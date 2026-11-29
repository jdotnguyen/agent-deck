//! The status pipe server and the Claude settings files.
//!
//! Uses nothing else of the app, so that `tests/claude_hooks.rs` can compile it
//! beside the built `deck-hook`.

use std::fs::File;
use std::io::{self, BufRead, BufReader, Read};
use std::os::windows::ffi::OsStrExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use serde::Deserialize;
use windows_sys::Win32::Foundation::{ERROR_NO_DATA, ERROR_PIPE_CONNECTED, INVALID_HANDLE_VALUE};
use windows_sys::Win32::Storage::FileSystem::{FILE_FLAG_FIRST_PIPE_INSTANCE, PIPE_ACCESS_INBOUND};
use windows_sys::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, DisconnectNamedPipe, PIPE_READMODE_BYTE,
    PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_UNLIMITED_INSTANCES, PIPE_WAIT,
};

/// The pipe's buffer, and the longest line read from it.
const LINE_LIMIT: u32 = 64 * 1024;

/// The longest Claude Code waits for one run of the helper, in seconds.
const HOOK_TIMEOUT: u32 = 5;

/// The Claude Code events the helper is run for (design.md, "Status events").
const CLAUDE_EVENTS: [&str; 9] = [
    "SessionStart",
    "UserPromptSubmit",
    "PermissionRequest",
    "Notification",
    "PostToolUse",
    "PostToolUseFailure",
    "Stop",
    "StopFailure",
    "SessionEnd",
];

/// The tools that stop to ask the user something. `PreToolUse` runs the helper
/// for these only.
const ASKING_TOOLS: &str = "AskUserQuestion|ExitPlanMode";

/// This run's status pipe, `\\.\pipe\agent-deck-<random>`. Every tab's program
/// gets it in `AGENT_DECK_PIPE`, and `deck-hook` writes its events to it. The
/// [`PipeServer`] listens on it.
pub fn pipe_path() -> &'static str {
    static PIPE: OnceLock<String> = OnceLock::new();
    PIPE.get_or_init(|| format!(r"\\.\pipe\agent-deck-{}", uuid::Uuid::new_v4().simple()))
}

/// One line from `deck-hook`.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct HookEvent {
    /// Id of the tab the event comes from.
    pub tab: String,
    /// `claude` or `codex`.
    pub agent: String,
    /// The agent's own name for the event, such as `Stop` or
    /// `agent-turn-complete`.
    pub event: String,
    /// The agent's id for the conversation.
    pub session_id: Option<String>,
    /// Claude Code: the notification type, the session start's source, or the
    /// tool's name.
    pub detail: Option<String>,
    /// Claude Code: set when the event comes from a subagent.
    pub agent_id: Option<String>,
}

/// Listens on a named pipe and passes on each event written to it, one at a
/// time and in the order the helpers connected. Dropping it stops listening.
pub struct PipeServer {
    path: String,
    closing: Arc<AtomicBool>,
    thread: Option<JoinHandle<()>>,
}

impl PipeServer {
    /// Starts listening on `path`. It is ready when this returns. Fails if the
    /// pipe already exists.
    pub fn start(
        path: &str,
        mut received: impl FnMut(HookEvent) + Send + 'static,
    ) -> io::Result<PipeServer> {
        let mut pipe = create_instance(path, true)?;
        let closing = Arc::new(AtomicBool::new(false));
        let (name, stop) = (path.to_owned(), closing.clone());
        let thread = std::thread::Builder::new()
            .name("status pipe".into())
            .spawn(move || {
                loop {
                    let connected = wait_for_client(&pipe);
                    if stop.load(Ordering::SeqCst) {
                        return;
                    }
                    if let Err(error) = connected {
                        eprintln!("status pipe: {error}");
                        std::thread::sleep(Duration::from_millis(100));
                        disconnect(&pipe);
                        continue;
                    }
                    // The next instance exists before this one is read, so the next
                    // helper can connect and write meanwhile.
                    let next = create_instance(&name, false);
                    if let Some(event) = read_event(&pipe) {
                        received(event);
                    }
                    match next {
                        Ok(next) => pipe = next,
                        Err(error) => {
                            eprintln!("status pipe: {error}");
                            disconnect(&pipe);
                        }
                    }
                }
            })?;
        Ok(PipeServer {
            path: path.to_owned(),
            closing,
            thread: Some(thread),
        })
    }
}

impl Drop for PipeServer {
    fn drop(&mut self) {
        self.closing.store(true, Ordering::SeqCst);
        let Some(thread) = self.thread.take() else {
            return;
        };
        // Connecting ends the thread's wait for a client.
        while !thread.is_finished() {
            let _ = std::fs::OpenOptions::new().write(true).open(&self.path);
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = thread.join();
    }
}

fn create_instance(path: &str, first: bool) -> io::Result<File> {
    let wide: Vec<u16> = std::ffi::OsStr::new(path)
        .encode_wide()
        .chain([0])
        .collect();
    let first = if first {
        FILE_FLAG_FIRST_PIPE_INSTANCE
    } else {
        0
    };
    // SAFETY: the name is live and nul-terminated. Without security attributes,
    // only this user, administrators and the system may write to the pipe.
    let handle = unsafe {
        CreateNamedPipeW(
            wide.as_ptr(),
            PIPE_ACCESS_INBOUND | first,
            PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            0,
            LINE_LIMIT,
            0,
            std::ptr::null(),
        )
    };
    if handle == INVALID_HANDLE_VALUE {
        return Err(io::Error::last_os_error());
    }
    // SAFETY: a new handle that nothing else owns.
    Ok(unsafe { File::from_raw_handle(handle) })
}

fn wait_for_client(pipe: &File) -> io::Result<()> {
    // SAFETY: the handle is live; no overlapped I/O.
    if unsafe { ConnectNamedPipe(pipe.as_raw_handle(), std::ptr::null_mut()) } != 0 {
        return Ok(());
    }
    let error = io::Error::last_os_error();
    match error.raw_os_error().map(|code| code as u32) {
        // The client came before this call. With `ERROR_NO_DATA` it has also
        // gone again, and what it wrote is still there to read.
        Some(ERROR_PIPE_CONNECTED | ERROR_NO_DATA) => Ok(()),
        _ => Err(error),
    }
}

fn disconnect(pipe: &File) {
    // SAFETY: the handle is live. Failing leaves nothing to do.
    unsafe { DisconnectNamedPipe(pipe.as_raw_handle()) };
}

/// The client's line, or `None` if it sent none that is an event.
fn read_event(pipe: &File) -> Option<HookEvent> {
    let mut line = Vec::new();
    BufReader::new(pipe.take(u64::from(LINE_LIMIT)))
        .read_until(b'\n', &mut line)
        .ok()?;
    serde_json::from_slice(&line).ok()
}

/// The Claude Code plugin that is on only in three.js projects. Its MCP servers
/// run several Node processes in every session that has it.
const THREE_PLUGIN: &str = "parallax-threejs@synced";

/// The settings file in the app's data folder for a tab whose folder is, or is
/// not, in a three.js project: `run\claude-hooks-three.json` or
/// `run\claude-hooks.json`.
pub fn claude_settings_file(data_dir: &Path, three: bool) -> PathBuf {
    let name = if three {
        "claude-hooks-three.json"
    } else {
        "claude-hooks.json"
    };
    data_dir.join("run").join(name)
}

/// The settings a Claude Code tab gets through `--settings`, which adds them to
/// the user's own: hooks that run `helper`, and [`THREE_PLUGIN`] on or off. The
/// hooks run the helper directly, with no shell, so any path works.
fn claude_settings(helper: &Path, three: bool) -> serde_json::Value {
    let run = serde_json::json!({
        "type": "command",
        "command": helper.display().to_string(),
        "args": ["claude"],
        "timeout": HOOK_TIMEOUT,
    });
    let mut hooks: serde_json::Map<String, serde_json::Value> = CLAUDE_EVENTS
        .iter()
        .map(|event| (event.to_string(), serde_json::json!([{ "hooks": [run] }])))
        .collect();
    hooks.insert(
        "PreToolUse".into(),
        serde_json::json!([{ "matcher": ASKING_TOOLS, "hooks": [run] }]),
    );
    serde_json::json!({ "hooks": hooks, "enabledPlugins": { THREE_PLUGIN: three } })
}

/// Writes both settings files. Done on each launch, before any tab starts, so
/// they name the helper of the running copy.
pub fn write_claude_settings(data_dir: &Path, helper: &Path) -> io::Result<()> {
    for three in [false, true] {
        let file = claude_settings_file(data_dir, three);
        if let Some(dir) = file.parent() {
            std::fs::create_dir_all(dir)?;
        }
        std::fs::write(
            file,
            serde_json::to_vec_pretty(&claude_settings(helper, three))?,
        )?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    use std::sync::mpsc;

    const PATIENCE: Duration = Duration::from_secs(10);

    fn test_pipe() -> String {
        format!(
            r"\\.\pipe\agent-deck-test-{}",
            uuid::Uuid::new_v4().simple()
        )
    }

    /// Writes `text` as a client does, waiting while the server is busy.
    fn send(path: &str, text: &str) {
        let deadline = std::time::Instant::now() + PATIENCE;
        loop {
            match std::fs::OpenOptions::new().write(true).open(path) {
                Ok(mut pipe) => return pipe.write_all(text.as_bytes()).expect("write"),
                Err(error) => assert!(std::time::Instant::now() < deadline, "open: {error}"),
            }
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    #[test]
    fn events_arrive_in_the_order_sent_and_other_lines_are_skipped() {
        let path = test_pipe();
        let (sender, received) = mpsc::channel();
        let server =
            PipeServer::start(&path, move |event| sender.send(event).unwrap()).expect("serve");
        for n in 0..50 {
            if n % 10 == 0 {
                send(&path, "not json\n");
                send(&path, "");
            }
            send(
                &path,
                &format!("{{\"tab\":\"t{n}\",\"agent\":\"claude\",\"event\":\"Stop\"}}\n"),
            );
        }
        for n in 0..50 {
            let event = received.recv_timeout(PATIENCE).expect("an event");
            let expected = HookEvent {
                tab: format!("t{n}"),
                agent: "claude".into(),
                event: "Stop".into(),
                ..HookEvent::default()
            };
            assert_eq!(event, expected);
        }
        // A second server cannot take over the same pipe.
        assert!(PipeServer::start(&path, |_| {}).is_err());
        drop(server);
        assert!(
            std::fs::OpenOptions::new().write(true).open(&path).is_err(),
            "still listening"
        );
    }

    #[test]
    fn the_settings_run_the_helper_for_each_event() {
        let helper = Path::new(r"C:\Program Files\agent-deck\deck-hook.exe");
        let settings = claude_settings(helper, false);
        let hooks = settings["hooks"].as_object().expect("hooks");
        assert_eq!(
            settings.as_object().unwrap().len(),
            2,
            "hooks and the plugin: {settings}"
        );
        assert_eq!(hooks.len(), CLAUDE_EVENTS.len() + 1);
        for (event, groups) in hooks {
            let command = &groups[0]["hooks"][0];
            assert_eq!(
                command["command"], r"C:\Program Files\agent-deck\deck-hook.exe",
                "{event}"
            );
            assert_eq!(command["args"], serde_json::json!(["claude"]), "{event}");
        }
        assert_eq!(
            hooks["PreToolUse"][0]["matcher"],
            "AskUserQuestion|ExitPlanMode"
        );
        assert_eq!(hooks["Stop"][0].get("matcher"), None);
    }

    #[test]
    fn the_plugin_is_on_only_in_the_three_js_settings() {
        for three in [false, true] {
            let settings = claude_settings(Path::new("deck-hook.exe"), three);
            assert_eq!(
                settings["enabledPlugins"],
                serde_json::json!({ THREE_PLUGIN: three })
            );
        }
    }

    #[test]
    fn writing_the_settings_makes_the_folder_and_replaces_the_files() {
        let dir = std::env::temp_dir().join(format!("agent-deck-hooks-{}", uuid::Uuid::new_v4()));
        assert!(claude_settings_file(&dir, false).ends_with(r"run\claude-hooks.json"));
        assert!(claude_settings_file(&dir, true).ends_with(r"run\claude-hooks-three.json"));
        write_claude_settings(&dir, Path::new(r"C:\old\deck-hook.exe")).expect("first");
        write_claude_settings(&dir, Path::new(r"C:\new\deck-hook.exe")).expect("again");
        for three in [false, true] {
            let file = claude_settings_file(&dir, three);
            let saved: serde_json::Value =
                serde_json::from_slice(&std::fs::read(&file).expect("read")).expect("json");
            assert_eq!(
                saved["hooks"]["Stop"][0]["hooks"][0]["command"],
                r"C:\new\deck-hook.exe"
            );
            assert_eq!(saved["enabledPlugins"][THREE_PLUGIN], three);
        }
        std::fs::remove_dir_all(&dir).expect("clean up");
    }
}
