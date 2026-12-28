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
//! [`time_limit_message`], a failure in words for the feature. A call that
//! had failed one way by then and was trying another
//! ([`RecomputeMonitor::note_failure`]) fails with that failure, its words
//! and places, the time in its detail (mitcad#7098: a shell whose offset had
//! failed said only that the time was up, not why).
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
//! (mitcad#4444): the bridges' OCCT kernel (`core/ffi-kernel/src/kernel/abandon.rs`,
//! which lists the calls run here) gives its cancel scopes, its crash
//! handlers and the import's worker stack, so that the time limit, the
//! cancel and the count of calls given up live here, below the bridges,
//! where their tests run.
//!
//! Calls that go on past a cancel ([`continued`], mitcad#4163) run here too:
//! a read the user's next edit cancels (the sketch's section snaps) leaves
//! its call running instead of giving it up, and the next read that asks
//! for the same takes its result, so that a call longer than the time
//! between two edits still completes, and the edit waits for none of it.

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Condvar, Mutex, PoisonError};
use std::time::{Duration, Instant};

use crate::kernel::KernelError;
use crate::monitor::RecomputeMonitor;
use crate::notice::FeatureError;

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

/// For tests: as [`TEST_HANG_VARIABLE`], for the booleans alone
/// ([`abandonable_boolean`], mitcad#6181). A variable of its own: a test
/// that lets a fillet hang computes the joins and cuts before it as usual.
pub const TEST_BOOLEAN_HANG_VARIABLE: &str = "MITCAD_TEST_BOOLEAN_HANG";

/// How often the waiting thread looks at the monitor and the clock.
const POLL: Duration = Duration::from_millis(10);

/// Not read from the environment yet.
const UNSET: u64 = u64::MAX;

/// The kernel's time limit in milliseconds, 0 for none.
static LIMIT_MS: AtomicU64 = AtomicU64::new(UNSET);

/// The test hang in milliseconds, 0 for none.
static TEST_HANG_MS: AtomicU64 = AtomicU64::new(UNSET);

/// The booleans' test hang in milliseconds, 0 for none.
static TEST_BOOLEAN_HANG_MS: AtomicU64 = AtomicU64::new(UNSET);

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
/// [`default_time_limit`], unless [`set_kernel_time_limit`] set it. On the
/// wall clock: a hard limit a person can count on, far above what a call
/// that returns takes on a busy machine too.
pub fn kernel_time_limit() -> Option<Duration> {
    THREAD_SETTINGS.with(|s| s.get()).map_or_else(
        || setting(&LIMIT_MS, TIME_LIMIT_VARIABLE, default_time_limit()),
        |(limit, _)| limit,
    )
}

/// The kernel's time limit when [`TIME_LIMIT_VARIABLE`] sets none:
/// [`DEFAULT_TIME_LIMIT`] times [`test_time_scale`]. A limit set by
/// [`TIME_LIMIT_VARIABLE`] or [`set_kernel_time_limit`] stays as set.
pub fn default_time_limit() -> Duration {
    DEFAULT_TIME_LIMIT * test_time_scale()
}

/// The time scale of a slower machine's tests (`MITCAD_TEST_TIME_SCALE`,
/// mitcad#2683) of this process's environment: [`test_time_scale_of`] its
/// value. On the product's own time limits that a test on a slower machine
/// would otherwise run into on the machine's speed alone (the kernel's
/// default time limit, the `.f3d` import's item time): an operation that
/// takes 120 s on the usual machines and 320 s there is not given up at
/// 300 s. A user's environment never has the variable: 1.
pub fn test_time_scale() -> u32 {
    test_time_scale_of(std::env::var(mitcad_test_time::VARIABLE).ok().as_deref())
}

/// The factor a value of `MITCAD_TEST_TIME_SCALE` gives the product's
/// limits: parsed as the tests parse it (`mitcad_test_time::parse`), 1 for
/// none, and 1 for a value the tests' helper refuses (the tests fail on
/// that value themselves; the product never stops on it).
pub fn test_time_scale_of(value: Option<&str>) -> u32 {
    mitcad_test_time::parse(value).unwrap_or(1)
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

/// For tests: the hang of [`TEST_BOOLEAN_HANG_VARIABLE`], or the one
/// [`set_test_boolean_hang`] set.
fn test_boolean_hang_time() -> Option<Duration> {
    THREAD_SETTINGS.with(|s| s.get()).map_or_else(
        || {
            setting(
                &TEST_BOOLEAN_HANG_MS,
                TEST_BOOLEAN_HANG_VARIABLE,
                Duration::ZERO,
            )
        },
        |(_, hang)| hang,
    )
}

/// For tests: every boolean ([`abandonable_boolean`]) in the whole process
/// first waits `hang` without looking at any cancel, as one in a stretch of
/// the kernel that asks nothing (None: none, as without
/// [`TEST_BOOLEAN_HANG_VARIABLE`]).
#[doc(hidden)]
pub fn set_test_boolean_hang(hang: Option<Duration>) {
    TEST_BOOLEAN_HANG_MS.store(as_ms(hang), Ordering::Relaxed);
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

/// The failure of a call given up at the time limit after it had failed one
/// way with `failure` and gone on with another: that failure, for the
/// person as it is, with the time in the agent's text.
fn failure_at_limit(failure: &str, limit: Duration) -> KernelError {
    let error = FeatureError::from_text(failure);
    let over = time_limit_message(limit);
    let detail = [error.agent_text(), over.as_str()].join("; ");
    KernelError::Failed(error.with_detail(detail).text())
}

/// The failure of a call given up on a cancel (as the geometry's own
/// `Cancelled`): the recompute drops it as cancelled.
pub const CANCELLED_MESSAGE: &str = "the operation was canceled";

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
/// fails with [`time_limit_message`], or with the failure it had noted by
/// then ([`RecomputeMonitor::note_failure`]). Without a monitor and a limit
/// it runs on this thread. `call` runs on a thread of the kernel's stack
/// ([`KernelCalls::stack_size`]), started by the kernel
/// ([`KernelCalls::start_thread`]), its geometry stopped by the monitor and
/// by its being given up ([`KernelCalls::interruptible`]); a panic in it is
/// its failure.
pub fn abandonable<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    abandonable_within(hooks, kernel_time_limit(), test_hang_time(), call)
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
    abandonable_within(hooks, None, test_hang_time(), call)
}

/// As [`abandonable_on_cancel`], for a boolean (mitcad#6181): the kernel
/// asks its progress range before each pair of faces, not while one pair is
/// intersected nor in every step between, so that a cut of two nearly
/// coincident bodies ran on for 110 s after its cancel; and one of large
/// bodies takes minutes and still computes. Under a monitor cancelled
/// already nothing is started, as the kernel's own booleans stop at their
/// first question: a feature that goes on to its next bodies after a cancel
/// starts no thread for each.
pub fn abandonable_boolean<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    if hooks.current().is_some_and(|(m, _)| m.is_cancelled()) {
        return Err(KernelError::failed(CANCELLED_MESSAGE));
    }
    abandonable_within(hooks, None, test_boolean_hang_time(), call)
}

/// [`abandonable`] with the time limit `limit` and the test hang `hang`
/// (None for none).
fn abandonable_within<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    limit: Option<Duration>,
    hang: Option<Duration>,
    call: impl FnOnce() -> Result<T, KernelError> + Send + 'static,
) -> Result<T, KernelError> {
    let stopping = hooks.current();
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
        // (Before the cancel, which ends the call's ways.)
        let noted = own.noted_failure();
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
            Some(limit) if !cancelled => noted.map_or_else(
                || KernelError::Failed(time_limit_message(limit)),
                |failure| failure_at_limit(&failure, limit),
            ),
            _ => KernelError::failed(CANCELLED_MESSAGE),
        });
    }
}

// Calls that go on past a cancel (mitcad#4163).

/// For tests: the environment variable that makes every call run by
/// [`continued`] on a thread of its own, or on the caller's without a
/// monitor, first wait this many seconds without looking at any cancel or
/// limit, as a body's section whose face/plane intersection takes long
/// (OCCT's face/face intersection takes no progress range).
pub const TEST_CONTINUED_HANG_VARIABLE: &str = "MITCAD_TEST_CONTINUED_HANG";

/// The continued calls' test hang in milliseconds, 0 for none.
static TEST_CONTINUED_HANG_MS: AtomicU64 = AtomicU64::new(UNSET);

/// How many continued calls are kept at most (running, or returned and not
/// taken) before the oldest that no caller waits for are given up: the
/// calls of readers gone (a closed document's).
const CONTINUED_KEPT: usize = 16;

/// For tests: the hang of [`TEST_CONTINUED_HANG_VARIABLE`].
fn continued_hang_time() -> Option<Duration> {
    setting(
        &TEST_CONTINUED_HANG_MS,
        TEST_CONTINUED_HANG_VARIABLE,
        Duration::ZERO,
    )
}

/// A reader of continued calls unlike every other this process made
/// ([`ContinuedKey::reader`]: a document's section reads).
pub fn new_continued_reader() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What a call run by [`continued`] makes, and for whom.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ContinuedKey {
    /// Who asks ([`new_continued_reader`]): a call started for it gives up
    /// the calls it left running for other things, which it no longer asks
    /// for (a body changed, the plane moved).
    pub reader: u64,
    /// What the call makes (the reader's fingerprint of the call's
    /// inputs): a caller that asks for the same joins the call that runs or
    /// takes the result it left.
    pub what: u128,
}

/// The call [`continued`] runs on a thread of its own, made by its
/// `prepare` on the caller's thread.
pub type ContinuedCall<T> = Box<dyn FnOnce() -> Result<T, KernelError> + Send>;

/// One continued call.
struct Continued<T> {
    key: ContinuedKey,
    /// Its result once it returned, until a caller takes it.
    result: Mutex<Option<Result<T, KernelError>>>,
    returned: Condvar,
    /// The call's own monitor: cancelled only when the call is given up
    /// (another call of its reader started, or the time limit), never by
    /// the caller's cancel.
    own: Arc<RecomputeMonitor>,
    /// Running while a caller waits for it, Abandoned while none does
    /// (counted in [`abandoned_kernel_calls`]), Done once it returned.
    state: Mutex<State>,
    started: Instant,
}

fn locked<V>(value: &Mutex<V>) -> std::sync::MutexGuard<'_, V> {
    value.lock().unwrap_or_else(PoisonError::into_inner)
}

impl<T> Continued<T> {
    /// A caller waits for it again.
    fn joined(&self) {
        let mut state = locked(&self.state);
        if *state == State::Abandoned {
            ABANDONED.fetch_sub(1, Ordering::SeqCst);
            *state = State::Running;
        }
    }

    /// Its caller left it (a cancel, or it was given up): it goes on
    /// without one, counted until it returns.
    fn left(&self) {
        let mut state = locked(&self.state);
        if *state == State::Running {
            ABANDONED.fetch_add(1, Ordering::SeqCst);
            *state = State::Abandoned;
        }
    }

    /// Whether a caller waits for it.
    fn waited_for(&self) -> bool {
        *locked(&self.state) == State::Running
    }

    /// The call returned `result` (on the call's thread).
    fn finish(&self, result: Result<T, KernelError>) {
        *locked(&self.result) = Some(result);
        self.returned.notify_all();
        let mut state = locked(&self.state);
        if *state == State::Abandoned {
            ABANDONED.fetch_sub(1, Ordering::SeqCst);
        }
        *state = State::Done;
    }

    /// Given up: its own monitor cancelled, so that the geometry's steps
    /// inside stop at their next check; its result is dropped.
    fn give_up(&self) {
        self.left();
        self.own.cancel();
    }
}

/// The calls [`continued`] left running or returned and not taken yet, of
/// one kind of call (a kernel keeps one for its sections). A process-wide
/// value of the kernel's, shared by its documents: the readers of the keys
/// keep them apart.
pub struct ContinuedCalls<T> {
    calls: Mutex<Vec<Arc<Continued<T>>>>,
}

impl<T> Default for ContinuedCalls<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> ContinuedCalls<T> {
    /// A table without calls (for a `static`).
    pub const fn new() -> Self {
        Self {
            calls: Mutex::new(Vec::new()),
        }
    }

    /// How many calls it keeps: running, or returned and not taken.
    pub fn len(&self) -> usize {
        locked(&self.calls).len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    fn find(&self, key: ContinuedKey) -> Option<Arc<Continued<T>>> {
        locked(&self.calls)
            .iter()
            .find(|call| call.key == key)
            .cloned()
    }

    fn remove(&self, call: &Arc<Continued<T>>) {
        locked(&self.calls).retain(|kept| !Arc::ptr_eq(kept, call));
    }

    /// Keeps `call`, giving up the calls its reader left for other things
    /// and, beyond [`CONTINUED_KEPT`], the oldest no caller waits for.
    fn insert(&self, call: Arc<Continued<T>>) {
        let mut calls = locked(&self.calls);
        calls.retain(|kept| {
            let stale = kept.key.reader == call.key.reader && !kept.waited_for();
            if stale {
                kept.give_up();
            }
            !stale
        });
        calls.push(call);
        while calls.len() > CONTINUED_KEPT {
            let Some(oldest) = calls.iter().position(|kept| !kept.waited_for()) else {
                break;
            };
            calls.remove(oldest).give_up();
        }
    }
}

/// Runs the kernel call that `prepare` makes so that it goes on past the
/// caller's cancel (see the module): with a `monitor` (the caller's, as
/// [`KernelCalls::current`] gives it), the call runs on a thread of its own
/// while the caller waits, and a cancel of the monitor fails the caller as
/// cancelled within [`POLL`] while the call goes on, counted in
/// [`abandoned_kernel_calls`] until it returns. A later caller with the
/// same `key` joins it, or takes the result it left, without `prepare`
/// running again; starting a call for another key of the same reader gives
/// up the reader's calls nobody waits for. After [`kernel_time_limit`] from
/// its start the call is given up and fails with [`time_limit_message`].
/// Without a monitor it runs on the caller's thread (nothing can cancel
/// the caller), unless a call of the key runs. `prepare` runs on the
/// caller's thread, only for a call that starts: what the call reads must
/// be its own (a detached copy of the shapes the caller goes on using).
/// The call runs as [`abandonable`]'s calls do: on a thread the kernel
/// started, in an interruptible scope of its own monitor; a panic in it is
/// its failure.
pub fn continued<H: KernelCalls, T: Send + 'static>(
    hooks: H,
    calls: &ContinuedCalls<T>,
    key: ContinuedKey,
    monitor: Option<Arc<RecomputeMonitor>>,
    prepare: impl FnOnce() -> Result<ContinuedCall<T>, KernelError>,
) -> Result<T, KernelError> {
    let limit = kernel_time_limit();
    if let Some(call) = calls.find(key) {
        call.joined();
        return wait_for(calls, &call, monitor.as_deref(), limit);
    }
    let hang = continued_hang_time();
    let made = prepare()?;
    if monitor.is_none() {
        test_hang(hang);
        return made();
    }
    let call = Arc::new(Continued {
        key,
        result: Mutex::new(None),
        returned: Condvar::new(),
        own: Arc::new(RecomputeMonitor::new()),
        state: Mutex::new(State::Running),
        started: Instant::now(),
    });
    let made = Arc::new(Mutex::new(Some(made)));
    let started = {
        let call = Arc::clone(&call);
        let made = Arc::clone(&made);
        std::thread::Builder::new()
            .name("mitcad-continued-call".to_owned())
            .stack_size(hooks.stack_size())
            .spawn(move || {
                hooks.start_thread();
                let taken = locked(&made).take();
                let result = taken.map_or_else(
                    || Err(KernelError::failed(ENDED_MESSAGE)),
                    |made| {
                        catch_unwind(AssertUnwindSafe(|| {
                            let mut made = Some(made);
                            let mut result = None;
                            hooks.interruptible(&call.own, None, &mut || {
                                test_hang(hang);
                                if let Some(made) = made.take() {
                                    result = Some(made());
                                }
                            });
                            result.unwrap_or_else(|| Err(KernelError::failed(ENDED_MESSAGE)))
                        }))
                        .unwrap_or_else(|_| Err(KernelError::failed(ENDED_MESSAGE)))
                    },
                );
                call.finish(result);
            })
    };
    if started.is_err() {
        // No stack for the thread: the call runs here, as before.
        let taken = locked(&made).take();
        return match taken {
            Some(made) => {
                test_hang(hang);
                made()
            }
            None => Err(KernelError::failed(ENDED_MESSAGE)),
        };
    }
    calls.insert(Arc::clone(&call));
    wait_for(calls, &call, monitor.as_deref(), limit)
}

/// Waits for `call`'s result, which it takes (the call leaves `calls`);
/// on the monitor's cancel it leaves the call running, kept in `calls`; at
/// the time limit it gives the call up.
fn wait_for<T>(
    calls: &ContinuedCalls<T>,
    call: &Arc<Continued<T>>,
    monitor: Option<&RecomputeMonitor>,
    limit: Option<Duration>,
) -> Result<T, KernelError> {
    let mut result = locked(&call.result);
    loop {
        if let Some(made) = result.take() {
            drop(result);
            calls.remove(call);
            return made;
        }
        if monitor.is_some_and(RecomputeMonitor::is_cancelled) {
            drop(result);
            call.left();
            return Err(KernelError::failed(CANCELLED_MESSAGE));
        }
        if let Some(limit) = limit.filter(|limit| call.started.elapsed() >= *limit) {
            drop(result);
            call.give_up();
            calls.remove(call);
            return Err(KernelError::Failed(time_limit_message(limit)));
        }
        result = call
            .returned
            .wait_timeout(result, POLL)
            .unwrap_or_else(PoisonError::into_inner)
            .0;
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
    use std::sync::atomic::AtomicBool;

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
        assert_eq!(abandoned_kernel_calls(), 0, "a call still runs");
    }

    /// The longest a [`held`] call holds: far over every time a test waits
    /// for it, so that a caller that did not give it up fails its test
    /// instead of waiting for good.
    const HELD_AT_MOST: Duration = Duration::from_secs(10);

    /// A call that does not return, as deaf to every cancel as a test hang,
    /// until the test drops its gate; then it gives `value`.
    fn held(
        value: i32,
    ) -> (
        mpsc::Sender<()>,
        impl FnOnce() -> Result<i32, KernelError> + Send + 'static,
    ) {
        let (gate, opened) = mpsc::channel::<()>();
        let call = move || {
            let _ = opened.recv_timeout(HELD_AT_MOST);
            Ok(value)
        };
        (gate, call)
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
        let (monitor, canceller) = cancelled_after(Duration::from_millis(50));
        let before = abandoned_kernel_calls();
        let (gate, call) = held(1);
        let got = with_test_settings(None, None, || {
            interruptible(&monitor, || abandonable(Plain, call))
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
        drop(gate);
    }

    #[test]
    fn the_time_limit_fails_a_call_in_words() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        let start = Instant::now();
        let (gate, call) = held(1);
        let got = with_test_settings(Some(Duration::from_millis(100)), None, || {
            abandonable(Plain, call)
        });
        let took = start.elapsed();
        drop(gate);
        assert_eq!(
            got,
            Err(KernelError::Failed(time_limit_message(
                Duration::from_millis(100)
            )))
        );
        assert!(
            took >= Duration::from_millis(100) && took < Duration::from_secs(2),
            "{took:?}"
        );
        assert_eq!(
            time_limit_message(Duration::from_secs(300)),
            "the geometry kernel did not finish within 300 s; the operation was given up"
        );
    }

    /// A call that had failed one way and was trying another when the time
    /// limit gave it up (mitcad#7098) fails with that failure: its words and
    /// its places, the time in the agent's text. A failure taken back (the
    /// other way built) is not said, nor one after a cancel.
    #[test]
    fn a_failure_noted_before_the_time_limit_is_the_calls() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        let noted = |notes: &'static [&'static str], cancel: bool| {
            let monitor = Arc::new(RecomputeMonitor::new());
            let caller = Arc::clone(&monitor);
            with_test_settings(Some(Duration::from_millis(400)), None, || {
                interruptible(&monitor, || {
                    abandonable(Plain, move || {
                        let own = Plain.current().expect("a monitor of the call's own").0;
                        for note in notes {
                            own.note_failure(note);
                        }
                        if cancel {
                            caller.cancel();
                        }
                        while !own.is_cancelled() {
                            std::thread::sleep(Duration::from_millis(5));
                        }
                        // (Deaf to its own cancel for a while, as OCCT.)
                        std::thread::sleep(Duration::from_millis(300));
                        Ok(1)
                    })
                })
            })
        };
        let placed = "the wall does not close up\n[placed: {\"message\":\"the wall does not close up\",\
                      \"detail\":\"the wall does not close up (F1:side(c1))\",\
                      \"places\":[{\"kind\":\"face\",\"name\":\"F1:side(c1)\"}]}]";
        let notes: &'static [&'static str] = Box::leak(Box::new(["another", placed]));
        let Err(KernelError::Failed(text)) = noted(notes, false) else {
            panic!("the call did not fail");
        };
        let error = FeatureError::from_text(&text);
        assert_eq!(error.message, "the wall does not close up");
        assert_eq!(
            error.places,
            vec![crate::notice::NoticePlace::face("F1:side(c1)")]
        );
        assert!(
            error.detail.contains("(F1:side(c1))")
                && error.detail.contains("did not finish within"),
            "{}",
            error.detail
        );
        assert_eq!(
            noted(&["another", ""], false),
            Err(KernelError::Failed(time_limit_message(
                Duration::from_millis(400)
            )))
        );
        assert_eq!(
            noted(&["another"], true),
            Err(KernelError::failed(CANCELLED_MESSAGE))
        );
        settle();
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
            Some(Duration::from_millis(50)),
            Some(Duration::from_millis(200)),
            || interruptible(&monitor, || abandonable_on_cancel(Plain, || Ok(1))),
        );
        assert_eq!(got, Ok(1));
        assert!(start.elapsed() >= Duration::from_millis(200));
        // Without a monitor, on this thread.
        let here = std::thread::current().id();
        let ran = with_test_settings(Some(Duration::from_millis(100)), None, || {
            abandonable_on_cancel(Plain, move || Ok(std::thread::current().id()))
        });
        assert_eq!(ran, Ok(here));
        // A cancel gives it up.
        let (monitor, canceller) = cancelled_after(Duration::from_millis(50));
        let (gate, call) = held(1);
        let got = with_test_settings(Some(Duration::from_secs(60)), None, || {
            interruptible(&monitor, || abandonable_on_cancel(Plain, call))
        });
        let returned = Instant::now();
        let cancelled = canceller.join().unwrap();
        drop(gate);
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below HELD_AT_MOST.
        assert!(returned.duration_since(cancelled) < Duration::from_secs(1));
    }

    /// A boolean (mitcad#6181): the time limit does not fail it, a cancel
    /// gives it up while the kernel asks nothing, and under a monitor
    /// cancelled already it is not started.
    #[test]
    fn a_boolean_is_given_up_on_a_cancel_only_and_not_started_after_one() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let monitor = Arc::new(RecomputeMonitor::new());
        let got = with_test_settings(
            Some(Duration::from_millis(50)),
            Some(Duration::from_millis(200)),
            || interruptible(&monitor, || abandonable_boolean(Plain, || Ok(1))),
        );
        assert_eq!(got, Ok(1));
        // Without a monitor, on this thread.
        let here = std::thread::current().id();
        let ran = with_test_settings(Some(Duration::from_millis(100)), None, || {
            abandonable_boolean(Plain, move || Ok(std::thread::current().id()))
        });
        assert_eq!(ran, Ok(here));
        // A cancel while it runs: once it says that it started, as one
        // before that would start no call at all.
        let (started, running) = mpsc::channel::<()>();
        let canceller = {
            let monitor = Arc::clone(&monitor);
            std::thread::spawn(move || {
                running.recv().expect("the boolean did not start");
                monitor.cancel();
                Instant::now()
            })
        };
        let before = abandoned_kernel_calls();
        let (gate, call) = held(1);
        let got = with_test_settings(None, None, || {
            interruptible(&monitor, || {
                abandonable_boolean(Plain, move || {
                    let _ = started.send(());
                    call()
                })
            })
        });
        let returned = Instant::now();
        let cancelled = canceller.join().unwrap();
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below HELD_AT_MOST.
        assert!(returned.duration_since(cancelled) < Duration::from_secs(1));
        assert_eq!(abandoned_kernel_calls(), before + 1);
        drop(gate);
        // The next one, under the cancelled monitor.
        let got = with_test_settings(None, None, || {
            interruptible(&monitor, || {
                abandonable_boolean::<_, i32>(Plain, || panic!("no boolean starts after a cancel"))
            })
        });
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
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

    // Calls that go on past a cancel (mitcad#4163).

    /// A key of `reader` for `what`.
    fn key(reader: u64, what: u128) -> ContinuedKey {
        ContinuedKey { reader, what }
    }

    /// A call that takes `time` without looking at any cancel (a face whose
    /// intersection with the plane takes long), then gives `value`.
    fn slow(time: Duration, value: i32) -> ContinuedCall<i32> {
        Box::new(move || {
            std::thread::sleep(time);
            Ok(value)
        })
    }

    /// A monitor cancelled `after` from now, and when it was.
    fn cancelled_after(
        after: Duration,
    ) -> (Arc<RecomputeMonitor>, std::thread::JoinHandle<Instant>) {
        let monitor = Arc::new(RecomputeMonitor::new());
        let canceller = {
            let monitor = Arc::clone(&monitor);
            std::thread::spawn(move || {
                std::thread::sleep(after);
                monitor.cancel();
                Instant::now()
            })
        };
        (monitor, canceller)
    }

    /// The read the user's edit cancels gives way at once while the call
    /// goes on (counted as a call left running); the next read with the
    /// same key takes its result without starting it again (mitcad#4163:
    /// a body's section longer than the time between two edits completes).
    #[test]
    fn a_continued_call_goes_on_past_a_cancel_and_the_next_caller_takes_it() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let calls = ContinuedCalls::<i32>::new();
        let reader = new_continued_reader();
        let before = abandoned_kernel_calls();
        let (monitor, canceller) = cancelled_after(Duration::from_millis(50));
        let (gate, call) = held(7);
        let got = continued(Plain, &calls, key(reader, 1), Some(monitor), || {
            Ok(Box::new(call))
        });
        let returned = Instant::now();
        let cancelled = canceller.join().unwrap();
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        // Not times MITCAD_TEST_TIME_SCALE (mitcad#2683): below
        // HELD_AT_MOST, which the caller did not wait for.
        assert!(
            returned.duration_since(cancelled) < Duration::from_millis(500),
            "returned {:?} after the cancel",
            returned.duration_since(cancelled)
        );
        assert_eq!(calls.len(), 1, "the call goes on, kept");
        assert_eq!(abandoned_kernel_calls(), before + 1);
        // The next read joins it: no new call, its result once it returns,
        // shortly after the read waits for it.
        let opener = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(100));
            drop(gate);
        });
        let next = Arc::new(RecomputeMonitor::new());
        let got = continued(Plain, &calls, key(reader, 1), Some(next), || {
            panic!("a call of the key runs: none starts")
        });
        opener.join().unwrap();
        assert_eq!(got, Ok(7));
        assert!(calls.is_empty(), "the result taken leaves");
        assert_eq!(abandoned_kernel_calls(), before);
    }

    /// A call that returned while nobody waited keeps its result for the
    /// next caller of the key, also one without a monitor.
    #[test]
    fn a_continued_call_that_returned_meanwhile_gives_its_result() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let calls = ContinuedCalls::<i32>::new();
        let reader = new_continued_reader();
        let before = abandoned_kernel_calls();
        let (monitor, canceller) = cancelled_after(Duration::from_millis(50));
        let got = continued(Plain, &calls, key(reader, 2), Some(monitor), || {
            Ok(slow(Duration::from_millis(300), 11))
        });
        canceller.join().unwrap();
        assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        // It returns while nobody waits for it.
        let deadline = Instant::now() + Duration::from_secs(5);
        while abandoned_kernel_calls() > before && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(20));
        }
        assert_eq!(calls.len(), 1, "returned, not taken yet");
        let got = continued(Plain, &calls, key(reader, 2), None, || {
            panic!("the call of the key returned: none starts")
        });
        assert_eq!(got, Ok(11));
        assert!(calls.is_empty());
    }

    /// Without a monitor nothing can cancel the caller: the call runs on
    /// its thread, as the kernel's call did before; with one, on a thread
    /// the kernel started, in a scope of its own monitor, which the
    /// caller's cancel does not cancel.
    #[test]
    fn a_continued_call_runs_on_its_own_thread_only_for_a_caller_that_can_cancel() {
        let calls = ContinuedCalls::<std::thread::ThreadId>::new();
        let reader = new_continued_reader();
        let here = std::thread::current().id();
        let got = continued(Plain, &calls, key(reader, 3), None, || {
            Ok(Box::new(|| Ok(std::thread::current().id())))
        });
        assert_eq!(got, Ok(here));
        let calls = ContinuedCalls::<(bool, Option<Arc<RecomputeMonitor>>)>::new();
        let monitor = Arc::new(RecomputeMonitor::new());
        let got = continued(
            Plain,
            &calls,
            key(reader, 4),
            Some(Arc::clone(&monitor)),
            || {
                Ok(Box::new(|| {
                    Ok((STARTED.with(Cell::get), Plain.current().map(|(m, _)| m)))
                }))
            },
        );
        let (started, own) = got.unwrap();
        assert!(started);
        let own = own.expect("the call's own monitor");
        assert!(!Arc::ptr_eq(&own, &monitor));
        monitor.cancel();
        assert!(!own.is_cancelled(), "the caller's cancel leaves the call");
        let calls = ContinuedCalls::<i32>::new();
        let panicked = continued(
            Plain,
            &calls,
            key(reader, 5),
            Some(Arc::new(RecomputeMonitor::new())),
            || {
                Ok(Box::new(|| -> Result<i32, KernelError> {
                    panic!("a kernel call that panics")
                }))
            },
        );
        assert_eq!(panicked, Err(KernelError::failed(ENDED_MESSAGE)));
        assert!(calls.is_empty());
    }

    /// A call started for another key of the reader gives up the call the
    /// reader left (its own monitor cancelled, so that the geometry inside
    /// stops); another reader's call left running stays.
    #[test]
    fn a_new_call_of_the_reader_gives_up_the_one_it_left() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        settle();
        let calls = ContinuedCalls::<bool>::new();
        let (reader, other) = (new_continued_reader(), new_continued_reader());
        // A call that waits for its own monitor's cancel, until the test
        // drops its gate, and says whether it came (in its result and in
        // `seen`).
        let until_given_up = |seen: Arc<AtomicBool>, opened: mpsc::Receiver<()>| {
            move || -> Result<ContinuedCall<bool>, KernelError> {
                Ok(Box::new(move || {
                    let own = Plain.current().map(|(m, _)| m);
                    let deadline = Instant::now() + HELD_AT_MOST;
                    loop {
                        if own.as_ref().is_some_and(|m| m.is_cancelled()) {
                            seen.store(true, Ordering::SeqCst);
                            return Ok(true);
                        }
                        let waited = opened.recv_timeout(Duration::from_millis(5));
                        if waited != Err(RecvTimeoutError::Timeout) || Instant::now() >= deadline {
                            return Ok(false);
                        }
                    }
                }))
            }
        };
        let (_reader_gate, reader_opened) = mpsc::channel::<()>();
        let (other_gate, other_opened) = mpsc::channel::<()>();
        let seen = [
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        ];
        for (who, what, seen, opened) in [
            (reader, 6, &seen[0], reader_opened),
            (other, 7, &seen[1], other_opened),
        ] {
            let (monitor, canceller) = cancelled_after(Duration::from_millis(50));
            let got = continued(
                Plain,
                &calls,
                key(who, what),
                Some(monitor),
                until_given_up(Arc::clone(seen), opened),
            );
            canceller.join().unwrap();
            assert_eq!(got, Err(KernelError::failed(CANCELLED_MESSAGE)));
        }
        assert_eq!(calls.len(), 2);
        let got = continued(
            Plain,
            &calls,
            key(reader, 8),
            Some(Arc::new(RecomputeMonitor::new())),
            || Ok(Box::new(|| Ok(true))),
        );
        assert_eq!(got, Ok(true));
        assert_eq!(
            calls.len(),
            1,
            "the reader's old call given up, the other's kept"
        );
        let deadline = Instant::now() + Duration::from_secs(2);
        while !seen[0].load(Ordering::SeqCst) && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(seen[0].load(Ordering::SeqCst), "the given-up call stopped");
        // The other reader's call is still asked for: it was not given up,
        // so it runs until its gate opens, not cancelled. (Its look for a
        // cancel comes every 5 ms: one given up with the first would have
        // seen it by then.)
        let opener = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(50));
            drop(other_gate);
        });
        let got = continued(
            Plain,
            &calls,
            key(other, 7),
            Some(Arc::new(RecomputeMonitor::new())),
            || panic!("the other reader's call runs: none starts"),
        );
        opener.join().unwrap();
        assert_eq!(got, Ok(false));
        assert!(!seen[1].load(Ordering::SeqCst));
        assert!(calls.is_empty());
    }

    /// The kernel's time limit counts from the call's start, across the
    /// callers that joined it.
    #[test]
    fn the_time_limit_gives_up_a_continued_call() {
        let _counting = COUNTING.lock().unwrap_or_else(PoisonError::into_inner);
        let calls = ContinuedCalls::<i32>::new();
        let reader = new_continued_reader();
        let start = Instant::now();
        let (gate, call) = held(1);
        let got = with_test_settings(Some(Duration::from_millis(100)), None, || {
            continued(
                Plain,
                &calls,
                key(reader, 9),
                Some(Arc::new(RecomputeMonitor::new())),
                || Ok(Box::new(call)),
            )
        });
        let took = start.elapsed();
        drop(gate);
        assert_eq!(
            got,
            Err(KernelError::Failed(time_limit_message(
                Duration::from_millis(100)
            )))
        );
        assert!(
            took >= Duration::from_millis(100) && took < Duration::from_secs(2),
            "{took:?}"
        );
        assert!(calls.is_empty(), "a call given up leaves");
    }

    /// The default time limit takes a slower machine's test time scale
    /// (mitcad#2683): none or empty is 1 (a user's environment), 3 is 3,
    /// and a value the tests' helper refuses is 1, never a panic.
    #[test]
    fn the_default_time_limit_takes_the_test_time_scale() {
        assert_eq!(test_time_scale_of(None), 1);
        assert_eq!(test_time_scale_of(Some("")), 1);
        assert_eq!(test_time_scale_of(Some("1")), 1);
        assert_eq!(test_time_scale_of(Some("3")), 3);
        assert_eq!(test_time_scale_of(Some("100")), 100);
        for refused in ["0", "101", "03", "-3", " 3", "1.5", "three"] {
            assert_eq!(test_time_scale_of(Some(refused)), 1, "{refused}");
        }
        let scale = test_time_scale_of(std::env::var(mitcad_test_time::VARIABLE).ok().as_deref());
        assert_eq!(test_time_scale(), scale);
        assert_eq!(default_time_limit(), DEFAULT_TIME_LIMIT * scale);
    }
}
