//! Terminals and output batching.
//!
//! Each tab's program runs in a ConPTY pseudo console (`portable-pty`) in the
//! tab's folder. Three threads serve it:
//!
//! - the reader takes the console's output and hands it on in chunks, through
//!   a bounded queue, so a fast program waits for the app instead of filling
//!   memory;
//! - the batcher gathers those chunks and sends them on about every
//!   [`FLUSH_EVERY`], or as soon as [`FLUSH_AT`] bytes are waiting, never more
//!   than [`FLUSH_AT`] at once;
//! - the waiter waits for the program to exit, lets its last output through,
//!   closes the console and reports the exit code.
//!
//! The console starts with a cursor position request (`ESC [ 6 n`, ConPTY's
//! `PSEUDOCONSOLE_INHERIT_CURSOR`) and draws nothing until it is answered. The
//! batcher answers it with the top left corner and leaves it out of the output,
//! so a tab starts whether or not its terminal view exists yet.

use std::collections::HashMap;
use std::io::{self, Read, Write};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use portable_pty::{ChildKiller, MasterPty, PtySize, SlavePty, native_pty_system};
use serde::{Deserialize, Serialize};

use crate::procs::{self, ProcessIdentity};
use crate::state::{ExitClass, classify_exit};
use crate::status::Statuses;

/// The longest output waits before it is sent on.
pub const FLUSH_EVERY: Duration = Duration::from_millis(8);

/// Output is sent on once this much is waiting, and never more at once.
pub const FLUSH_AT: usize = 64 * 1024;

/// Bytes the reader takes from the console at a time.
const READ_SIZE: usize = 16 * 1024;

/// Chunks the reader may get ahead of the batcher. With [`READ_SIZE`] and
/// [`FLUSH_AT`] this bounds the output held per tab to about 200 KB.
const QUEUED_CHUNKS: usize = 8;

/// After the program exits, the console is closed once its output has been
/// quiet this long, or at the latest after [`SETTLE_LIMIT`], so the last lines
/// it drew are not lost.
const SETTLE: Duration = Duration::from_millis(100);
const SETTLE_LIMIT: Duration = Duration::from_secs(2);

/// The console's opening cursor position request, and the answer it gets.
const CURSOR_REQUEST: &[u8] = b"\x1b[6n";
const CURSOR_AT_TOP_LEFT: &[u8] = b"\x1b[1;1R";

/// Every tab's program gets these: the tab's id and the status pipe's path.
pub const TAB_ENV: &str = "AGENT_DECK_TAB";
pub const PIPE_ENV: &str = "AGENT_DECK_PIPE";

/// What a tab runs.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Launch {
    /// A program on the `PATH`, or a path to one.
    pub program: String,
    pub args: Vec<String>,
    /// The program's working folder.
    pub folder: PathBuf,
    /// Added to the app's own environment, after [`TAB_ENV`] and [`PIPE_ENV`].
    #[serde(default)]
    pub env: Vec<(String, String)>,
}

/// Columns and rows.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Size {
    pub cols: u16,
    pub rows: u16,
}

impl From<Size> for PtySize {
    fn from(size: Size) -> PtySize {
        PtySize {
            cols: size.cols.max(1),
            rows: size.rows.max(1),
            pixel_width: 0,
            pixel_height: 0,
        }
    }
}

/// How a tab's program ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Exit {
    pub code: u32,
    pub class: ExitClass,
}

/// The console and both its ends. Dropping it closes the console, which ends
/// the reader and whatever is still attached to the console.
struct Console {
    master: Box<dyn MasterPty + Send>,
    _slave: Box<dyn SlavePty + Send>,
}

/// One tab's running program. Dropping it ends the program.
pub struct Terminal {
    console: Arc<Mutex<Option<Console>>>,
    input: Arc<Mutex<Box<dyn Write + Send>>>,
    process: Option<ProcessIdentity>,
    /// Ends the root process when its identity could not be read.
    killer: Mutex<Box<dyn ChildKiller + Send + Sync>>,
    /// Set before the app ends the program itself (design.md, "How an exit is
    /// classified").
    stopping: Arc<AtomicBool>,
    exited: Arc<AtomicBool>,
}

impl Terminal {
    /// Starts `launch` in a new console of `size`. `output` gets the console's
    /// output in batches; `exited` is called once, after the last output.
    pub fn start(
        tab: &str,
        pipe: &str,
        launch: &Launch,
        size: Size,
        output: impl FnMut(Vec<u8>) + Send + 'static,
        exited: impl FnOnce(Exit) + Send + 'static,
    ) -> io::Result<Terminal> {
        let pair = native_pty_system()
            .openpty(size.into())
            .map_err(io::Error::other)?;
        let mut command = portable_pty::CommandBuilder::new(&launch.program);
        command.args(&launch.args);
        command.cwd(&launch.folder);
        command.env(TAB_ENV, tab);
        command.env(PIPE_ENV, pipe);
        for (key, value) in &launch.env {
            command.env(key, value);
        }
        let mut child = pair
            .slave
            .spawn_command(command)
            .map_err(io::Error::other)?;
        let process = child.process_id().and_then(procs::identify);
        let killer = Mutex::new(child.clone_killer());
        let reader = pair.master.try_clone_reader().map_err(io::Error::other)?;
        let input = Arc::new(Mutex::new(
            pair.master.take_writer().map_err(io::Error::other)?,
        ));
        let console = Arc::new(Mutex::new(Some(Console {
            master: pair.master,
            _slave: pair.slave,
        })));
        let stopping = Arc::new(AtomicBool::new(false));
        let exited_flag = Arc::new(AtomicBool::new(false));
        let started = Instant::now();
        // Milliseconds after `started` of the latest output.
        let last_output = Arc::new(AtomicU64::new(0));

        let (chunks, queued) = mpsc::sync_channel(QUEUED_CHUNKS);
        let read_mark = last_output.clone();
        spawn("terminal reader", move || {
            let mut reader = reader;
            let mut buffer = vec![0; READ_SIZE];
            loop {
                match reader.read(&mut buffer) {
                    Ok(0) | Err(_) => return,
                    Ok(read) => {
                        read_mark.store(millis_since(started), Ordering::Relaxed);
                        if chunks.send(buffer[..read].to_vec()).is_err() {
                            return;
                        }
                    }
                }
            }
        });

        let (code_sender, code) = mpsc::channel();
        let reply_input = input.clone();
        let class_stopping = stopping.clone();
        let class_exited = exited_flag.clone();
        spawn("terminal batcher", move || {
            let reply = move |answer: &[u8]| {
                if let Ok(mut input) = reply_input.lock() {
                    let _ = input.write_all(answer).and_then(|()| input.flush());
                }
            };
            batch(queued, FLUSH_EVERY, FLUSH_AT, output, reply);
            // The reader has finished, so all output has been sent on.
            let code = code.recv().unwrap_or(u32::MAX);
            class_exited.store(true, Ordering::SeqCst);
            let class = classify_exit(class_stopping.load(Ordering::SeqCst), code);
            exited(Exit { code, class });
        });

        let waiter_console = console.clone();
        spawn("terminal waiter", move || {
            let code = child
                .wait()
                .map(|status| status.exit_code())
                .unwrap_or(u32::MAX);
            let exit = Instant::now();
            loop {
                let latest = last_output.load(Ordering::Relaxed);
                let quiet = Duration::from_millis(millis_since(started).saturating_sub(latest));
                if quiet >= SETTLE || exit.elapsed() >= SETTLE_LIMIT {
                    break;
                }
                std::thread::sleep(Duration::from_millis(10));
            }
            // Closing the console ends the reader, then the batcher reports.
            let closed = waiter_console.lock().map(|mut console| console.take());
            drop(closed);
            let _ = code_sender.send(code);
        });

        Ok(Terminal {
            console,
            input,
            process,
            killer,
            stopping,
            exited: exited_flag,
        })
    }

    /// Types `bytes` into the program.
    pub fn write(&self, bytes: &[u8]) -> io::Result<()> {
        let mut input = self
            .input
            .lock()
            .map_err(|_| io::Error::other("input lock poisoned"))?;
        input.write_all(bytes)?;
        input.flush()
    }

    /// Tells the program its console now has `size`. Does nothing once the
    /// program has ended.
    pub fn resize(&self, size: Size) -> io::Result<()> {
        let console = self
            .console
            .lock()
            .map_err(|_| io::Error::other("console lock poisoned"))?;
        match console.as_ref() {
            Some(console) => console.master.resize(size.into()).map_err(io::Error::other),
            None => Ok(()),
        }
    }

    /// The program's root process, as recorded for the boot sweep. `None` if it
    /// ended before it could be identified.
    pub fn process(&self) -> Option<&ProcessIdentity> {
        self.process.as_ref()
    }

    /// Whether the exit has been reported.
    pub fn has_exited(&self) -> bool {
        self.exited.load(Ordering::SeqCst)
    }

    /// Ends the program and everything it started. Its exit then counts as
    /// stopped by the app.
    pub fn stop(&self) {
        self.stopping.store(true, Ordering::SeqCst);
        if self.has_exited() {
            return;
        }
        let ended = self.process.as_ref().map(procs::end_tree);
        if !matches!(ended, Some(procs::EndOutcome::Ended { .. })) {
            if let Ok(mut killer) = self.killer.lock() {
                let _ = killer.kill();
            }
        }
    }
}

impl Drop for Terminal {
    fn drop(&mut self) {
        self.stop();
    }
}

fn spawn(name: &str, work: impl FnOnce() + Send + 'static) {
    std::thread::Builder::new()
        .name(name.into())
        .spawn(work)
        .expect("start a terminal thread");
}

fn millis_since(start: Instant) -> u64 {
    u64::try_from(start.elapsed().as_millis()).unwrap_or(u64::MAX)
}

/// Gathers `chunks` and passes them to `send`: once `every` has passed since
/// the oldest unsent byte, or once `at` bytes are waiting, at most `at` bytes
/// at a time. Returns when `chunks` ends, after sending the rest.
///
/// If the output starts with the console's cursor position request, that is
/// answered through `reply` and left out.
fn batch(
    chunks: Receiver<Vec<u8>>,
    every: Duration,
    at: usize,
    mut send: impl FnMut(Vec<u8>),
    mut reply: impl FnMut(&[u8]),
) {
    let mut waiting: Vec<u8> = Vec::new();
    let mut due: Option<Instant> = None;
    // Until the start of the output has been checked for the request.
    let mut checking_start = true;
    loop {
        let next = match due {
            Some(due) => chunks.recv_timeout(due.saturating_duration_since(Instant::now())),
            None => chunks.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        let ended = match next {
            Ok(chunk) => {
                waiting.extend_from_slice(&chunk);
                if checking_start {
                    if waiting.len() < CURSOR_REQUEST.len() && CURSOR_REQUEST.starts_with(&waiting)
                    {
                        // Only part of it so far.
                        continue;
                    }
                    checking_start = false;
                    if waiting.starts_with(CURSOR_REQUEST) {
                        reply(CURSOR_AT_TOP_LEFT);
                        waiting.drain(..CURSOR_REQUEST.len());
                    }
                }
                false
            }
            Err(RecvTimeoutError::Timeout) => false,
            Err(RecvTimeoutError::Disconnected) => true,
        };
        while waiting.len() >= at {
            let rest = waiting.split_off(at);
            send(std::mem::replace(&mut waiting, rest));
        }
        let now = Instant::now();
        if waiting.is_empty() {
            due = None;
        } else if ended || due.is_some_and(|due| due <= now) {
            send(std::mem::take(&mut waiting));
            due = None;
        } else if due.is_none() {
            due = Some(now + every);
        }
        if ended {
            return;
        }
    }
}

// ---------------------------------------------------------------- app commands

/// What the frontend hears about a tab's program, besides its output.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum TerminalEvent {
    Exited(Exit),
}

/// The running terminals, by tab id.
pub struct Terminals {
    pipe: String,
    tabs: Mutex<HashMap<String, Terminal>>,
}

impl Terminals {
    /// `pipe` is the status pipe every tab's program is told about.
    pub fn new(pipe: String) -> Terminals {
        Terminals {
            pipe,
            tabs: Mutex::new(HashMap::new()),
        }
    }

    /// Starts `launch` in `tab`, ending what ran there before. Returns the
    /// program's process record.
    pub fn start(
        &self,
        tab: &str,
        launch: &Launch,
        size: Size,
        output: impl FnMut(Vec<u8>) + Send + 'static,
        exited: impl FnOnce(Exit) + Send + 'static,
    ) -> io::Result<Option<ProcessIdentity>> {
        let mut tabs = self.lock()?;
        if let Some(previous) = tabs.remove(tab) {
            previous.stop();
        }
        let terminal = Terminal::start(tab, &self.pipe, launch, size, output, exited)?;
        let process = terminal.process().cloned();
        tabs.insert(tab.to_owned(), terminal);
        Ok(process)
    }

    pub fn write(&self, tab: &str, bytes: &[u8]) -> io::Result<()> {
        self.with(tab, |terminal| terminal.write(bytes))
    }

    pub fn resize(&self, tab: &str, size: Size) -> io::Result<()> {
        self.with(tab, |terminal| terminal.resize(size))
    }

    /// Ends the tab's program and forgets the tab. Its exit is still reported.
    pub fn stop(&self, tab: &str) -> io::Result<()> {
        let terminal = self.lock()?.remove(tab);
        if let Some(terminal) = terminal {
            terminal.stop();
        }
        Ok(())
    }

    /// Ends every program, for the app closing.
    pub fn stop_all(&self) {
        if let Ok(tabs) = self.tabs.lock() {
            for terminal in tabs.values() {
                terminal.stop();
            }
        }
    }

    fn with(&self, tab: &str, work: impl FnOnce(&Terminal) -> io::Result<()>) -> io::Result<()> {
        let tabs = self.lock()?;
        let terminal = tabs.get(tab).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::NotFound,
                format!("no terminal for tab {tab}"),
            )
        })?;
        work(terminal)
    }

    fn lock(&self) -> io::Result<std::sync::MutexGuard<'_, HashMap<String, Terminal>>> {
        self.tabs
            .lock()
            .map_err(|_| io::Error::other("terminals lock poisoned"))
    }
}

// A session is started by `sessions::session_start`, which builds its command
// line and records it.

#[tauri::command]
pub fn terminal_write(
    terminals: tauri::State<'_, Terminals>,
    tab: String,
    data: String,
) -> Result<(), String> {
    terminals
        .write(&tab, data.as_bytes())
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn terminal_resize(
    terminals: tauri::State<'_, Terminals>,
    tab: String,
    size: Size,
) -> Result<(), String> {
    terminals
        .resize(&tab, size)
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub fn terminal_stop(
    terminals: tauri::State<'_, Terminals>,
    statuses: tauri::State<'_, Statuses>,
    telemetry: tauri::State<'_, crate::telemetry_worker::TelemetryWorker>,
    tab: String,
) -> Result<(), String> {
    statuses.remove(&tab);
    telemetry.forget(&tab);
    terminals.stop(&tab).map_err(|error| error.to_string())
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use tauri::ipc::{Channel, InvokeResponseBody};

    const PATIENCE: Duration = Duration::from_secs(20);
    const SIZE: Size = Size {
        cols: 100,
        rows: 30,
    };
    const PIPE: &str = r"\\.\pipe\agent-deck-test";

    /// A started terminal and what it has printed so far.
    struct Watched {
        terminal: Terminal,
        output: Arc<Mutex<Vec<u8>>>,
        exit: Receiver<Exit>,
    }

    impl Watched {
        fn start(program: &str, args: &[&str], folder: PathBuf) -> Watched {
            Watched::start_with(program, args, folder, SIZE, Vec::new())
        }

        fn start_with(
            program: &str,
            args: &[&str],
            folder: PathBuf,
            size: Size,
            env: Vec<(String, String)>,
        ) -> Watched {
            let launch = Launch {
                program: program.into(),
                args: args.iter().map(|arg| arg.to_string()).collect(),
                folder,
                env,
            };
            let output = Arc::new(Mutex::new(Vec::new()));
            let (exit_sender, exit) = mpsc::channel();
            // Through a real Tauri channel, as the app sends it.
            let collected = output.clone();
            let channel: Channel<InvokeResponseBody> = Channel::new(move |body| {
                if let InvokeResponseBody::Raw(bytes) = body {
                    collected.lock().unwrap().extend_from_slice(&bytes);
                }
                Ok(())
            });
            let terminal = Terminal::start(
                "tab-1",
                PIPE,
                &launch,
                size,
                move |bytes| channel.send(InvokeResponseBody::Raw(bytes)).expect("send"),
                move |exit| exit_sender.send(exit).expect("report"),
            )
            .expect("start");
            Watched {
                terminal,
                output,
                exit,
            }
        }

        fn exit(&self) -> Exit {
            self.exit.recv_timeout(PATIENCE).expect("the program exits")
        }

        fn text(&self) -> String {
            visible_text(&self.output.lock().unwrap())
        }

        fn wait_for(&self, needle: &str) {
            let deadline = Instant::now() + PATIENCE;
            while !self.text().contains(needle) {
                assert!(
                    Instant::now() < deadline,
                    "never printed {needle:?}: {:?}",
                    self.text()
                );
                std::thread::sleep(Duration::from_millis(20));
            }
        }
    }

    /// The text of terminal output, without escape sequences. A cursor move
    /// forward (`ESC [ n C`), which ConPTY uses for spaces, becomes spaces.
    pub(crate) fn visible_text(bytes: &[u8]) -> String {
        let text = String::from_utf8_lossy(bytes);
        let mut out = String::new();
        let mut chars = text.chars();
        while let Some(c) = chars.next() {
            if c != '\x1b' {
                out.push(c);
                continue;
            }
            match chars.next() {
                // CSI: parameters, then one final byte.
                Some('[') => {
                    let mut parameters = String::new();
                    for c in chars.by_ref() {
                        if ('\x40'..='\x7e').contains(&c) {
                            if c == 'C' {
                                let count = parameters.parse().unwrap_or(1);
                                out.extend(std::iter::repeat_n(' ', count));
                            }
                            break;
                        }
                        parameters.push(c);
                    }
                }
                // OSC: up to BEL or ESC \.
                Some(']') => {
                    while let Some(c) = chars.next() {
                        if c == '\x07' {
                            break;
                        }
                        if c == '\x1b' {
                            chars.next();
                            break;
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    fn here() -> PathBuf {
        std::env::current_dir().expect("current dir")
    }

    #[test]
    fn output_reaches_the_channel() {
        let watched = Watched::start("cmd", &["/d", "/c", "echo hi"], here());
        let exit = watched.exit();
        assert!(watched.text().contains("hi"), "{:?}", watched.text());
        assert_eq!(
            exit,
            Exit {
                code: 0,
                class: ExitClass::EndedByUser
            }
        );
        // The opening cursor request was answered and left out.
        let output = watched.output.lock().unwrap();
        assert!(
            !output
                .windows(CURSOR_REQUEST.len())
                .any(|bytes| bytes == CURSOR_REQUEST)
        );
    }

    #[test]
    fn the_exit_code_is_reported() {
        let watched = Watched::start("cmd", &["/d", "/c", "exit 3"], here());
        assert_eq!(
            watched.exit(),
            Exit {
                code: 3,
                class: ExitClass::Failed
            }
        );
        assert!(watched.terminal.has_exited());
    }

    #[test]
    fn the_program_runs_in_the_folder_with_the_tab_env() {
        let folder = std::env::temp_dir();
        let watched = Watched::start_with(
            "cmd",
            &[
                "/d",
                "/c",
                "cd & echo [%AGENT_DECK_TAB%] [%AGENT_DECK_PIPE%] [%EXTRA%]",
            ],
            folder.clone(),
            SIZE,
            vec![("EXTRA".into(), "more".into())],
        );
        watched.exit();
        let text = watched.text();
        let shown = folder.display().to_string();
        let shown = shown.trim_end_matches('\\').to_lowercase();
        assert!(text.to_lowercase().contains(&shown), "{shown} in {text:?}");
        assert!(
            text.contains(&format!("[tab-1] [{PIPE}] [more]")),
            "{text:?}"
        );
    }

    #[test]
    fn input_reaches_the_program_and_a_resize_is_seen() {
        // Waits for a line, then prints its console size.
        let script = "$null = [Console]::ReadLine(); $s = $Host.UI.RawUI.WindowSize; \
                      Write-Output \"size=$($s.Width)x$($s.Height)\"";
        let watched = Watched::start(
            "powershell",
            &[
                "-NoLogo",
                "-NoProfile",
                "-NonInteractive",
                "-Command",
                script,
            ],
            here(),
        );
        watched
            .terminal
            .resize(Size {
                cols: 123,
                rows: 41,
            })
            .expect("resize");
        watched.terminal.write(b"go\r").expect("type");
        watched.wait_for("size=123x41");
        assert_eq!(watched.exit().code, 0);
        // After the exit, a resize is a harmless no-op.
        watched.terminal.resize(SIZE).expect("resize after exit");
    }

    #[test]
    fn stop_ends_the_program_and_its_children_as_stopped_by_the_app() {
        // cmd starts ping as its child.
        let watched = Watched::start("cmd", &["/d", "/c", "ping -n 30 127.0.0.1"], here());
        watched.wait_for("127.0.0.1");
        let root = watched.terminal.process().cloned().expect("identified");
        assert!(root.image.eq_ignore_ascii_case("cmd.exe"), "{}", root.image);
        watched.terminal.stop();
        assert_eq!(watched.exit().class, ExitClass::StoppedByApp);
        assert_eq!(procs::end_tree(&root), procs::EndOutcome::NotRunning);
    }

    #[test]
    fn a_missing_program_is_an_error() {
        let launch = Launch {
            program: "agent-deck-no-such-program".into(),
            args: vec![],
            folder: here(),
            env: vec![],
        };
        assert!(Terminal::start("t", PIPE, &launch, SIZE, |_| {}, |_| {}).is_err());
    }

    #[test]
    fn terminals_start_write_and_stop_by_tab() {
        let terminals = Terminals::new(PIPE.into());
        let (exit_sender, exits) = mpsc::channel();
        let launch = Launch {
            program: "cmd".into(),
            args: vec!["/d".into(), "/k".into()],
            folder: here(),
            env: vec![],
        };
        let sender = exit_sender.clone();
        terminals
            .start(
                "a",
                &launch,
                SIZE,
                |_| {},
                move |exit| sender.send(("a1", exit)).unwrap(),
            )
            .expect("start a");
        // Starting the tab again ends what ran there first.
        let sender = exit_sender.clone();
        terminals
            .start(
                "a",
                &launch,
                SIZE,
                |_| {},
                move |exit| sender.send(("a2", exit)).unwrap(),
            )
            .expect("start a again");
        let (which, exit) = exits.recv_timeout(PATIENCE).expect("first one ended");
        assert_eq!((which, exit.class), ("a1", ExitClass::StoppedByApp));

        terminals.write("a", b"exit 0\r").expect("type");
        let (which, exit) = exits.recv_timeout(PATIENCE).expect("second one ended");
        assert_eq!(
            (which, exit),
            (
                "a2",
                Exit {
                    code: 0,
                    class: ExitClass::EndedByUser
                }
            )
        );

        assert_eq!(
            terminals.write("b", b"x").unwrap_err().kind(),
            io::ErrorKind::NotFound
        );
        terminals.stop("a").expect("stop");
        terminals.stop("a").expect("stopping again is fine");

        // Closing the app ends every tab as stopped by the app.
        for tab in ["b", "c"] {
            let sender = exit_sender.clone();
            terminals
                .start(
                    tab,
                    &launch,
                    SIZE,
                    |_| {},
                    move |exit| sender.send((tab, exit)).unwrap(),
                )
                .expect("start");
        }
        terminals.stop_all();
        let mut ended: Vec<_> = (0..2)
            .map(|_| exits.recv_timeout(PATIENCE).expect("ended"))
            .map(|(tab, exit)| (tab, exit.class))
            .collect();
        ended.sort_by_key(|(tab, _)| *tab);
        assert_eq!(
            ended,
            [
                ("b", ExitClass::StoppedByApp),
                ("c", ExitClass::StoppedByApp)
            ]
        );
    }

    // ------------------------------------------------------------ 10 MB burst

    /// Working set and peak working set of a process, in bytes.
    fn memory_of(process: windows_sys::Win32::Foundation::HANDLE) -> Option<(usize, usize)> {
        use windows_sys::Win32::System::ProcessStatus::{
            K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS,
        };
        // SAFETY: the counters are a live local of the size passed.
        unsafe {
            let mut counters: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
            let size = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
            (K32GetProcessMemoryInfo(process, &mut counters, size) != 0)
                .then_some((counters.WorkingSetSize, counters.PeakWorkingSetSize))
        }
    }

    /// The console hosts this test process has started, open for reading
    /// their memory.
    fn console_hosts() -> Vec<std::os::windows::io::OwnedHandle> {
        use std::os::windows::io::FromRawHandle;
        use windows_sys::Win32::System::Threading::{
            OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
        };
        let me = std::process::id();
        procs::snapshot()
            .into_iter()
            .filter(|(_, parent)| *parent == me)
            .filter_map(|(pid, _)| procs::identify(pid))
            .filter(|child| {
                child.image.eq_ignore_ascii_case("conhost.exe")
                    || child.image.eq_ignore_ascii_case("OpenConsole.exe")
            })
            .filter_map(|child| {
                // SAFETY: no pointers; a non-null result is a handle we own.
                let handle = unsafe {
                    OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ,
                        0,
                        child.pid,
                    )
                };
                (!handle.is_null())
                    .then(|| unsafe { std::os::windows::io::OwnedHandle::from_raw_handle(handle) })
            })
            .collect()
    }

    /// Task 4.2: 10 MB through ConPTY and the batching, measured. ConPTY draws
    /// what the program prints rather than passing its bytes on, so "all
    /// delivered" means every line arrives, in order. The output goes to a file
    /// as it arrives, so the test's own memory stays out of the measurement.
    /// Run with `--nocapture` to see the numbers (`docs/manual-checks.md`).
    #[test]
    fn a_10_mb_burst_arrives_whole() {
        use std::fmt::Write as _;
        use std::os::windows::io::AsRawHandle;
        use windows_sys::Win32::System::Threading::GetCurrentProcess;

        const LINES: usize = 100_000;
        let dir = std::env::temp_dir().join(format!("agent-deck-burst-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let source = dir.join("burst.txt");
        let mut text = String::with_capacity(11 << 20);
        // Varied letters, so nothing is shortened as a run of one character.
        let alphabet: Vec<char> = ('a'..='z').chain('A'..='Z').chain('0'..='9').collect();
        for n in 0..LINES {
            let filler: String = (0..92)
                .map(|i| alphabet[(n * 7 + i * 13) % alphabet.len()])
                .collect();
            writeln!(text, "L{n:06} {filler}\r").expect("format");
        }
        std::fs::write(&source, &text).expect("write the source");
        let source_bytes = text.len();
        drop(text);

        let raw_path = dir.join("output.bin");
        let mut raw = std::io::BufWriter::new(std::fs::File::create(&raw_path).expect("sink"));
        let delivered = Arc::new(AtomicU64::new(0));
        let sends = Arc::new(AtomicU64::new(0));
        let largest = Arc::new(AtomicU64::new(0));
        let (counted, sent, big) = (delivered.clone(), sends.clone(), largest.clone());
        let (done, finished) = mpsc::channel();

        // SAFETY: the pseudo handle of this process needs no closing.
        let me = || unsafe { GetCurrentProcess() };
        let before = memory_of(me()).expect("own memory").0;
        let sampling = Arc::new(AtomicBool::new(true));
        let still = sampling.clone();
        let sampler = std::thread::spawn(move || {
            let (mut own_peak, mut host_peak) = (0usize, 0usize);
            let mut hosts = Vec::new();
            while still.load(Ordering::Relaxed) {
                if hosts.is_empty() {
                    hosts = console_hosts();
                }
                own_peak = own_peak.max(memory_of(me()).map_or(0, |(now, _)| now));
                for host in &hosts {
                    let raw = host.as_raw_handle() as windows_sys::Win32::Foundation::HANDLE;
                    host_peak = host_peak.max(memory_of(raw).map_or(0, |(_, peak)| peak));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            (own_peak, host_peak)
        });

        let launch = Launch {
            program: "cmd".into(),
            args: vec![
                "/d".into(),
                "/c".into(),
                format!("type {}", source.display()),
            ],
            folder: dir.clone(),
            env: vec![],
        };
        let start = Instant::now();
        let terminal = Terminal::start(
            "burst",
            PIPE,
            &launch,
            Size {
                cols: 200,
                rows: 50,
            },
            move |bytes| {
                counted.fetch_add(bytes.len() as u64, Ordering::Relaxed);
                sent.fetch_add(1, Ordering::Relaxed);
                big.fetch_max(bytes.len() as u64, Ordering::Relaxed);
                raw.write_all(&bytes).expect("sink write");
            },
            move |exit| done.send(exit).expect("report"),
        )
        .expect("start");
        let exit = finished
            .recv_timeout(Duration::from_secs(300))
            .expect("type finishes");
        let elapsed = start.elapsed();
        sampling.store(false, Ordering::Relaxed);
        let (own_peak, host_peak) = sampler.join().expect("sampler");
        drop(terminal);
        assert_eq!(exit.code, 0);

        let output = std::fs::read(&raw_path).expect("read the output");
        let shown = visible_text(&output);
        let mut from = 0;
        for n in 0..LINES {
            let marker = format!("L{n:06} ");
            match shown[from..].find(&marker) {
                Some(at) => from += at + marker.len(),
                None => panic!(
                    "line {n} missing or out of order; output in {}",
                    raw_path.display()
                ),
            }
        }
        let _ = std::fs::remove_dir_all(&dir);
        assert!(largest.load(Ordering::Relaxed) as usize <= FLUSH_AT);

        let mb = |bytes: usize| bytes as f64 / (1 << 20) as f64;
        eprintln!(
            "burst: {:.1} MB source, {:.1} MB delivered in {} sends (largest {} KB), {:.2} s, \
             {:.1} MB/s; test process working set +{:.1} MB at peak, console host peak {:.1} MB",
            mb(source_bytes),
            mb(delivered.load(Ordering::Relaxed) as usize),
            sends.load(Ordering::Relaxed),
            largest.load(Ordering::Relaxed) / 1024,
            elapsed.as_secs_f64(),
            mb(source_bytes) / elapsed.as_secs_f64(),
            mb(own_peak.saturating_sub(before)),
            mb(host_peak),
        );
    }

    // ------------------------------------------------------------ batching

    /// Runs [`batch`] over `chunks`, sent `gap` apart. Returns what was sent on
    /// and the replies to the console.
    fn batched(
        chunks: Vec<Vec<u8>>,
        gap: Duration,
        every: Duration,
        at: usize,
    ) -> (Vec<Vec<u8>>, Vec<Vec<u8>>) {
        let (sender, queued) = mpsc::sync_channel(QUEUED_CHUNKS);
        let feeder = std::thread::spawn(move || {
            for chunk in chunks {
                sender.send(chunk).unwrap();
                std::thread::sleep(gap);
            }
        });
        let mut sent = Vec::new();
        let mut replies = Vec::new();
        batch(
            queued,
            every,
            at,
            |bytes| sent.push(bytes),
            |answer| replies.push(answer.to_vec()),
        );
        feeder.join().unwrap();
        (sent, replies)
    }

    #[test]
    fn batching_keeps_every_byte_in_order_and_caps_each_send() {
        let data: Vec<u8> = (0..1_000_000u32).map(|n| (n % 251) as u8).collect();
        let chunks = data.chunks(10_007).map(<[u8]>::to_vec).collect();
        let (sent, replies) = batched(chunks, Duration::ZERO, FLUSH_EVERY, FLUSH_AT);
        assert!(
            sent.iter()
                .all(|piece| !piece.is_empty() && piece.len() <= FLUSH_AT)
        );
        assert_eq!(sent.concat(), data);
        assert!(replies.is_empty());
    }

    #[test]
    fn small_output_is_gathered_then_sent_after_a_short_wait() {
        let chunks = (0..5).map(|n| vec![b'a' + n]).collect();
        let (sent, _) = batched(
            chunks,
            Duration::from_millis(1),
            Duration::from_millis(500),
            FLUSH_AT,
        );
        assert_eq!(sent, vec![b"abcde".to_vec()]);

        // Chunks further apart than the wait go separately.
        let chunks = vec![b"a".to_vec(), b"b".to_vec()];
        let (sent, _) = batched(
            chunks,
            Duration::from_millis(150),
            Duration::from_millis(10),
            FLUSH_AT,
        );
        assert_eq!(sent, vec![b"a".to_vec(), b"b".to_vec()]);
    }

    #[test]
    fn the_opening_cursor_request_is_answered_even_when_split() {
        let chunks = vec![b"\x1b[".to_vec(), b"6nhello".to_vec()];
        let (sent, replies) = batched(chunks, Duration::from_millis(1), FLUSH_EVERY, FLUSH_AT);
        assert_eq!(sent.concat(), b"hello");
        assert_eq!(replies, vec![CURSOR_AT_TOP_LEFT.to_vec()]);

        // ConPTY sends it on its own, then the rest once it is answered.
        let chunks = vec![CURSOR_REQUEST.to_vec(), b"hello".to_vec()];
        let (sent, replies) = batched(chunks, Duration::from_millis(1), FLUSH_EVERY, FLUSH_AT);
        assert_eq!(sent.concat(), b"hello");
        assert_eq!(replies, vec![CURSOR_AT_TOP_LEFT.to_vec()]);

        // Only at the very start.
        let (sent, replies) = batched(
            vec![b"x\x1b[6n".to_vec()],
            Duration::ZERO,
            FLUSH_EVERY,
            FLUSH_AT,
        );
        assert_eq!(sent.concat(), b"x\x1b[6n");
        assert!(replies.is_empty());

        // Output that ends inside the request is still sent.
        let (sent, replies) = batched(
            vec![b"\x1b".to_vec()],
            Duration::ZERO,
            FLUSH_EVERY,
            FLUSH_AT,
        );
        assert_eq!(sent.concat(), b"\x1b");
        assert!(replies.is_empty());
    }
}
