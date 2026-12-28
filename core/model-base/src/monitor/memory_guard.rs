// SPDX-License-Identifier: MIT
//! The memory guard of a model command (mitcad#1480): while a command
//! computes, the process's memory is measured against its limits, and the
//! command is stopped with an error that says so before the process runs
//! out of memory. An allocation that fails ends the process (Rust's
//! cannot be caught), and on Linux the system ends a process that takes
//! more than it has left; one boolean of many large, nearly flat spheres
//! took several GiB, and the headless MCP server was ended without a word
//! to its client.
//!
//! The guard cancels the command's monitor with its reason
//! ([`RecomputeMonitor::cancel_because`]): the recompute stops before the
//! next feature, and the geometry's long operations (booleans, fillets,
//! sweeps, ...) stop inside the feature being evaluated (P7e). A cancelled
//! command changes nothing, so the document stays as it was before it.
//! The measurement is the caller's (`mitcad-ffi` measures the process
//! against its limits as the imports' memory guard does, mitcad#80), so
//! that the guard is tested here with readings of its own.
//!
//! The error says what the command was ([`GuardedWork`], mitcad#2032): a
//! modelling command is told to do the work in smaller steps, a file's
//! import (`import_file`) that the file needs more memory than the system
//! has left, as there is nothing of it to do in steps, and a sketch edit
//! (mitcad#2437) to free memory, as a sketch edit has no smaller steps.
//! A command refused before it started ([`refusal_at_start`], mitcad#2437)
//! did not take the memory: it was in use before, and the error says so
//! and how to free it, not to do the work in smaller steps. The commands
//! that open a design ([`GuardedWork::Open`], mitcad#7468) have words of
//! their own: a person opening a file has no steps to make smaller.

use std::sync::Arc;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::time::{Duration, Instant};

use super::RecomputeMonitor;

/// The process's memory as the guard is given it.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MemoryReading {
    /// The share of the tightest memory limit in use; 0 without a known
    /// limit.
    pub share: f64,
    /// The share of the same limit that is memory the process holds: as
    /// `share`, but under a limit that counts reserved address space too
    /// (`ulimit -v`, `ulimit -d`) the resident memory against it. Growth is
    /// judged by both ([`MemoryGrowth`], mitcad#7110).
    pub held: f64,
    /// What is left of the same limit, in bytes; None when the reading
    /// gives shares only.
    pub left: Option<u64>,
    /// What can be allocated right now, in bytes, where the system raises
    /// its limit while it is asked for more (Windows' commit limit with a
    /// page file that can grow, mitcad#7468); None elsewhere. `share` and
    /// `left` count what the limit can grow to.
    pub left_now: Option<u64>,
    /// What is in use against which limit, for the error ("5.9 GiB of
    /// 6.9 GiB (memory the system has left)").
    pub text: String,
    /// How many allocations inside the geometry kernel have failed in the
    /// process so far (also those it caught inside, mitcad#132).
    pub failed_allocations: u64,
}

/// What a guarded command does, for the words of its error (mitcad#2032).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum GuardedWork {
    /// A modelling command: its error advises doing the work in smaller
    /// steps.
    #[default]
    Command,
    /// A file's import (`import_file`: STEP, IGES, ...): its error says the
    /// file needs more memory than the system has left.
    Import,
    /// A sketch edit (the `sketch.` and `sketch3d.` commands, mitcad#2437):
    /// its error advises freeing memory.
    Sketch,
    /// A command of a design's open (mitcad#7468: `update_links`,
    /// `recompute`, ... as the file is read): its error says that most of
    /// the memory was in use already and advises freeing it.
    Open,
    /// An [`GuardedWork::Open`] that took most of the memory itself (a
    /// large design): the guard's own, as it knows what was in use before.
    LargeOpen,
}

/// The share of the tightest limit at which a command is stopped: as the
/// imports' guard cuts a definition short (mitcad#80), with room left for
/// the memory a boolean takes between two measurements.
pub const MEMORY_LOW: f64 = 0.85;

/// How often the guard measures the process while a command computes.
/// A boolean of many B-spline faces (mitcad#1493: a plate and 38 flattened
/// spheres in one join) grew by about 6 GiB a second, every thread of
/// the kernel building its own sampling grids of the faces: measured
/// every 0.1 s, it passed a limit of 600 MiB by half before the guard saw
/// it near (925 MiB at the peak, 870 MiB at the guard's first look), so
/// the guard measures more often.
pub const MEMORY_POLL: Duration = Duration::from_millis(20);

/// How far ahead the guard looks at the memory's growth: a command whose
/// memory, growing on as it grew since the last measurement, would reach
/// [`MEMORY_LOW`] within this time is stopped now. It covers the next
/// measurement and the time the kernel's threads take to see the cancel
/// (each finishes the intersection it is in).
pub const MEMORY_AHEAD: Duration = Duration::from_millis(100);

/// The room, in bytes, that growth may take the memory down to: growth
/// stops a command only when, going on for [`MEMORY_AHEAD`], it would
/// leave less than this of the limit (mitcad#7468: a step of 30 MiB
/// refused a small design's open with 0.9 GiB left, as the process held
/// 4.1 GiB from the designs opened before). It is what the boolean of
/// mitcad#1493, about 6 GiB a second, takes in 80 ms: the guard's next
/// measurements and the kernel's threads seeing the cancel.
pub const MEMORY_ROOM: u64 = 512 << 20;

/// The growth, in bytes a second, that must fit in what is left now
/// ([`MemoryReading::left_now`]) for [`MEMORY_AHEAD`] (0.4 GiB at least):
/// an allocation beyond the system's present limit can fail while the
/// system raises it (`commit_room` in `core/cpp/bridge/memory.cpp` has the
/// sources), and slower growth leaves it the time.
pub const MEMORY_FAST: u64 = 4 << 30;

/// The error of a command stopped for `reading`, or None while the memory
/// suffices: at [`MEMORY_LOW`] of the tightest limit, or once an
/// allocation in the geometry kernel failed after the command started
/// (`failed_before` failed before it).
pub fn refusal(reading: &MemoryReading, failed_before: u64) -> Option<String> {
    refusal_ahead(reading, failed_before, 0.0)
}

/// [`refusal`] for memory that grows by `growth` (shares of the limit a
/// second, from the last measurement): also when it would reach
/// [`MEMORY_LOW`] within [`MEMORY_AHEAD`] at that rate.
pub fn refusal_ahead(reading: &MemoryReading, failed_before: u64, growth: f64) -> Option<String> {
    refusal_for(GuardedWork::Command, reading, failed_before, growth)
}

/// [`refusal_ahead`] in the words for `work`: a modelling command's, or a
/// file's import's (mitcad#2032).
pub fn refusal_for(
    work: GuardedWork,
    reading: &MemoryReading,
    failed_before: u64,
    growth: f64,
) -> Option<String> {
    let cause = if reading.failed_allocations > failed_before {
        " (an allocation in the geometry kernel failed)"
    } else if reading.share >= MEMORY_LOW {
        ""
    } else if grows_out(reading, growth) {
        " (growing too fast to go on)"
    } else {
        return None;
    };
    Some(match work {
        GuardedWork::Command => format!(
            "the operation ran out of memory{cause} at {} and was stopped before the system would \
             end the process; the document is as it was before the command. Do the work in \
             smaller steps, for example join the bodies in smaller groups",
            reading.text
        ),
        GuardedWork::Import => format!(
            "the file could not be imported because it needs more memory than the system has \
             left{cause}: the import was stopped at {} before the system would end the process, \
             and the design is as it was before the import",
            reading.text
        ),
        GuardedWork::Sketch => format!(
            "the operation ran out of memory{cause} at {} and was stopped before the system would \
             end the process; the sketch and the document are as they were before the command. \
             Close the designs and other applications you do not need, or save your work and \
             restart MitCad, then try again",
            reading.text
        ),
        GuardedWork::Open => format!(
            "opening the design ran out of memory{cause} at {} and was stopped before the system \
             would end the process; the open designs are as they were. Most of the memory was in \
             use before. Close the designs and other applications you do not need, or save your \
             work and restart MitCad, then try again",
            reading.text
        ),
        GuardedWork::LargeOpen => format!(
            "opening the design ran out of memory{cause} at {} and was stopped before the system \
             would end the process; the open designs are as they were. The design needs more \
             memory than was left. Close the designs and other applications you do not need, or \
             save your work and restart MitCad, then try again",
            reading.text
        ),
    })
}

/// The error of a command refused before it started, at `reading` taken
/// before it, or None while the memory suffices (below [`MEMORY_LOW`]).
/// Such a command took none of the memory (mitcad#2437: a sketch
/// dimension was refused at 13.9 GiB of 16 GiB that graphics textures of the
/// view held): the error says that it was in use before the command and
/// how to free it, not to do the work in smaller steps. A file's import
/// keeps its own words ([`refusal_for`]).
pub fn refusal_at_start(work: GuardedWork, reading: &MemoryReading) -> Option<String> {
    if reading.share < MEMORY_LOW {
        return None;
    }
    match work {
        GuardedWork::Import => refusal_for(work, reading, reading.failed_allocations, 0.0),
        GuardedWork::Open | GuardedWork::LargeOpen => Some(format!(
            "opening the design ran out of memory at {} before it started; the open designs are \
             as they were. The memory was in use before. Close the designs and other \
             applications you do not need, or save your work and restart MitCad, then try again",
            reading.text
        )),
        GuardedWork::Command | GuardedWork::Sketch => Some(format!(
            "the operation ran out of memory at {} before it started and was not run; the \
             document is as it was before the command. The memory was in use before the \
             command: close the designs and other applications you do not need, or save your \
             work and restart MitCad, then try again",
            reading.text
        )),
    }
}

/// The commands the memory guard of model commands does not stop
/// (`mitcad-ffi`'s `command_answer`): undo and redo, which take back
/// states whose results the cache mostly keeps and put back what a refused
/// command array changed (mitcad#689, mitcad#1480); the bookkeeping of the
/// document's file (`mark_saved`, `set_version_release`), which takes no
/// memory and whose callers have already written the file (mitcad#4281: a
/// refused `mark_saved` after Save ended the application); and the
/// commands that take work back or free memory (`restore_command`,
/// `discard_command`, `clear_cache`), which a cancelled panel and a tight
/// memory need most when the memory is short.
pub const UNGUARDED_COMMANDS: [&str; 7] = [
    "undo",
    "redo",
    "mark_saved",
    "set_version_release",
    "restore_command",
    "discard_command",
    "clear_cache",
];

/// Whether the command named `cmd` runs without the memory guard
/// ([`UNGUARDED_COMMANDS`]).
pub fn unguarded(cmd: &str) -> bool {
    UNGUARDED_COMMANDS.contains(&cmd)
}

/// Whether memory at `share` of the tightest limit, growing by `growth`
/// (shares of the limit a second, [`MemoryGrowth`]), would reach
/// [`MEMORY_LOW`] within [`MEMORY_AHEAD`]; also the imports' memory guard's
/// (`mitcad-import-base`, mitcad#1505).
pub fn low_ahead(share: f64, growth: f64) -> bool {
    share + growth.max(0.0) * MEMORY_AHEAD.as_secs_f64() >= MEMORY_LOW
}

/// Whether memory at `reading`, growing by `growth` (shares of the limit a
/// second), is to stop a command before it is low: it would reach
/// [`MEMORY_LOW`] within [`MEMORY_AHEAD`] and leave less than
/// [`MEMORY_ROOM`] of the limit, or it grows by [`MEMORY_FAST`] or more and
/// would take more than is left now. A reading of shares only is judged by
/// [`low_ahead`] alone.
fn grows_out(reading: &MemoryReading, growth: f64) -> bool {
    let low = low_ahead(reading.share, growth);
    let Some(left) = reading.left.filter(|_| reading.share < 1.0) else {
        return low;
    };
    let limit = left as f64 / (1.0 - reading.share);
    let rate = growth.max(0.0) * limit;
    let step = rate * MEMORY_AHEAD.as_secs_f64();
    (low && left as f64 - step < MEMORY_ROOM as f64)
        || (rate >= MEMORY_FAST as f64 && reading.left_now.is_some_and(|now| step > now as f64))
}

/// How fast the memory grows from one measurement to the next, for the
/// look-ahead ([`low_ahead`]); also the imports' memory guard's
/// (`mitcad-import-base`, mitcad#1505).
///
/// Only memory the process holds is growth to go on with (mitcad#7110): a
/// data or address-space limit counts a thread's stack whole when it is
/// reserved, so seven workers starting at once, each with a stack of 64 MiB
/// and another for its boolean's thread, moved a reading from 1.3 to
/// 2.1 GiB of 4 GiB within 40 ms while the process held less than 1 GiB
/// throughout. Whether that fell between two measurements or across a third
/// was chance, and with it whether the import kept the item.
#[derive(Debug, Clone, Default)]
pub struct MemoryGrowth {
    /// The last measurement: when, the share of the limit and the share
    /// held.
    last: Option<(Instant, f64, f64)>,
}

impl MemoryGrowth {
    /// The growth up to `reading` measured at `now` since the last
    /// measurement, in shares of the limit a second (0 at the first, or
    /// when it did not grow): the slower of the growth of the share in use
    /// and of the share held, so neither address space only reserved nor
    /// memory taken from what the limit counts already is growth towards
    /// it. `now` becomes the last measurement.
    pub fn measured(&mut self, now: Instant, reading: &MemoryReading) -> f64 {
        let rate = self.last.map_or(0.0, |(then, share, held)| {
            growth((then, share), (now, reading.share))
                .min(growth((then, held), (now, reading.held)))
        });
        self.last = Some((now, reading.share, reading.held));
        rate
    }
}

/// Runs `f`, a command computing with `monitor`, while `measure` is asked
/// for the process's memory before it and every [`MEMORY_POLL`] on a
/// thread of the guard's own; once the memory runs low, or grows so fast
/// that it would within [`MEMORY_AHEAD`] ([`refusal_ahead`]), the monitor
/// is cancelled with the reason, and `f`'s
/// computation fails at its next check. The guard stops measuring when
/// `f` returns or the monitor is cancelled otherwise (by the user).
pub fn guarded<T>(
    monitor: &Arc<RecomputeMonitor>,
    measure: impl FnMut() -> MemoryReading + Send + 'static,
    f: impl FnOnce() -> T,
) -> T {
    guarded_for(monitor, GuardedWork::Command, measure, f)
}

/// [`guarded`] for `work`, whose words the reason takes ([`refusal_for`],
/// mitcad#2032: a file's import is not told to join bodies).
pub fn guarded_for<T>(
    monitor: &Arc<RecomputeMonitor>,
    work: GuardedWork,
    mut measure: impl FnMut() -> MemoryReading + Send + 'static,
    f: impl FnOnce() -> T,
) -> T {
    let first = measure();
    let failed_before = first.failed_allocations;
    let held_before = first.share;
    if monitor.is_cancelled() {
        // (Fails at its first check.)
        return f();
    }
    // Low before the command started: in the words of a refusal at the
    // start (mitcad#2437).
    if let Some(reason) = refusal_at_start(work, &first) {
        monitor.cancel_because(&reason);
        return f();
    }
    let (done, finished) = mpsc::channel::<()>();
    let watched = Arc::clone(monitor);
    let mut growth = MemoryGrowth::default();
    growth.measured(Instant::now(), &first);
    let watch = std::thread::Builder::new()
        .name("mitcad-command-memory".to_owned())
        .stack_size(1 << 20)
        .spawn(move || {
            while matches!(
                finished.recv_timeout(MEMORY_POLL),
                Err(RecvTimeoutError::Timeout)
            ) {
                if watched.is_cancelled() {
                    break;
                }
                let reading = measure();
                let rate = growth.measured(Instant::now(), &reading);
                // An open that took more than was in use before it.
                let work = if work == GuardedWork::Open && reading.share > 2.0 * held_before {
                    GuardedWork::LargeOpen
                } else {
                    work
                };
                if refuse(&watched, work, &reading, failed_before, rate) {
                    break;
                }
            }
        });
    // (Without the thread, the command runs as it did without a guard.)
    let result = f();
    drop(done);
    if let Ok(watch) = watch {
        let _ = watch.join();
    }
    result
}

/// [`guarded_for`] for a command whose result can say that it failed:
/// refused before it started ([`refusal_at_start`]), or with its monitor
/// cancelled for a reason already, `f` is not run at all and the result is
/// `refused` of the reason (mitcad#2437). [`guarded_for`] runs it to fail at
/// its first check of the monitor, but an edit that checks none before it
/// changes the document would be made although refused. A monitor the user
/// cancelled (no reason) runs `f` as [`guarded_for`] does.
pub fn guarded_command<T, E>(
    monitor: &Arc<RecomputeMonitor>,
    work: GuardedWork,
    measure: impl FnMut() -> MemoryReading + Send + 'static,
    refused: impl FnOnce(String) -> E,
    f: impl FnOnce() -> Result<T, E>,
) -> Result<T, E> {
    guarded_for(monitor, work, measure, || {
        match monitor.cancel_reason().filter(|_| monitor.is_cancelled()) {
            Some(reason) => Err(refused(reason)),
            None => f(),
        }
    })
}

/// How fast the memory grew from `before` to `after` (a time and a share
/// each), in shares of the limit a second; 0 when it did not grow. The
/// time counts as at least half a [`MEMORY_POLL`], so that two
/// measurements close together do not make a small step a fast growth.
fn growth(before: (Instant, f64), after: (Instant, f64)) -> f64 {
    let seconds = after
        .0
        .saturating_duration_since(before.0)
        .max(MEMORY_POLL / 2)
        .as_secs_f64();
    (after.1 - before.1).max(0.0) / seconds
}

/// Cancels `monitor` with the reason for `work` when `reading`, growing at
/// `rate`, refuses the command; whether it did.
fn refuse(
    monitor: &RecomputeMonitor,
    work: GuardedWork,
    reading: &MemoryReading,
    failed_before: u64,
    rate: f64,
) -> bool {
    match refusal_for(work, reading, failed_before, rate) {
        Some(reason) => {
            monitor.cancel_because(&reason);
            true
        }
        None => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::Instant;

    fn reading(share: f64, failed_allocations: u64) -> MemoryReading {
        MemoryReading {
            share,
            held: share,
            left: None,
            left_now: None,
            text: format!("{share:.1} GiB of 1.0 GiB (the command memory limit)"),
            failed_allocations,
        }
    }

    const MIB: u64 = 1 << 20;

    /// `used` of `used + left` MiB, `now` of the rest at once.
    fn held(used: u64, left: u64, now: Option<u64>) -> MemoryReading {
        MemoryReading {
            left: Some(left * MIB),
            left_now: now.map(|now| now * MIB),
            ..reading(used as f64 / (used + left) as f64, 0)
        }
    }

    /// The growth from `before` to `after`, one [`MEMORY_POLL`] apart.
    fn step(before: &MemoryReading, after: &MemoryReading) -> f64 {
        let start = Instant::now();
        let mut growth = MemoryGrowth::default();
        growth.measured(start, before);
        growth.measured(start + MEMORY_POLL, after)
    }

    /// A small step does not stop a command because the process held much
    /// before it (mitcad#7468: a small design refused with 4.1 GiB held and
    /// 0.9 GiB left); mitcad#1493's boolean, about 6 GiB a second, is still
    /// stopped before it is low, also where the system could raise the
    /// limit but not at once.
    #[test]
    fn a_small_step_with_much_held_goes_on() {
        let before = held(4198, 922, None);
        let small = held(4248, 872, None);
        let rate = step(&before, &small);
        assert!(low_ahead(small.share, rate), "the shares alone refuse it");
        assert_eq!(refusal_for(GuardedWork::Open, &small, 0, rate), None);

        let fast = held(4318, 802, None);
        let rate = step(&before, &fast);
        assert!(fast.share < MEMORY_LOW);
        assert!(refusal_ahead(&fast, 0, rate).is_some());

        // 50 GiB more once the page file has grown, 0.4 GiB now.
        let before = held(4198, 52_000, Some(520));
        let rate = step(&before, &held(4318, 51_880, Some(400)));
        assert!(refusal_ahead(&held(4318, 51_880, Some(400)), 0, rate).is_some());
        assert_eq!(
            refusal_ahead(&held(4318, 51_880, Some(4000)), 0, rate),
            None
        );
        let rate = step(&before, &held(4248, 51_950, Some(200)));
        assert_eq!(refusal_ahead(&held(4248, 51_950, Some(200)), 0, rate), None);
    }

    /// The refusal of an open (mitcad#7468), at the start and while it
    /// computes, advises freeing memory, never smaller steps; a design that
    /// took the memory itself is not said to have found it in use.
    #[test]
    fn an_opens_refusal_in_its_own_words() {
        let stopped = |before: f64| {
            let monitor = Arc::new(RecomputeMonitor::new());
            let calls = AtomicUsize::new(0);
            let measure = move || {
                let first = calls.fetch_add(1, Ordering::SeqCst) == 0;
                reading(if first { before } else { 0.9 }, 0)
            };
            guarded_for(&monitor, GuardedWork::Open, measure, || {
                let start = Instant::now();
                while !monitor.is_cancelled() && start.elapsed() < Duration::from_secs(30) {
                    std::thread::sleep(Duration::from_millis(5));
                }
            });
            monitor.cancel_reason().expect("stopped")
        };
        let in_use = stopped(0.8);
        let large = stopped(0.1);
        let at_start = refusal_at_start(GuardedWork::Open, &reading(0.9, 0)).expect("low");
        for text in [&in_use, &large, &at_start] {
            assert!(
                text.starts_with("opening the design ran out of memory"),
                "{text}"
            );
            assert!(
                text.contains(
                    "Close the designs and other applications you do not need, or save your work \
                     and restart MitCad, then try again"
                ),
                "{text}"
            );
            assert!(!text.contains("smaller steps"), "{text}");
            assert!(!text.contains("join the bodies"), "{text}");
        }
        assert!(in_use.contains("Most of the memory was in use before"));
        assert!(!large.contains("in use before"), "{large}");
        assert!(at_start.contains("The memory was in use before"));
    }

    #[test]
    fn refusal_at_the_low_share_or_a_failed_allocation() {
        assert_eq!(refusal(&reading(0.5, 0), 0), None);
        assert_eq!(refusal(&reading(MEMORY_LOW - 0.01, 3), 3), None);
        let low = refusal(&reading(0.9, 0), 0).expect("low on memory");
        assert!(
            low.starts_with(
                "the operation ran out of memory at 0.9 GiB of 1.0 GiB (the command memory limit)"
            ),
            "{low}"
        );
        assert!(low.contains("as it was before the command"), "{low}");
        assert!(low.contains("join the bodies in smaller groups"), "{low}");
        let failed = refusal(&reading(0.2, 4), 3).expect("an allocation failed");
        assert!(
            failed.starts_with(
                "the operation ran out of memory (an allocation in the geometry kernel failed) at"
            ),
            "{failed}"
        );
    }

    /// A command that starts low on memory fails at its first check.
    #[test]
    fn refused_before_the_work() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let cancelled = guarded(&monitor, || reading(0.95, 0), || monitor.is_cancelled());
        assert!(cancelled);
        let reason = monitor.cancel_reason().expect("a reason");
        assert!(reason.contains("ran out of memory at 0.9"), "{reason}");
        // In the words of a refusal at the start (mitcad#2437).
        assert!(
            reason.contains("before it started and was not run"),
            "{reason}"
        );
        assert!(!reason.contains("smaller steps"), "{reason}");
    }

    /// A command refused before it started took none of the memory
    /// (mitcad#2437: a sketch dimension refused at 13.9 GiB of 16 GiB that
    /// the view's graphics textures held): its error says the memory was in
    /// use before the command and how to free it, not to do the work in
    /// smaller steps or to join bodies; a sketch edit's the same. A file's
    /// import keeps its own words; below the low share, none.
    #[test]
    fn a_refusal_at_the_start_in_its_own_words() {
        assert_eq!(
            refusal_at_start(GuardedWork::Command, &reading(MEMORY_LOW - 0.01, 0)),
            None
        );
        for work in [GuardedWork::Command, GuardedWork::Sketch] {
            let low = refusal_at_start(work, &reading(0.9, 0)).expect("low at the start");
            assert!(
                low.starts_with(
                    "the operation ran out of memory at 0.9 GiB of 1.0 GiB (the command memory \
                     limit) before it started and was not run; the document is as it was before \
                     the command"
                ),
                "{low}"
            );
            assert!(
                low.contains("The memory was in use before the command"),
                "{low}"
            );
            assert!(
                low.contains(
                    "close the designs and other applications you do not need, or save your \
                     work and restart MitCad, then try again"
                ),
                "{low}"
            );
            assert!(!low.contains("smaller steps"), "{low}");
            assert!(!low.contains("join the bodies"), "{low}");
        }
        assert_eq!(
            refusal_at_start(GuardedWork::Import, &reading(0.9, 0)),
            refusal_for(GuardedWork::Import, &reading(0.9, 0), 0, 0.0)
        );
        // The guard refuses a sketch edit at the start in these words.
        let monitor = Arc::new(RecomputeMonitor::new());
        let ran = guarded_for(
            &monitor,
            GuardedWork::Sketch,
            || reading(0.9, 0),
            || monitor.is_cancelled(),
        );
        assert!(ran, "the edit ran with the monitor cancelled");
        assert_eq!(
            monitor.cancel_reason(),
            refusal_at_start(GuardedWork::Sketch, &reading(0.9, 0))
        );
    }

    /// A command refused before it started is not run at all
    /// (mitcad#2437): an edit that checks no monitor would otherwise be
    /// made although refused. With enough memory it runs; a monitor the
    /// user cancelled before runs it to fail at its first check.
    #[test]
    fn a_command_refused_at_the_start_is_not_run() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let mut ran = false;
        let result: Result<(), String> = guarded_command(
            &monitor,
            GuardedWork::Sketch,
            || reading(0.9, 0),
            |reason| reason,
            || {
                ran = true;
                Ok(())
            },
        );
        assert!(!ran, "the refused command ran");
        let reason = result.expect_err("refused");
        assert_eq!(
            Some(reason),
            refusal_at_start(GuardedWork::Sketch, &reading(0.9, 0))
        );
        let monitor = Arc::new(RecomputeMonitor::new());
        let result: Result<u32, String> = guarded_command(
            &monitor,
            GuardedWork::Sketch,
            || reading(0.3, 0),
            |reason| reason,
            || Ok(7),
        );
        assert_eq!(result, Ok(7));
        assert!(!monitor.is_cancelled());
        let monitor = Arc::new(RecomputeMonitor::new());
        monitor.cancel();
        let mut checked = false;
        let result: Result<(), String> = guarded_command(
            &monitor,
            GuardedWork::Command,
            || reading(0.3, 0),
            |reason| reason,
            || {
                checked = true;
                Err("cancelled".to_owned())
            },
        );
        assert!(checked, "a user's cancel runs the command to its check");
        assert_eq!(result, Err("cancelled".to_owned()));
    }

    /// A sketch edit stopped while it computes (mitcad#2437) is told to
    /// free memory, not to join bodies; the sketch and the document stay.
    #[test]
    fn a_sketch_edits_refusal_in_its_own_words() {
        assert_eq!(
            refusal_for(GuardedWork::Sketch, &reading(0.5, 0), 0, 0.0),
            None
        );
        let low = refusal_for(GuardedWork::Sketch, &reading(0.9, 0), 0, 0.0).expect("low");
        assert!(
            low.starts_with(
                "the operation ran out of memory at 0.9 GiB of 1.0 GiB (the command memory \
                 limit) and was stopped before the system would end the process; the sketch and \
                 the document are as they were before the command"
            ),
            "{low}"
        );
        assert!(low.contains("save your work and restart MitCad"), "{low}");
        assert!(!low.contains("join the bodies"), "{low}");
        assert!(!low.contains("smaller steps"), "{low}");
        let fast = refusal_for(GuardedWork::Sketch, &reading(0.5, 0), 0, 4.0).expect("fast");
        assert!(
            fast.starts_with("the operation ran out of memory (growing too fast to go on) at 0.5"),
            "{fast}"
        );
    }

    /// Memory that runs low while the command computes cancels it then.
    #[test]
    fn refused_while_the_work_runs() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let measure = move || {
            // Low from the third measurement on.
            let n = counted.fetch_add(1, Ordering::SeqCst);
            reading(if n >= 2 { 0.9 } else { 0.3 }, 0)
        };
        let stopped = guarded(&monitor, measure, || {
            let start = Instant::now();
            while !monitor.is_cancelled() && start.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(5));
            }
            monitor.is_cancelled()
        });
        assert!(stopped, "the guard did not stop the command");
        assert!(calls.load(Ordering::SeqCst) >= 3);
        assert!(
            monitor
                .cancel_reason()
                .is_some_and(|r| r.contains("ran out of memory at 0.9"))
        );
    }

    /// Memory that would reach the low share within the look-ahead at
    /// the rate it grows is refused before it gets there; slower growth,
    /// or memory given back, is not.
    #[test]
    fn refusal_ahead_of_fast_growth() {
        assert_eq!(refusal_ahead(&reading(0.5, 0), 0, 1.0), None);
        assert_eq!(refusal_ahead(&reading(0.5, 0), 0, -20.0), None);
        let fast = refusal_ahead(&reading(0.5, 0), 0, 4.0).expect("growing fast");
        assert!(
            fast.starts_with("the operation ran out of memory (growing too fast to go on) at 0.5"),
            "{fast}"
        );
        assert!(fast.contains("join the bodies in smaller groups"), "{fast}");
        // At the low share the plain reason, whatever the growth.
        let low = refusal_ahead(&reading(0.9, 0), 0, 4.0).expect("low");
        assert!(
            low.starts_with("the operation ran out of memory at 0.9"),
            "{low}"
        );
    }

    /// An import stopped for memory (mitcad#2032) says the file needs more
    /// memory than the system has left, without the modelling commands'
    /// advice; the commands' words stay as they were.
    #[test]
    fn an_imports_refusal_in_its_own_words() {
        assert_eq!(
            refusal_for(GuardedWork::Import, &reading(0.5, 0), 0, 0.0),
            None
        );
        let low = refusal_for(GuardedWork::Import, &reading(0.9, 0), 0, 0.0).expect("low");
        assert!(
            low.starts_with(
                "the file could not be imported because it needs more memory than the system \
                 has left: the import was stopped at 0.9 GiB of 1.0 GiB (the command memory limit)"
            ),
            "{low}"
        );
        assert!(low.contains("as it was before the import"), "{low}");
        assert!(!low.contains("join the bodies"), "{low}");
        assert!(!low.contains("smaller steps"), "{low}");
        let fast = refusal_for(GuardedWork::Import, &reading(0.5, 0), 0, 4.0).expect("fast");
        assert!(
            fast.contains("has left (growing too fast to go on): the import was stopped at 0.5"),
            "{fast}"
        );
        let failed = refusal_for(GuardedWork::Import, &reading(0.2, 4), 3, 0.0).expect("failed");
        assert!(
            failed.contains("(an allocation in the geometry kernel failed): the import"),
            "{failed}"
        );
        assert_eq!(
            refusal_for(GuardedWork::Command, &reading(0.9, 0), 0, 0.0),
            refusal(&reading(0.9, 0), 0)
        );
    }

    /// The guard of an import cancels its monitor with the import's words.
    #[test]
    fn an_import_refused_while_it_runs() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let measure = move || {
            let n = counted.fetch_add(1, Ordering::SeqCst);
            reading(if n >= 1 { 0.9 } else { 0.3 }, 0)
        };
        let stopped = guarded_for(&monitor, GuardedWork::Import, measure, || {
            let start = Instant::now();
            while !monitor.is_cancelled() && start.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(5));
            }
            monitor.is_cancelled()
        });
        assert!(stopped, "the guard did not stop the import");
        let reason = monitor.cancel_reason().expect("a reason");
        assert!(
            reason.starts_with("the file could not be imported"),
            "{reason}"
        );
        assert!(!reason.contains("join the bodies"), "{reason}");
    }

    #[test]
    fn growth_in_shares_a_second() {
        let start = Instant::now();
        let later = start + Duration::from_millis(200);
        assert!((growth((start, 0.1), (later, 0.5)) - 2.0).abs() < 1e-9);
        assert_eq!(growth((start, 0.5), (later, 0.1)), 0.0);
        // Two measurements close together count as half a poll apart.
        let close = start + Duration::from_millis(1);
        let half = MEMORY_POLL.as_secs_f64() / 2.0;
        assert!((growth((start, 0.1), (close, 0.2)) - 0.1 / half).abs() < 1e-9);
    }

    /// The growth from the last measurement: none at the first, then in
    /// shares a second, and memory given back is no growth.
    #[test]
    fn growth_from_the_last_measurement() {
        let start = Instant::now();
        let mut growth = MemoryGrowth::default();
        assert_eq!(growth.measured(start, &reading(0.4, 0)), 0.0);
        let rate = growth.measured(start + Duration::from_millis(100), &reading(0.5, 0));
        assert!((rate - 1.0).abs() < 1e-9, "{rate}");
        assert_eq!(
            growth.measured(start + Duration::from_millis(200), &reading(0.3, 0)),
            0.0
        );
        // From the last measurement, not the first.
        let rate = growth.measured(start + Duration::from_millis(250), &reading(0.35, 0));
        assert!((rate - 1.0).abs() < 1e-9, "{rate}");
        // At 0.8, 0.6 a second reaches the low share within the look-ahead,
        // 0.4 a second does not; nor does memory given back.
        assert!(low_ahead(0.8, 0.6));
        assert!(!low_ahead(0.8, 0.4));
        assert!(!low_ahead(0.8, -3.0));
    }

    /// Address space reserved but not held (thread stacks under a data
    /// limit, mitcad#7110) is no growth, nor is memory taken from what the
    /// limit counts already; memory held grows at the slower of the two.
    #[test]
    fn reserved_address_space_is_no_growth() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let counted = |share: f64, held: f64| MemoryReading {
            held,
            ..reading(share, 0)
        };
        let mut growth = MemoryGrowth::default();
        growth.measured(at(0), &counted(0.3, 0.2));
        // Reserved only.
        assert_eq!(growth.measured(at(100), &counted(0.5, 0.2)), 0.0);
        // The reserved memory taken into use.
        assert_eq!(growth.measured(at(200), &counted(0.5, 0.3)), 0.0);
        // 0.2 more counted, 0.1 of it held.
        let rate = growth.measured(at(300), &counted(0.7, 0.4));
        assert!((rate - 1.0).abs() < 1e-9, "{rate}");
    }

    /// A command whose memory jumps between two measurements (a boolean's
    /// threads all building their grids at once, mitcad#1493) is stopped
    /// below the low share: from 0.1 to 0.8 within any delay up to 1.4 s
    /// of the guard's thread.
    #[test]
    fn refused_while_the_memory_jumps() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let measure = move || {
            let n = counted.fetch_add(1, Ordering::SeqCst);
            reading(if n >= 1 { 0.8 } else { 0.1 }, 0)
        };
        let stopped = guarded(&monitor, measure, || {
            let start = Instant::now();
            while !monitor.is_cancelled() && start.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(5));
            }
            monitor.is_cancelled()
        });
        assert!(stopped, "the guard did not stop the command");
        assert_eq!(calls.load(Ordering::SeqCst), 2);
        assert!(
            monitor
                .cancel_reason()
                .is_some_and(|r| r.contains("growing too fast to go on) at 0.8"))
        );
    }

    /// Memory that grows slowly is left alone below the low share.
    #[test]
    fn slow_growth_leaves_the_command_alone() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let seen = Arc::clone(&calls);
        let measure = move || {
            let n = counted.fetch_add(1, Ordering::SeqCst);
            reading(0.3 + 0.0005 * n as f64, 0)
        };
        // At least 300 ms and until the guard measured a few times: on a
        // loaded machine its thread may not run within a fixed 300 ms
        // (0.94.0-rc8 on Windows: fewer than 3 measurements).
        let value = guarded(&monitor, measure, move || {
            let start = Instant::now();
            while (start.elapsed() < Duration::from_millis(300) || seen.load(Ordering::SeqCst) < 3)
                && start.elapsed() < Duration::from_secs(30)
            {
                std::thread::sleep(Duration::from_millis(5));
            }
            7
        });
        assert_eq!(value, 7);
        assert!(!monitor.is_cancelled());
        assert_eq!(monitor.cancel_reason(), None);
        assert!(calls.load(Ordering::SeqCst) >= 3);
    }

    /// An allocation in the kernel that fails while the command computes
    /// stops it, whatever the share.
    #[test]
    fn refused_after_a_failed_allocation() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let calls = Arc::new(AtomicUsize::new(0));
        let counted = Arc::clone(&calls);
        let measure = move || {
            let n = counted.fetch_add(1, Ordering::SeqCst);
            // Two failed before the command, a third during it.
            reading(0.1, if n >= 1 { 3 } else { 2 })
        };
        let stopped = guarded(&monitor, measure, || {
            let start = Instant::now();
            while !monitor.is_cancelled() && start.elapsed() < Duration::from_secs(30) {
                std::thread::sleep(Duration::from_millis(5));
            }
            monitor.is_cancelled()
        });
        assert!(stopped);
        assert!(
            monitor
                .cancel_reason()
                .is_some_and(|r| r.contains("an allocation in the geometry kernel failed"))
        );
    }

    /// With enough memory the command runs as without the guard.
    #[test]
    fn enough_memory_leaves_the_command_alone() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let value = guarded(
            &monitor,
            || reading(0.2, 0),
            || {
                std::thread::sleep(Duration::from_millis(250));
                42
            },
        );
        assert_eq!(value, 42);
        assert!(!monitor.is_cancelled());
        assert_eq!(monitor.cancel_reason(), None);
    }

    /// The user's cancel takes no reason; a monitor within another has
    /// the other's.
    #[test]
    fn cancel_reasons() {
        let user = RecomputeMonitor::new();
        user.cancel();
        user.cancel_because("late");
        assert!(user.is_cancelled());
        assert_eq!(user.cancel_reason(), None);

        let parent = Arc::new(RecomputeMonitor::new());
        let child = RecomputeMonitor::within(vec![Arc::clone(&parent)], None);
        assert_eq!(child.cancel_reason(), None);
        parent.cancel_because("out of memory");
        parent.cancel_because("second");
        assert!(child.is_cancelled());
        assert_eq!(child.cancel_reason().as_deref(), Some("out of memory"));
    }

    /// The commands that take no memory, free it or take work back run
    /// without the guard (mitcad#4281: Save's `mark_saved` refused at
    /// 2.2 GiB of 2.6 GiB ended the application); modelling, sketch and
    /// import commands do not.
    #[test]
    fn unguarded_commands() {
        for cmd in [
            "undo",
            "redo",
            "mark_saved",
            "set_version_release",
            "restore_command",
            "discard_command",
            "clear_cache",
        ] {
            assert!(unguarded(cmd), "{cmd} is guarded");
        }
        for cmd in [
            "add_feature",
            "recompute",
            "begin_command",
            "merge_undo",
            "import_file",
            "sketch.line",
            "sketch.delete",
            "export",
            "",
        ] {
            assert!(!unguarded(cmd), "{cmd} is not guarded");
        }
    }
}
