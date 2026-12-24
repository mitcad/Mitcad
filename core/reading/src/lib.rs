// SPDX-License-Identifier: MIT
//! The steps and the stop of a long read of a file (mitcad#6090).
//!
//! Reading a large design package takes minutes on several threads, deep in
//! readers that return no errors for "stop". Whoever watches such a read
//! (the `.f3d` import, `mitcad_import::read_watch`) runs it with
//! [`run`] on a [`Reading`]. The readers' loops call [`step`] or, where a
//! turn takes well under a microsecond, [`tick`]: that counts the read's
//! progress, and once [`Reading::stop`] was called it ends the read there.
//!
//! The end is an unwinding with [`Stopped`] as its payload, so that nothing
//! between the loop and [`run`] has to pass it on: every value of the read
//! is dropped on the way, and [`run`] returns `Err(Stopped)`. It starts
//! with `resume_unwind`, which calls no panic hook, so it leaves no message
//! and no crash note. A thread the read starts works on the same reading
//! once it has [`enter`]ed it, and hands its end on as it does a panic
//! (`std::thread::scope`, `join`).
//!
//! Without a reading on the thread both calls do nothing but look for one.

use std::cell::{Cell, RefCell};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// A read that can be watched and stopped from another thread.
#[derive(Debug, Default)]
pub struct Reading {
    steps: AtomicU64,
    stop: AtomicBool,
}

/// The read was stopped ([`Reading::stop`]) and ended at its next step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stopped;

impl Reading {
    pub fn new() -> Arc<Self> {
        Arc::new(Self::default())
    }

    /// How far the read has come: a value that changes is progress.
    pub fn steps(&self) -> u64 {
        self.steps.load(Ordering::Relaxed)
    }

    /// Asks the read to end at its next step, on each of its threads.
    pub fn stop(&self) {
        self.stop.store(true, Ordering::SeqCst);
    }

    /// Whether the read was asked to end.
    pub fn stopped(&self) -> bool {
        self.stop.load(Ordering::SeqCst)
    }
}

/// How many [`tick`]s of a thread are one [`step`].
pub const TICKS_PER_STEP: u32 = 1024;

thread_local! {
    /// The reading this thread works on.
    static CURRENT: RefCell<Option<Arc<Reading>>> = const { RefCell::new(None) };
    static TICKS: Cell<u32> = const { Cell::new(0) };
}

/// The reading this thread works on, for the threads it starts ([`enter`]).
pub fn current() -> Option<Arc<Reading>> {
    CURRENT.with(|c| c.borrow().clone())
}

/// While it lives, this thread works on a reading ([`enter`]).
#[must_use]
pub struct Entered(Option<Arc<Reading>>);

/// This thread works on `reading` until the result is dropped, then on the
/// one before it (none, usually).
pub fn enter(reading: Option<Arc<Reading>>) -> Entered {
    Entered(CURRENT.with(|c| c.replace(reading)))
}

impl Drop for Entered {
    fn drop(&mut self) {
        let before = self.0.take();
        CURRENT.with(|c| *c.borrow_mut() = before);
    }
}

/// The read moved on; ends it when it was asked to stop. For a loop whose
/// turns take a microsecond or more.
pub fn step() {
    let stopped = CURRENT.with(|c| {
        c.borrow().as_ref().is_some_and(|reading| {
            reading.steps.fetch_add(1, Ordering::Relaxed);
            reading.stopped()
        })
    });
    // (A value dropped on the way out may read too.)
    if stopped && !std::thread::panicking() {
        resume_unwind(Box::new(Stopped));
    }
}

/// [`step`] once in [`TICKS_PER_STEP`] calls of this thread: for the small
/// functions every reader's loop goes through.
#[inline]
pub fn tick() {
    TICKS.with(|t| {
        let n = (t.get() + 1) % TICKS_PER_STEP;
        t.set(n);
        if n == 0 {
            step();
        }
    });
}

/// Runs `read` on `reading`: its result, or [`Stopped`] when it ended
/// because of [`Reading::stop`]. A panic of `read` goes on.
pub fn run<T>(reading: &Arc<Reading>, read: impl FnOnce() -> T) -> Result<T, Stopped> {
    let _entered = enter(Some(Arc::clone(reading)));
    match catch_unwind(AssertUnwindSafe(read)) {
        Ok(result) => Ok(result),
        Err(payload) if payload.is::<Stopped>() => Err(Stopped),
        Err(payload) => resume_unwind(payload),
    }
}

/// Runs `work`, a share of the read on a thread that nobody joins by hand
/// (`std::thread::scope` waits for it), on `reading` ([`current`] of the
/// thread that starts it). A stop ends the share quietly: the scope would
/// take its unwinding for a panic. The thread that started it calls
/// [`step`] after the scope, and ends there.
pub fn share(reading: Option<Arc<Reading>>, work: impl FnOnce()) {
    match reading {
        Some(reading) => {
            let _ = run(&reading, work);
        }
        None => work(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A stop that only a scoped thread meets is no panic of the scope: the
    /// read ends at the step after it.
    #[test]
    fn a_stopped_share_ends_quietly() {
        let reading = Reading::new();
        let mut after_scope = false;
        let mut after_step = false;
        let ended = run(&reading, || {
            let shared = current();
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    share(shared, || {
                        reading.stop();
                        step();
                    });
                });
            });
            after_scope = true;
            step();
            after_step = true;
        });
        assert_eq!(ended, Err(Stopped));
        assert!(after_scope && !after_step);
        // Without a reading the share is just run.
        let mut ran = false;
        share(None, || ran = true);
        assert!(ran);
    }

    #[test]
    fn a_read_counts_its_steps_and_ends_with_its_result() {
        let reading = Reading::new();
        let sum = run(&reading, || {
            (0..10u32).fold(0, |sum, k| {
                step();
                sum + k
            })
        });
        assert_eq!(sum, Ok(45));
        assert_eq!(reading.steps(), 10);
        // Off the reading nothing counts.
        step();
        assert_eq!(reading.steps(), 10);
        assert!(current().is_none());
    }

    #[test]
    fn a_tick_is_a_step_now_and_then() {
        let reading = Reading::new();
        let done = run(&reading, || {
            for _ in 0..5 * TICKS_PER_STEP {
                tick();
            }
        });
        assert_eq!(done, Ok(()));
        assert_eq!(reading.steps(), 5);
    }

    /// A stopped read ends at its next step and drops what it held.
    #[test]
    fn a_stopped_read_ends_at_its_next_step_and_holds_nothing() {
        let reading = Reading::new();
        let held = Arc::new(());
        let inside = Arc::clone(&held);
        let mut turns = 0;
        let ended: Result<(), Stopped> = run(&reading, || {
            let _data = inside;
            loop {
                turns += 1;
                if turns == 3 {
                    reading.stop();
                }
                step();
            }
        });
        assert_eq!(ended, Err(Stopped));
        assert_eq!(turns, 3);
        assert_eq!(Arc::strong_count(&held), 1);
        assert!(current().is_none());
    }

    /// The threads of a read end with it, those waiting for them too.
    #[test]
    fn a_stop_ends_the_threads_of_the_read() {
        let reading = Reading::new();
        let ended = run(&reading, || {
            let shared = current();
            std::thread::scope(|scope| {
                let threads: Vec<_> = (0..3)
                    .map(|_| {
                        let shared = shared.clone();
                        scope.spawn(move || -> u32 {
                            let _entered = enter(shared);
                            loop {
                                step();
                                std::thread::yield_now();
                            }
                        })
                    })
                    .collect();
                while reading.steps() < 30 {
                    std::thread::yield_now();
                }
                reading.stop();
                for thread in threads {
                    if let Err(payload) = thread.join() {
                        resume_unwind(payload);
                    }
                }
            });
        });
        assert_eq!(ended, Err(Stopped));
    }

    #[test]
    fn another_panic_goes_on() {
        let reading = Reading::new();
        let caught = catch_unwind(AssertUnwindSafe(|| {
            let _: Result<(), Stopped> =
                run(&reading, || resume_unwind(Box::new("a reader's bug")));
        }));
        let payload = caught.expect_err("the panic goes on");
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"a reader's bug"));
        assert!(current().is_none());
    }
}
