//! The job object, the boot sweep and process identity.
//!
//! The job object is what keeps tab programs from outliving the app: the app
//! joins a kill-on-close job at startup, every process it starts inherits it,
//! and Windows ends them all when the app's last handle to the job closes,
//! which happens however the app ends. The boot sweep is a safety net for
//! anything that escaped: it ends processes recorded in the saved state, but
//! only when their id, creation time and image name all still match.

use std::ffi::OsString;
use std::io;
use std::os::windows::ffi::OsStringExt;
use std::os::windows::io::{AsRawHandle, FromRawHandle, IntoRawHandle, OwnedHandle};
use std::path::Path;

use serde::{Deserialize, Serialize};
use windows_sys::Win32::Foundation::{
    ERROR_ACCESS_DENIED, FILETIME, HANDLE, INVALID_HANDLE_VALUE, WAIT_OBJECT_0,
};
use windows_sys::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows_sys::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOBOBJECT_EXTENDED_LIMIT_INFORMATION, JobObjectExtendedLimitInformation,
    SetInformationJobObject,
};
use windows_sys::Win32::System::SystemInformation::GetSystemTimePreciseAsFileTime;
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, GetProcessTimes, OpenProcess, PROCESS_ACCESS_RIGHTS,
    PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE,
    QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject,
};

/// `GetExitCodeProcess` reports this while the process is still running.
const STILL_ACTIVE: u32 = 259;

/// How long to wait for one ended process to be gone.
const END_WAIT_MS: u32 = 2_000;

/// Rounds of "snapshot, end what is new" before giving up on stragglers that
/// keep starting children while the tree is being ended.
const END_ROUNDS: usize = 5;

/// Puts the app process in a new job object that ends every process in it
/// when the job's last handle closes.
///
/// Every process the app starts from then on, and everything those start,
/// inherits the job, so when the app ends for any reason (closed, crashed,
/// killed from Task Manager) Windows ends them too. The job handle is
/// deliberately never closed: closing it would end the app itself. Windows
/// closes it when the process ends.
///
/// Nested jobs work on Windows 8 and later, so this also succeeds when the app
/// was started from inside another job (a terminal, a test runner).
pub fn contain_self() -> io::Result<()> {
    // SAFETY: plain Win32 calls; every pointer passed refers to a live local.
    unsafe {
        let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
        if job.is_null() {
            return Err(io::Error::last_os_error());
        }
        let job = OwnedHandle::from_raw_handle(job);

        let mut limits: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        if SetInformationJobObject(
            job.as_raw_handle(),
            JobObjectExtendedLimitInformation,
            (&raw const limits).cast(),
            size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
        ) == 0
        {
            return Err(io::Error::last_os_error());
        }
        if AssignProcessToJobObject(job.as_raw_handle(), GetCurrentProcess()) == 0 {
            return Err(io::Error::last_os_error());
        }
        // Keep the handle open for the life of the process (see above).
        let _ = job.into_raw_handle();
    }
    Ok(())
}

/// What the app records about a process it started, so it can later tell that
/// process apart from an unrelated one that got the same id.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ProcessIdentity {
    pub pid: u32,
    /// Creation time as a Windows FILETIME: 100 ns ticks since 1601 (UTC).
    pub created: u64,
    /// File name of the executable, such as `codex.exe`. Compared without case.
    pub image: String,
}

/// The identity of a running process, or `None` if it is not running or the
/// app is not allowed to query it.
// The terminals (task 4.1) call it to record each tab's process.
#[cfg_attr(not(test), allow(dead_code))]
pub fn identify(pid: u32) -> Option<ProcessIdentity> {
    let process = open(pid, PROCESS_QUERY_LIMITED_INFORMATION).ok()?;
    if !is_running(&process) {
        return None;
    }
    Some(ProcessIdentity {
        pid,
        created: creation_time(&process)?,
        image: image_name(&process)?,
    })
}

/// What [`end_tree`] did with a record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EndOutcome {
    /// No process with that id is running. Nothing was done.
    NotRunning,
    /// A process with that id is running but is not the recorded one (another
    /// creation time or image, or it is the app itself). It was left alone.
    Mismatch,
    /// The recorded process matched and was ended, with its descendants.
    /// `ended` counts the processes ended, `failed` those that would not end.
    Ended { ended: usize, failed: usize },
}

/// Ends the recorded process and its descendants, but only if a process with
/// the recorded id is running and has the recorded creation time and image.
///
/// Descendants are found by parent id in a process snapshot. A process counts
/// as a child only if it was created after its parent, and, once the parent has
/// been ended, before that, which keeps a reused parent id from pulling in
/// unrelated processes. The tree is ended top down, then snapshotted again for
/// children that started meanwhile.
///
/// A descendant whose parent already exited cannot be found this way; the job
/// object covers that case.
pub fn end_tree(record: &ProcessIdentity) -> EndOutcome {
    if record.pid == std::process::id() {
        return EndOutcome::Mismatch;
    }
    let access = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE;
    let root = match open(record.pid, access) {
        Ok(process) => process,
        // It exists, but the app may not end it, so the app did not start it.
        Err(error) if error.raw_os_error() == Some(ERROR_ACCESS_DENIED as i32) => {
            return EndOutcome::Mismatch;
        }
        Err(_) => return EndOutcome::NotRunning,
    };
    if !is_running(&root) {
        return EndOutcome::NotRunning;
    }
    let matches = creation_time(&root) == Some(record.created)
        && image_name(&root).is_some_and(|image| image.eq_ignore_ascii_case(&record.image));
    if !matches {
        return EndOutcome::Mismatch;
    }

    let mut tree = vec![Member {
        pid: record.pid,
        created: record.created,
        ended_at: None,
        process: root,
    }];
    let mut ended = 0;
    let mut failed = 0;
    for round in 0..END_ROUNDS {
        let found = add_descendants(&mut tree, &snapshot(), access);
        if round > 0 && found == 0 {
            break;
        }
        for member in tree.iter_mut().filter(|member| member.ended_at.is_none()) {
            if terminate(&member.process) {
                ended += 1;
            } else {
                failed += 1;
            }
            member.ended_at = Some(now());
        }
    }
    EndOutcome::Ended { ended, failed }
}

/// Ends what the previous run left running: every process recorded in the
/// saved state at `state_path` that still matches its record, with its
/// descendants. Run it at launch before anything else starts.
///
/// A missing or unreadable state file means there is nothing to sweep.
pub fn boot_sweep(state_path: &Path) -> Vec<(ProcessIdentity, EndOutcome)> {
    let text = match std::fs::read_to_string(state_path) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Vec::new(),
        Err(error) => {
            eprintln!("boot sweep: cannot read {}: {error}", state_path.display());
            return Vec::new();
        }
    };
    records_in_state(&text)
        .into_iter()
        .map(|record| {
            let outcome = end_tree(&record);
            (record, outcome)
        })
        .collect()
}

/// The process records in a saved state: the `process` field of each entry in
/// `tabs`. Entries without one, or with one that does not parse, are skipped,
/// and so is the whole file if it is not valid JSON.
pub fn records_in_state(state_json: &str) -> Vec<ProcessIdentity> {
    let state: serde_json::Value = match serde_json::from_str(state_json) {
        Ok(state) => state,
        Err(error) => {
            eprintln!("boot sweep: state is not valid JSON: {error}");
            return Vec::new();
        }
    };
    let Some(tabs) = state.get("tabs").and_then(|tabs| tabs.as_array()) else {
        return Vec::new();
    };
    tabs.iter()
        .filter_map(|tab| tab.get("process"))
        .filter_map(|process| serde_json::from_value(process.clone()).ok())
        .collect()
}

/// A process in a tree being ended.
struct Member {
    pid: u32,
    created: u64,
    /// When the app ended it, as a FILETIME. `None` while still running.
    ended_at: Option<u64>,
    process: OwnedHandle,
}

/// Adds every running process in `snapshot` that is a child of a member and
/// not yet in the tree, repeating until no more are found. Returns how many
/// were added.
fn add_descendants(
    tree: &mut Vec<Member>,
    snapshot: &[(u32, u32)],
    access: PROCESS_ACCESS_RIGHTS,
) -> usize {
    let own_pid = std::process::id();
    let before = tree.len();
    let mut next = 0;
    while next < tree.len() {
        let (parent_pid, parent_created, parent_ended) =
            (tree[next].pid, tree[next].created, tree[next].ended_at);
        next += 1;
        for &(pid, _) in snapshot
            .iter()
            .filter(|&&(pid, ppid)| ppid == parent_pid && pid != own_pid && pid != parent_pid)
        {
            if tree.iter().any(|member| member.pid == pid) {
                continue;
            }
            let Ok(process) = open(pid, access) else {
                continue;
            };
            if !is_running(&process) {
                continue;
            }
            let Some(created) = creation_time(&process) else {
                continue;
            };
            let is_child =
                created >= parent_created && parent_ended.is_none_or(|ended| created <= ended);
            if is_child {
                tree.push(Member {
                    pid,
                    created,
                    ended_at: None,
                    process,
                });
            }
        }
    }
    tree.len() - before
}

/// Every process as (id, parent id). Empty if the snapshot fails.
pub(crate) fn snapshot() -> Vec<(u32, u32)> {
    let mut processes = Vec::new();
    // SAFETY: plain Win32 calls; the entry is a live local with dwSize set.
    unsafe {
        let handle = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if handle == INVALID_HANDLE_VALUE {
            return processes;
        }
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

fn open(pid: u32, access: PROCESS_ACCESS_RIGHTS) -> io::Result<OwnedHandle> {
    // SAFETY: OpenProcess takes no pointers; a non-null result is a handle we own.
    unsafe {
        let handle = OpenProcess(access, 0, pid);
        if handle.is_null() {
            Err(io::Error::last_os_error())
        } else {
            Ok(OwnedHandle::from_raw_handle(handle))
        }
    }
}

fn raw(process: &OwnedHandle) -> HANDLE {
    process.as_raw_handle()
}

fn is_running(process: &OwnedHandle) -> bool {
    let mut code = 0;
    // SAFETY: `code` is a live local.
    unsafe { GetExitCodeProcess(raw(process), &mut code) != 0 && code == STILL_ACTIVE }
}

fn creation_time(process: &OwnedHandle) -> Option<u64> {
    let zero = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    let (mut created, mut exited, mut kernel, mut user) = (zero, zero, zero, zero);
    // SAFETY: all four out-pointers are live locals.
    let ok = unsafe {
        GetProcessTimes(
            raw(process),
            &mut created,
            &mut exited,
            &mut kernel,
            &mut user,
        ) != 0
    };
    ok.then(|| filetime(created))
}

fn image_name(process: &OwnedHandle) -> Option<String> {
    let mut buffer = vec![0u16; 32_768];
    let mut len = buffer.len() as u32;
    // SAFETY: `buffer` holds `len` u16s, and the call writes at most that many.
    let ok = unsafe {
        QueryFullProcessImageNameW(
            raw(process),
            PROCESS_NAME_WIN32,
            buffer.as_mut_ptr(),
            &mut len,
        ) != 0
    };
    if !ok {
        return None;
    }
    let path = OsString::from_wide(&buffer[..len as usize]);
    Path::new(&path)
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
}

/// Ends the process and waits until it is gone. True if it is gone.
fn terminate(process: &OwnedHandle) -> bool {
    // SAFETY: plain Win32 calls on a handle we own.
    unsafe {
        TerminateProcess(raw(process), 1);
        WaitForSingleObject(raw(process), END_WAIT_MS) == WAIT_OBJECT_0
    }
}

fn now() -> u64 {
    let mut time = FILETIME {
        dwLowDateTime: 0,
        dwHighDateTime: 0,
    };
    // SAFETY: `time` is a live local.
    unsafe { GetSystemTimePreciseAsFileTime(&mut time) };
    filetime(time)
}

fn filetime(time: FILETIME) -> u64 {
    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader};
    use std::process::{Child, Command, Stdio};
    use std::time::{Duration, Instant};

    /// Set only for the throwaway child process that runs [`job_helper`].
    const JOB_HELPER_ENV: &str = "AGENT_DECK_JOB_TEST_HELPER";
    const PING_PID_PREFIX: &str = "ping-pid=";

    /// Ends the processes it holds when dropped, so a failed test does not
    /// leave pings running.
    struct Reap(Vec<ProcessIdentity>);

    impl Drop for Reap {
        fn drop(&mut self) {
            for record in &self.0 {
                end_tree(record);
            }
        }
    }

    fn ping() -> Command {
        let mut command = Command::new("ping");
        command
            .args(["-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null());
        command
    }

    fn spawn_ping() -> (Child, ProcessIdentity) {
        let child = ping().spawn().expect("start ping");
        let identity = identify(child.id()).expect("ping is running");
        (child, identity)
    }

    fn is_alive(record: &ProcessIdentity) -> bool {
        identify(record.pid).is_some_and(|now| now.created == record.created)
    }

    fn wait_until(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
        let deadline = Instant::now() + limit;
        loop {
            if done() {
                return true;
            }
            if Instant::now() >= deadline {
                return false;
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    fn child_named(parent: u32, image: &str) -> Option<ProcessIdentity> {
        snapshot()
            .into_iter()
            .filter(|&(_, ppid)| ppid == parent)
            .filter_map(|(pid, _)| identify(pid))
            .find(|child| child.image.eq_ignore_ascii_case(image))
    }

    /// Runs only inside the throwaway process that
    /// `job_ends_grandchild_when_owner_is_killed` starts: joins the job, starts
    /// a ping, reports its id and waits to be killed.
    #[test]
    #[ignore = "helper for job_ends_grandchild_when_owner_is_killed"]
    fn job_helper() {
        if std::env::var_os(JOB_HELPER_ENV).is_none() {
            return;
        }
        contain_self().expect("join a kill-on-close job");
        let ping = ping().spawn().expect("start ping");
        println!("{PING_PID_PREFIX}{}", ping.id());
        std::thread::sleep(Duration::from_secs(60));
    }

    #[test]
    fn job_ends_grandchild_when_owner_is_killed() {
        let exe = std::env::current_exe().expect("test exe path");
        let mut helper = Command::new(exe)
            .args([
                "procs::tests::job_helper",
                "--exact",
                "--ignored",
                "--nocapture",
            ])
            .env(JOB_HELPER_ENV, "1")
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("start the helper");
        let helper_record = identify(helper.id()).expect("helper is running");
        let _reap_helper = Reap(vec![helper_record]);

        let stdout = helper.stdout.take().expect("helper stdout");
        let ping_pid: u32 = BufReader::new(stdout)
            .lines()
            .map_while(Result::ok)
            .find_map(|line| line.strip_prefix(PING_PID_PREFIX).map(str::to_owned))
            .expect("helper reports its ping")
            .trim()
            .parse()
            .expect("ping id");
        let ping = identify(ping_pid).expect("ping is running");
        let _reap_ping = Reap(vec![ping.clone()]);

        helper.kill().expect("kill the helper");
        helper.wait().expect("helper exits");
        assert!(
            wait_until(Duration::from_secs(2), || !is_alive(&ping)),
            "the ping outlived its job owner by more than 2 s"
        );
    }

    #[test]
    fn matching_record_ends_process_and_its_child() {
        let mut cmd = Command::new("cmd")
            .args(["/c", "ping", "-n", "30", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .spawn()
            .expect("start cmd");
        let root = identify(cmd.id()).expect("cmd is running");
        let mut reap = Reap(vec![root.clone()]);
        let mut child = None;
        assert!(
            wait_until(Duration::from_secs(5), || {
                child = child_named(root.pid, "ping.exe");
                child.is_some()
            }),
            "cmd started no ping"
        );
        let child = child.unwrap();
        reap.0.push(child.clone());

        let outcome = end_tree(&root);
        assert!(
            matches!(outcome, EndOutcome::Ended { ended, failed: 0 } if ended >= 2),
            "{outcome:?}"
        );
        cmd.wait().expect("cmd exits");
        assert!(!is_alive(&root), "cmd still running");
        assert!(!is_alive(&child), "ping still running");
    }

    #[test]
    fn wrong_creation_time_leaves_process_alone() {
        let (mut child, identity) = spawn_ping();
        let _reap = Reap(vec![identity.clone()]);
        let stale = ProcessIdentity {
            created: identity.created + 1,
            ..identity.clone()
        };

        assert_eq!(end_tree(&stale), EndOutcome::Mismatch);
        assert!(is_alive(&identity));
        child.kill().ok();
        child.wait().ok();
    }

    #[test]
    fn wrong_image_leaves_process_alone() {
        let (mut child, identity) = spawn_ping();
        let _reap = Reap(vec![identity.clone()]);
        let stale = ProcessIdentity {
            image: "codex.exe".into(),
            ..identity.clone()
        };

        assert_eq!(end_tree(&stale), EndOutcome::Mismatch);
        assert!(is_alive(&identity));
        child.kill().ok();
        child.wait().ok();
    }

    #[test]
    fn missing_process_is_a_no_op() {
        let (mut child, identity) = spawn_ping();
        child.kill().expect("kill ping");
        child.wait().expect("ping exits");
        // While the handle is open the exited process can still be opened.
        assert_eq!(end_tree(&identity), EndOutcome::NotRunning);
        drop(child);
        // Once it is closed the id no longer names any process.
        assert_eq!(end_tree(&identity), EndOutcome::NotRunning);
    }

    #[test]
    fn never_ends_the_app_itself() {
        let own = identify(std::process::id()).expect("own identity");
        assert_eq!(end_tree(&own), EndOutcome::Mismatch);
    }

    #[test]
    fn boot_sweep_ends_matching_records_only() {
        let (mut live, live_record) = spawn_ping();
        let (mut reused, reused_record) = spawn_ping();
        let (mut gone, gone_record) = spawn_ping();
        let _reap = Reap(vec![live_record.clone(), reused_record.clone()]);
        gone.kill().expect("kill ping");
        gone.wait().expect("ping exits");
        drop(gone);
        // Same id as a running process, but an earlier start: the record of a
        // process that ended, whose id Windows has since given to another one.
        let stale_record = ProcessIdentity {
            created: reused_record.created - 10_000_000,
            ..reused_record.clone()
        };

        let state = serde_json::json!({
            "groups": [],
            "tabs": [
                { "id": "live", "process": live_record },
                { "id": "stale", "process": stale_record },
                { "id": "gone", "process": gone_record },
                { "id": "never-started" },
            ],
        });
        let dir =
            std::env::temp_dir().join(format!("agent-deck-sweep-{}-{}", std::process::id(), now()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join("state.json");
        std::fs::write(&path, state.to_string()).expect("seed state");

        let report = boot_sweep(&path);
        std::fs::remove_dir_all(&dir).ok();

        let pids: Vec<_> = report.iter().map(|(record, _)| record.pid).collect();
        assert_eq!(
            pids,
            vec![live_record.pid, reused_record.pid, gone_record.pid]
        );
        // At least the ping; more if Windows gave it a console host of its own.
        assert!(
            matches!(report[0].1, EndOutcome::Ended { ended, failed: 0 } if ended >= 1),
            "{:?}",
            report[0].1
        );
        assert_eq!(report[1].1, EndOutcome::Mismatch);
        assert_eq!(report[2].1, EndOutcome::NotRunning);
        live.wait().expect("live ping exits");
        assert!(!is_alive(&live_record), "matching record still running");
        assert!(is_alive(&reused_record), "stale record's id was ended");
        reused.kill().ok();
        reused.wait().ok();
    }

    #[test]
    fn boot_sweep_without_a_usable_state_does_nothing() {
        let dir = std::env::temp_dir().join(format!(
            "agent-deck-sweep-empty-{}-{}",
            std::process::id(),
            now()
        ));
        std::fs::create_dir_all(&dir).expect("temp dir");
        let missing = boot_sweep(&dir.join("state.json"));
        let broken_path = dir.join("broken.json");
        std::fs::write(&broken_path, "{\"tabs\": [").expect("write broken state");
        let broken = boot_sweep(&broken_path);
        std::fs::remove_dir_all(&dir).ok();

        assert!(missing.is_empty());
        assert!(broken.is_empty());
        assert!(records_in_state("{\"tabs\": 3}").is_empty());
    }
}
