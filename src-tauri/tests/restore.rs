//! Runs the built app, its window hidden, through a launch, a forced kill, a
//! relaunch and a normal close, with stand-in agents set in its settings
//! (task 9.1), and measures its memory (task 9.2, ignored by default).
//!
//! The app must carry its page, so these need the built page and the feature:
//!
//! ```sh
//! npm run build
//! cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol --test restore
//! cargo test --manifest-path src-tauri/Cargo.toml --features custom-protocol --test restore -- --ignored --nocapture
//! ```
//!
//! Like `single_instance.rs`, the app gets a temporary `APPDATA` and WebView2
//! folder and an identifier of its own, so it never sees the user's state or
//! meets a copy the user is running.

#![cfg(all(windows, debug_assertions))]

use std::io::{BufRead, BufReader};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::time::{Duration, Instant, SystemTime};

use serde_json::{Value, json};
use windows_sys::Win32::Foundation::{FILETIME, HWND, LPARAM, STILL_ACTIVE};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::ProcessStatus::{
    K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS, PROCESS_MEMORY_COUNTERS_EX,
};
use windows_sys::Win32::System::Threading::{
    CREATE_NO_WINDOW, GetExitCodeProcess, GetProcessTimes, OpenProcess,
    PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_VM_READ,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetWindowTextW, GetWindowThreadProcessId, PostMessageW, WM_CLOSE,
};

/// Long enough for a first WebView2 start on a busy PC.
const PATIENCE: Duration = Duration::from_secs(90);

/// How soon after the app ends its programs must be gone.
const CLEANUP: Duration = Duration::from_secs(5);

// ---------------------------------------------------------------- the app

/// The running app and the lines it writes to stderr.
struct App {
    child: Child,
    created: u64,
    lines: Receiver<String>,
    seen: Vec<String>,
}

impl App {
    fn pid(&self) -> u32 {
        self.child.id()
    }

    /// Reads lines until one starts with `wanted`, and returns that one.
    fn wait_for(&mut self, wanted: &str) -> String {
        if let Some(line) = self.seen.iter().find(|line| line.starts_with(wanted)) {
            return line.clone();
        }
        let deadline = Instant::now() + PATIENCE;
        loop {
            let left = deadline.saturating_duration_since(Instant::now());
            let Ok(line) = self.lines.recv_timeout(left) else {
                panic!("the app never wrote {wanted:?}; it wrote {:?}", self.seen);
            };
            self.seen.push(line.clone());
            if line.starts_with(wanted) {
                return line;
            }
        }
    }

    fn wait_exit(&mut self) {
        let deadline = Instant::now() + PATIENCE;
        while self.child.try_wait().expect("query the app").is_none() {
            assert!(Instant::now() < deadline, "the app did not exit");
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Ends the app as Task Manager would.
    fn kill(&mut self) {
        let _ = self.child.kill();
        self.wait_exit();
    }

    /// Asks the app's hidden window to close, as its close button would.
    fn close_window(&mut self) {
        let window = window_titled(self.pid(), "agent-deck").expect("the app's window");
        // SAFETY: a plain message to a window handle; a stale one is refused.
        let posted = unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
        assert_ne!(posted, 0, "post WM_CLOSE");
        self.wait_exit();
    }
}

impl Drop for App {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// The test's own folders, removed when dropped.
struct Sandbox(PathBuf);

impl Sandbox {
    fn new(name: &str) -> Sandbox {
        let unique = SystemTime::now()
            .duration_since(SystemTime::UNIX_EPOCH)
            .expect("clock");
        let dir = std::env::temp_dir().join(format!(
            "agent-deck-{name}-{}-{}",
            std::process::id(),
            unique.as_nanos()
        ));
        for sub in ["appdata/agent-deck", "work", "fakes"] {
            std::fs::create_dir_all(dir.join(sub)).expect("temp dir");
        }
        Sandbox(dir)
    }

    fn data_dir(&self) -> PathBuf {
        self.0.join("appdata").join("agent-deck")
    }

    fn work(&self) -> PathBuf {
        self.0.join("work")
    }

    fn write_settings(&self, settings: Value) {
        std::fs::write(self.data_dir().join("settings.json"), settings.to_string())
            .expect("settings");
    }

    fn write_state(&self, state: Value) {
        std::fs::write(self.data_dir().join("state.json"), state.to_string()).expect("state");
    }

    fn state(&self) -> Value {
        let text = std::fs::read_to_string(self.data_dir().join("state.json")).expect("state file");
        serde_json::from_str(&text).expect("state parses")
    }

    /// Waits until the saved state passes `check`, and returns it.
    fn state_when(&self, what: &str, check: impl Fn(&Value) -> bool) -> Value {
        let deadline = Instant::now() + Duration::from_secs(10);
        loop {
            let state = self.state();
            if check(&state) {
                return state;
            }
            assert!(
                Instant::now() < deadline,
                "the state never had {what}: {state:#}"
            );
            std::thread::sleep(Duration::from_millis(50));
        }
    }

    /// A batch file standing in for an agent. It ignores its arguments.
    fn fake(&self, name: &str, body: &str) -> String {
        let file = self.0.join("fakes").join(format!("{name}.cmd"));
        std::fs::write(&file, format!("@echo off\r\n{body}\r\n")).expect("fake agent");
        file.display().to_string()
    }

    fn start_app(&self) -> App {
        let mut child = Command::new(env!("CARGO_BIN_EXE_agent-deck"))
            .env("AGENT_DECK_TEST_HIDDEN", "1")
            .env("APPDATA", self.0.join("appdata"))
            .env("WEBVIEW2_USER_DATA_FOLDER", self.0.join("webview"))
            // The agents' own files (`~/.claude`, `~/.codex`) are looked for here.
            .env("USERPROFILE", self.0.join("home"))
            .creation_flags(CREATE_NO_WINDOW)
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::piped())
            .spawn()
            .expect("start the app");
        let created = creation_time(child.id()).expect("the app's creation time");
        let stderr = child.stderr.take().expect("app stderr");
        let (sender, lines) = mpsc::channel();
        std::thread::spawn(move || {
            for line in BufReader::new(stderr).lines().map_while(Result::ok) {
                if sender.send(line).is_err() {
                    break;
                }
            }
        });
        App {
            child,
            created,
            lines,
            seen: Vec::new(),
        }
    }
}

impl Drop for Sandbox {
    fn drop(&mut self) {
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

// ---------------------------------------------------------------- processes

/// Every process as (id, parent id).
fn snapshot() -> Vec<(u32, u32)> {
    let mut processes = Vec::new();
    // SAFETY: plain Win32 calls; the entry is a live local with dwSize set.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        let handle = OwnedHandle::from_raw_handle(handle);
        let mut entry: PROCESSENTRY32W = std::mem::zeroed();
        entry.dwSize = size_of::<PROCESSENTRY32W>() as u32;
        let mut more = Process32FirstW(handle.as_raw_handle(), &mut entry) != 0;
        while more {
            processes.push((entry.th32ProcessID, entry.th32ParentProcessID));
            more = Process32NextW(handle.as_raw_handle(), &mut entry) != 0;
        }
    }
    processes
}

fn open(pid: u32, access: u32) -> Option<OwnedHandle> {
    // SAFETY: no pointers; a non-null result is a handle we own.
    let handle = unsafe { OpenProcess(access, 0, pid) };
    (!handle.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(handle) })
}

fn creation_time(pid: u32) -> Option<u64> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION)?;
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: a live handle and live out-pointers.
    let ok = unsafe {
        GetProcessTimes(
            process.as_raw_handle(),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        )
    };
    (ok != 0).then(|| (u64::from(created.dwHighDateTime) << 32) | u64::from(created.dwLowDateTime))
}

/// A process the app started: its id and creation time.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Proc {
    pid: u32,
    created: u64,
}

impl Proc {
    fn is_running(&self) -> bool {
        let Some(process) = open(self.pid, PROCESS_QUERY_LIMITED_INFORMATION) else {
            return false;
        };
        let mut code = 0;
        // SAFETY: a live handle and a live out-pointer.
        let ok = unsafe { GetExitCodeProcess(process.as_raw_handle(), &mut code) } != 0;
        ok && code == STILL_ACTIVE as u32 && creation_time(self.pid) == Some(self.created)
    }
}

/// `root` and everything below it now, by parent id, keeping only processes
/// created after their parent.
fn tree(root: Proc) -> Vec<Proc> {
    let all = snapshot();
    let mut found = vec![root];
    let mut next = 0;
    while next < found.len() {
        let parent = found[next];
        next += 1;
        for &(pid, _) in all
            .iter()
            .filter(|(pid, ppid)| *ppid == parent.pid && *pid != parent.pid)
        {
            if found.iter().any(|known| known.pid == pid) {
                continue;
            }
            if let Some(created) = creation_time(pid).filter(|created| *created >= parent.created) {
                found.push(Proc { pid, created });
            }
        }
    }
    found
}

fn assert_all_gone(processes: &[Proc], when: &str) {
    let deadline = Instant::now() + CLEANUP;
    loop {
        let left: Vec<&Proc> = processes.iter().filter(|proc| proc.is_running()).collect();
        if left.is_empty() {
            return;
        }
        assert!(Instant::now() < deadline, "{when}: still running: {left:?}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

/// The recorded root process of each tab in a saved state.
fn recorded(state: &Value) -> Vec<(String, Proc)> {
    tabs(state)
        .iter()
        .filter_map(|tab| {
            let process = tab.get("process").filter(|process| !process.is_null())?;
            let proc = Proc {
                pid: process["pid"].as_u64()? as u32,
                created: process["created"].as_u64()?,
            };
            Some((tab["id"].as_str()?.to_owned(), proc))
        })
        .collect()
}

fn tabs(state: &Value) -> &Vec<Value> {
    state["tabs"].as_array().expect("tabs")
}

fn tab<'a>(state: &'a Value, id: &str) -> Option<&'a Value> {
    tabs(state).iter().find(|tab| tab["id"] == id)
}

fn window_titled(pid: u32, wanted: &str) -> Option<HWND> {
    struct Search<'a> {
        pid: u32,
        wanted: &'a str,
        found: Option<HWND>,
    }
    unsafe extern "system" fn look(window: HWND, data: LPARAM) -> i32 {
        // SAFETY: `data` is the pointer to the live `Search` below.
        unsafe {
            let search = &mut *(data as *mut Search);
            let mut owner = 0;
            GetWindowThreadProcessId(window, &mut owner);
            if owner == search.pid {
                let mut title = [0u16; 256];
                let len = GetWindowTextW(window, title.as_mut_ptr(), title.len() as i32);
                if String::from_utf16_lossy(&title[..len as usize]) == search.wanted {
                    search.found = Some(window);
                    return 0;
                }
            }
        }
        1
    }
    let mut search = Search {
        pid,
        wanted,
        found: None,
    };
    // SAFETY: the callback only uses `data` during this call.
    unsafe { EnumWindows(Some(look), (&raw mut search) as LPARAM) };
    search.found
}

// ---------------------------------------------------------------- restore

fn saved_tab(id: &str, agent: &str, folder: &Path) -> Value {
    json!({
        "id": id, "group": "g", "agent": agent, "folder": folder, "title": id,
        "model": null, "effort": null, "command": null,
        "sessionId": null, "restore": true, "process": null,
    })
}

fn group() -> Value {
    json!({ "id": "g", "name": "work", "color": null, "collapsed": false, "repo": null })
}

/// Task 9.1: three tabs, one ended by the user, a forced kill, then a relaunch
/// that restores exactly two and leaves nothing running; then a normal close
/// that keeps both for the next launch.
#[test]
#[cfg_attr(
    not(feature = "custom-protocol"),
    ignore = "needs `npm run build` and `--features custom-protocol`"
)]
fn a_relaunch_restores_what_the_user_did_not_end_and_leaves_nothing_behind() {
    let sandbox = Sandbox::new("restore");
    let runs = sandbox.fake("runs", "echo stand-in agent\r\nping -n 600 127.0.0.1 >nul");
    let quits = sandbox.fake(
        "quits",
        "echo stand-in agent, leaving\r\nping -n 4 127.0.0.1 >nul\r\nexit /b 0",
    );
    sandbox.write_settings(json!({
        "programs": { "claude": runs, "codex": runs, "antigravity": quits },
    }));
    // As a previous run left it: three tabs, the Codex one last visible.
    let work = sandbox.work();
    sandbox.write_state(json!({
        "groups": [group()],
        "tabs": [
            saved_tab("a", "claude", &work),
            saved_tab("b", "codex", &work),
            saved_tab("c", "antigravity", &work),
        ],
        "activeTab": "b",
    }));

    // ---- first launch: all three start, the last visible first
    let mut first = sandbox.start_app();
    assert_eq!(first.wait_for("test: loaded"), "test: loaded 3 [b,a,c]");
    for id in ["b", "a", "c"] {
        first.wait_for(&format!("test: started {id}"));
    }
    let order: Vec<&String> = first
        .seen
        .iter()
        .filter(|line| line.starts_with("test: started"))
        .collect();
    assert_eq!(
        order,
        ["test: started b", "test: started a", "test: started c"]
    );
    // The Antigravity stand-in exits with 0 by itself: ended by the user.
    first.wait_for("test: exited c EndedByUser");
    let state = sandbox.state_when("c ended and a, b running", |state| {
        tab(state, "c").is_some_and(|c| c["restore"] == false) && recorded(state).len() == 2
    });
    assert!(
        tab(&state, "a").unwrap()["sessionId"].is_string(),
        "Claude's id is known at once"
    );
    let mut first_programs: Vec<Proc> = Vec::new();
    for (id, root) in recorded(&state) {
        let tree = tree(root);
        assert!(
            tree.len() >= 2,
            "tab {id}: the stand-in and its ping: {tree:?}"
        );
        first_programs.extend(tree);
    }
    let first_app = Proc {
        pid: first.pid(),
        created: first.created,
    };
    let first_all = tree(first_app);

    // ---- forced kill: the job ends everything the app started
    first.kill();
    assert_all_gone(&first_programs, "after the forced kill");
    assert_all_gone(&first_all, "after the forced kill (whole tree)");

    // ---- relaunch: exactly the two the user did not end
    let mut second = sandbox.start_app();
    assert_eq!(second.wait_for("test: loaded"), "test: loaded 2 [b,a]");
    second.wait_for("test: started b");
    second.wait_for("test: started a");
    // The file still holds the first run's state until the new one is saved.
    let state = sandbox.state_when("two new programs running", |state| {
        let programs = recorded(state);
        programs.len() == 2 && programs.iter().all(|(_, root)| root.is_running())
    });
    let mut ids: Vec<&str> = tabs(&state)
        .iter()
        .map(|tab| tab["id"].as_str().unwrap())
        .collect();
    ids.sort();
    assert_eq!(ids, ["a", "b"]);
    assert_eq!(state["activeTab"], "b");
    let mut second_programs = Vec::new();
    for (_, root) in recorded(&state) {
        assert!(root.is_running());
        assert!(
            !first_programs.contains(&root),
            "a new program, not the old one"
        );
        second_programs.extend(tree(root));
    }

    // ---- normal close: saved with both still to restore, then all ended
    let second_all = tree(Proc {
        pid: second.pid(),
        created: second.created,
    });
    second.close_window();
    second.wait_for("test: closed");
    assert_all_gone(&second_programs, "after closing");
    assert_all_gone(&second_all, "after closing (whole tree)");
    let state = sandbox.state();
    assert_eq!(tabs(&state).len(), 2);
    assert!(
        tabs(&state).iter().all(|tab| tab["restore"] == true),
        "{state:#}"
    );
}

// ---------------------------------------------------------------- memory

/// Working set and private bytes of a process.
fn memory(pid: u32) -> Option<(usize, usize)> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_VM_READ)?;
    // SAFETY: the counters are a live local of the size passed.
    unsafe {
        let mut counters: PROCESS_MEMORY_COUNTERS_EX = std::mem::zeroed();
        let size = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        let ok = K32GetProcessMemoryInfo(
            process.as_raw_handle(),
            (&raw mut counters).cast::<PROCESS_MEMORY_COUNTERS>(),
            size,
        ) != 0;
        ok.then_some((counters.WorkingSetSize, counters.PrivateUsage))
    }
}

/// The app's whole tree: (processes, working set MB, private MB).
fn tree_memory(app: &App) -> (usize, f64, f64) {
    let all = tree(Proc {
        pid: app.pid(),
        created: app.created,
    });
    let (mut working, mut private) = (0, 0);
    for proc in &all {
        let (w, p) = memory(proc.pid).unwrap_or_default();
        working += w;
        private += p;
    }
    let mb = |bytes: usize| bytes as f64 / (1 << 20) as f64;
    (all.len(), mb(working), mb(private))
}

/// Task 9.2: memory with no tabs, then with ten shell tabs whose output has
/// filled the default scrollback. Prints the numbers for
/// `docs/manual-checks.md`.
#[test]
#[ignore = "a measurement; run with --ignored --nocapture (needs `npm run build` and `--features custom-protocol`)"]
fn memory_with_no_tabs_and_ten_full_tabs() {
    const SETTLE: Duration = Duration::from_secs(10);
    let sandbox = Sandbox::new("memory");
    sandbox.write_settings(json!({}));

    let mut app = sandbox.start_app();
    app.wait_for("test: loaded 0");
    std::thread::sleep(SETTLE);
    let empty = tree_memory(&app);
    app.close_window();

    // 6,000 lines each, past the 5,000 kept; each tab then ends by itself.
    let work = sandbox.work();
    let tabs: Vec<Value> = (0..10)
        .map(|n| {
            let mut tab = saved_tab(&format!("t{n}"), "shell", &work);
            tab["command"] = json!(
                "for /l %i in (1,1,6000) do @echo line %i of a tab filling its scrollback with text"
            );
            tab
        })
        .collect();
    sandbox.write_state(json!({ "groups": [group()], "tabs": tabs, "activeTab": "t0" }));
    let mut app = sandbox.start_app();
    app.wait_for("test: loaded 10");
    for n in 0..10 {
        app.wait_for(&format!("test: exited t{n} EndedByUser"));
    }
    std::thread::sleep(SETTLE);
    let full = tree_memory(&app);
    app.close_window();

    let per_tab = (full.2 - empty.2) / 10.0;
    eprintln!(
        "memory: no tabs: {} processes, {:.0} MB working set, {:.0} MB private; \
         ten full tabs: {} processes, {:.0} MB working set, {:.0} MB private; \
         {per_tab:.1} MB private per tab",
        empty.0, empty.1, empty.2, full.0, full.1, full.2
    );
}
