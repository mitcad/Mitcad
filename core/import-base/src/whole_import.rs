// SPDX-License-Identifier: MIT
//! The memory guard of an import as a whole (mitcad#6464), for the imports
//! that cannot give single items up as the `.f3d` replay does
//! ([`crate::memory_guard`]): the drawings, the `.3dm`, `.sldprt`,
//! `.sldasm` and XT files, FreeCAD's and SolidCraft's designs, and an
//! assembly's walk around its parts' own imports. A file too large for the
//! machine ended the process, in the application's Locate Missing File with
//! the unsaved work.
//!
//! [`watched`] measures the process before the import and every
//! [`MEMORY_POLL`] while it runs, with the limits and the look-ahead of the
//! other imports' guard. When the memory runs low it cancels the import's
//! monitor, so that the geometry kernel's long operations stop inside; the
//! import's loops ask [`stopped`] between their steps and end; the caller
//! takes the half of the import back ([`take_back`]) and says the guard's
//! reason. A part's import with a guard of its own runs [`paused`]: it gives
//! items up when the memory gets low and frees it again, which is no reason
//! to stop the assembly around it.

use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use mitcad_model::monitor::Cancelled;
use mitcad_model::monitor::memory_guard::{
    GuardedWork, MEMORY_POLL, MemoryGrowth, MemoryReading, refusal_at_start, refusal_for,
};
use mitcad_model::{Document, Kernel, RecomputeMonitor};

use crate::memory_guard::LOOK_AHEAD_FROM;

/// Judges the process's memory from one measurement to the next.
struct Judge {
    growth: MemoryGrowth,
    /// The growth at the measurement before.
    grew: f64,
    /// The allocations in the geometry kernel that had failed when last
    /// measured.
    failed_allocations: u64,
}

impl Judge {
    /// A judge from `reading` on: what came before is not the import's.
    fn starting(reading: &MemoryReading, now: Instant) -> Self {
        let mut growth = MemoryGrowth::default();
        growth.measured(now, reading.share);
        Self {
            growth,
            grew: 0.0,
            failed_allocations: reading.failed_allocations,
        }
    }

    /// Why the import is to stop at `reading`, or None. As the imports'
    /// other guard, it looks ahead only from [`LOOK_AHEAD_FROM`] of the
    /// limit on and at growth kept up over two measurements: a file read
    /// into one buffer is no growth to go on with. An allocation that
    /// failed below that share was one absurd request (a damaged body's),
    /// not the memory's end: that body fails alone.
    fn refusal(&mut self, reading: &MemoryReading, now: Instant) -> Option<String> {
        let grows = self.growth.measured(now, reading.share);
        let rate = grows.min(self.grew);
        self.grew = grows;
        let failed_before =
            std::mem::replace(&mut self.failed_allocations, reading.failed_allocations);
        if reading.share < LOOK_AHEAD_FROM {
            return None;
        }
        refusal_for(GuardedWork::Import, reading, failed_before, rate)
    }
}

/// An import being watched, shared with the guard's thread.
struct Watch {
    monitor: Arc<RecomputeMonitor>,
    /// Why the guard stopped it.
    refused: Mutex<Option<String>>,
    /// The imports with a guard of their own running inside it.
    paused: AtomicUsize,
    /// Whether one ran since the guard's thread last looked.
    was_paused: AtomicBool,
    /// The steps the import has asked at ([`stopped`]).
    steps: AtomicUsize,
    /// For tests: the step at which the memory counts as low.
    low_at: Option<usize>,
}

impl Watch {
    fn refuse(&self, reason: String) {
        {
            let mut refused = self.refused.lock().unwrap_or_else(PoisonError::into_inner);
            if refused.is_none() {
                *refused = Some(reason.clone());
            }
        }
        self.monitor.cancel_because(&reason);
    }

    fn refused(&self) -> Option<String> {
        self.refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// A step of the import: whether the guard has stopped it.
    fn step(&self) -> bool {
        let step = self.steps.fetch_add(1, Ordering::Relaxed) + 1;
        if self.low_at == Some(step) {
            let low = MemoryReading {
                share: 1.0,
                text: "a test's limit".to_owned(),
                failed_allocations: 0,
            };
            if let Some(reason) = refusal_at_start(GuardedWork::Import, &low) {
                self.refuse(reason);
            }
        }
        self.refused().is_some()
    }
}

thread_local! {
    /// The import being watched on this thread.
    static WATCHED: RefCell<Option<Arc<Watch>>> = const { RefCell::new(None) };
}

/// Names the import watched on this thread until dropped.
struct Watching(Option<Arc<Watch>>);

impl Watching {
    fn enter(watch: Arc<Watch>) -> Self {
        Self(WATCHED.with(|w| w.replace(Some(watch))))
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        let before = self.0.take();
        WATCHED.with(|w| *w.borrow_mut() = before);
    }
}

fn current() -> Option<Arc<Watch>> {
    WATCHED.with(|w| w.borrow().clone())
}

/// Whether the memory guard has stopped the import running on this thread:
/// an import's loops ask it before each step and end. False without a guard
/// and when the user cancelled the import.
pub fn stopped() -> bool {
    current().is_some_and(|w| w.step())
}

/// [`stopped`] as an error, for a step whose function can fail: a cancelled
/// computation's, in place of which [`watched`] gives the guard's reason.
pub fn check() -> Result<(), String> {
    if stopped() {
        Err(Cancelled::MESSAGE.to_owned())
    } else {
        Ok(())
    }
}

/// Runs `f`, an import with a memory guard of its own inside the one
/// running on this thread, whose guard does not look meanwhile and forgets
/// how the memory grew.
pub fn paused<T>(f: impl FnOnce() -> T) -> T {
    struct Pause(Arc<Watch>);
    impl Drop for Pause {
        fn drop(&mut self) {
            self.0.paused.fetch_sub(1, Ordering::SeqCst);
        }
    }
    let _pause = current().map(|watch| {
        watch.paused.fetch_add(1, Ordering::SeqCst);
        watch.was_paused.store(true, Ordering::SeqCst);
        Pause(watch)
    });
    f()
}

/// Runs `f`, an import computing with `monitor` on this thread, while
/// `measure` is asked for the process's memory. Err with the reason, in
/// words for the user, when the guard stopped it: `f` was not run, or what
/// it did (whatever it returned) is to be taken back ([`take_back`]).
/// `low_at`: for tests, the step ([`stopped`]) at which the memory counts as
/// low.
pub fn watched<T>(
    monitor: &Arc<RecomputeMonitor>,
    mut measure: impl FnMut() -> MemoryReading + Send + 'static,
    low_at: Option<usize>,
    f: impl FnOnce() -> T,
) -> Result<T, String> {
    let first = measure();
    if let Some(reason) = refusal_at_start(GuardedWork::Import, &first) {
        return Err(reason);
    }
    let mut judge = Judge::starting(&first, Instant::now());
    let watch = Arc::new(Watch {
        monitor: Arc::clone(monitor),
        refused: Mutex::new(None),
        paused: AtomicUsize::new(0),
        was_paused: AtomicBool::new(false),
        steps: AtomicUsize::new(0),
        low_at,
    });
    let (done, finished) = mpsc::channel::<()>();
    let shared = Arc::clone(&watch);
    let guard = std::thread::Builder::new()
        .name("mitcad-import-memory".to_owned())
        .stack_size(1 << 20)
        .spawn(move || {
            while matches!(
                finished.recv_timeout(MEMORY_POLL),
                Err(RecvTimeoutError::Timeout)
            ) {
                let was_paused = shared.was_paused.swap(false, Ordering::SeqCst);
                if shared.paused.load(Ordering::SeqCst) > 0 {
                    shared.was_paused.store(true, Ordering::SeqCst);
                    continue;
                }
                let reading = measure();
                let now = Instant::now();
                if was_paused {
                    judge = Judge::starting(&reading, now);
                }
                if let Some(reason) = judge.refusal(&reading, now) {
                    // (A part's import may have started while it measured.)
                    if shared.paused.load(Ordering::SeqCst) == 0 {
                        shared.refuse(reason);
                        break;
                    }
                }
            }
        });
    // (Without the thread, the import runs as it did without a guard.)
    let result = {
        let _watching = Watching::enter(Arc::clone(&watch));
        f()
    };
    drop(done);
    if let Ok(guard) = guard {
        let _ = guard.join();
    }
    match watch.refused() {
        Some(reason) => Err(reason),
        None => Ok(result),
    }
}

/// Takes back what an import that was stopped, or failed part way, did to
/// `doc`: its undo steps after the first `depth`, as one, not kept for redo.
/// Not stopped by the document's monitor, which the guard cancelled. (An
/// undo per step instead leaves on the redo stack the steps that need no
/// evaluation, mitcad#6663.)
/// The import's steps cleared Redo: the caller has the steps that were there
/// before it ([`Document::set_redo_aside`]) and puts them back (mitcad#6674).
pub fn take_back<K: Kernel>(doc: &mut Document<K>, depth: usize) {
    let monitor = doc.monitor().cloned();
    doc.set_monitor(None);
    doc.merge_undo(depth, "Import");
    while doc.undo_depth() > depth && matches!(doc.try_undo_dropping(), Ok(Some(_))) {}
    doc.set_monitor(monitor);
}

#[cfg(test)]
mod tests {
    use super::*;
    use mitcad_model::testing::MockKernel;
    use mitcad_model::{ComponentUid, Transform};
    use std::time::Duration;

    fn reading(share: f64, failed_allocations: u64) -> MemoryReading {
        MemoryReading {
            share,
            text: format!("{share:.1} GiB of 1.0 GiB (a limit)"),
            failed_allocations,
        }
    }

    fn add(doc: &mut Document<MockKernel>, name: &str) {
        doc.add_component(Some(name), ComponentUid::ROOT, Transform::IDENTITY)
            .expect("the component is added");
    }

    fn components(doc: &Document<MockKernel>) -> usize {
        doc.assembly().components.len()
    }

    /// An import whose memory runs low half-way ends at its next step, says
    /// that the file needs more memory than there is, and leaves nothing
    /// behind: the design and its undo steps are as they were, and Redo
    /// does not offer the half that was taken back but the step the user
    /// undid before the import (mitcad#6674).
    #[test]
    fn an_import_stopped_half_way_is_undone_as_a_whole() {
        let mut doc = Document::new(MockKernel::default());
        add(&mut doc, "Mine");
        add(&mut doc, "Undone");
        doc.undo().expect("the user's step is undone");
        let (depth, before) = (doc.undo_depth(), components(&doc));
        let redo = doc.redo_revision();
        assert!(redo.is_some());
        let aside = doc.set_redo_aside();
        let monitor = Arc::new(RecomputeMonitor::new());
        let mut placed = 0;
        let result = watched(
            &monitor,
            || reading(0.1, 0),
            Some(3),
            || {
                for i in 0..10 {
                    if stopped() {
                        break;
                    }
                    add(&mut doc, &format!("Part {i}"));
                    placed += 1;
                }
            },
        );
        let reason = result.expect_err("the import was not stopped");
        assert!(
            reason.starts_with(
                "the file could not be imported because it needs more memory than the system \
                 has left: the import was stopped at "
            ),
            "{reason}"
        );
        assert!(monitor.is_cancelled(), "the kernel was not told");
        assert_eq!(placed, 2);
        assert_eq!(components(&doc), before + 2);
        doc.set_monitor(Some(monitor));
        take_back(&mut doc, depth);
        assert_eq!((doc.undo_depth(), components(&doc)), (depth, before));
        assert_eq!(doc.redo_label(), None);
        doc.put_redo_back(aside);
        assert_eq!(doc.redo_revision(), redo);
        assert!(doc.redo().is_some());
        assert_eq!(components(&doc), before + 1);
        // The import after it is not stopped, nor is a step outside one.
        assert!(!stopped());
        assert_eq!(check(), Ok(()));
    }

    /// Low before it starts, the import is not run at all; with memory
    /// enough its result is given.
    #[test]
    fn an_import_is_not_started_without_memory() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let mut ran = false;
        let refused = watched(&monitor, || reading(0.9, 0), None, || ran = true);
        assert!(refused.is_err_and(|r| r.contains("0.9 GiB of 1.0 GiB (a limit)")));
        assert!(!ran);
        assert_eq!(watched(&monitor, || reading(0.2, 0), None, || 7), Ok(7));
        assert!(!monitor.is_cancelled());
    }

    /// The guard's thread stops an import whose memory runs low while it
    /// works, but not while a part's import with a guard of its own runs
    /// inside it.
    #[test]
    fn the_guard_looks_away_from_a_part_with_its_own_guard() {
        let share = Arc::new(Mutex::new(0.1));
        let (measured, looks) = (Arc::clone(&share), Arc::new(AtomicUsize::new(0)));
        let counted = Arc::clone(&looks);
        let set = |value: f64| *share.lock().unwrap() = value;
        // Until the guard has measured twice more, at most 30 s.
        let looked = || {
            let (from, start) = (looks.load(Ordering::SeqCst), Instant::now());
            while looks.load(Ordering::SeqCst) < from + 2
                && !stopped()
                && start.elapsed() < Duration::from_secs(30)
            {
                std::thread::sleep(Duration::from_millis(2));
            }
        };
        let monitor = Arc::new(RecomputeMonitor::new());
        let result = watched(
            &monitor,
            move || {
                counted.fetch_add(1, Ordering::SeqCst);
                reading(*measured.lock().unwrap(), 0)
            },
            None,
            || {
                looked();
                paused(|| {
                    set(0.95);
                    std::thread::sleep(MEMORY_POLL * 4);
                    // The part's import gave its items up.
                    set(0.6);
                });
                looked();
                assert!(!stopped(), "stopped for a part's import");
                set(0.95);
                looked();
                stopped()
            },
        );
        assert!(result.is_err(), "low memory was let through");
    }

    /// One large buffer and an absurd request that failed while half of the
    /// memory is free stop nothing; growth kept up and an allocation that
    /// failed near the limit do.
    #[test]
    fn what_stops_an_import() {
        let start = Instant::now();
        let at = |ms: u64| start + Duration::from_millis(ms);
        let mut judge = Judge::starting(&reading(0.1, 0), start);
        assert_eq!(judge.refusal(&reading(0.6, 0), at(20)), None);
        assert_eq!(judge.refusal(&reading(0.6, 0), at(40)), None);
        assert_eq!(judge.refusal(&reading(0.3, 1), at(60)), None);
        assert_eq!(judge.refusal(&reading(0.4, 1), at(80)), None);
        let grows = judge.refusal(&reading(0.6, 1), at(100)).expect("grows on");
        assert!(grows.contains("growing too fast"), "{grows}");
        let mut judge = Judge::starting(&reading(0.7, 1), start);
        let failed = judge.refusal(&reading(0.7, 2), at(1000)).expect("failed");
        assert!(failed.contains("an allocation"), "{failed}");
        let mut judge = Judge::starting(&reading(0.8, 0), start);
        assert!(judge.refusal(&reading(0.86, 0), at(1000)).is_some());
    }
}
