// SPDX-License-Identifier: MIT
//! The reading of an `.f3d` or `.f3z` file under the import's limits
//! (mitcad#6090): its time limit, a request to stop, and its hang limit.
//!
//! The import reads a file once, before its first try, and waited for it
//! without a limit: a large package read for hours that neither limit nor
//! a cancel ended. [`watched`] runs the reading on a thread of its own as a
//! `mitcad_reading` read, whose loops count their steps, and asks it to
//! stop when a limit is reached: it ends at its next step with all its
//! threads and drops what it read.
//!
//! What is read after the time limit is not given up at once: a design
//! whose limit is over still takes the bodies its file stores, and so do
//! the documents it refers to, each of which is read then. So every file
//! has some time to be read in whatever is left of the limit
//! ([`READING_ROOM`]), and a stop leaves the documents a design refers to
//! the same (what was imported is kept, with them).

use std::any::Any;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::Arc;
use std::sync::mpsc::{RecvTimeoutError, channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use mitcad_import_base::ImportDeadline;
use mitcad_import_base::memory_guard::MEMORY_POLL;
use mitcad_model::RecomputeMonitor;
use mitcad_model::monitor::{now, since};
use mitcad_reading::{Reading, Stopped};

/// How long a file may be read however little is left of the import's time
/// limit; a document of a package mostly takes a few seconds.
pub const READING_ROOM: Duration = Duration::from_secs(30);

/// How long a reading asked to stop is waited for: its next step is
/// mostly milliseconds away, a kernel call that heals one of its bodies
/// can take longer.
pub const END_WAIT: Duration = Duration::from_secs(30);

/// What ends a reading before it is done. The times are on the import's
/// clock (`mitcad_model::monitor::now`), as those of the replay.
#[derive(Debug, Clone)]
pub struct ReadingLimits {
    /// The import's one deadline, and how long the file may be read
    /// however little is left of it.
    pub deadline: Option<ImportDeadline>,
    pub deadline_room: Duration,
    /// The request to stop, and how long the file may still be read after
    /// it.
    pub stop: Option<Arc<RecomputeMonitor>>,
    pub stop_room: Duration,
    /// Seconds without a step after which the reading is taken to hang.
    pub hang: Option<f64>,
    /// How long it is waited for once it was asked to stop.
    pub end_wait: Duration,
}

/// Why a reading was ended.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ReadingEnd {
    /// On request.
    Stopped,
    /// The import's time limit (s) was over.
    TimeLimit(f64),
    /// It made no step for this many seconds.
    Hung(f64),
}

impl std::fmt::Display for ReadingEnd {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Stopped => write!(f, "the import was stopped before the file was read"),
            Self::TimeLimit(seconds) => write!(
                f,
                "the import's time limit of {seconds} s was over before the file was read"
            ),
            Self::Hung(seconds) => write!(
                f,
                "the import stopped: reading the file made no progress for {seconds} s"
            ),
        }
    }
}

/// Why [`watched`] has no result.
pub enum ReadingFailure {
    /// Its thread did not start.
    NotStarted(std::io::Error),
    /// A limit ended it; `running`: its thread had not ended yet when it
    /// was no longer waited for.
    Ended { end: ReadingEnd, running: bool },
    /// The reading panicked.
    Panicked(Box<dyn Any + Send>),
}

/// When a reading has reached one of its limits.
struct Watch<'a> {
    limits: &'a ReadingLimits,
    started: Instant,
    /// When the request to stop was seen.
    asked: Option<Instant>,
    steps: u64,
    moved: Instant,
}

impl<'a> Watch<'a> {
    fn new(limits: &'a ReadingLimits) -> Self {
        let started = now();
        Self {
            limits,
            started,
            asked: None,
            steps: 0,
            moved: started,
        }
    }

    /// Whether the reading, `steps` far, is to end now.
    fn check(&mut self, steps: u64) -> Option<ReadingEnd> {
        let limits = self.limits;
        if limits.stop.as_ref().is_some_and(|s| s.is_cancelled())
            && since(*self.asked.get_or_insert_with(now)) >= limits.stop_room
        {
            return Some(ReadingEnd::Stopped);
        }
        if let Some(deadline) = limits.deadline.filter(ImportDeadline::over)
            && since(self.started) >= limits.deadline_room
        {
            return Some(ReadingEnd::TimeLimit(deadline.seconds()));
        }
        if steps != self.steps {
            self.steps = steps;
            self.moved = now();
        } else if let Some(hang) = limits.hang.filter(|s| *s > 0.0)
            && since(self.moved).as_secs_f64() > hang
        {
            return Some(ReadingEnd::Hung(hang));
        }
        None
    }
}

/// Runs `read` on the thread `start` starts, within `limits`: its result,
/// or why there is none. `each` is called with the steps so far while it is
/// waited for. When this returns the thread has ended and everything read
/// is dropped, unless it says that it still runs.
pub fn watched<T: Send + 'static>(
    limits: &ReadingLimits,
    start: impl FnOnce(Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>>,
    read: impl FnOnce() -> T + Send + 'static,
    mut each: impl FnMut(u64),
) -> Result<T, ReadingFailure> {
    let reading = Reading::new();
    let (sender, receiver) = channel();
    let work = {
        let reading = Arc::clone(&reading);
        Box::new(move || {
            let result = catch_unwind(AssertUnwindSafe(|| mitcad_reading::run(&reading, read)));
            // (The threads that heal bodies beside it hold the reading too,
            // `ended_whole`.)
            drop(reading);
            let _ = sender.send(result);
        })
    };
    let thread = start(work).map_err(ReadingFailure::NotStarted)?;
    let mut watch = Watch::new(limits);
    let mut ending: Option<(ReadingEnd, Instant)> = None;
    loop {
        let result = match receiver.recv_timeout(MEMORY_POLL) {
            Ok(result) => result,
            Err(RecvTimeoutError::Timeout) => {
                each(reading.steps());
                match ending {
                    None => {
                        if let Some(end) = watch.check(reading.steps()) {
                            reading.stop();
                            ending = Some((end, Instant::now()));
                        }
                    }
                    Some((end, at)) if at.elapsed() >= limits.end_wait => {
                        return Err(ReadingFailure::Ended { end, running: true });
                    }
                    Some(_) => {}
                }
                continue;
            }
            Err(RecvTimeoutError::Disconnected) => {
                Err(Box::new("the import stopped without a result") as Box<dyn Any + Send>)
            }
        };
        // (Its stack is gone before the first try's is reserved.)
        let _ = thread.join();
        return match (result, ending) {
            // (Also one done as it was asked to stop.)
            (Ok(Ok(read)), _) => Ok(read),
            (Ok(Err(Stopped)), ending) => {
                let (end, at) = ending.unwrap_or((ReadingEnd::Stopped, Instant::now()));
                wait_for_others(&reading, limits.end_wait.saturating_sub(at.elapsed()));
                Err(ReadingFailure::Ended {
                    end,
                    running: false,
                })
            }
            (Err(panic), _) => Err(ReadingFailure::Panicked(panic)),
        };
    }
}

/// Waits until no thread works on a stopped `reading` any more (those that
/// heal its bodies hold it while they do), at most `limit`.
fn wait_for_others(reading: &Arc<Reading>, limit: Duration) {
    let started = Instant::now();
    while Arc::strong_count(reading) > 1 && started.elapsed() < limit {
        std::thread::sleep(MEMORY_POLL);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};

    fn limits() -> ReadingLimits {
        // (The wall clock: a time limit ends after its time however busy
        // the machine is.)
        mitcad_model::monitor::wall_pace_for_tests();
        ReadingLimits {
            deadline: None,
            deadline_room: Duration::ZERO,
            stop: None,
            stop_room: Duration::ZERO,
            hang: None,
            end_wait: Duration::from_secs(20),
        }
    }

    fn start(work: Box<dyn FnOnce() + Send>) -> std::io::Result<JoinHandle<()>> {
        std::thread::Builder::new().spawn(work)
    }

    /// A file's memory, and whether a reading that holds it is still there.
    fn memory() -> (Arc<Vec<u8>>, Arc<Vec<u8>>) {
        let held = Arc::new(vec![1u8; 1 << 16]);
        (Arc::clone(&held), held)
    }

    /// A reading that never ends by itself but goes on step by step.
    fn endless(data: Arc<Vec<u8>>) -> usize {
        loop {
            std::thread::sleep(Duration::from_millis(1));
            assert!(!data.is_empty());
            mitcad_reading::step();
        }
    }

    /// The end of a reading none of whose threads run any more.
    fn end<T>(result: Result<T, ReadingFailure>) -> ReadingEnd {
        match result {
            Err(ReadingFailure::Ended {
                end,
                running: false,
            }) => end,
            Err(ReadingFailure::Ended { running: true, .. }) => panic!("its thread still runs"),
            Err(ReadingFailure::NotStarted(e)) => panic!("not started: {e}"),
            Err(ReadingFailure::Panicked(_)) => panic!("it panicked"),
            Ok(_) => panic!("it was not ended"),
        }
    }

    /// A reading of 20 steps of 5 ms, long enough for its limits to be
    /// looked at and with steps at which it would stop.
    fn short_reading() -> i32 {
        for _ in 0..20 {
            std::thread::sleep(Duration::from_millis(5));
            mitcad_reading::step();
        }
        7
    }

    #[test]
    fn a_reading_within_its_limits_gives_its_result() {
        let mut limits = limits();
        limits.deadline = ImportDeadline::from_now(Some(600.0));
        limits.stop = Some(Arc::new(RecomputeMonitor::new()));
        limits.hang = Some(60.0);
        let read = watched(&limits, start, short_reading, |_| {});
        assert!(matches!(read, Ok(7)));
    }

    /// The time limit ends a reading that goes on: nothing of it is left.
    #[test]
    fn the_time_limit_ends_a_reading() {
        let mut limits = limits();
        limits.deadline = ImportDeadline::from_now(Some(0.05));
        let (data, held) = memory();
        let ended = end(watched(&limits, start, move || endless(data), |_| {}));
        assert_eq!(ended, ReadingEnd::TimeLimit(0.05));
        assert_eq!(Arc::strong_count(&held), 1);
        assert_eq!(
            ended.to_string(),
            "the import's time limit of 0.05 s was over before the file was read"
        );
    }

    /// A limit that is over leaves a file its room: a document read after
    /// it still comes in, one that takes longer does not.
    #[test]
    fn a_file_has_its_room_after_the_time_limit() {
        let mut limits = limits();
        limits.deadline = ImportDeadline::from_now(Some(0.001));
        limits.deadline_room = Duration::from_secs(600);
        assert!(matches!(
            watched(&limits, start, short_reading, |_| {}),
            Ok(7)
        ));
        limits.deadline_room = Duration::from_millis(100);
        let started = Instant::now();
        let (data, _held) = memory();
        let ended = end(watched(&limits, start, move || endless(data), |_| {}));
        assert_eq!(ended, ReadingEnd::TimeLimit(0.001));
        assert!(started.elapsed() >= limits.deadline_room);
    }

    #[test]
    fn a_request_to_stop_ends_a_reading() {
        let stop = Arc::new(RecomputeMonitor::new());
        let mut limits = limits();
        limits.stop = Some(Arc::clone(&stop));
        let (data, held) = memory();
        // Asked for once the reading has come some way.
        let each = |steps| {
            if steps > 3 {
                stop.cancel();
            }
        };
        let ended = end(watched(&limits, start, move || endless(data), each));
        assert_eq!(ended, ReadingEnd::Stopped);
        assert_eq!(Arc::strong_count(&held), 1);
        // With room after the request, a reading that ends in it is kept.
        limits.stop_room = Duration::from_secs(600);
        assert!(matches!(
            watched(&limits, start, short_reading, |_| {}),
            Ok(7)
        ));
    }

    /// Without a step for the hang limit it hangs; a slow reading that goes
    /// on for several times the limit does not.
    #[test]
    fn only_a_reading_without_steps_hangs() {
        let mut limits = limits();
        limits.hang = Some(0.4);
        let slow = || {
            for _ in 0..20 {
                std::thread::sleep(Duration::from_millis(40));
                mitcad_reading::step();
            }
            7
        };
        assert!(matches!(watched(&limits, start, slow, |_| {}), Ok(7)));
        limits.hang = Some(0.2);
        let (data, held) = memory();
        let stuck = move || {
            let reading = mitcad_reading::current().expect("it is read");
            while !reading.stopped() {
                std::thread::sleep(Duration::from_millis(5));
            }
            mitcad_reading::step();
            data.len()
        };
        let ended = end(watched(&limits, start, stuck, |_| {}));
        assert_eq!(ended, ReadingEnd::Hung(0.2));
        assert_eq!(Arc::strong_count(&held), 1);
    }

    /// A thread that heals a body of a stopped reading is waited for; a
    /// reading that does not come to its next step is said to run still.
    #[test]
    fn a_stopped_reading_is_waited_for() {
        let mut limits = limits();
        limits.deadline = ImportDeadline::from_now(Some(0.01));
        let healed = Arc::new(AtomicBool::new(false));
        let beside = Arc::clone(&healed);
        let ended = end(watched(
            &limits,
            start,
            move || {
                let reading = mitcad_reading::current().expect("it is read");
                std::thread::spawn(move || {
                    while !reading.stopped() {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    std::thread::sleep(Duration::from_millis(100));
                    beside.store(true, Ordering::SeqCst);
                });
                endless(memory().0)
            },
            |_| {},
        ));
        assert_eq!(ended, ReadingEnd::TimeLimit(0.01));
        assert!(healed.load(Ordering::SeqCst));

        limits.end_wait = Duration::from_millis(50);
        let go_on = Arc::new(AtomicBool::new(false));
        let waits = Arc::clone(&go_on);
        let stuck = move || {
            while !waits.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(5));
            }
        };
        let left = watched(&limits, start, stuck, |_| {});
        go_on.store(true, Ordering::SeqCst);
        assert!(matches!(
            left,
            Err(ReadingFailure::Ended { running: true, .. })
        ));
    }

    #[test]
    fn a_reader_s_panic_is_handed_on() {
        let bug = || -> usize { std::panic::resume_unwind(Box::new("a reader's bug")) };
        match watched(&limits(), start, bug, |_| {}) {
            Err(ReadingFailure::Panicked(panic)) => {
                assert_eq!(panic.downcast_ref::<&str>(), Some(&"a reader's bug"));
            }
            _ => panic!("the panic is lost"),
        }
    }
}
