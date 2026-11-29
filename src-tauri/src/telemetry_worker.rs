//! Keeps each tab's HUD telemetry current: one thread reads the transcripts,
//! so a tab never has two reads at once and its readings arrive in order.
//!
//! A tab is read when it is touched: its turn ended, a tool call finished, or
//! it is Running and the periodic check came round. A transcript whose length
//! and modified time are those of the last reading is not read again.

use std::collections::{BTreeSet, HashMap};
use std::path::PathBuf;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};
use std::time::{Duration, Instant, SystemTime};

use crate::telemetry::TabTelemetry;

/// The least time between two reads of one tab. Touches within it are held
/// until it has passed, not dropped, so the last state is always read.
const THROTTLE: Duration = Duration::from_secs(3);

/// How often Running tabs are checked, for agents that report no tool calls.
const POLL: Duration = Duration::from_secs(10);

/// Where a tab's telemetry is read from: its transcript, and how to read it.
pub struct Reading {
    pub file: PathBuf,
    pub read: Box<dyn FnOnce() -> Option<TabTelemetry> + Send>,
}

type Locate = dyn Fn(&str) -> Option<Reading> + Send + Sync;
type Emit = dyn Fn(TabTelemetry) + Send + Sync;

/// What the transcript was at the last reading.
#[derive(Clone, PartialEq, Eq)]
struct Stamp {
    file: PathBuf,
    len: u64,
    modified: Option<SystemTime>,
}

impl Stamp {
    fn of(file: PathBuf) -> Option<Stamp> {
        let metadata = std::fs::metadata(&file).ok()?;
        Some(Stamp {
            len: metadata.len(),
            modified: metadata.modified().ok(),
            file,
        })
    }
}

#[derive(Default)]
struct Work {
    /// Tabs to read, as soon as their throttle allows.
    dirty: BTreeSet<String>,
    /// Tabs whose turn is running: checked every [`POLL`].
    running: BTreeSet<String>,
    last_read: HashMap<String, Instant>,
    seen: HashMap<String, Stamp>,
    next_poll: Option<Instant>,
}

struct Inner {
    work: Mutex<Work>,
    wake: Condvar,
    locate: Box<Locate>,
    emit: Box<Emit>,
    throttle: Duration,
    poll: Duration,
}

/// The telemetry reader. Clones share it.
#[derive(Clone)]
pub struct TelemetryWorker(Arc<Inner>);

impl TelemetryWorker {
    /// Starts the thread. `locate` finds a tab's transcript; `emit` gets each
    /// reading. Neither may call back into this.
    pub fn start(
        locate: impl Fn(&str) -> Option<Reading> + Send + Sync + 'static,
        emit: impl Fn(TabTelemetry) + Send + Sync + 'static,
    ) -> TelemetryWorker {
        TelemetryWorker::start_with(THROTTLE, POLL, locate, emit)
    }

    fn start_with(
        throttle: Duration,
        poll: Duration,
        locate: impl Fn(&str) -> Option<Reading> + Send + Sync + 'static,
        emit: impl Fn(TabTelemetry) + Send + Sync + 'static,
    ) -> TelemetryWorker {
        let worker = TelemetryWorker(Arc::new(Inner {
            work: Mutex::new(Work::default()),
            wake: Condvar::new(),
            locate: Box::new(locate),
            emit: Box::new(emit),
            throttle,
            poll,
        }));
        let running = worker.clone();
        std::thread::Builder::new()
            .name("telemetry".into())
            .spawn(move || running.run())
            .expect("start the telemetry worker");
        worker
    }

    /// `tab`'s telemetry may have changed: read it soon.
    pub fn touch(&self, tab: &str) {
        let mut work = self.lock();
        if work.dirty.insert(tab.to_owned()) {
            self.0.wake.notify_one();
        }
    }

    /// Whether `tab`'s turn is running, which makes it checked periodically.
    pub fn running(&self, tab: &str, running: bool) {
        let mut work = self.lock();
        let changed = if running {
            work.running.insert(tab.to_owned())
        } else {
            work.running.remove(tab)
        };
        if changed && running && work.next_poll.is_none() {
            work.next_poll = Some(Instant::now() + self.0.poll);
            self.0.wake.notify_one();
        }
        if work.running.is_empty() {
            work.next_poll = None;
        }
    }

    /// `tab`'s program stopped: what is known of it goes.
    pub fn forget(&self, tab: &str) {
        let mut work = self.lock();
        work.dirty.remove(tab);
        work.running.remove(tab);
        work.last_read.remove(tab);
        work.seen.remove(tab);
        if work.running.is_empty() {
            work.next_poll = None;
        }
    }

    fn lock(&self) -> MutexGuard<'_, Work> {
        // A panic while holding it leaves plain data, still usable.
        self.0
            .work
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner())
    }

    fn run(&self) {
        loop {
            for tab in self.next_tabs() {
                self.read(&tab);
            }
        }
    }

    /// Waits until some tab is due to be read, and takes those that are.
    fn next_tabs(&self) -> Vec<String> {
        let mut work = self.lock();
        loop {
            let now = Instant::now();
            if work.next_poll.is_some_and(|at| at <= now) {
                let running: Vec<String> = work.running.iter().cloned().collect();
                work.dirty.extend(running);
                work.next_poll = Some(now + self.0.poll);
            }
            let throttle = self.0.throttle;
            let due =
                |work: &Work, tab: &str| work.last_read.get(tab).map_or(now, |at| *at + throttle);
            let ready: Vec<String> = work
                .dirty
                .iter()
                .filter(|tab| due(&work, tab) <= now)
                .cloned()
                .collect();
            if !ready.is_empty() {
                for tab in &ready {
                    work.dirty.remove(tab);
                }
                return ready;
            }
            // The soonest a held tab, or the next check, is due.
            let soonest = work
                .dirty
                .iter()
                .map(|tab| due(&work, tab))
                .chain(work.next_poll)
                .min();
            work = match soonest {
                Some(at) => {
                    let wait = at.saturating_duration_since(now);
                    self.0
                        .wake
                        .wait_timeout(work, wait)
                        .map_or_else(|e| e.into_inner().0, |r| r.0)
                }
                None => self
                    .0
                    .wake
                    .wait(work)
                    .unwrap_or_else(|poisoned| poisoned.into_inner()),
            };
        }
    }

    fn read(&self, tab: &str) {
        let Some(reading) = (self.0.locate)(tab) else {
            return;
        };
        let Some(stamp) = Stamp::of(reading.file) else {
            return;
        };
        if self.lock().seen.get(tab) == Some(&stamp) {
            return;
        }
        // Telemetry is only shown: a reader that panics loses one reading.
        let read = reading.read;
        let telemetry = std::panic::catch_unwind(std::panic::AssertUnwindSafe(read));
        {
            let mut work = self.lock();
            work.last_read.insert(tab.to_owned(), Instant::now());
            work.seen.insert(tab.to_owned(), stamp);
        }
        match telemetry {
            Ok(Some(telemetry)) => (self.0.emit)(telemetry),
            Ok(None) => {}
            Err(_) => eprintln!("reading the telemetry of {tab} failed"),
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::mpsc::{self, Receiver};

    use super::*;

    const SHORT: Duration = Duration::from_millis(300);

    /// A transcript file and a worker that reads it for tab `t`.
    struct Case {
        file: PathBuf,
        worker: TelemetryWorker,
        reads: Arc<AtomicUsize>,
        emitted: Receiver<TabTelemetry>,
    }

    impl Case {
        fn new(name: &str, throttle: Duration, poll: Duration) -> Case {
            let unique = SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let dir = std::env::temp_dir()
                .join(format!("agent-deck-{name}-{}-{unique}", std::process::id()));
            std::fs::create_dir_all(&dir).expect("temp dir");
            let file = dir.join("transcript.jsonl");
            std::fs::write(&file, "one\n").expect("write");
            let reads = Arc::new(AtomicUsize::new(0));
            let (sender, emitted) = mpsc::channel();
            let sender = Mutex::new(sender);
            let (located, counted) = (file.clone(), reads.clone());
            let worker = TelemetryWorker::start_with(
                throttle,
                poll,
                move |tab| {
                    let file = located.clone();
                    let reads = counted.clone();
                    let tab = tab.to_owned();
                    Some(Reading {
                        file: file.clone(),
                        read: Box::new(move || {
                            let number = reads.fetch_add(1, Ordering::SeqCst) + 1;
                            let len = std::fs::metadata(&file).ok()?.len();
                            Some(TabTelemetry {
                                tab,
                                model: Some(format!("read {number}")),
                                effort: None,
                                context_used: Some(len),
                                context_window: Some(1_000_000),
                            })
                        }),
                    })
                },
                move |telemetry| {
                    let _ = sender.lock().unwrap().send(telemetry);
                },
            );
            Case {
                file,
                worker,
                reads,
                emitted,
            }
        }

        fn grow(&self) {
            use std::io::Write;
            let mut file = std::fs::OpenOptions::new()
                .append(true)
                .open(&self.file)
                .unwrap();
            writeln!(file, "more").unwrap();
        }

        fn reads(&self) -> usize {
            self.reads.load(Ordering::SeqCst)
        }

        fn next(&self, within: Duration) -> Option<TabTelemetry> {
            self.emitted.recv_timeout(within).ok()
        }
    }

    impl Drop for Case {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(self.file.parent().unwrap());
        }
    }

    #[test]
    fn repeated_touches_cost_one_read() {
        let case = Case::new("telemetry-burst", SHORT, Duration::from_secs(60));
        for _ in 0..20 {
            case.worker.touch("t");
        }
        assert!(case.next(Duration::from_secs(2)).is_some());
        assert!(case.next(SHORT * 2).is_none());
        assert_eq!(case.reads(), 1);
    }

    #[test]
    fn an_unchanged_transcript_is_not_read_again() {
        let case = Case::new("telemetry-same", Duration::ZERO, Duration::from_secs(60));
        case.worker.touch("t");
        assert!(case.next(Duration::from_secs(2)).is_some());
        case.worker.touch("t");
        assert!(case.next(SHORT).is_none());
        assert_eq!(case.reads(), 1);
        // Changed: read again.
        case.grow();
        case.worker.touch("t");
        assert!(case.next(Duration::from_secs(2)).is_some());
        assert_eq!(case.reads(), 2);
    }

    #[test]
    fn a_touch_inside_the_throttle_is_read_once_it_passes() {
        let case = Case::new("telemetry-held", SHORT, Duration::from_secs(60));
        case.worker.touch("t");
        assert!(case.next(Duration::from_secs(2)).is_some());
        let first = Instant::now();
        case.grow();
        case.worker.touch("t");
        let held = case
            .next(Duration::from_secs(2))
            .expect("read once the throttle passed");
        assert!(
            first.elapsed() >= SHORT - Duration::from_millis(50),
            "{:?}",
            first.elapsed()
        );
        // The reading is of the file as it is now: two lines.
        assert_eq!(held.context_used, Some(9));
        assert_eq!(case.reads(), 2);
    }

    #[test]
    fn readings_of_a_tab_arrive_in_order() {
        let case = Case::new("telemetry-order", Duration::ZERO, Duration::from_secs(60));
        let mut models = Vec::new();
        for _ in 0..5 {
            case.grow();
            case.worker.touch("t");
            models.push(
                case.next(Duration::from_secs(2))
                    .expect("a reading")
                    .model
                    .unwrap(),
            );
        }
        assert_eq!(models, ["read 1", "read 2", "read 3", "read 4", "read 5"]);
    }

    /// Scenario: "Agent without tool reports still updates while running".
    #[test]
    fn a_running_tab_is_checked_periodically() {
        let case = Case::new("telemetry-poll", Duration::ZERO, SHORT);
        case.worker.running("t", true);
        // The first check reads it; later ones only if it grew.
        assert!(case.next(Duration::from_secs(2)).is_some());
        assert!(case.next(SHORT * 2).is_none());
        case.grow();
        let grown = case
            .next(Duration::from_secs(2))
            .expect("the growth is read by a check");
        assert_eq!(grown.context_used, Some(9));
    }

    /// Scenario: "Idle tabs are not checked".
    #[test]
    fn idle_tabs_are_not_checked() {
        let case = Case::new("telemetry-idle", Duration::ZERO, Duration::from_millis(100));
        case.worker.running("t", true);
        assert!(case.next(Duration::from_secs(2)).is_some());
        case.worker.running("t", false);
        case.grow();
        assert!(case.next(Duration::from_millis(500)).is_none());
        assert_eq!(case.reads(), 1);

        // Forgotten after being running: not checked either.
        case.worker.running("t", true);
        assert!(case.next(Duration::from_secs(2)).is_some());
        case.worker.forget("t");
        case.grow();
        assert!(case.next(Duration::from_millis(500)).is_none());
        assert_eq!(case.reads(), 2);
    }

    #[test]
    fn a_reader_that_panics_does_not_stop_the_worker() {
        let (sender, emitted) = mpsc::channel();
        let sender = Mutex::new(sender);
        let dir =
            std::env::temp_dir().join(format!("agent-deck-telemetry-panic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("t.jsonl");
        std::fs::write(&file, "x").unwrap();
        let worker = TelemetryWorker::start_with(
            Duration::ZERO,
            Duration::from_secs(60),
            move |tab| {
                let tab = tab.to_owned();
                Some(Reading {
                    file: file.clone(),
                    read: Box::new(move || {
                        assert_ne!(tab, "bad", "a reader bug");
                        Some(TabTelemetry {
                            tab,
                            model: None,
                            effort: None,
                            context_used: None,
                            context_window: None,
                        })
                    }),
                })
            },
            move |telemetry| {
                let _ = sender.lock().unwrap().send(telemetry);
            },
        );
        worker.touch("bad");
        std::thread::sleep(SHORT);
        worker.touch("good");
        let reading = emitted
            .recv_timeout(Duration::from_secs(2))
            .expect("still reading");
        assert_eq!(reading.tab, "good");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
