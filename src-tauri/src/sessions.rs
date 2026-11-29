//! The open sessions: the state the app keeps for the page, the restore plan at
//! launch, starting a tab's session, and saving on the way out (design.md,
//! "Between the page and the backend" and "Restore runs one session at a
//! time").
//!
//! The page owns the rail (groups, order, titles, models). The app owns what
//! the page never sees: each tab's session id, whether it is restored, and the
//! process it runs. Every change to either is saved through one [`Saver`].

use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::ipc::{Channel, InvokeResponseBody};

use crate::agents::{self, AgentHomes, LaunchContext, Started};
use crate::procs::ProcessIdentity;
use crate::pty::{Exit, Size, TerminalEvent, Terminals};
use crate::state::{self, Agent, SessionStart, Settings, State, Tab};
use crate::status::Statuses;

/// The app's sessions. Clones share them.
#[derive(Clone)]
pub struct Sessions(Arc<Shared>);

struct Shared {
    inner: Mutex<Inner>,
    /// `None` without a data folder, so nothing is saved.
    saver: Option<state::Saver>,
    settings: Settings,
    hook: PathBuf,
    /// Holds the Claude settings files.
    data_dir: PathBuf,
    homes: Option<AgentHomes>,
    /// Report progress on stderr, for the tests that run the built app.
    report: bool,
}

struct Inner {
    state: State,
    page_settings: PageSettings,
    /// Why the saved state could not be read. Nothing is saved then, so the
    /// file is never written over.
    load_error: Option<String>,
    /// Set once the app is closing: the exits that follow change nothing.
    closing: bool,
    /// Each tab's latest start, so an earlier program's exit is ignored.
    starts: HashMap<String, StartRecord>,
    next_start: u64,
}

struct StartRecord {
    number: u64,
    /// Milliseconds since 1970 (UTC), for finding a Codex session by time.
    at: u64,
    exited: bool,
}

/// The reply to `app_load`.
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Loaded {
    pub state: State,
    /// The tabs whose sessions to start, in this order.
    pub starts: Vec<String>,
    pub settings: PageSettings,
}

/// The settings the page uses.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSettings {
    pub scrollback: u32,
    #[serde(default = "default_font_size")]
    pub font_size: u16,
    pub low_quota: u8,
    pub clear_at: u8,
    #[serde(default)]
    pub snippets: Vec<state::Snippet>,
}

fn default_font_size() -> u16 {
    14
}

impl Sessions {
    /// Reads the saved state. Run it after the boot sweep.
    pub fn load(report: bool) -> Sessions {
        let (state, load_error) = match state::state_file() {
            Some(file) => match state::load::<State>(&file) {
                Ok(state) => (state, None),
                Err(error) => (
                    State::default(),
                    Some(format!("{}: {error}", file.display())),
                ),
            },
            None => (State::default(), Some("APPDATA is not set".to_owned())),
        };
        let data_dir = state::data_dir().unwrap_or_else(std::env::temp_dir);
        let saver = match (&load_error, state::state_file()) {
            (None, Some(file)) => Some(state::Saver::new(file)),
            _ => None,
        };
        let hook = agents::hook_exe().unwrap_or_else(|| PathBuf::from(agents::HOOK_EXE));
        let settings = state::saved_settings();
        let page_settings = PageSettings {
            scrollback: settings.scrollback,
            font_size: settings.font_size,
            low_quota: settings.low_quota,
            clear_at: settings.clear_at,
            snippets: settings.snippets.clone(),
        };
        Sessions(Arc::new(Shared {
            inner: Mutex::new(Inner {
                state,
                page_settings,
                load_error,
                closing: false,
                starts: HashMap::new(),
                next_start: 0,
            }),
            saver,
            settings,
            hook,
            data_dir,
            homes: AgentHomes::of_user(),
            report,
        }))
    }

    /// The rail to show and the sessions to start: the restore plan of the
    /// state as it is now. At launch that is the saved state; after the page
    /// reloads it is the running one, and each session is started again.
    pub fn app_load(&self) -> Result<Loaded, String> {
        let mut inner = self.lock();
        if let Some(error) = &inner.load_error {
            return Err(format!("the saved tabs could not be read ({error})"));
        }
        let plan = state::restore_plan(inner.state.clone(), |tab, id| self.can_resume(tab, id));
        inner.state = plan.state.clone();
        self.save(&inner);
        let starts: Vec<String> = plan.starts.into_iter().map(|start| start.tab).collect();
        if self.0.report {
            eprintln!(
                "test: loaded {} [{}]",
                inner.state.tabs.len(),
                starts.join(",")
            );
        }
        Ok(Loaded {
            state: plan.state,
            starts,
            settings: inner.page_settings.clone(),
        })
    }

    /// Saves updated UI settings to `settings.json` and updates the cached copy.
    pub fn save_settings(&self, next: PageSettings) -> Result<PageSettings, String> {
        let file = state::settings_file().ok_or_else(|| "APPDATA is not set".to_owned())?;
        let saved = state::update_settings_file(
            &file,
            next.scrollback,
            next.font_size,
            next.low_quota,
            next.clear_at,
            next.snippets,
        )
        .map_err(|error| format!("{}: {error}", file.display()))?;
        let page = PageSettings {
            scrollback: saved.scrollback,
            font_size: saved.font_size,
            low_quota: saved.low_quota,
            clear_at: saved.clear_at,
            snippets: saved.snippets,
        };
        self.lock().page_settings = page.clone();
        Ok(page)
    }

    /// The page's rail changed.
    pub fn save_rail(&self, page: State) {
        let mut inner = self.lock();
        if inner.load_error.is_some() {
            return;
        }
        inner.state = inner.state.with_page_rail(page);
        self.save(&inner);
    }

    /// Whether the agent still has the conversation `id`. Only Claude Code has
    /// an id before it has a conversation; the others' ids come from their
    /// conversations.
    fn can_resume(&self, tab: &Tab, id: &str) -> bool {
        match tab.agent {
            Agent::Claude => self.0.homes.as_ref().is_some_and(|homes| {
                agents::claude_has_conversation(&homes.claude_projects, &tab.folder, id)
            }),
            _ => true,
        }
    }

    /// The command line for a start of `page_tab`'s session: the conversation
    /// `resume` if given, else the tab's saved one if the agent still has it,
    /// or a new one when `fresh`.
    fn prepare(
        &self,
        page_tab: Tab,
        fresh: bool,
        resume: Option<String>,
    ) -> Result<(Tab, Started), String> {
        let mut tab = page_tab;
        if let Some(kept) = self.lock().state.tabs.iter().find(|kept| kept.id == tab.id) {
            tab.session_id = kept.session_id.clone();
        }
        let session = match (fresh, resume, &tab.session_id) {
            (true, _, _) => SessionStart::Fresh,
            (false, Some(id), _) => SessionStart::Resume(id),
            (false, None, Some(id)) if self.can_resume(&tab, id) => {
                SessionStart::Resume(id.clone())
            }
            (false, None, _) => SessionStart::Fresh,
        };
        // Read at each start, so a project that gains or drops three.js changes
        // with its tab's next start.
        let three = agents::uses_three(&tab.folder);
        let claude_settings = crate::hooks::claude_settings_file(&self.0.data_dir, three);
        let context = LaunchContext {
            flags: &self.0.settings.flags,
            hook: &self.0.hook,
            claude_settings: &claude_settings,
        };
        let mut started =
            agents::launch(&tab, &session, &context).map_err(|error| error.to_string())?;
        if let Some(program) = self.0.settings.programs.of(tab.agent) {
            started.launch.program = program.to_owned();
        }
        Ok((tab, started))
    }

    /// A session is about to start in `tab`: it is saved as one to restore,
    /// with the session id it starts with. Returns the start's number.
    fn begin(&self, mut tab: Tab, session_id: Option<String>) -> u64 {
        let mut inner = self.lock();
        inner.next_start += 1;
        let number = inner.next_start;
        inner.starts.insert(
            tab.id.clone(),
            StartRecord {
                number,
                at: now_millis(),
                exited: false,
            },
        );
        tab.session_id = session_id;
        tab.record_start(None);
        match inner.state.tab_mut(&tab.id) {
            Some(kept) => *kept = tab,
            // A new tab whose rail has not been saved yet.
            None => inner.state.tabs.push(tab),
        }
        self.save(&inner);
        number
    }

    /// The program of start `number` is running as `process`.
    fn running(&self, tab: &str, number: u64, process: Option<ProcessIdentity>) {
        let mut inner = self.lock();
        if !inner
            .starts
            .get(tab)
            .is_some_and(|start| start.number == number && !start.exited)
        {
            return;
        }
        if let Some(kept) = inner.state.tab_mut(tab) {
            kept.process = process;
        }
        self.save(&inner);
        if self.0.report {
            eprintln!("test: started {tab}");
        }
    }

    /// The program of start `number` exited.
    fn exited(&self, tab: &str, number: u64, exit: Exit) {
        let mut inner = self.lock();
        if inner.closing {
            return;
        }
        match inner.starts.get_mut(tab) {
            Some(start) if start.number == number => start.exited = true,
            _ => return,
        }
        if let Some(kept) = inner.state.tab_mut(tab) {
            kept.record_exit(exit.class);
        }
        self.save(&inner);
        if self.0.report {
            eprintln!("test: exited {tab} {:?}", exit.class);
        }
    }

    /// The agent reported the conversation it is in now.
    pub fn reported(&self, tab: &str, session_id: &str) {
        let mut inner = self.lock();
        let Some(kept) = inner.state.tab_mut(tab) else {
            return;
        };
        if kept.session_id.as_deref() == Some(session_id) {
            return;
        }
        kept.session_id = Some(session_id.to_owned());
        self.save(&inner);
    }

    /// The tab's program went quiet for the first time without an id: looks
    /// for its conversation in the agent's own files, on a thread of its own.
    /// Antigravity reports nothing; for Codex this is the fallback.
    pub fn discover(&self, tab: &str) {
        let searched = self.lock().state.tabs.iter().any(|kept| {
            kept.id == tab
                && kept.session_id.is_none()
                && matches!(kept.agent, Agent::Codex | Agent::Antigravity)
        });
        if !searched {
            return;
        }
        let sessions = self.clone();
        let tab = tab.to_owned();
        std::thread::spawn(move || sessions.discover_now(&tab));
    }

    fn discover_now(&self, id: &str) {
        let Some(homes) = &self.0.homes else { return };
        let (agent, folder, started, claimed) = {
            let inner = self.lock();
            let Some(tab) = inner.state.tabs.iter().find(|tab| tab.id == id) else {
                return;
            };
            if tab.session_id.is_some() {
                return;
            }
            let claimed: Vec<String> = inner
                .state
                .tabs
                .iter()
                .filter(|other| other.id != id && other.agent == tab.agent)
                .filter_map(|other| other.session_id.clone())
                .collect();
            let started = inner.starts.get(id).map_or(0, |start| start.at);
            (tab.agent, tab.folder.clone(), started, claimed)
        };
        let claimed: Vec<&str> = claimed.iter().map(String::as_str).collect();
        let found = match agent {
            Agent::Codex => {
                agents::codex_session_for(&homes.codex_sessions, &folder, started, &claimed)
                    .map(|session| session.id)
            }
            Agent::Antigravity => {
                agents::antigravity_conversation(&homes.antigravity_last, &folder, &claimed)
            }
            Agent::Claude | Agent::Shell => None,
        };
        let Some(found) = found else { return };
        let mut inner = self.lock();
        if let Some(tab) = inner
            .state
            .tab_mut(id)
            .filter(|tab| tab.session_id.is_none())
        {
            tab.session_id = Some(found);
            self.save(&inner);
        }
    }

    /// Reads live model/context telemetry for `id` from its local transcript.
    pub fn read_telemetry(&self, id: &str) -> Option<crate::telemetry::TabTelemetry> {
        let homes = self.0.homes.as_ref()?;
        let tab = self
            .lock()
            .state
            .tabs
            .iter()
            .find(|tab| tab.id == id)?
            .clone();
        crate::telemetry::read_for_tab(homes, &tab)
    }

    /// Where `id`'s telemetry is read from, for the telemetry worker.
    pub fn telemetry_reading(&self, id: &str) -> Option<crate::telemetry_worker::Reading> {
        let homes = self.0.homes.as_ref()?;
        let tab = self
            .lock()
            .state
            .tabs
            .iter()
            .find(|tab| tab.id == id)?
            .clone();
        let file = crate::telemetry::transcript_file(homes, &tab)?;
        let read = {
            let file = file.clone();
            Box::new(move || crate::telemetry::read_file(&tab, &file))
        };
        Some(crate::telemetry_worker::Reading { file, read })
    }

    /// The app is closing. The state is written as it stands, every running
    /// session still marked to restore, before the programs are ended; the
    /// exits that follow are not recorded.
    pub fn close(&self) {
        let mut inner = self.lock();
        inner.closing = true;
        self.save(&inner);
        drop(inner);
        if let Some(saver) = &self.0.saver
            && let Err(error) = saver.flush()
        {
            eprintln!("could not save the tabs on closing: {error}");
        }
        if self.0.report {
            eprintln!("test: closed");
        }
    }

    fn save(&self, inner: &Inner) {
        if let Some(saver) = &self.0.saver
            && let Err(error) = saver.save(&inner.state)
        {
            eprintln!("could not save the tabs: {error}");
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        // A panic while holding it leaves plain data, still usable.
        self.0
            .inner
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| {
            u64::try_from(since.as_millis()).unwrap_or(u64::MAX)
        })
}

// ---------------------------------------------------------------- app commands

#[tauri::command]
pub fn app_load(sessions: tauri::State<'_, Sessions>) -> Result<Loaded, String> {
    sessions.app_load()
}

#[tauri::command]
pub fn state_save(sessions: tauri::State<'_, Sessions>, state: State) {
    sessions.save_rail(state);
}

#[tauri::command]
pub fn settings_save(
    sessions: tauri::State<'_, Sessions>,
    settings: PageSettings,
) -> Result<PageSettings, String> {
    sessions.save_settings(settings)
}

#[tauri::command(async)]
pub fn tab_telemetry(
    sessions: tauri::State<'_, Sessions>,
    tab: String,
) -> Option<crate::telemetry::TabTelemetry> {
    sessions.read_telemetry(&tab)
}

/// Starts or restarts a tab's session, ending what ran there before. Output
/// arrives on `output` as raw bytes, the exit on `events`, and the tab's
/// status is followed from here on. Off the main thread, as it starts a
/// program.
#[tauri::command(async)]
#[allow(clippy::too_many_arguments)] // A command's parameters are its message.
pub fn session_start(
    sessions: tauri::State<'_, Sessions>,
    terminals: tauri::State<'_, Terminals>,
    statuses: tauri::State<'_, Statuses>,
    tab: Tab,
    fresh: bool,
    resume: Option<String>,
    size: Size,
    output: Channel<InvokeResponseBody>,
    events: Channel<TerminalEvent>,
) -> Result<(), String> {
    let (tab, started) = sessions.prepare(tab, fresh, resume)?;
    let (id, agent) = (tab.id.clone(), tab.agent);
    let number = sessions.begin(tab, started.session_id.clone());
    let run = statuses.start(&id, agent);
    let (output_status, output_tab) = (statuses.inner().clone(), id.clone());
    let (exit_status, exit_sessions, exit_tab) = (
        statuses.inner().clone(),
        sessions.inner().clone(),
        id.clone(),
    );
    let process = terminals
        .start(
            &id,
            &started.launch,
            size,
            move |bytes| {
                output_status.output(&output_tab, run);
                let _ = output.send(InvokeResponseBody::Raw(bytes));
            },
            move |exit| {
                exit_status.exit(&exit_tab, run, exit);
                exit_sessions.exited(&exit_tab, number, exit);
                let _ = events.send(TerminalEvent::Exited(exit));
            },
        )
        .map_err(|error| {
            statuses.remove(&id);
            format!("could not start {}: {error}", started.launch.program)
        })?;
    sessions.running(&id, number, process);
    Ok(())
}
