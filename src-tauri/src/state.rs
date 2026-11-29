//! State, settings, atomic saves, the restore plan and exit classes.
//!
//! Everything the app writes lives under [`data_dir`]. The types and the
//! restore plan are plain data and pure functions, so they are tested without
//! starting any program. Files are written by [`Saver`], which waits for a
//! pause in the changes and then swaps a complete new file into place.

use std::fs::File;
use std::io::{self, Write};
use std::os::windows::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};
use windows_sys::Win32::Storage::FileSystem::{REPLACEFILE_IGNORE_MERGE_ERRORS, ReplaceFileW};

use crate::procs::ProcessIdentity;

/// How long after the last change a file is written.
const QUIET: Duration = Duration::from_millis(250);

/// The longest a change waits to be written while newer ones keep arriving,
/// so a crash loses less than a second of changes.
const MAX_WAIT: Duration = Duration::from_millis(750);

/// Attempts at swapping a new file into place while another program (a virus
/// scanner, the search indexer) holds one of the two open.
const SWAP_ATTEMPTS: u32 = 10;
const SWAP_RETRY: Duration = Duration::from_millis(20);

/// `%APPDATA%\agent-deck\`, where the app keeps everything it writes.
pub fn data_dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|appdata| PathBuf::from(appdata).join("agent-deck"))
}

/// The saved state: groups, tabs and the active tab. Each running tab's entry
/// in `tabs` carries a `process` record (see `procs::ProcessIdentity`), which
/// the boot sweep reads.
pub fn state_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("state.json"))
}

/// The user's settings ([`Settings`]).
pub fn settings_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("settings.json"))
}

/// The last fetched usage limits (`usage::SavedUsage`).
pub fn usage_file() -> Option<PathBuf> {
    data_dir().map(|dir| dir.join("usage.json"))
}

// ---------------------------------------------------------------- state

/// What a tab runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Agent {
    Claude,
    Codex,
    Antigravity,
    /// A plain shell running a project action.
    Shell,
}

/// The saved groups and tabs. The rail shows the groups in the order of
/// `groups`, and inside each group its tabs in the order of `tabs`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct State {
    pub groups: Vec<Group>,
    pub tabs: Vec<Tab>,
    /// The tab that was last visible.
    pub active_tab: Option<String>,
    /// Recently opened project folders, most recent first.
    #[serde(default)]
    pub recent_folders: Vec<PathBuf>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Group {
    pub id: String,
    pub name: String,
    pub color: Option<String>,
    #[serde(default)]
    pub collapsed: bool,
    /// The repo whose new tabs join this group, kept when the group is
    /// renamed. `None` for a group the user created empty.
    pub repo: Option<PathBuf>,
    /// Preferred agent, model, and effort remembered for new tabs in this group.
    #[serde(default)]
    pub default_agent: Option<Agent>,
    #[serde(default)]
    pub default_model: Option<String>,
    #[serde(default)]
    pub default_effort: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Tab {
    pub id: String,
    /// Id of the group the tab is in.
    pub group: String,
    pub agent: Agent,
    pub folder: PathBuf,
    pub title: String,
    /// `None` leaves the choice to the CLI.
    pub model: Option<String>,
    pub effort: Option<String>,
    /// The command line of a shell tab's project action.
    pub command: Option<String>,
    /// The agent's own id for the conversation, once known.
    pub session_id: Option<String>,
    /// Whether the next launch starts this session again. False once the user
    /// has ended it.
    #[serde(default = "restore_by_default")]
    pub restore: bool,
    /// True when the user put the tab to sleep: kept in the rail without
    /// spawning its CLI until woken.
    #[serde(default)]
    pub sleeping: bool,
    /// True when pinned at the top of its group and exempt from Sleep inactive.
    #[serde(default)]
    pub pinned: bool,
    /// The program now running in the tab, for the boot sweep.
    pub process: Option<ProcessIdentity>,
}

fn restore_by_default() -> bool {
    true
}

impl State {
    /// The tabs in the order the rail shows them. A tab whose group is missing
    /// comes last rather than being lost.
    pub fn rail_order(&self) -> Vec<&Tab> {
        let mut tabs: Vec<&Tab> = self.tabs.iter().collect();
        // Stable, so the tabs of one group keep their order in `tabs`.
        tabs.sort_by_key(|tab| {
            self.groups
                .iter()
                .position(|group| group.id == tab.group)
                .unwrap_or(self.groups.len())
        });
        tabs
    }

    /// The rail as the page now has it, with what the app keeps about each tab
    /// that remains: its session id, whether it is restored, and its process.
    /// Tabs the page no longer has are dropped. A tab new to the app keeps what
    /// the page sent, which is no session id and no process.
    pub fn with_page_rail(&self, page: State) -> State {
        let mut state = page;
        for tab in &mut state.tabs {
            if let Some(kept) = self.tabs.iter().find(|kept| kept.id == tab.id) {
                tab.session_id = kept.session_id.clone();
                tab.restore = kept.restore;
                tab.process = kept.process.clone();
            }
        }
        state
    }

    pub fn tab_mut(&mut self, id: &str) -> Option<&mut Tab> {
        self.tabs.iter_mut().find(|tab| tab.id == id)
    }
}

// ---------------------------------------------------------------- exits

/// Why a tab's program is no longer running.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ExitClass {
    /// The app ended it: it is closing, the tab was closed, or the session is
    /// being started again.
    StoppedByApp,
    /// It exited by itself with code 0.
    EndedByUser,
    /// It exited by itself with any other code.
    Failed,
}

/// Classifies an exit. `stopping` is the tab's flag, which the app sets before
/// it ends a program itself.
pub fn classify_exit(stopping: bool, exit_code: u32) -> ExitClass {
    match (stopping, exit_code) {
        (true, _) => ExitClass::StoppedByApp,
        (false, 0) => ExitClass::EndedByUser,
        (false, _) => ExitClass::Failed,
    }
}

impl Tab {
    /// A program started in the tab, so the session is to be restored again.
    pub fn record_start(&mut self, process: Option<ProcessIdentity>) {
        self.restore = true;
        self.process = process;
    }

    /// The tab's program exited. A stop by the app leaves `restore` as it was:
    /// a closed tab is removed from the state, everything else comes back.
    pub fn record_exit(&mut self, class: ExitClass) {
        self.process = None;
        match class {
            ExitClass::StoppedByApp => {}
            ExitClass::EndedByUser => self.restore = false,
            ExitClass::Failed => self.restore = true,
        }
    }
}

// ---------------------------------------------------------------- restore plan

/// How to start a restored session.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SessionStart {
    /// Continue the conversation with this id.
    Resume(String),
    /// A new conversation, with the tab's folder, model and effort.
    Fresh,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Start {
    /// The tab's id.
    pub tab: String,
    pub session: SessionStart,
}

#[derive(Clone, Debug, PartialEq)]
pub struct RestorePlan {
    /// What the rail shows, all of it starting: the saved state without the
    /// sessions the user ended and without the last run's process records.
    /// Groups are kept, empty or not.
    pub state: State,
    /// The sessions to start, one after another, in this order: the last
    /// visible tab first, then the rest in rail order.
    pub starts: Vec<Start>,
}

/// Plans what a launch does with the saved state. Run it after the boot sweep.
///
/// `can_resume` says whether the agent has a conversation with the given id (a
/// Claude Code tab has an id before its first prompt, but no conversation yet).
/// It is not asked about tabs without an id.
///
/// If the last visible tab is not restored, the next restored tab after it in
/// the rail takes its place, or else the nearest one before it.
pub fn restore_plan(saved: State, can_resume: impl Fn(&Tab, &str) -> bool) -> RestorePlan {
    let order = saved.rail_order();
    let last_visible = order
        .iter()
        .position(|tab| Some(&tab.id) == saved.active_tab.as_ref())
        .unwrap_or(0);
    let (before, from) = order.split_at(last_visible);
    let active_tab = from
        .iter()
        .chain(before.iter().rev())
        .find(|tab| tab.restore && !tab.sleeping)
        .or_else(|| {
            from.iter()
                .chain(before.iter().rev())
                .find(|tab| tab.restore)
        })
        .map(|tab| tab.id.clone());

    let mut restored: Vec<&Tab> = order
        .into_iter()
        .filter(|tab| tab.restore && !tab.sleeping)
        .collect();
    // Stable: moves the visible tab to the front and keeps the rest in order.
    restored.sort_by_key(|tab| Some(&tab.id) != active_tab.as_ref());
    let starts = restored
        .into_iter()
        .map(|tab| Start {
            tab: tab.id.clone(),
            session: match &tab.session_id {
                Some(id) if can_resume(tab, id) => SessionStart::Resume(id.clone()),
                _ => SessionStart::Fresh,
            },
        })
        .collect();

    let mut state = saved;
    state.tabs.retain(|tab| tab.restore);
    for tab in &mut state.tabs {
        tab.process = None;
    }
    state.active_tab = active_tab;
    RestorePlan { state, starts }
}

// ---------------------------------------------------------------- settings

/// `settings.json`. A field left out of the file keeps its default.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The folder whose git repos the picker lists.
    pub root: PathBuf,
    /// The project actions file.
    pub actions_file: PathBuf,
    /// Command line flags for each agent.
    pub flags: AgentFlags,
    /// The program each agent runs, where it is not the agent's own CLI on the
    /// `PATH`. The tests use it for stand-in agents.
    pub programs: AgentPrograms,
    /// Use, in percent, from which a limit counts as nearly used up.
    pub low_quota: u8,
    /// Context fill, in percent, from which the HUD recommends clearing the conversation.
    pub clear_at: u8,
    /// Quick-command snippets shown in the session HUD.
    pub snippets: Vec<Snippet>,
    /// Scrollback lines kept per tab.
    pub scrollback: u32,
    /// Terminal font size in pixels.
    pub font_size: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Snippet {
    pub label: String,
    pub command: String,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentFlags {
    pub claude: Vec<String>,
    pub codex: Vec<String>,
    pub antigravity: Vec<String>,
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct AgentPrograms {
    pub claude: Option<String>,
    pub codex: Option<String>,
    pub antigravity: Option<String>,
}

impl AgentPrograms {
    /// The program set for `agent`, if any.
    pub fn of(&self, agent: Agent) -> Option<&str> {
        match agent {
            Agent::Claude => self.claude.as_deref(),
            Agent::Codex => self.codex.as_deref(),
            Agent::Antigravity => self.antigravity.as_deref(),
            Agent::Shell => None,
        }
    }
}

impl Default for Settings {
    fn default() -> Self {
        let home = PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default());
        let root = home.join("Documents").join("Git").join("graphql-react");
        Settings {
            actions_file: root.join("ai-launcher.actions.json"),
            root,
            flags: AgentFlags::default(),
            programs: AgentPrograms::default(),
            low_quota: 90,
            clear_at: 75,
            snippets: vec![Snippet {
                label: "/compact".into(),
                command: "/compact".into(),
            }],
            scrollback: 5_000,
            font_size: 14,
        }
    }
}

impl Default for AgentFlags {
    /// The launcher's flags.
    fn default() -> Self {
        let words = |flags: &str| flags.split(' ').map(str::to_owned).collect();
        AgentFlags {
            claude: words("--permission-mode auto"),
            codex: words("--approve-for-me"),
            antigravity: words("--mode auto --dangerously-skip-permissions"),
        }
    }
}

/// The settings as `settings.json` has them now, or the defaults if it cannot
/// be read.
pub fn saved_settings() -> Settings {
    settings_file()
        .and_then(|file| load::<Settings>(&file).ok())
        .unwrap_or_default()
}

/// Updates the UI-editable settings in `path` atomically, preserving fields
/// edited only in JSON (`root`, `actions_file`, `flags`, `programs`).
pub fn update_settings_file(
    path: &Path,
    scrollback: u32,
    font_size: u16,
    low_quota: u8,
    clear_at: u8,
    snippets: Vec<Snippet>,
) -> io::Result<Settings> {
    let mut current = load::<Settings>(path)?;
    current.scrollback = scrollback.clamp(500, 50_000);
    current.font_size = font_size.clamp(9, 28);
    current.low_quota = low_quota.clamp(10, 100);
    current.clear_at = clear_at.clamp(10, 100);
    current.snippets = snippets
        .into_iter()
        .filter_map(|s| {
            let label = s.label.trim().to_owned();
            let command = s.command.trim().to_owned();
            (!label.is_empty() && !command.is_empty()).then_some(Snippet { label, command })
        })
        .collect();
    let bytes = serde_json::to_vec_pretty(&current).map_err(io::Error::other)?;
    atomic_write(path, &bytes)?;
    Ok(current)
}

// ---------------------------------------------------------------- files

/// Reads one of the app's JSON files. A missing file gives the default.
///
/// A file that does not parse also gives the default, after being copied to
/// `<name>.broken` so that the next save does not destroy it. An error means
/// the file is there but cannot be read or copied, so the caller must not save
/// over it.
pub fn load<T: DeserializeOwned + Default>(path: &Path) -> io::Result<T> {
    let bytes = match std::fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // A swap that failed half way can leave only the new file. It is
            // used if it is complete.
            let left_over = std::fs::read(with_suffix(path, ".tmp")).ok();
            return Ok(left_over
                .and_then(|bytes| serde_json::from_slice(&bytes).ok())
                .unwrap_or_default());
        }
        Err(error) => return Err(error),
    };
    match serde_json::from_slice(&bytes) {
        Ok(value) => Ok(value),
        Err(error) => {
            let copy = with_suffix(path, ".broken");
            std::fs::write(&copy, &bytes)?;
            eprintln!(
                "{} does not parse ({error}); kept a copy in {}",
                path.display(),
                copy.display()
            );
            Ok(T::default())
        }
    }
}

/// Replaces the file at `path` so that a reader, also one after a crash, sees
/// the old contents or the new ones, never a part of either: writes
/// `<name>.tmp` beside it, flushes that to disk and swaps it in.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let temp = with_suffix(path, ".tmp");
    let mut file = File::create(&temp)?;
    file.write_all(bytes)?;
    file.sync_all()?;
    drop(file);
    swap_in(&temp, path)
}

fn swap_in(temp: &Path, path: &Path) -> io::Result<()> {
    let wide = |path: &Path| -> Vec<u16> { path.as_os_str().encode_wide().chain([0]).collect() };
    let (target, replacement) = (wide(path), wide(temp));
    let mut attempt = 1;
    loop {
        // SAFETY: both paths are live and nul-terminated; the rest may be null.
        let replaced = unsafe {
            ReplaceFileW(
                target.as_ptr(),
                replacement.as_ptr(),
                std::ptr::null(),
                REPLACEFILE_IGNORE_MERGE_ERRORS,
                std::ptr::null(),
                std::ptr::null(),
            ) != 0
        };
        if replaced {
            return Ok(());
        }
        let error = io::Error::last_os_error();
        // Nothing to replace: the first save.
        if !path.try_exists()? {
            return std::fs::rename(temp, path);
        }
        if attempt == SWAP_ATTEMPTS {
            return Err(error);
        }
        attempt += 1;
        std::thread::sleep(SWAP_RETRY);
    }
}

fn with_suffix(path: &Path, suffix: &str) -> PathBuf {
    let mut name = path.as_os_str().to_owned();
    name.push(suffix);
    PathBuf::from(name)
}

// ---------------------------------------------------------------- debounced saves

/// Writes one file on its own thread: [`QUIET`] after the last change, and at
/// the latest [`MAX_WAIT`] after the first unwritten one. Only the newest
/// contents are written. Dropping it writes what is still waiting.
pub struct Saver {
    /// `None` only while dropping, which tells the thread to finish.
    messages: Option<Sender<Message>>,
    thread: Option<JoinHandle<()>>,
}

enum Message {
    Save(Vec<u8>),
    Flush(Sender<io::Result<()>>),
}

struct Pending {
    bytes: Vec<u8>,
    /// When to write.
    due: Instant,
    /// Newer changes do not move `due` past this.
    latest: Instant,
}

impl Saver {
    pub fn new(path: PathBuf) -> Saver {
        Saver::with_writer(QUIET, MAX_WAIT, move |bytes| atomic_write(&path, bytes))
    }

    fn with_writer(
        quiet: Duration,
        max_wait: Duration,
        write: impl FnMut(&[u8]) -> io::Result<()> + Send + 'static,
    ) -> Saver {
        let (messages, inbox) = mpsc::channel();
        let thread = std::thread::spawn(move || run_saver(inbox, quiet, max_wait, write));
        Saver {
            messages: Some(messages),
            thread: Some(thread),
        }
    }

    /// Queues `value` to be written, replacing anything not yet written.
    pub fn save<T: Serialize>(&self, value: &T) -> serde_json::Result<()> {
        let bytes = serde_json::to_vec_pretty(value)?;
        self.send(Message::Save(bytes));
        Ok(())
    }

    /// Writes what is waiting now and returns once it is on disk.
    pub fn flush(&self) -> io::Result<()> {
        let (reply, result) = mpsc::channel();
        self.send(Message::Flush(reply));
        result
            .recv()
            .unwrap_or_else(|_| Err(io::Error::other("the save thread has stopped")))
    }

    fn send(&self, message: Message) {
        let sent = self
            .messages
            .as_ref()
            .is_some_and(|sender| sender.send(message).is_ok());
        if !sent {
            eprintln!("the save thread has stopped");
        }
    }
}

impl Drop for Saver {
    fn drop(&mut self) {
        self.messages = None;
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

fn run_saver(
    inbox: Receiver<Message>,
    quiet: Duration,
    max_wait: Duration,
    mut write: impl FnMut(&[u8]) -> io::Result<()>,
) {
    let mut pending: Option<Pending> = None;
    // Writes what is waiting. After a failure it stays, to be tried again.
    let mut write_pending = |pending: &mut Option<Pending>| -> io::Result<()> {
        let Some(waiting) = pending.as_mut() else {
            return Ok(());
        };
        match write(&waiting.bytes) {
            Ok(()) => {
                *pending = None;
                Ok(())
            }
            Err(error) => {
                eprintln!("save failed: {error}");
                waiting.latest = Instant::now() + max_wait;
                waiting.due = waiting.latest;
                Err(error)
            }
        }
    };
    loop {
        // Checked before receiving, so a stream of changes cannot put it off.
        if pending
            .as_ref()
            .is_some_and(|waiting| waiting.due <= Instant::now())
        {
            let _ = write_pending(&mut pending);
        }
        let message = match &pending {
            Some(waiting) => {
                inbox.recv_timeout(waiting.due.saturating_duration_since(Instant::now()))
            }
            None => inbox.recv().map_err(|_| RecvTimeoutError::Disconnected),
        };
        match message {
            Ok(Message::Save(bytes)) => {
                let now = Instant::now();
                let latest = pending
                    .as_ref()
                    .map_or(now + max_wait, |waiting| waiting.latest);
                pending = Some(Pending {
                    bytes,
                    due: latest.min(now + quiet),
                    latest,
                });
            }
            Ok(Message::Flush(reply)) => {
                let _ = reply.send(write_pending(&mut pending));
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => {
                let _ = write_pending(&mut pending);
                return;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::procs;
    use crate::usage::{AgentUsage, Limit, SavedUsage};

    /// A temporary folder, removed when dropped.
    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> TempDir {
            let unique = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("agent-deck-{name}-{}-{unique}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            TempDir(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn group(id: &str) -> Group {
        Group {
            id: id.into(),
            name: id.into(),
            color: None,
            collapsed: false,
            repo: Some(PathBuf::from(format!(r"C:\repos\{id}"))),
            default_agent: None,
            default_model: None,
            default_effort: None,
        }
    }

    /// A running Claude Code tab whose conversation is `session-<id>`.
    fn tab(id: &str, group: &str) -> Tab {
        Tab {
            id: id.into(),
            group: group.into(),
            agent: Agent::Claude,
            folder: PathBuf::from(format!(r"C:\repos\{group}")),
            title: "Claude Code".into(),
            model: Some("opus".into()),
            effort: Some("high".into()),
            command: None,
            session_id: Some(format!("session-{id}")),
            restore: true,
            sleeping: false,
            pinned: false,
            process: Some(ProcessIdentity {
                pid: 4000,
                created: 1,
                image: "claude.exe".into(),
            }),
        }
    }

    fn state(groups: &[&str], tabs: Vec<Tab>, active: &str) -> State {
        State {
            groups: groups.iter().map(|id| group(id)).collect(),
            tabs,
            active_tab: Some(active.into()),
            recent_folders: Vec::new(),
        }
    }

    fn exit(state: &mut State, id: &str, stopping: bool, code: u32) {
        let tab = state.tabs.iter_mut().find(|tab| tab.id == id).expect("tab");
        tab.record_exit(classify_exit(stopping, code));
    }

    fn resume(id: &str) -> (String, SessionStart) {
        (id.into(), SessionStart::Resume(format!("session-{id}")))
    }

    fn fresh(id: &str) -> (String, SessionStart) {
        (id.into(), SessionStart::Fresh)
    }

    fn ids<'a>(tabs: impl IntoIterator<Item = &'a Tab>) -> Vec<&'a str> {
        tabs.into_iter().map(|tab| tab.id.as_str()).collect()
    }

    fn json<T: Serialize>(value: &T) -> Vec<u8> {
        serde_json::to_vec(value).expect("serialize")
    }

    #[test]
    fn the_files_live_in_the_data_folder() {
        let dir = data_dir().expect("APPDATA");
        assert!(dir.ends_with("agent-deck"));
        for (file, name) in [
            (state_file(), "state.json"),
            (settings_file(), "settings.json"),
            (usage_file(), "usage.json"),
        ] {
            assert_eq!(file, Some(dir.join(name)));
        }
    }

    #[test]
    fn exit_classes_match_the_design_table() {
        for (stopping, code, class) in [
            (true, 0, ExitClass::StoppedByApp),
            (true, 1, ExitClass::StoppedByApp),
            (false, 0, ExitClass::EndedByUser),
            (false, 1, ExitClass::Failed),
            // STATUS_CONTROL_C_EXIT.
            (false, 0xC000_013A, ExitClass::Failed),
        ] {
            assert_eq!(
                classify_exit(stopping, code),
                class,
                "stopping {stopping}, code {code}"
            );
        }
    }

    #[test]
    fn each_exit_class_sets_what_is_restored() {
        for (class, before, after) in [
            (ExitClass::StoppedByApp, true, true),
            (ExitClass::StoppedByApp, false, false),
            (ExitClass::EndedByUser, true, false),
            (ExitClass::Failed, true, true),
        ] {
            let mut tab = tab("a", "g");
            tab.restore = before;
            tab.record_exit(class);
            assert_eq!(tab.restore, after, "{class:?} from {before}");
            assert_eq!(tab.process, None);
        }
        // Starting an ended session again makes it come back.
        let mut tab = tab("a", "g");
        tab.record_exit(ExitClass::EndedByUser);
        tab.record_start(None);
        assert!(tab.restore);
    }

    struct Case {
        /// A scenario of `specs/session-restore`.
        scenario: &'static str,
        /// The state at some point of the previous run.
        saved: State,
        /// What then happened before the next launch.
        then: fn(&mut State),
        /// Conversations the agent does not have.
        no_conversation: &'static [&'static str],
        /// The rail after the launch.
        rail: &'static [&'static str],
        /// The sessions started, in order.
        starts: Vec<(String, SessionStart)>,
    }

    /// The other scenarios are about files and processes, not the plan:
    /// "Interrupted save" is `interrupted_save_keeps_the_last_good_state`;
    /// "Agent survived a crash", "Process id reused" and "Sessions outside the
    /// app" are the sweep tests in `procs` (only recorded processes are ever
    /// opened); "Launched twice" is `tests/single_instance.rs`.
    #[test]
    fn restore_plan_matches_the_scenarios() {
        let four = || {
            let mut codex = tab("b", "one");
            codex.agent = Agent::Codex;
            let tabs = vec![tab("a", "one"), tab("c", "two"), codex, tab("d", "two")];
            state(&["one", "two"], tabs, "a")
        };
        let cases = [
            Case {
                scenario: "Crash after opening a tab",
                saved: {
                    let mut opened = tab("b", "one");
                    opened.agent = Agent::Codex;
                    opened.session_id = None;
                    state(&["one"], vec![tab("a", "one"), opened], "b")
                },
                then: |_| {},
                no_conversation: &[],
                rail: &["a", "b"],
                starts: vec![fresh("b"), resume("a")],
            },
            Case {
                scenario: "Restart after closing the app",
                saved: four(),
                // The app flags every tab, then ends the programs, which exit
                // with whatever code that gives them.
                then: |state| {
                    for (id, code) in [("a", 0), ("b", 1), ("c", 0xC000_013A), ("d", 1)] {
                        exit(state, id, true, code);
                    }
                },
                no_conversation: &[],
                rail: &["a", "b", "c", "d"],
                starts: vec![resume("a"), resume("b"), resume("c"), resume("d")],
            },
            Case {
                scenario: "Restart after a reboot",
                saved: four(),
                then: |_| {},
                no_conversation: &[],
                rail: &["a", "b", "c", "d"],
                starts: vec![resume("a"), resume("b"), resume("c"), resume("d")],
            },
            Case {
                scenario: "No conversation yet",
                saved: state(&["one"], vec![tab("a", "one")], "a"),
                then: |_| {},
                no_conversation: &["session-a"],
                rail: &["a"],
                starts: vec![fresh("a")],
            },
            Case {
                scenario: "Conversation can no longer be resumed: left as it is",
                saved: state(&["one"], vec![tab("a", "one")], "a"),
                then: |state| exit(state, "a", false, 1),
                no_conversation: &[],
                rail: &["a"],
                starts: vec![resume("a")],
            },
            Case {
                scenario: "Conversation can no longer be resumed: start fresh",
                saved: state(&["one"], vec![tab("a", "one")], "a"),
                then: |state| {
                    exit(state, "a", false, 1);
                    state.tabs[0].session_id = None;
                },
                no_conversation: &[],
                rail: &["a"],
                starts: vec![fresh("a")],
            },
            Case {
                scenario: "Conversation can no longer be resumed: close the tab",
                saved: state(&["one"], vec![tab("a", "one"), tab("b", "one")], "a"),
                then: |state| {
                    exit(state, "a", false, 1);
                    state.tabs.retain(|tab| tab.id != "a");
                },
                no_conversation: &[],
                rail: &["b"],
                starts: vec![resume("b")],
            },
            Case {
                scenario: "User ran exit",
                saved: state(&["one"], vec![tab("a", "one"), tab("b", "one")], "a"),
                // The ended tab stays open, then the app closes.
                then: |state| {
                    exit(state, "a", false, 0);
                    exit(state, "b", true, 1);
                },
                no_conversation: &[],
                rail: &["b"],
                starts: vec![resume("b")],
            },
            Case {
                scenario: "Agent failed",
                saved: state(&["one"], vec![tab("a", "one")], "a"),
                then: |state| exit(state, "a", false, 1),
                no_conversation: &[],
                rail: &["a"],
                starts: vec![resume("a")],
            },
            Case {
                scenario: "Ten tabs restored",
                // Stored interleaved: the rail order comes from the groups.
                saved: state(
                    &["one", "two"],
                    [
                        ("t6", "two"),
                        ("t1", "one"),
                        ("t7", "two"),
                        ("t2", "one"),
                        ("t3", "one"),
                        ("t8", "two"),
                        ("t4", "one"),
                        ("t9", "two"),
                        ("t5", "one"),
                        ("t10", "two"),
                    ]
                    .map(|(id, group)| tab(id, group))
                    .to_vec(),
                    "t8",
                ),
                then: |_| {},
                no_conversation: &[],
                rail: &["t1", "t2", "t3", "t4", "t5", "t6", "t7", "t8", "t9", "t10"],
                starts: ["t8", "t1", "t2", "t3", "t4", "t5", "t6", "t7", "t9", "t10"]
                    .map(resume)
                    .to_vec(),
            },
        ];

        for case in cases {
            let scenario = case.scenario;
            let mut saved = case.saved;
            (case.then)(&mut saved);
            // Only what survives the file reaches the next run.
            let saved: State = serde_json::from_slice(&json(&saved)).expect("parse");
            let expected = saved.clone();
            let plan = restore_plan(saved, |_, id| !case.no_conversation.contains(&id));

            let starts: Vec<_> = plan
                .starts
                .into_iter()
                .map(|start| (start.tab, start.session))
                .collect();
            assert_eq!(starts, case.starts, "{scenario}: starts");
            assert_eq!(ids(plan.state.rail_order()), case.rail, "{scenario}: rail");
            assert_eq!(plan.state.groups, expected.groups, "{scenario}: groups");
            assert_eq!(
                plan.state.active_tab.as_ref(),
                case.starts.first().map(|(id, _)| id),
                "{scenario}: active tab"
            );
            // Same folder, model, effort, title and group as before.
            for tab in &plan.state.tabs {
                let before = expected.tabs.iter().find(|before| before.id == tab.id);
                let before = Tab {
                    process: None,
                    ..before.expect("saved tab").clone()
                };
                assert_eq!(tab, &before, "{scenario}: tab {}", tab.id);
            }
        }
    }

    #[test]
    fn an_ended_visible_tab_hands_over_to_its_neighbour() {
        let active_after_ending = |ended: &[&str], active: &str| {
            let tabs = vec![tab("a", "one"), tab("b", "one"), tab("c", "one")];
            let mut saved = state(&["one"], tabs, active);
            for id in ended {
                exit(&mut saved, id, false, 0);
            }
            let plan = restore_plan(saved, |_, _| true);
            assert_eq!(
                plan.starts.first().map(|start| &start.tab),
                plan.state.active_tab.as_ref()
            );
            plan.state.active_tab
        };

        assert_eq!(active_after_ending(&["b"], "b").as_deref(), Some("c"));
        assert_eq!(active_after_ending(&["c"], "c").as_deref(), Some("b"));
        assert_eq!(active_after_ending(&["b", "c"], "b").as_deref(), Some("a"));
        assert_eq!(active_after_ending(&["a", "b", "c"], "b"), None);
        // An unknown id means the first tab in the rail.
        assert_eq!(active_after_ending(&[], "gone").as_deref(), Some("a"));
    }

    #[test]
    fn a_tab_without_a_session_id_starts_fresh_unasked() {
        let mut shell = tab("a", "one");
        shell.agent = Agent::Shell;
        shell.command = Some("call npm run dev".into());
        shell.session_id = None;
        let plan = restore_plan(state(&["one"], vec![shell], "a"), |_, _| panic!("asked"));
        assert_eq!(plan.starts[0].session, SessionStart::Fresh);
        assert_eq!(
            plan.state.tabs[0].command.as_deref(),
            Some("call npm run dev")
        );
    }

    #[test]
    fn a_tab_with_a_missing_group_is_not_lost() {
        let saved = state(&["one"], vec![tab("x", "gone"), tab("a", "one")], "a");
        assert_eq!(ids(saved.rail_order()), ["a", "x"]);
        assert_eq!(restore_plan(saved, |_, _| true).starts.len(), 2);
    }

    #[test]
    fn the_page_rail_keeps_what_the_app_knows_about_each_tab() {
        let mut ended = tab("b", "one");
        ended.record_exit(ExitClass::EndedByUser);
        let kept = state(
            &["one", "two"],
            vec![tab("a", "one"), ended, tab("c", "two")],
            "a",
        );

        // The page sends only its own fields: it renamed "a", moved it, closed
        // "c" and opened "d", whose session has not started yet.
        let page: State = serde_json::from_str(
            r#"{
              "groups": [{"id": "one", "name": "one", "color": null, "collapsed": false, "repo": null}],
              "tabs": [
                {"id": "b", "group": "one", "agent": "claude", "folder": "C:\\repos\\one",
                 "title": "Claude Code", "model": "opus", "effort": "high", "command": null},
                {"id": "a", "group": "one", "agent": "claude", "folder": "C:\\repos\\one",
                 "title": "Renamed", "model": "opus", "effort": "high", "command": null},
                {"id": "d", "group": "one", "agent": "codex", "folder": "C:\\repos\\one",
                 "title": "Codex", "model": null, "effort": null, "command": null}
              ],
              "activeTab": "d"
            }"#,
        )
        .expect("the page's rail parses as a state");
        let merged = kept.with_page_rail(page);

        assert_eq!(ids(&merged.tabs), ["b", "a", "d"]);
        assert_eq!(merged.active_tab.as_deref(), Some("d"));
        assert_eq!(merged.groups.len(), 1);
        let [b, a, d] = [0, 1, 2].map(|n| &merged.tabs[n]);
        assert_eq!(a.title, "Renamed");
        assert_eq!(a.session_id.as_deref(), Some("session-a"));
        assert!(a.restore);
        assert_eq!(a.process, kept.tabs[0].process);
        assert!(!b.restore, "ended by the user stays ended");
        assert_eq!(b.process, None);
        assert_eq!(
            (d.session_id.as_ref(), d.restore, d.process.as_ref()),
            (None, true, None)
        );
    }

    #[test]
    fn state_round_trips_through_its_file() {
        let dir = TempDir::new("state");
        let path = dir.0.join("nested").join("state.json");
        assert_eq!(
            load::<State>(&path).expect("missing file"),
            State::default()
        );

        let mut ended = tab("b", "one");
        ended.agent = Agent::Antigravity;
        ended.record_exit(ExitClass::EndedByUser);
        let mut saved = state(&["one"], vec![tab("a", "one"), ended], "a");
        saved.groups[0].color = Some("teal".into());
        saved.groups[0].collapsed = true;

        let saver = Saver::new(path.clone());
        saver.save(&saved).expect("queue");
        saver.flush().expect("first save");
        assert_eq!(load::<State>(&path).expect("read"), saved);
        // A second save replaces the file rather than creating it.
        saved.tabs[0].title = "VO casting".into();
        saver.save(&saved).expect("queue");
        saver.flush().expect("second save");
        assert_eq!(load::<State>(&path).expect("read"), saved);
        assert!(!with_suffix(&path, ".tmp").exists());

        // The boot sweep reads the process records from the same file.
        let text = std::fs::read_to_string(&path).expect("text");
        assert_eq!(
            procs::records_in_state(&text),
            vec![saved.tabs[0].process.clone().unwrap()]
        );
    }

    #[test]
    fn settings_round_trip_and_fill_in_defaults() {
        let dir = TempDir::new("settings");
        let path = dir.0.join("settings.json");
        let defaults = load::<Settings>(&path).expect("missing file");
        assert_eq!(defaults.low_quota, 90);
        assert_eq!(defaults.scrollback, 5_000);
        assert!(defaults.root.ends_with(r"Documents\Git\graphql-react"));
        assert_eq!(
            defaults.actions_file,
            defaults.root.join("ai-launcher.actions.json")
        );
        assert_eq!(defaults.flags.claude, ["--permission-mode", "auto"]);
        assert_eq!(defaults.flags.codex, ["--approve-for-me"]);
        assert_eq!(
            defaults.flags.antigravity,
            ["--mode", "auto", "--dangerously-skip-permissions"]
        );

        std::fs::write(&path, r#"{"scrollback": 100, "flags": {"codex": []}}"#).expect("write");
        let partial = load::<Settings>(&path).expect("read");
        let expected = Settings {
            scrollback: 100,
            flags: AgentFlags {
                codex: Vec::new(),
                ..AgentFlags::default()
            },
            ..defaults
        };
        assert_eq!(partial, expected);

        let saver = Saver::new(path.clone());
        saver.save(&partial).expect("queue");
        saver.flush().expect("save");
        assert_eq!(load::<Settings>(&path).expect("read"), partial);
    }

    #[test]
    fn usage_round_trips_through_its_file() {
        let dir = TempDir::new("usage");
        let path = dir.0.join("usage.json");
        let limit = Limit {
            group: "Gemini".into(),
            label: "5 hour".into(),
            used: 12.5,
            reset: 1_790_000_000,
            minutes: 300,
            note: String::new(),
        };
        let usage = SavedUsage::from([(
            Agent::Antigravity,
            AgentUsage {
                fetched: 1_789_999_000,
                limits: vec![limit],
                extra: vec!["Plan".into()],
            },
        )]);

        let saver = Saver::new(path.clone());
        saver.save(&usage).expect("queue");
        saver.flush().expect("save");
        assert_eq!(load::<SavedUsage>(&path).expect("read"), usage);
    }

    #[test]
    fn interrupted_save_keeps_the_last_good_state() {
        let dir = TempDir::new("interrupted");
        let path = dir.0.join("state.json");
        let good = state(&["one"], vec![tab("a", "one")], "a");
        atomic_write(&path, &json(&good)).expect("write");

        // Killed while writing the next save: half a temp file is left behind.
        let temp = with_suffix(&path, ".tmp");
        std::fs::write(&temp, r#"{"groups": [], "tabs": [{"id": "#).expect("truncated temp");
        assert_eq!(load::<State>(&path).expect("read"), good);

        // The next save writes over it.
        let next = state(&["one"], vec![tab("b", "one")], "b");
        atomic_write(&path, &json(&next)).expect("write");
        assert_eq!(load::<State>(&path).expect("read"), next);
        assert!(!temp.exists());
    }

    #[test]
    fn a_lone_temp_file_is_used_only_when_complete() {
        let dir = TempDir::new("lone-temp");
        let path = dir.0.join("state.json");
        let temp = with_suffix(&path, ".tmp");
        std::fs::write(&temp, r#"{"tabs": ["#).expect("truncated temp");
        assert_eq!(load::<State>(&path).expect("read"), State::default());

        let good = state(&["one"], vec![tab("a", "one")], "a");
        std::fs::write(&temp, json(&good)).expect("temp");
        assert_eq!(load::<State>(&path).expect("read"), good);
    }

    #[test]
    fn a_file_that_does_not_parse_is_kept_aside() {
        let dir = TempDir::new("broken");
        let path = dir.0.join("settings.json");
        std::fs::write(&path, "{ scrollback: 100 }").expect("write");
        assert_eq!(load::<Settings>(&path).expect("read"), Settings::default());
        let copy = std::fs::read_to_string(with_suffix(&path, ".broken")).expect("copy");
        assert_eq!(copy, "{ scrollback: 100 }");
    }

    #[test]
    fn a_file_that_cannot_be_read_is_an_error() {
        let dir = TempDir::new("unreadable");
        // A folder where the file should be.
        let path = dir.0.join("state.json");
        std::fs::create_dir(&path).expect("folder");
        assert!(load::<State>(&path).is_err());
    }

    /// A saver that reports its writes instead of making them. The first
    /// `failures` writes fail.
    fn watched_saver(
        quiet_ms: u64,
        max_wait_ms: u64,
        mut failures: u32,
    ) -> (Saver, Receiver<String>) {
        let (written, writes) = mpsc::channel();
        let saver = Saver::with_writer(
            Duration::from_millis(quiet_ms),
            Duration::from_millis(max_wait_ms),
            move |bytes| {
                if failures > 0 {
                    failures -= 1;
                    return Err(io::Error::other("disk full"));
                }
                let _ = written.send(String::from_utf8_lossy(bytes).into_owned());
                Ok(())
            },
        );
        (saver, writes)
    }

    const PATIENCE: Duration = Duration::from_secs(5);

    #[test]
    fn debounce_writes_once_after_a_burst() {
        let (saver, writes) = watched_saver(100, 10_000, 0);
        let start = Instant::now();
        for n in 0..50 {
            saver.save(&n).expect("queue");
        }
        assert_eq!(writes.recv_timeout(PATIENCE).expect("a write"), "49");
        assert!(
            start.elapsed() >= Duration::from_millis(100),
            "written without waiting"
        );
        assert!(
            writes.recv_timeout(Duration::from_millis(300)).is_err(),
            "written twice"
        );
    }

    #[test]
    fn changes_that_keep_coming_are_still_written() {
        // Without the longest wait, nothing is written until the stream stops.
        let (saver, writes) = watched_saver(1_000, 100, 0);
        let start = Instant::now();
        let mut seen = false;
        while !seen && start.elapsed() < PATIENCE {
            saver.save(&1).expect("queue");
            seen = writes.recv_timeout(Duration::from_millis(10)).is_ok();
        }
        assert!(seen, "no write while changes kept coming");
    }

    #[test]
    fn flush_and_drop_write_at_once() {
        let (saver, writes) = watched_saver(60_000, 60_000, 0);
        saver.save(&1).expect("queue");
        saver.flush().expect("flush");
        assert_eq!(writes.try_recv().expect("written by flush"), "1");
        saver.flush().expect("nothing waiting");
        assert!(writes.try_recv().is_err());

        saver.save(&2).expect("queue");
        drop(saver);
        assert_eq!(writes.try_recv().expect("written by drop"), "2");
    }

    #[test]
    fn a_failed_write_is_tried_again() {
        let (saver, writes) = watched_saver(10, 50, 2);
        saver.save(&7).expect("queue");
        assert_eq!(writes.recv_timeout(PATIENCE).expect("a retry"), "7");

        let (saver, writes) = watched_saver(60_000, 60_000, 1);
        saver.save(&8).expect("queue");
        assert!(saver.flush().is_err());
        saver.flush().expect("second try");
        assert_eq!(writes.try_recv().expect("written"), "8");
    }

    #[test]
    fn recent_folders_round_trip_and_default_when_missing() {
        let legacy: State = serde_json::from_str(r#"{"groups":[],"tabs":[],"activeTab":null}"#)
            .expect("legacy state without recentFolders");
        assert!(legacy.recent_folders.is_empty());

        let mut saved = state(&["one"], vec![tab("a", "one")], "a");
        saved.recent_folders = vec![
            PathBuf::from(r"C:\work\api"),
            PathBuf::from(r"C:\repos\js-fps"),
        ];
        let encoded = serde_json::to_string(&saved).expect("serialize");
        assert!(encoded.contains(r#""recentFolders""#));
        let decoded: State = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded.recent_folders, saved.recent_folders);

        let plan = restore_plan(decoded.clone(), |_, _| true);
        assert_eq!(plan.state.recent_folders, saved.recent_folders);

        let mut page = decoded.clone();
        page.recent_folders = vec![PathBuf::from(r"D:\notes")];
        let merged = decoded.with_page_rail(page);
        assert_eq!(merged.recent_folders, vec![PathBuf::from(r"D:\notes")]);
    }

    #[test]
    fn sleeping_tabs_stay_in_rail_without_starting_and_group_defaults_round_trip() {
        let mut sleeping = tab("b", "one");
        sleeping.sleeping = true;
        let mut saved = state(&["one"], vec![tab("a", "one"), sleeping], "b");
        saved.groups[0].default_agent = Some(Agent::Codex);
        saved.groups[0].default_model = Some("gpt-large".into());
        saved.groups[0].default_effort = Some("high".into());

        let encoded = serde_json::to_string(&saved).expect("serialize");
        let decoded: State = serde_json::from_str(&encoded).expect("deserialize");
        assert_eq!(decoded.groups[0].default_agent, Some(Agent::Codex));
        assert_eq!(
            decoded.groups[0].default_model.as_deref(),
            Some("gpt-large")
        );
        assert_eq!(decoded.groups[0].default_effort.as_deref(), Some("high"));

        let plan = restore_plan(decoded, |_, _| true);
        assert_eq!(ids(&plan.state.tabs), ["a", "b"]);
        assert!(plan.state.tabs[1].sleeping);
        assert_eq!(plan.state.active_tab.as_deref(), Some("a"));
        assert_eq!(plan.starts.len(), 1);
        assert_eq!(plan.starts[0].tab, "a");
    }

    #[test]
    fn update_settings_file_preserves_other_fields_and_clamps() {
        let dir = TempDir::new("update-settings");
        let file = dir.0.join("settings.json");
        let mut initial = Settings::default();
        initial.root = PathBuf::from(r"D:\custom-root");
        initial.flags.claude = vec!["--custom".into()];
        atomic_write(&file, &serde_json::to_vec_pretty(&initial).unwrap()).unwrap();

        let updated = update_settings_file(
            &file,
            100,
            40,
            150,
            5,
            vec![
                Snippet {
                    label: " /plan ".into(),
                    command: " /plan ".into(),
                },
                Snippet {
                    label: "   ".into(),
                    command: "/empty".into(),
                },
            ],
        )
        .unwrap();

        assert_eq!(updated.root, PathBuf::from(r"D:\custom-root"));
        assert_eq!(updated.flags.claude, vec!["--custom"]);
        assert_eq!(updated.scrollback, 500);
        assert_eq!(updated.font_size, 28);
        assert_eq!(updated.low_quota, 100);
        assert_eq!(updated.clear_at, 10);
        assert_eq!(
            updated.snippets,
            vec![Snippet {
                label: "/plan".into(),
                command: "/plan".into()
            }]
        );

        let reloaded = load::<Settings>(&file).unwrap();
        assert_eq!(reloaded, updated);
    }
}
