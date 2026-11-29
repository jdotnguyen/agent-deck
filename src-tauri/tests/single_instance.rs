//! Starts the built app twice, with its window hidden, and checks that the
//! second copy exits before it creates the job, sweeps or touches the state.
//!
//! The app gets a temporary `APPDATA` and WebView2 folder and an identifier of
//! its own (see `AGENT_DECK_TEST_HIDDEN` in `main.rs`), so it neither sees the
//! user's state nor meets a copy the user is running.

#![cfg(all(windows, debug_assertions))]

use std::io::{BufRead, BufReader};
use std::os::windows::io::AsRawHandle;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

use windows_sys::Win32::Foundation::{FILETIME, HWND, LPARAM};
use windows_sys::Win32::System::Threading::{CREATE_NO_WINDOW, GetProcessTimes};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GWL_EXSTYLE, GetWindowLongPtrW, GetWindowTextW, GetWindowThreadProcessId,
    IsWindowVisible, WS_EX_LAYERED, WS_EX_TOOLWINDOW, WS_EX_TRANSPARENT,
};

/// Long enough for a first WebView2 start on a busy PC.
const PATIENCE: Duration = Duration::from_secs(60);

/// A started program, ended when dropped so a failed test leaves nothing behind.
struct Running(Child);

impl Running {
    fn is_running(&mut self) -> bool {
        self.0.try_wait().expect("query the process").is_none()
    }

    fn wait(&mut self, limit: Duration) -> Option<ExitStatus> {
        let deadline = Instant::now() + limit;
        loop {
            if let Some(status) = self.0.try_wait().expect("query the process") {
                return Some(status);
            }
            if Instant::now() >= deadline {
                return None;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    fn end(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

impl Drop for Running {
    fn drop(&mut self) {
        self.end();
    }
}

/// The test's own folders, removed when dropped.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new() -> Sandbox {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("clock");
        let dir = std::env::temp_dir().join(format!(
            "agent-deck-instance-{}-{}",
            std::process::id(),
            unique.as_nanos()
        ));
        std::fs::create_dir_all(dir.join("appdata")).expect("temp dir");
        Sandbox(dir)
    }

    fn data_dir(&self) -> PathBuf {
        self.0.join("appdata").join("agent-deck")
    }

    /// Starts the app and returns it with the lines it writes to stderr.
    fn start_app(&self) -> (Running, Receiver<String>) {
        let mut child = Command::new(env!("CARGO_BIN_EXE_agent-deck"))
            .env("AGENT_DECK_TEST_HIDDEN", "1")
            .env("APPDATA", self.0.join("appdata"))
            .env("WEBVIEW2_USER_DATA_FOLDER", self.0.join("webview"))
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the app");
        let stderr = child.stderr.take().expect("app stderr");
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        (Running(child), lines)
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
        // Tauri makes this folder for the test identifier and leaves it empty,
        // as WebView2 writes to the sandbox. `remove_dir` takes only an empty one.
        if let Some(local) = std::env::var_os("LOCALAPPDATA") {
            let _ = std::fs::remove_dir(Path::new(&local).join("dev.agentdeck.desktop.test"));
        }
        // WebView2 lets go of its files shortly after the app has ended.
        for _ in 0..50 {
            if std::fs::remove_dir_all(&self.0).is_ok() {
                return;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        eprintln!("left behind: {}", self.0.display());
    }
}

/// Reads lines until `wanted`, and returns all of them.
fn read_until(lines: &Receiver<String>, wanted: &str) -> Vec<String> {
    let deadline = Instant::now() + PATIENCE;
    let mut seen = Vec::new();
    loop {
        let left = deadline.saturating_duration_since(Instant::now());
        let Ok(line) = lines.recv_timeout(left) else {
            panic!("the app never wrote {wanted:?}; it wrote {seen:?}");
        };
        let done = line == wanted;
        seen.push(line);
        if done {
            return seen;
        }
    }
}

/// The process's windows, as their title and whether the user can see them.
///
/// The event loop and the single-instance plugin each make a message window
/// that Windows counts as visible but never draws (a layered, transparent tool
/// window). Those count as unseen.
fn windows_of(pid: u32) -> Vec<(String, bool)> {
    struct Search {
        pid: u32,
        found: Vec<(String, bool)>,
    }
    unsafe extern "system" fn collect(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the pointer to the live `Search` below.
        unsafe {
            let search = &mut *(data as *mut Search);
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner == search.pid {
                let mut title = [0u16; 256];
                let len = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
                let title = String::from_utf16_lossy(&title[..len as usize]);
                let never_drawn = WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW;
                let style = GetWindowLongPtrW(window, GWL_EXSTYLE) as u32;
                let seen = IsWindowVisible(window) != 0 && style & never_drawn != never_drawn;
                search.found.push((title, seen));
            }
        }
        1
    }
    let mut search = Search {
        pid,
        found: Vec::new(),
    };
    // SAFETY: the callback only uses `data` during this call.
    unsafe { EnumWindows(Some(collect), (&raw mut search) as LPARAM) };
    search.found
}

/// The app has made its window and shows nothing.
fn assert_hidden(pid: u32, when: &str) {
    let windows = windows_of(pid);
    assert!(
        windows.iter().any(|(title, _)| title == "agent-deck"),
        "{when}: no app window among {windows:?}"
    );
    assert!(
        windows.iter().all(|(_, seen)| !seen),
        "{when}: a window is shown: {windows:?}"
    );
}

/// A state file whose one tab records `program` as running.
fn state_recording(program: &Child, image: &str) -> String {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: the handle belongs to `program`; the out-pointers are live locals.
    let ok = unsafe {
        GetProcessTimes(
            program.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    assert_ne!(ok, 0, "creation time");
    let created = (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime);
    format!(
        r#"{{"groups":[],"tabs":[{{"id":"a","process":{{"pid":{},"created":{created},"image":"{image}"}}}}]}}"#,
        program.id()
    )
}

/// Name, size and time of change of every file in the folder.
fn listing(dir: &Path) -> Vec<(String, u64, SystemTime)> {
    let mut files: Vec<_> = std::fs::read_dir(dir)
        .expect("list the data folder")
        .map(|entry| {
            let entry = entry.expect("entry");
            let meta = entry.metadata().expect("metadata");
            let name = entry.file_name().to_string_lossy().into_owned();
            (name, meta.len(), meta.modified().expect("time of change"))
        })
        .collect();
    files.sort();
    files
}

#[test]
fn second_copy_exits_before_job_sweep_or_state() {
    let sandbox = Sandbox::new();
    let (mut first, first_lines) = sandbox.start_app();
    let said = read_until(&first_lines, "test: ready");
    assert!(said.iter().any(|line| line == "test: startup"), "{said:?}");
    assert_hidden(first.0.id(), "after the first launch");

    // A recorded program, which any copy that sweeps would end.
    let ping = Command::new("ping")
        .args(["-n", "120", "127.0.0.1"])
        .creation_flags(CREATE_NO_WINDOW)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .expect("start ping");
    let mut ping = Running(ping);
    let state = state_recording(&ping.0, "PING.EXE");
    std::fs::create_dir_all(sandbox.data_dir()).expect("data folder");
    let state_file = sandbox.data_dir().join("state.json");
    std::fs::write(&state_file, &state).expect("seed state");
    let before = listing(&sandbox.data_dir());

    let (mut second, second_lines) = sandbox.start_app();
    let status = second.wait(PATIENCE).expect("the second copy exits");
    assert!(status.success(), "second copy: {status}");
    // Ends when the pipe closes, so this is everything it wrote.
    let said: Vec<String> = second_lines.iter().collect();
    // "test: startup" is written just before the job and the sweep.
    assert!(
        !said
            .iter()
            .any(|line| line == "test: startup" || line == "test: ready"),
        "the second copy went past the single-instance check: {said:?}"
    );
    read_until(&first_lines, "test: second launch");
    assert!(first.is_running(), "the first copy ended");
    assert_hidden(first.0.id(), "after the second launch");
    assert!(ping.is_running(), "the second copy swept");
    assert_eq!(std::fs::read_to_string(&state_file).expect("state"), state);
    assert_eq!(
        listing(&sandbox.data_dir()),
        before,
        "the second copy wrote"
    );

    // The control: once the first copy is gone, a new one does sweep that
    // record, so the second copy above had something to leave alone.
    first.end();
    let (_third, third_lines) = sandbox.start_app();
    read_until(&third_lines, "test: ready");
    assert!(
        ping.wait(Duration::from_secs(5)).is_some(),
        "the record was never sweepable"
    );
}
