// SPDX-License-Identifier: MIT
//! Kernel calls given up by a Cancel or the time limit (mitcad#1917).
//!
//! A kernel call cannot be interrupted from outside, and some of OCCT's
//! algorithms never look at their progress range (the fillet's and the
//! chamfer's `Build`): a call that does not return held the recompute, and
//! with it the application's Cancel, for good (a rounding whose corners meet
//! in the middle of its edge, mitcad#1819). Such calls run here on a thread
//! of their own ([`abandonable`]) while the evaluation's thread waits for
//! them. It takes the call's result when it comes, and gives the call up
//! once the recompute's monitor is cancelled (the user's Cancel, the MCP
//! cancel, the memory guard, the import's watchdog and deadlines) or once
//! the call has run for the kernel's time limit ([`kernel_time_limit`]): a
//! cancel fails the call as cancelled, the limit with
//! [`time_limit_message`], a failure in words for the feature.
//!
//! A call given up goes on on its thread, since the kernel's state cannot
//! be torn down under it, with its own monitor cancelled: the geometry's
//! own steps and the algorithms that look at a progress range stop at
//! their next check, and the call's result is dropped when it returns. One
//! that loops for good keeps a processor busy until the process ends. It
//! shares its input shapes with the work that goes on, as the import's
//! definitions evaluated on other threads do (mitcad#95). While one runs,
//! a process ends without its static destructors (`abandoned_imports`, as
//! after the import's given-up tries, mitcad#82).
//!
//! What a call's thread needs of the kernel comes as [`KernelCalls`]
//! (mitcad#4444): the bridges' OCCT kernel (`core/ffi/src/kernel/abandon.rs`,
//! which lists the calls run here) gives its cancel scopes, its crash
//! handlers and the import's worker stack, so that the time limit, the
//! cancel and the count of calls given up live here, below the bridges,
//! where their tests run.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::kernel::KernelError;
use crate::monitor::RecomputeMonitor;

/// What a kernel call's own thread needs of the kernel ([`abandonable`]).
pub trait KernelCalls: Copy + Send + 'static {
    /// What the call's progress ticks (the bridges: the progress of the
    /// `.f3d` import running on the evaluation's thread, for its watchdog).
    type Progress: Clone + Send + 'static;

    /// What stops this thread's kernel calls now: the monitor of the
    /// interruptible scope it runs in ([`KernelCalls::interruptible`]),
    /// with its progress; None outside one.
    fn current(&self) -> Option<(Arc<RecomputeMonitor>, Option<Self::Progress>)>;

    /// Prepares a call's own thread before the call runs there (the
    /// bridges: OCCT's crash handlers).
    fn start_thread(&self);

    /// Runs `call` with this thread's kernel calls stopping once `monitor`
    /// is cancelled, their progress ticking `progress`, and with
    /// [`KernelCalls::current`] giving them while it runs.
    fn interruptible(
        &self,
        monitor: &Arc<RecomputeMonitor>,
        progress: Option<Self::Progress>,
        call: &mut dyn FnMut(),
    );

    /// The stack of a call's own thread, in bytes (the bridges: the
    /// import's worker stack).
    fn stack_size(&self) -> usize;
}

/// The kernel's time limit when none is set: far longer than any operation
/// that finishes takes (minutes for the largest booleans and roundings),
/// far shorter than a user waits for one that does not.
pub const DEFAULT_TIME_LIMIT: Duration = Duration::from_secs(300);

/// The environment variable that sets the kernel's time limit in seconds
/// (0 for none) for the whole process.
pub const TIME_LIMIT_VARIABLE: &str = "MITCAD_KERNEL_TIME_LIMIT";

/// For tests: the environment variable that makes every call run here first
/// wait this many seconds without looking at any cancel or limit, as a call
/// that does not return (a fillet whose corners meet in the middle of its
/// edge, mitcad#1819, before it was refused).
pub const TEST_HANG_VARIABLE: &str = "MITCAD_TEST_KERNEL_HANG";

/// How often the waiting thread looks at the monitor and the clock.
const POLL: Duration = Duration::from_millis(10);

/// Not read from the environment yet.
const UNSET: u64 = u64::MAX;

/// The kernel's time limit in milliseconds, 0 for none.
static LIMIT_MS: AtomicU64 = AtomicU64::new(UNSET);

/// The test hang in milliseconds, 0 for none.
static TEST_HANG_MS: AtomicU64 = AtomicU64::new(UNSET);

/// The calls given up that still run.
static ABANDONED: AtomicUsize = AtomicUsize::new(0);

/// Milliseconds of a time in seconds from the environment; `default` when
/// it is missing or not a number of seconds.
fn read_ms(variable: &str, default: Duration) -> u64 {
    std::env::var(variable)
        .ok()
        .and_then(|text| text.trim().parse::<f64>().ok())
        .filter(|seconds| seconds.is_finite() && *seconds >= 0.0)
        .map_or_else(
            || u64::try_from(default.as_millis()).unwrap_or(u64::MAX - 1),
            |seconds| (seconds * 1000.0).round().min((u64::MAX - 1) as f64) as u64,
        )
}

/// A setting in milliseconds, read from `variable` the first time.
fn setting(value: &AtomicU64, variable: &str, default: Duration) -> Option<Duration> {
    let mut ms = value.load(Ordering::Relaxed);
    if ms == UNSET {
        let read = read_ms(variable, default);
        ms = match value.compare_exchange(UNSET, read, Ordering::Relaxed, Ordering::Relaxed) {
            Ok(_) => read,
            Err(set) => set,
        };
    }
    (ms > 0).then(|| Duration::from_millis(ms))
}

/// How long a kernel call run by [`abandonable`] may take before it is given
/// up and fails with [`time_limit_message`]; None for no limit. From
/// [`TIME_LIMIT_VARIABLE`] (seconds, 0 for none), else
/// [`DEFAULT_TIME_LIMIT`], unless [`set_kernel_time_limit`] set it. On the
/// wall clock: a hard limit a person can count on, far above what a call
/// that returns takes on a busy machine too.
pub fn kernel_time_limit() -> Option<Duration> {
    THREAD_SETTINGS.with(|s| s.get()).map_or_else(
        || setting(&LIMIT_MS, TIME_LIMIT_VARIABLE, DEFAULT_TIME_LIMIT),
        |(limit, _)| limit,
    )
}

/// Milliseconds of a setting, 0 for none.
fn as_ms(time: Option<Duration>) -> u64 {
    time.map_or(0, |t| {
        u64::try_from(t.as_millis()).unwrap_or(u64::MAX - 1).max(1)
    })
}

/// Sets the kernel's time limit for the whole process (None for none).
pub fn set_kernel_time_limit(limit: Option<Duration>) {
    LIMIT_MS.store(as_ms(limit), Ordering::Relaxed);
}

/// For tests: the hang of [`TEST_HANG_VARIABLE`], or the one
/// [`set_test_hang`] set.
fn test_hang_time() -> Option<Duration> {
    THREAD_SETTINGS.with(|s| s.get()).map_or_else(
        || setting(&TEST_HANG_MS, TEST_HANG_VARIABLE, Duration::ZERO),
        |(_, hang)| hang,
    )
}

/// For tests: every call run by [`abandonable`] in the whole process first
/// waits `hang` without looking at any cancel or limit, as a kernel call
/// that does not return (None: none, as without [`TEST_HANG_VARIABLE`]).
#[doc(hidden)]
pub fn set_test_hang(hang: Option<Duration>) {
    TEST_HANG_MS.store(as_ms(hang), Ordering::Relaxed);
}

thread_local! {
    /// For tests: the time limit and the test hang of the calls made on
    /// this thread, in place of the process's ([`with_test_settings`]).
    static THREAD_SETTINGS: std::cell::Cell<Option<(Option<Duration>, Option<Duration>)>> =
        const { std::cell::Cell::new(None) };
}

/// For tests: runs `f` with the time limit `limit` and the test hang `hang`
/// for the calls it makes on this thread only, so that tests running beside
/// each other in one process keep the process's settings.
#[doc(hidden)]
pub fn with_test_settings<R>(
    limit: Option<Duration>,
    hang: Option<Duration>,
    f: impl FnOnce() -> R,
) -> R {
    struct Restore(Option<(Option<Duration>, Option<Duration>)>);
    impl Drop for Restore {
        fn drop(&mut self) {
            THREAD_SETTINGS.with(|s| s.set(self.0));
        }
    }
    let _restore = Restore(THREAD_SETTINGS.with(|s| s.replace(Some((limit, hang)))));
    f()
}

/// Waits a test hang, deaf to every cancel.
fn test_hang(hang: Option<Duration>) {
    if let Some(hang) = hang {
        std::thread::sleep(hang);
    }
}

/// How many calls given up still run: their kernel call has not returned.
pub fn abandoned_kernel_calls() -> usize {
    ABANDONED.load(Ordering::SeqCst)
}

/// The failure of a call given up at the time limit, for the feature: what
/// went wrong in words (mitcad#1917). `limit` in whole seconds, at least 1.
pub fn time_limit_message(limit: Duration) -> String {
    let seconds = limit.as_secs_f64().round().max(1.0);
    format!("the geometry kernel did not finish within {seconds} s; the operation was given up")
}

/// The failure of a call given up on a cancel (as the geometry's own
/// `Cancelled`): the recompute drops it as cancelled.
pub const CANCELLED_MESSAGE: &str = "the operation was cancelled";

/// The failure of a call that panicked or whose thread ended without its
/// result.
const ENDED_MESSAGE: &str = "the geometry kernel's operation ended unexpectedly";

/// Where a call is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum State {
    Running,
    /// Given up while running: counted in [`ABANDONED`] until it returns.
    Abandoned,
    Done,
}

fn lock(state: &Mutex<State>) -> std::sync::MutexGuard<'_, State> {
    state.lock().unwrap_or_else(PoisonError::into_inner)
}

/// Runs `call`, a kernel call that may not return, so that the evaluation's
/// thread can give it up (see the module): with the monitor of the
/// interruptible scope it runs in ([`KernelCalls::current`]), it fails as
/// cancelled within [`POLL`] of a cancel; after [`kernel_time_limit`] it
/// fails with [`time_limit_message`]. Without a monitor and a limit it runs
/// on this thread. `call` runs on a thread of the kernel's stack
/// ([`KernelCalls::stack_size`]), started by the kernel
/// ([`KernelCalls::start_thread`]), its geometry stopped by the monitor and
/// by its being given up ([`KernelCalls::interruptible`]); a panic in it is
/// its failure.
pub fn abandonable<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    abandonable_within(hooks, kernel_time_limit(), call)
}

/// As [`abandonable`], but given up on a cancel only, never at the
/// kernel's time limit: for a call whose valid runs can take longer than
/// the limit (a tapered extrusion of an outline of hundreds of segments,
/// whose walls meet, took minutes, mitcad#2881), so that no limit tells a
/// slow one from one that does not return, while a Cancel still returns
/// control at once (mitcad#4673). Without a monitor it runs on this
/// thread.
pub fn abandonable_on_cancel<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    abandonable_within(hooks, None, call)
}

/// [`abandonable`] with the time limit `limit` (None for none).
fn abandonable_within<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    limit: Option<Duration>,
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    let stopping = hooks.current();
    let hang = test_hang_time();
    if stopping.is_none() && limit.is_none() {
        test_hang(hang);
        return call();
    }
    let (monitor, progress) = match stopping {
        Some((monitor, progress)) => (Some(monitor), progress),
        None => (None, None),
    };
    // The call's own monitor: cancelled with the evaluation's, and when
    // the call is given up, so that the geometry's operations inside stop.
    let own = Arc::new(RecomputeMonitor::within(
        monitor.iter().cloned().collect(),
        None,
    ));
    let state = Arc::new(Mutex::new(State::Running));
    let (sender, receiver) = mpsc::sync_channel::<Result<T, KernelError>>(1);
    let call = Arc::new(Mutex::new(Some(call)));
    let started = {
        let own = Arc::clone(&own);
        let state = Arc::clone(&state);
        let call = Arc::clone(&call);
        std::thread::Builder::new()
            .name("mitcad-kernel-call".to_owned())
            .stack_size(hooks.stack_size())
            .spawn(move || {
                hooks.start_thread();
                let taken = call.lock().unwrap_or_else(PoisonError::into_inner).take();
                let result = taken.map_or_else(
                    || Err(KernelError::failed(CANCELLED_MESSAGE)),
                    |call| {
                        catch_unwind(AssertUnwindSafe(|| {
                            let mut call = Some(call);
                            let mut result = None;
                            hooks.interruptible(&own, progress, &mut || {
                                test_hang(hang);
                                if let Some(call) = call.take() {
                                    result = Some(call());
                                }
                            });
                            result.unwrap_or_else(|| Err(KernelError::failed(ENDED_MESSAGE)))
                        }))
                        .unwrap_or_else(|_| Err(KernelError::failed(ENDED_MESSAGE)))
                    },
                );
                // (Sent before the call counts as done: a waiter that finds
                // it done finds its result.)
                let _ = sender.send(result);
                let mut state = lock(&state);
                if *state == State::Abandoned {
                    ABANDONED.fetch_sub(1, Ordering::SeqCst);
                }
                *state = State::Done;
            })
    };
    if started.is_err() {
        // No stack for the thread: the call runs here, as before.
        let taken = call.lock().unwrap_or_else(PoisonError::into_inner).take();
        return match taken {
            Some(call) => {
                test_hang(hang);
                call()
            }
            None => Err(KernelError::failed(CANCELLED_MESSAGE)),
        };
    }
    let start = Instant::now();
    loop {
        match receiver.recv_timeout(POLL) {
            Ok(result) => return result,
            Err(RecvTimeoutError::Disconnected) => {
                return Err(KernelError::failed(ENDED_MESSAGE));
            }
            Err(RecvTimeoutError::Timeout) => {}
        }
        let cancelled = monitor.as_ref().is_some_and(|m| m.is_cancelled());
        let over = limit.filter(|limit| start.elapsed() >= *limit);
        if !cancelled && over.is_none() {
            continue;
        }
        {
            let mut state = lock(&state);
            if *state == State::Running {
                *state = State::Abandoned;
                ABANDONED.fetch_add(1, Ordering::SeqCst);
            }
        }
        own.cancel();
        // A call that returned meanwhile: its result.
        if let Ok(result) = receiver.try_recv() {
            let mut state = lock(&state);
            if *state == State::Abandoned {
                ABANDONED.fetch_sub(1, Ordering::SeqCst);
                *state = State::Done;
            }
            drop(state);
            if !cancelled {
                return result;
            }
        }
        return Err(match over {
            Some(limit) if !cancelled => KernelError::Failed(time_limit_message(limit)),
            _ => KernelError::failed(CANCELLED_MESSAGE),
        });
    }
}

#[cfg(test)]
mod tests {
    //! The time limit, the cancel and the count of calls given up, with a
    //! kernel of the tests' own that only keeps the monitor; in the
    //! bridges' crate, where they were first, these tests never ran
    //! (mitcad#4444).
    use super::*;
    use std::cell::{Cell, RefCell};

    thread_local! {
        /// The monitors of the tests' interruptible scopes on this thread.
        static CURRENT: RefCell<Vec<Arc<RecomputeMonitor>>> = const { RefCell::new(Vec::new()) };
        /// Whether this thread was started as a call's own.
        static STARTED: Cell<bool> = const { Cell::new(false) };
    }

    /// The tests' kernel: its interruptible scopes name their monitor, as
    /// the bridges' cancel scopes do.
    #[derive(Clone, Copy)]
    struct Plain;

    impl KernelCalls for Plain {
        type Progress = ();

        fn current(&self) -> Option<(Arc<RecomputeMonitor>, Option<()>)> {
            CURRENT
                .with(|c| c.borrow().last().cloned())
                .map(|m| (m, None))
        }

        fn start_thread(&self) {
            STARTED.with(|s| s.set(true));
        }

        fn interruptible(
            &self,
            monitor: &Arc<RecomputeMonitor>,
            _progress: Option<()>,
            call: &mut dyn FnMut(),
        ) {
            interruptible(monitor, call);
        }

        fn stack_size(&self) -> usize {
            1 << 20
        }
    }

    /// Runs `f` in an interruptible scope of `monitor`.
    fn interruptible<R>(monitor: &Arc<RecomputeMonitor>, f: impl FnOnce() -> R) -> R {
        CURRENT.with(|c| c.borrow_mut().push(Arc::clone(monitor)));
        let result = f();
        CURRENT.with(|c| {
            c.borrow_mut().pop();
        });
        result
    }

    /// The calls given up are counted in the whole process: one test that
    /// counts them at a time.
    static COUNTING: Mutex<()> = Mutex::new(());

    /// Waits until the calls earlier tests gave up have returned.
    fn settle() {
        let deadline = Instant::now() + Duration::from_secs(10);
        while abandoned_kernel_calls() > 0 && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    #[test]
    fn a_call_that_returns_gives_its_result() {
        with_test_settings(Some(Duration::from_secs(60)), None, || {
            assert_eq!(abandonable(Plain, || Ok(7)), Ok(7));
            assert_eq!(
                abandonable::<_, i32>(Plain, || Err(KernelError::failed("no"))),
                Err(KernelError::failed("no"))
            );
            let monitor = Arc::new(RecomputeMonitor::new());
            let got = interruptible(&monitor, || abandonable(Plain, || Ok("yes")));
            assert_eq!(got, Ok("yes"));
        });
        // Without a monitor and a limit, on this thread.
        let here = std::thread::current().id();
        let ran = with_test_settings(None, None, || {
            abandonable(Plain, move || Ok(std::thread::current().id()))
        });
        assert_eq!(ran, Ok(here));
    }

    /// A call on a thread of its own runs on a thread the kernel started,
    /// in an interruptible scope of its own monitor, which the
    /// evaluation's cancel cancels; a panic in it is its failure.
    #[test]
    fn a_call_runs_on_a_thread_the_kernel_prepared() {
        let monitor = Arc::new(RecomputeMonitor::new());
        let seen = with_test_settings(None, None, || {
            interruptible(&monitor, || {
                abandonable(Plain, || {
                    let own = Plain.current().map(|(m, _)| m);
                    Ok((STARTED.with(Cell::get), own))
                })
            })
        });
        let (started, own) = seen.unwrap();
        assert!(started);
        let own = own.expect("the call's own monitor");
        assert!(!Arc::ptr_eq(&own, &monitor));
        assert!(!own.is_cancelled());
        monitor.cancel();
        assert!(own.is_cancelled());
        let panicked = with_test_settings(Some(Duration::from_secs(60)), None, || {
            abandonable::<_, i32>(Plain, || panic!("a kernel call that panics"))
        });
        assert_eq!(panicked, Err(KernelError::failed(ENDED_MESSAGE)));
    }

    #[test]
    fn a_cancel_gives_up_a_call_that_does_not_return_at_once() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let monitor = Arc::new(RecomputeMonitor::new());
        let canceller = {
            let monitor = Arc::clone(&monitor);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                monitor.cancel();
                Instant::now()
            })
        };
        let before = abandoned_kernel_calls();
        let got = with_test_settings(None, Some(Duration::from_secs(2)), || {
            interruptible(&monitor, || abandonable(Plain, || Ok(1)))
        });
        let returned = Instant::now();
        let cancelled = canceller.join().unwrap();
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        assert!(
            returned.duration_since(cancelled) < Duration::from_secs(1),
            "returned {:?} after the cancel",
            returned.duration_since(cancelled)
        );
        assert!(abandoned_kernel_calls() > before);
    }

    #[test]
    fn the_time_limit_fails_a_call_in_words() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        let start = Instant::now();
        let got = with_test_settings(
            Some(Duration::from_millis(400)),
            Some(Duration::from_secs(2)),
            || abandonable(Plain, || Ok(1)),
        );
        let took = start.elapsed();
        assert_eq!(
            got,
            Err(KernelError::Failed(time_limit_message(
                Duration::from_millis(400)
            )))
        );
        assert!(
            took >= Duration::from_millis(400) && took < Duration::from_secs(2),
            "{took:?}"
        );
        assert_eq!(
            time_limit_message(Duration::from_secs(300)),
            "the geometry kernel did not finish within 300 s; the operation was given up"
        );
    }

    /// A call given up on a cancel only (mitcad#4673): the time limit does
    /// not fail it, it gives its result however long it takes; a cancel
    /// gives it up as [`abandonable`] does.
    #[test]
    fn a_call_given_up_on_a_cancel_only_outlasts_the_time_limit() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let monitor = Arc::new(RecomputeMonitor::new());
        let start = Instant::now();
        let got = with_test_settings(
            Some(Duration::from_millis(100)),
            Some(Duration::from_millis(500)),
            || interruptible(&monitor, || abandonable_on_cancel(Plain, || Ok(1))),
        );
        assert_eq!(got, Ok(1));
        assert!(start.elapsed() >= Duration::from_millis(500));
        // Without a monitor, on this thread.
        let here = std::thread::current().id();
        let ran = with_test_settings(Some(Duration::from_millis(100)), None, || {
            abandonable_on_cancel(Plain, move || Ok(std::thread::current().id()))
        });
        assert_eq!(ran, Ok(here));
        // A cancel gives it up.
        let canceller = {
            let monitor = Arc::clone(&monitor);
            std::thread::spawn(move || {
                std::thread::sleep(Duration::from_millis(300));
                monitor.cancel();
                Instant::now()
            })
        };
        let got = with_test_settings(
            Some(Duration::from_secs(60)),
            Some(Duration::from_secs(2)),
            || interruptible(&monitor, || abandonable_on_cancel(Plain, || Ok(1))),
        );
        let returned = Instant::now();
        let cancelled = canceller.join().unwrap();
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below the 2 s hang time set above.
        assert!(returned.duration_since(cancelled) < Duration::from_secs(1));
    }

    #[test]
    fn a_given_up_call_counts_until_it_returns() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let before = abandoned_kernel_calls();
        let got = with_test_settings(
            Some(Duration::from_millis(100)),
            Some(Duration::from_millis(600)),
            || abandonable(Plain, || Ok(1)),
        );
        assert!(got.is_err());
        assert_eq!(abandoned_kernel_calls(), before + 1);
        let deadline = Instant::now() + Duration::from_secs(5);
        while abandoned_kernel_calls() > before && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(abandoned_kernel_calls(), before);
    }
}
