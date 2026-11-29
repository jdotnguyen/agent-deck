//! The tab status machine: what each tab's program is doing, so the rail can
//! show which sessions need the user.
//!
//! Claude Code reports its own status through its hooks (see [`crate::hooks`]).
//! The other programs' status comes from their output, plus Codex's
//! turn-complete notice. Once a program has exited, nothing changes its tab's
//! status until the session is started again.
//!
//! [`Tracker`] is the machine and takes the time as an argument. [`Statuses`] is
//! the app's one, fed by the terminals, the status pipe and a ticking thread.

use std::collections::HashMap;
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;

use crate::hooks::HookEvent;
use crate::pty::Exit;
use crate::state::{Agent, ExitClass};

/// Output with no longer pause than this is one steady run. Long enough for a
/// program that only redraws a seconds counter.
const STEADY_GAP: Duration = Duration::from_millis(1500);

/// A steady run this long means a finished program is at work again. Shorter
/// bursts, such as a redraw after a resize, do not.
const STEADY: Duration = Duration::from_secs(1);

/// A running program that has printed nothing for this long has finished.
const QUIET: Duration = Duration::from_secs(5);

/// How often [`QUIET`] is checked, while some tab can go quiet.
const TICK: Duration = Duration::from_millis(250);

/// The longest the ticker sleeps while no tab can go quiet, in case a wake-up
/// were ever missed.
const ASLEEP_AT_MOST: Duration = Duration::from_secs(5);

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase", tag = "kind")]
pub enum Status {
    /// The session was started and its program has not said anything yet.
    Starting,
    Running,
    /// Waiting for the user to answer.
    Waiting,
    /// Its turn is over.
    Finished,
    /// The program exited with code 0.
    Ended,
    /// The program exited with another code.
    Failed {
        code: u32,
    },
}

/// What the frontend hears when a tab's status, mark or session id changes.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Update {
    pub tab: String,
    pub status: Status,
    /// It came to need the user while they were not looking at it.
    pub marked: bool,
    /// The agent's latest id for the conversation, if it has reported one.
    pub session_id: Option<String>,
    /// Flash the taskbar button.
    #[serde(skip)]
    pub flash: bool,
}

struct TabStatus {
    agent: Agent,
    /// Tells this start of the session from earlier ones.
    run: u64,
    status: Status,
    marked: bool,
    session_id: Option<String>,
    /// While waiting: the subagent that asked, or `None` for the main agent.
    asker: Option<String>,
    /// The first and latest output of the current steady run.
    steady: Option<(Instant, Instant)>,
}

impl TabStatus {
    fn has_exited(&self) -> bool {
        matches!(self.status, Status::Ended | Status::Failed { .. })
    }

    /// Running on a steady run of output, which ends when the output stops.
    /// Claude Code's tabs have no steady run: their hooks say when they finish.
    fn may_go_quiet(&self) -> bool {
        self.status == Status::Running && self.steady.is_some()
    }

    /// Whether the event is from the kind of agent the tab runs.
    fn reports(&self, event: &HookEvent) -> bool {
        matches!(
            (self.agent, event.agent.as_str()),
            (Agent::Claude, "claude") | (Agent::Codex, "codex")
        )
    }

    /// The status an event leads to, if it says anything about it.
    fn after(&mut self, event: &HookEvent) -> Option<Status> {
        match self.agent {
            Agent::Claude => self.after_claude(event),
            Agent::Codex if event.event == "agent-turn-complete" => {
                // What it still draws is not new work unless it keeps going.
                self.steady = None;
                Some(Status::Finished)
            }
            _ => None,
        }
    }

    fn after_claude(&mut self, event: &HookEvent) -> Option<Status> {
        let detail = event.detail.as_deref();
        match event.event.as_str() {
            // At its prompt. Compacting starts a session in the middle of a turn.
            "SessionStart" => (detail != Some("compact")).then_some(Status::Finished),
            "UserPromptSubmit" => Some(Status::Running),
            // `PreToolUse` is hooked only for the tools that ask a question.
            "PermissionRequest" | "PreToolUse" => {
                self.asker = event.agent_id.clone();
                Some(Status::Waiting)
            }
            "Notification" => match detail? {
                "permission_prompt"
                | "elicitation_dialog"
                | "elicitation_url_dialog"
                | "agent_needs_input" => Some(self.wait(event)),
                // Sent a minute after a turn ends. It is news only if the turn
                // ended with no `Stop`, as an interrupted one does.
                "idle_prompt" if self.status != Status::Finished => Some(self.wait(event)),
                _ => None,
            },
            "PostToolUse" | "PostToolUseFailure" => {
                let on = if self.status == Status::Waiting {
                    // The one who asked has had its answer. Another subagent
                    // working on does not answer it.
                    self.asker == event.agent_id
                } else {
                    // A subagent working on after the turn ended changes nothing.
                    event.agent_id.is_none()
                };
                on.then_some(Status::Running)
            }
            "Stop" | "StopFailure" => Some(Status::Finished),
            _ => None,
        }
    }

    fn wait(&mut self, event: &HookEvent) -> Status {
        if self.status != Status::Waiting {
            self.asker = event.agent_id.clone();
        }
        Status::Waiting
    }
}

/// The status of every tab with a session.
pub struct Tracker {
    tabs: HashMap<String, TabStatus>,
    runs: u64,
    /// The tab the window shows.
    open: Option<String>,
    /// Whether the app's window has the focus.
    focused: bool,
}

impl Default for Tracker {
    fn default() -> Tracker {
        // The window starts focused, and reports only changes.
        Tracker {
            tabs: HashMap::new(),
            runs: 0,
            open: None,
            focused: true,
        }
    }
}

impl Tracker {
    /// A session starts in `tab`, perhaps again. Returns the number its output
    /// and exit are reported with, so that an earlier program's are ignored.
    pub fn start(&mut self, tab: &str, agent: Agent) -> (u64, Update) {
        self.runs += 1;
        let state = TabStatus {
            agent,
            run: self.runs,
            status: Status::Starting,
            marked: false,
            session_id: None,
            asker: None,
            steady: None,
        };
        let update = report(tab, &state, false);
        self.tabs.insert(tab.to_owned(), state);
        (self.runs, update)
    }

    /// The tab was closed, or its program could not be started.
    pub fn remove(&mut self, tab: &str) {
        self.tabs.remove(tab);
    }

    /// The program printed something.
    pub fn output(&mut self, tab: &str, run: u64, now: Instant) -> Option<Update> {
        let state = self.tabs.get_mut(tab).filter(|state| state.run == run)?;
        // Claude Code says what it is doing; its screen is not read for it.
        if state.agent == Agent::Claude || state.has_exited() {
            return None;
        }
        let first = match state.steady {
            Some((first, latest)) if now.duration_since(latest) <= STEADY_GAP => first,
            _ => now,
        };
        state.steady = Some((first, now));
        let working = state.status == Status::Starting || now.duration_since(first) >= STEADY;
        if working {
            self.set(tab, Status::Running)
        } else {
            None
        }
    }

    /// Finishes the running tabs whose output has stopped.
    pub fn tick(&mut self, now: Instant) -> Vec<Update> {
        let quiet: Vec<String> = self
            .tabs
            .iter()
            .filter(|(_, state)| state.may_go_quiet())
            .filter(|(_, state)| {
                state
                    .steady
                    .is_some_and(|(_, latest)| now.duration_since(latest) >= QUIET)
            })
            .map(|(tab, _)| tab.clone())
            .collect();
        quiet
            .iter()
            .filter_map(|tab| self.set(tab, Status::Finished))
            .collect()
    }

    /// Whether [`Tracker::tick`] could finish any tab, now or later without
    /// another change. Until then there is nothing to check.
    pub fn can_go_quiet(&self) -> bool {
        self.tabs.values().any(TabStatus::may_go_quiet)
    }

    /// An event from the status pipe.
    pub fn hook(&mut self, event: &HookEvent) -> Option<Update> {
        let state = self
            .tabs
            .get_mut(&event.tab)
            .filter(|state| !state.has_exited() && state.reports(event))?;
        // `SessionEnd` names the session being left, as `/clear` does.
        let new_id = event.event != "SessionEnd"
            && event.session_id.is_some()
            && event.session_id != state.session_id;
        if new_id {
            state.session_id = event.session_id.clone();
        }
        let next = state.after(event);
        let changed = next.and_then(|status| self.set(&event.tab, status));
        changed.or_else(|| {
            new_id.then(|| {
                self.tabs
                    .get(&event.tab)
                    .map(|state| report(&event.tab, state, false))
            })?
        })
    }

    /// The program exited. A stop by the app says nothing: the tab is being
    /// closed or started again, or the app is closing.
    pub fn exit(&mut self, tab: &str, run: u64, exit: Exit) -> Option<Update> {
        self.tabs
            .get(tab)
            .filter(|state| state.run == run && !state.has_exited())?;
        let status = match exit.class {
            ExitClass::StoppedByApp => return None,
            ExitClass::EndedByUser => Status::Ended,
            ExitClass::Failed => Status::Failed { code: exit.code },
        };
        self.set(tab, status)
    }

    /// The window now shows `tab`.
    pub fn open(&mut self, tab: Option<&str>) -> Option<Update> {
        self.open = tab.map(str::to_owned);
        self.seen()
    }

    /// The app's window gained or lost the focus.
    pub fn focus(&mut self, focused: bool) -> Option<Update> {
        self.focused = focused;
        self.seen()
    }

    /// The user is looking at the open tab: its mark goes.
    fn seen(&mut self) -> Option<Update> {
        if !self.focused {
            return None;
        }
        let tab = self.open.as_deref()?;
        let state = self.tabs.get_mut(tab).filter(|state| state.marked)?;
        state.marked = false;
        Some(report(tab, state, false))
    }

    fn set(&mut self, tab: &str, status: Status) -> Option<Update> {
        // Seen only if it is the open tab of the window the user is in.
        let watched = self.focused && self.open.as_deref() == Some(tab);
        let focused = self.focused;
        let state = self
            .tabs
            .get_mut(tab)
            .filter(|state| state.status != status)?;
        state.status = status;
        let calls = matches!(status, Status::Waiting | Status::Finished) && !watched;
        state.marked |= calls;
        Some(report(tab, state, calls && !focused))
    }
}

fn report(tab: &str, state: &TabStatus, flash: bool) -> Update {
    Update {
        tab: tab.to_owned(),
        status: state.status,
        marked: state.marked,
        session_id: state.session_id.clone(),
        flash,
    }
}

// ---------------------------------------------------------------- the app's own

/// The app's tracker and where its updates go. Clones share both.
#[derive(Clone)]
pub struct Statuses(Arc<Inner>);

struct Inner {
    shared: Mutex<Shared>,
    /// Wakes the ticker when a tab may go quiet.
    wake: Condvar,
}

struct Shared {
    tracker: Tracker,
    send: Box<dyn FnMut(Update) + Send>,
}

impl Statuses {
    /// `send` gets each update, in order. It must not call back into this.
    pub fn new(send: impl FnMut(Update) + Send + 'static) -> Statuses {
        let shared = Shared {
            tracker: Tracker::default(),
            send: Box::new(send),
        };
        Statuses(Arc::new(Inner {
            shared: Mutex::new(shared),
            wake: Condvar::new(),
        }))
    }

    /// Checks for programs gone quiet, for as long as the app runs. While no
    /// tab can go quiet it sleeps, until a change wakes it.
    pub fn start_ticking(&self) {
        let statuses = self.clone();
        std::thread::spawn(move || {
            loop {
                {
                    let Ok(shared) = statuses.0.shared.lock() else {
                        return;
                    };
                    // The condition is checked under the lock that every
                    // change holds, so no wake-up falls between.
                    let waited =
                        statuses
                            .0
                            .wake
                            .wait_timeout_while(shared, ASLEEP_AT_MOST, |shared| {
                                !shared.tracker.can_go_quiet()
                            });
                    if waited.is_err() {
                        return;
                    }
                }
                std::thread::sleep(TICK);
                statuses.change(|tracker| tracker.tick(Instant::now()));
            }
        });
    }

    /// See [`Tracker::start`].
    pub fn start(&self, tab: &str, agent: Agent) -> u64 {
        let mut run = 0;
        self.change(|tracker| {
            let (started, update) = tracker.start(tab, agent);
            run = started;
            Some(update)
        });
        run
    }

    pub fn remove(&self, tab: &str) {
        self.change(|tracker| {
            tracker.remove(tab);
            None
        });
    }

    pub fn output(&self, tab: &str, run: u64) {
        self.change(|tracker| tracker.output(tab, run, Instant::now()));
    }

    pub fn exit(&self, tab: &str, run: u64, exit: Exit) {
        self.change(|tracker| tracker.exit(tab, run, exit));
    }

    pub fn hook(&self, event: &HookEvent) {
        self.change(|tracker| tracker.hook(event));
    }

    pub fn open(&self, tab: Option<&str>) {
        self.change(|tracker| tracker.open(tab));
    }

    pub fn focus(&self, focused: bool) {
        self.change(|tracker| tracker.focus(focused));
    }

    fn change<I: IntoIterator<Item = Update>>(&self, work: impl FnOnce(&mut Tracker) -> I) {
        let Ok(mut shared) = self.0.shared.lock() else {
            return;
        };
        for update in work(&mut shared.tracker) {
            (shared.send)(update);
        }
        if shared.tracker.can_go_quiet() {
            self.0.wake.notify_one();
        }
    }
}

/// The frontend shows `tab`, or no tab.
#[tauri::command]
pub fn tab_opened(statuses: tauri::State<'_, Statuses>, tab: Option<String>) {
    statuses.open(tab.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    const CLAUDE: &str = "claude-tab";
    const CODEX: &str = "codex-tab";
    const OTHER: &str = "other-tab";

    /// A tracker whose window is focused and shows another tab, and a clock.
    struct Case {
        tracker: Tracker,
        start: Instant,
    }

    impl Case {
        fn new() -> Case {
            let mut tracker = Tracker::default();
            tracker.open(Some(OTHER));
            Case {
                tracker,
                start: Instant::now(),
            }
        }

        fn at(&self, millis: u64) -> Instant {
            self.start + Duration::from_millis(millis)
        }

        fn status(&self, tab: &str) -> Status {
            self.tracker.tabs[tab].status
        }

        fn marked(&self, tab: &str) -> bool {
            self.tracker.tabs[tab].marked
        }

        fn claude(&mut self, event: &str, detail: Option<&str>) -> Option<Update> {
            self.claude_from(None, event, detail)
        }

        fn claude_from(
            &mut self,
            subagent: Option<&str>,
            event: &str,
            detail: Option<&str>,
        ) -> Option<Update> {
            self.tracker.hook(&HookEvent {
                tab: CLAUDE.into(),
                agent: "claude".into(),
                event: event.into(),
                session_id: Some("s1".into()),
                detail: detail.map(str::to_owned),
                agent_id: subagent.map(str::to_owned),
            })
        }

        fn codex_notice(&mut self) -> Option<Update> {
            self.tracker.hook(&HookEvent {
                tab: CODEX.into(),
                agent: "codex".into(),
                event: "agent-turn-complete".into(),
                session_id: Some("c1".into()),
                ..HookEvent::default()
            })
        }

        /// A Claude Code tab at its prompt.
        fn ready_claude(&mut self) -> u64 {
            let (run, _) = self.tracker.start(CLAUDE, Agent::Claude);
            self.claude("SessionStart", Some("startup"));
            run
        }

        /// Output every 100 ms from `from` to `to`.
        fn prints(&mut self, tab: &str, run: u64, from: u64, to: u64) -> Vec<Update> {
            (from..=to)
                .step_by(100)
                .filter_map(|millis| {
                    let now = self.at(millis);
                    self.tracker.output(tab, run, now)
                })
                .collect()
        }

        fn tick(&mut self, millis: u64) -> Vec<Update> {
            let now = self.at(millis);
            self.tracker.tick(now)
        }
    }

    fn exit(code: u32, stopping: bool) -> Exit {
        Exit {
            code,
            class: crate::state::classify_exit(stopping, code),
        }
    }

    // One test for each scenario in specs/agent-status.

    #[test]
    fn agent_at_work_shows_running() {
        let mut case = Case::new();
        let run = case.ready_claude();
        assert_eq!(case.status(CLAUDE), Status::Finished);
        case.claude("UserPromptSubmit", None);
        case.prints(CLAUDE, run, 0, 20_000);
        assert_eq!(case.status(CLAUDE), Status::Running);
        // Claude Code's quiet stretches are not the end of its turn.
        assert!(case.tick(60_000).is_empty());
        assert_eq!(case.status(CLAUDE), Status::Running);

        let (run, started) = case.tracker.start(CODEX, Agent::Codex);
        assert_eq!(started.status, Status::Starting);
        case.prints(CODEX, run, 0, 3000);
        assert_eq!(case.status(CODEX), Status::Running);
    }

    /// The tab shows waiting as soon as the event arrives; the group's mark is
    /// the rail's sum of its tabs (task 7.1).
    #[test]
    fn a_permission_prompt_shows_waiting_at_once() {
        let mut case = Case::new();
        case.ready_claude();
        case.claude("UserPromptSubmit", None);
        let update = case
            .claude("PermissionRequest", Some("Bash"))
            .expect("an update");
        assert_eq!(update.status, Status::Waiting);
        assert!(update.marked);
        // The notification that follows seconds later changes nothing.
        assert_eq!(case.claude("Notification", Some("permission_prompt")), None);
        // Allowed: the tool runs, and Claude works on.
        case.claude("PostToolUse", Some("Bash"));
        assert_eq!(case.status(CLAUDE), Status::Running);
        case.claude("Stop", None);
        assert_eq!(case.status(CLAUDE), Status::Finished);
    }

    #[test]
    fn only_a_running_tab_with_steady_output_can_go_quiet() {
        let mut case = Case::new();
        assert!(!case.tracker.can_go_quiet(), "no tabs");
        let claude = case.ready_claude();
        case.claude("UserPromptSubmit", None);
        case.prints(CLAUDE, claude, 0, 3000);
        assert!(
            !case.tracker.can_go_quiet(),
            "a running Claude Code tab has hooks"
        );

        let (codex, _) = case.tracker.start(CODEX, Agent::Codex);
        assert!(!case.tracker.can_go_quiet(), "a Codex tab still starting");
        case.prints(CODEX, codex, 0, 3000);
        assert!(case.tracker.can_go_quiet(), "a running Codex tab");
        case.codex_notice();
        assert!(
            !case.tracker.can_go_quiet(),
            "Codex has said its turn is over"
        );
    }

    /// The ticker sleeps with no tab that can go quiet, and a tab that then
    /// goes Running and quiet still finishes on time.
    #[test]
    fn a_sleeping_ticker_wakes_for_a_tab_that_goes_quiet() {
        let (sender, updates) = std::sync::mpsc::channel();
        let statuses = Statuses::new(move |update| {
            let _ = sender.send(update);
        });
        statuses.start_ticking();
        // Asleep by now: nothing can go quiet.
        std::thread::sleep(Duration::from_millis(300));

        let run = statuses.start(CODEX, Agent::Codex);
        statuses.output(CODEX, run);
        let printed = Instant::now();
        let mut finished = None;
        while let Ok(update) = updates.recv_timeout(Duration::from_secs(10)) {
            if update.status == Status::Finished {
                finished = Some(printed.elapsed());
                break;
            }
        }
        let finished = finished.expect("finished once quiet");
        assert!(finished >= QUIET, "finished after {finished:?}");
        assert!(finished < QUIET + 2 * TICK, "finished after {finished:?}");
    }

    #[test]
    fn codex_going_quiet_shows_finished() {
        let mut case = Case::new();
        let (run, _) = case.tracker.start(CODEX, Agent::Codex);
        case.prints(CODEX, run, 0, 3000);
        assert!(case.tick(7999).is_empty());
        assert_eq!(case.status(CODEX), Status::Running);
        let updates = case.tick(8000);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].status, Status::Finished);
        assert!(case.tick(9000).is_empty());
    }

    #[test]
    fn finishing_in_the_background_marks_and_flashes_until_opened() {
        let mut case = Case::new();
        case.ready_claude();
        case.tracker.open(Some(CLAUDE));
        case.tracker.open(Some(OTHER));
        case.claude("UserPromptSubmit", None);
        // The user goes to another program.
        assert_eq!(case.tracker.focus(false), None);
        let update = case.claude("Stop", None).expect("an update");
        assert!(update.marked && update.flash, "{update:?}");
        // Coming back to another tab leaves the mark.
        assert_eq!(case.tracker.focus(true), None);
        assert!(case.marked(CLAUDE));
        let opened = case.tracker.open(Some(CLAUDE)).expect("the mark goes");
        assert!(!opened.marked && !opened.flash);
        assert_eq!(opened.status, Status::Finished);
    }

    #[test]
    fn a_failed_tab_shows_its_code_until_started_again() {
        let mut case = Case::new();
        let (run, _) = case.tracker.start(CODEX, Agent::Codex);
        case.prints(CODEX, run, 0, 200);
        let update = case
            .tracker
            .exit(CODEX, run, exit(1, false))
            .expect("an update");
        assert_eq!(update.status, Status::Failed { code: 1 });
        // Nothing later changes it.
        assert!(case.prints(CODEX, run, 300, 3000).is_empty());
        assert_eq!(case.codex_notice(), None);
        assert!(case.tick(20_000).is_empty());
        assert_eq!(case.tracker.exit(CODEX, run, exit(0, false)), None);
        assert_eq!(case.status(CODEX), Status::Failed { code: 1 });
        let (_, again) = case.tracker.start(CODEX, Agent::Codex);
        assert_eq!(again.status, Status::Starting);
    }

    // The rules behind them.

    #[test]
    fn ended_is_final_too() {
        let mut case = Case::new();
        let run = case.ready_claude();
        case.tracker.exit(CLAUDE, run, exit(0, false));
        assert_eq!(case.status(CLAUDE), Status::Ended);
        assert_eq!(case.claude("UserPromptSubmit", None), None);
        assert_eq!(case.status(CLAUDE), Status::Ended);
    }

    #[test]
    fn an_earlier_programs_output_and_exit_are_ignored() {
        let mut case = Case::new();
        let (old, _) = case.tracker.start(CODEX, Agent::Codex);
        let (new, _) = case.tracker.start(CODEX, Agent::Codex);
        assert!(case.prints(CODEX, old, 0, 3000).is_empty());
        assert_eq!(case.tracker.exit(CODEX, old, exit(1, false)), None);
        assert_eq!(case.status(CODEX), Status::Starting);
        // Nor does a stop by the app say anything.
        assert_eq!(case.tracker.exit(CODEX, new, exit(1, true)), None);
        assert_eq!(case.status(CODEX), Status::Starting);
        case.tracker.remove(CODEX);
        assert!(case.prints(CODEX, new, 0, 100).is_empty());
        assert_eq!(case.codex_notice(), None);
    }

    #[test]
    fn a_short_burst_after_finishing_is_not_new_work() {
        let mut case = Case::new();
        let (run, _) = case.tracker.start(CODEX, Agent::Codex);
        case.prints(CODEX, run, 0, 2000);
        case.tick(7000);
        assert_eq!(case.status(CODEX), Status::Finished);
        // A redraw, and later another: neither lasts a second.
        assert!(case.prints(CODEX, run, 10_000, 10_900).is_empty());
        assert!(case.prints(CODEX, run, 12_500, 13_400).is_empty());
        // A second of steady output is.
        let updates = case.prints(CODEX, run, 20_000, 21_000);
        assert_eq!(updates.len(), 1);
        assert_eq!(updates[0].status, Status::Running);
    }

    #[test]
    fn a_seconds_counter_counts_as_steady_output() {
        let mut case = Case::new();
        let (run, _) = case.tracker.start(CODEX, Agent::Codex);
        case.prints(CODEX, run, 0, 0);
        case.tick(5000);
        let now = case.at(10_000);
        assert_eq!(case.tracker.output(CODEX, run, now), None);
        let now = case.at(11_200);
        let update = case.tracker.output(CODEX, run, now).expect("at work");
        assert_eq!(update.status, Status::Running);
    }

    #[test]
    fn codex_notice_finishes_the_turn_at_once() {
        let mut case = Case::new();
        let (run, _) = case.tracker.start(CODEX, Agent::Codex);
        case.prints(CODEX, run, 0, 3000);
        let update = case.codex_notice().expect("an update");
        assert_eq!(update.status, Status::Finished);
        assert_eq!(update.session_id.as_deref(), Some("c1"));
        // The rest of the screen being drawn.
        assert!(case.prints(CODEX, run, 3100, 3600).is_empty());
        assert!(case.tick(20_000).is_empty());
        assert_eq!(case.status(CODEX), Status::Finished);
    }

    #[test]
    fn programs_without_events_finish_by_going_quiet() {
        for agent in [Agent::Antigravity, Agent::Shell] {
            let mut case = Case::new();
            let (run, _) = case.tracker.start("t", agent);
            case.prints("t", run, 0, 0);
            assert_eq!(case.status("t"), Status::Running, "{agent:?}");
            case.tick(5000);
            assert_eq!(case.status("t"), Status::Finished, "{agent:?}");
        }
    }

    #[test]
    fn claude_questions_wait_and_their_answers_resume() {
        let mut case = Case::new();
        case.ready_claude();
        for tool in ["AskUserQuestion", "ExitPlanMode"] {
            case.claude("UserPromptSubmit", None);
            case.claude("PreToolUse", Some(tool));
            assert_eq!(case.status(CLAUDE), Status::Waiting, "{tool}");
            case.claude("PostToolUse", Some(tool));
            assert_eq!(case.status(CLAUDE), Status::Running, "{tool}");
        }
        case.claude("Notification", Some("elicitation_dialog"));
        assert_eq!(case.status(CLAUDE), Status::Waiting);
        case.claude("PostToolUseFailure", Some("mcp__x__y"));
        assert_eq!(case.status(CLAUDE), Status::Running);
        assert_eq!(case.claude("Notification", Some("auth_success")), None);
    }

    #[test]
    fn only_the_subagent_that_asked_ends_the_wait() {
        let mut case = Case::new();
        case.ready_claude();
        case.claude("UserPromptSubmit", None);
        case.claude_from(Some("a1"), "PermissionRequest", Some("Bash"));
        case.claude("Notification", Some("permission_prompt"));
        case.claude_from(Some("a2"), "PostToolUse", Some("Read"));
        case.claude("PostToolUse", Some("Task"));
        assert_eq!(case.status(CLAUDE), Status::Waiting);
        case.claude_from(Some("a1"), "PostToolUse", Some("Bash"));
        assert_eq!(case.status(CLAUDE), Status::Running);
        // After the turn, a subagent still working changes nothing, while the
        // main agent taking up again does.
        case.claude("Stop", None);
        assert_eq!(
            case.claude_from(Some("a2"), "PostToolUse", Some("Read")),
            None
        );
        case.claude("PostToolUse", Some("Read"));
        assert_eq!(case.status(CLAUDE), Status::Running);
    }

    #[test]
    fn an_idle_reminder_matters_only_if_the_turn_never_stopped() {
        let mut case = Case::new();
        case.ready_claude();
        assert_eq!(case.claude("Notification", Some("idle_prompt")), None);
        assert_eq!(case.status(CLAUDE), Status::Finished);
        // Interrupted, so no `Stop` came.
        case.claude("UserPromptSubmit", None);
        case.claude("Notification", Some("idle_prompt"));
        assert_eq!(case.status(CLAUDE), Status::Waiting);
        // A turn that fails is over too.
        case.claude("UserPromptSubmit", None);
        case.claude("StopFailure", None);
        assert_eq!(case.status(CLAUDE), Status::Finished);
    }

    #[test]
    fn the_session_id_follows_claude_through_clear_and_compact() {
        let mut case = Case::new();
        case.ready_claude();
        case.claude("UserPromptSubmit", None);
        let event = |event: &str, id: &str, detail: &str| HookEvent {
            tab: CLAUDE.into(),
            agent: "claude".into(),
            event: event.into(),
            session_id: Some(id.into()),
            detail: Some(detail.into()),
            agent_id: None,
        };
        // Compacting in the middle of a turn: still running, under a new id.
        let update = case
            .tracker
            .hook(&event("SessionStart", "s2", "compact"))
            .expect("new id");
        assert_eq!(
            (update.status, update.session_id.as_deref()),
            (Status::Running, Some("s2"))
        );
        case.claude("Stop", None);
        // `/clear` leaves one session and starts the next.
        case.tracker.hook(&event("SessionStart", "s3", "clear"));
        assert_eq!(case.tracker.hook(&event("SessionEnd", "s1", "clear")), None);
        assert_eq!(case.tracker.tabs[CLAUDE].session_id.as_deref(), Some("s3"));
    }

    #[test]
    fn the_open_tab_is_marked_only_while_the_window_is_away() {
        let mut case = Case::new();
        case.ready_claude();
        case.tracker.open(Some(CLAUDE));
        case.claude("UserPromptSubmit", None);
        let update = case.claude("Stop", None).expect("an update");
        assert!(!update.marked && !update.flash);
        case.claude("UserPromptSubmit", None);
        case.tracker.focus(false);
        let update = case.claude("Stop", None).expect("an update");
        assert!(update.marked && update.flash);
        let back = case.tracker.focus(true).expect("the mark goes");
        assert!(!back.marked);
        // A hidden tab in a focused window is marked, with no flash.
        case.tracker.open(Some(OTHER));
        case.claude("UserPromptSubmit", None);
        let update = case.claude("Stop", None).expect("an update");
        assert!(update.marked && !update.flash);
        // The mark stays while the agent goes on working.
        case.claude("UserPromptSubmit", None);
        assert!(case.marked(CLAUDE));
    }

    #[test]
    fn events_for_the_wrong_agent_or_an_unknown_tab_change_nothing() {
        let mut case = Case::new();
        case.tracker.start(CODEX, Agent::Codex);
        let stray = HookEvent {
            tab: CODEX.into(),
            agent: "claude".into(),
            event: "Stop".into(),
            session_id: Some("s9".into()),
            ..HookEvent::default()
        };
        assert_eq!(case.tracker.hook(&stray), None);
        assert_eq!(case.status(CODEX), Status::Starting);
        assert_eq!(case.claude("Stop", None), None);
    }

    #[test]
    fn the_shared_tracker_sends_updates_in_order() {
        let (sender, updates) = std::sync::mpsc::channel();
        let statuses = Statuses::new(move |update: Update| sender.send(update).unwrap());
        let run = statuses.start("t", Agent::Shell);
        statuses.start_ticking();
        statuses.output("t", run);
        let patience = Duration::from_secs(20);
        let seen: Vec<Status> = (0..3)
            .map(|_| updates.recv_timeout(patience).expect("update").status)
            .collect();
        assert_eq!(seen, [Status::Starting, Status::Running, Status::Finished]);
    }

    #[test]
    fn updates_reach_the_frontend_in_its_own_shape() {
        let update = Update {
            tab: "t".into(),
            status: Status::Failed { code: 3 },
            marked: true,
            session_id: None,
            flash: true,
        };
        assert_eq!(
            serde_json::to_value(&update).unwrap(),
            serde_json::json!({
                "tab": "t", "status": { "kind": "failed", "code": 3 }, "marked": true,
                "sessionId": null
            })
        );
    }
}
