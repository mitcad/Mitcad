// SPDX-License-Identifier: MIT
//! Progress of a recompute and a request to stop it (P7).
//!
//! A [`RecomputeMonitor`] is shared between the thread that computes and
//! the one that shows the progress: the recompute reports the timeline
//! position and the feature it evaluates, and checks for a cancel request
//! before each feature. A cancelled recompute returns [`Cancelled`], and
//! the command that ran it is rejected as a whole (see
//! `Document::set_monitor`). Results evaluated before the request stay in
//! the cache, so trying again continues from there; an evaluation that
//! ends after the request is dropped. The kernel may ask the monitor too,
//! and stop its long operations inside an evaluation (P7e,
//! `Kernel::interruptible`).
//!
//! A monitor can also be part of others ([`RecomputeMonitor::within`]):
//! it is cancelled once one of them is, or once its deadline passes (the
//! `.f3d` import gives each definition it tries the time left of the
//! item's, mitcad#69). Deadlines are on the import's clock ([`now`],
//! mitcad#874): the time the process's work took, without the time its
//! threads waited for a processor that other work held.
//!
//! The memory guard of a command ([`memory_guard`], mitcad#1480) cancels
//! a monitor with its reason ([`RecomputeMonitor::cancel_because`]), so
//! that the command's error says why instead of "canceled".

// The memory guard of model commands (mitcad#1480).
pub mod memory_guard;

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, PoisonError};
use std::thread;
use std::time::{Duration, Instant};

use crate::ids::FeatureUid;

/// Progress of a recompute and a request to stop it; shared between the
/// thread that computes and the one that shows the progress.
///
/// The counts are for one job: a monitor starts a job unused, and the
/// evaluations of every recompute it is given add up (a command and the
/// linked designs it reads). Once cancelled it stays cancelled, so a new
/// job takes a new monitor.
#[derive(Debug)]
pub struct RecomputeMonitor {
    cancel: AtomicBool,
    /// The timeline position being computed: the number of features before
    /// it; the total at the end of a recompute.
    position: AtomicUsize,
    /// The features before the marker.
    total: AtomicUsize,
    /// Evaluations (cache misses) kept so far in this job.
    evaluated: AtomicUsize,
    /// The name of the feature last evaluated; a cache hit leaves it.
    feature: Mutex<String>,
    /// Test hook: how long each evaluation is made to take longer.
    delay_ms: AtomicU32,
    /// Test hook: cancel once this many evaluations were kept.
    cancel_after: AtomicUsize,
    /// Cancelled with any of these ([`RecomputeMonitor::within`]).
    parents: Vec<Arc<RecomputeMonitor>>,
    /// Cancelled once this passes, on the clock of [`now`].
    deadline: Option<Instant>,
    /// A question the job puts to its user, and the user's answer
    /// ([`RecomputeMonitor::ask`]).
    question: Mutex<Question>,
    /// Why it was cancelled, when not on the user's request
    /// ([`RecomputeMonitor::cancel_because`]).
    reason: Mutex<Option<String>>,
    /// The features that must build: a recompute stops at the first of
    /// them that fails ([`RecomputeMonitor::stop_at_failure_of`]).
    must_build: Mutex<BTreeSet<FeatureUid>>,
    /// The time an evaluation of each of these features may take
    /// ([`RecomputeMonitor::limit_evaluations`]).
    limits: Mutex<BTreeMap<FeatureUid, Duration>>,
    /// While one of `limits` is evaluated: the feature, and when its time
    /// is over, on the clock of [`now`].
    evaluation_deadline: Mutex<Option<(FeatureUid, Instant)>>,
    /// Whether `evaluation_deadline` is set (it is asked often, from
    /// OCCT's worker threads too, and is set rarely).
    timed: AtomicBool,
    /// The first of `must_build` that failed
    /// ([`RecomputeMonitor::failed_must_build`]).
    failed_must_build: Mutex<Option<FeatureUid>>,
    /// What the kernel call running under it has failed with one way,
    /// while it goes on with another ([`RecomputeMonitor::note_failure`]).
    failure: Mutex<Option<String>>,
    /// What a failed allocation of the kernel's operations running under it
    /// cancels it with; None: nothing
    /// ([`RecomputeMonitor::refuse_failed_allocations`]).
    allocation_refusal: Mutex<Option<String>>,
    /// Whether one did ([`RecomputeMonitor::refused_for_allocation`]).
    allocation_refused: AtomicBool,
}

/// The reason of a monitor cancelled because a feature that must build
/// failed ([`RecomputeMonitor::stop_at_failure_of`], mitcad#4795).
pub const MUST_BUILD_FAILED: &str = "a feature that must build failed";

/// The reason of a monitor cancelled because an evaluation took longer
/// than its feature's time ([`RecomputeMonitor::limit_evaluations`],
/// mitcad#4929).
pub const EVALUATION_TOO_LONG: &str = "a feature took far longer to build than it did before";

/// A job's question to its user ([`RecomputeMonitor::ask`]).
#[derive(Debug, Default)]
struct Question {
    /// Asked and not answered yet.
    asked: Option<String>,
    /// Given and not taken yet.
    answer: Option<String>,
}

/// A recompute stopped on request; nothing it was part of took effect.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Cancelled;

impl Cancelled {
    /// The message of a command rejected because it was cancelled.
    pub const MESSAGE: &'static str = "the computation was canceled";
}

impl fmt::Display for Cancelled {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(Self::MESSAGE)
    }
}

impl std::error::Error for Cancelled {}

/// A snapshot of a [`RecomputeMonitor`].
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Progress {
    /// The features before the one being computed (shown as `position + 1`
    /// of `total`); `total` when the recompute is done.
    pub position: usize,
    /// The features before the timeline marker.
    pub total: usize,
    /// Evaluations kept so far in the job; cache hits are not counted.
    pub evaluated: usize,
    /// The feature being evaluated, or the last one; empty before any.
    pub feature: String,
    pub cancelled: bool,
}

/// The test delay sleeps in steps this long, checking for a cancel.
const DELAY_STEP: Duration = Duration::from_millis(10);

impl Default for RecomputeMonitor {
    fn default() -> Self {
        Self {
            cancel: AtomicBool::new(false),
            position: AtomicUsize::new(0),
            total: AtomicUsize::new(0),
            evaluated: AtomicUsize::new(0),
            feature: Mutex::new(String::new()),
            delay_ms: AtomicU32::new(0),
            cancel_after: AtomicUsize::new(usize::MAX),
            parents: Vec::new(),
            deadline: None,
            question: Mutex::new(Question::default()),
            reason: Mutex::new(None),
            must_build: Mutex::new(BTreeSet::new()),
            limits: Mutex::new(BTreeMap::new()),
            evaluation_deadline: Mutex::new(None),
            timed: AtomicBool::new(false),
            failed_must_build: Mutex::new(None),
            failure: Mutex::new(None),
            allocation_refusal: Mutex::new(None),
            allocation_refused: AtomicBool::new(false),
        }
    }
}

impl RecomputeMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// A monitor for part of the work of others: cancelled once one of
    /// `parents` is, or once `deadline` passes (and when cancelled itself).
    /// It counts its own evaluations, and slows them down by the longest
    /// test delay of its parents.
    pub fn within(parents: Vec<Arc<RecomputeMonitor>>, deadline: Option<Instant>) -> Self {
        let delay = parents
            .iter()
            .map(|p| p.delay_ms.load(Ordering::Relaxed))
            .max()
            .unwrap_or(0);
        Self {
            delay_ms: AtomicU32::new(delay),
            parents,
            deadline,
            ..Self::default()
        }
    }

    /// Whether its deadline passed ([`RecomputeMonitor::within`]; on the
    /// clock of [`now`]).
    pub fn past_deadline(&self) -> bool {
        self.deadline.is_some_and(|d| now() >= d)
    }

    /// Asks the recompute to stop: it does before the next feature, or
    /// when the evaluation running now returns, which the kernel's long
    /// operations cut short (P7e, `Kernel::interruptible`).
    pub fn cancel(&self) {
        // Nothing is published with the flag, so no ordering is needed.
        self.cancel.store(true, Ordering::Relaxed);
    }

    /// Cancels as [`RecomputeMonitor::cancel`] does, for `reason` rather
    /// than on the user's request (the memory guard, mitcad#1480): what
    /// the cancelled work fails with says it. The first reason given
    /// stays; a monitor cancelled already (by the user) takes none.
    pub fn cancel_because(&self, reason: &str) {
        {
            let mut kept = self.reason.lock().unwrap_or_else(PoisonError::into_inner);
            if kept.is_none() && !self.is_cancelled() {
                *kept = Some(reason.to_owned());
            }
        }
        self.cancel();
    }

    /// Why it was cancelled ([`RecomputeMonitor::cancel_because`]), or a
    /// parent's reason; None while it is not cancelled for a reason (also
    /// when the user cancelled it).
    pub fn cancel_reason(&self) -> Option<String> {
        self.reason
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .or_else(|| self.parents.iter().find_map(|p| p.cancel_reason()))
    }

    /// The kernel call running under this monitor has failed one way with
    /// `failure` (its text, [`crate::notice::FeatureError::text`]) and goes
    /// on with another (a shell whose offset failed, building its wall as a
    /// cavity, mitcad#7098); the last one noted stays, an empty one takes it
    /// back. Its own only: no parent learns of it.
    pub fn note_failure(&self, failure: &str) {
        *self.failure.lock().unwrap_or_else(PoisonError::into_inner) =
            (!failure.is_empty()).then(|| failure.to_owned());
    }

    /// The failure noted last ([`RecomputeMonitor::note_failure`]).
    pub fn noted_failure(&self) -> Option<String> {
        self.failure
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// From here on a kernel operation under it that runs out of memory
    /// ([`RecomputeMonitor::allocation_failed`]) cancels it with `reason`;
    /// None: it no longer does. The memory guard of a command sets it
    /// (mitcad#8181): the command's own failures stop it at once, also
    /// after the guard's last look at the process's count of failed
    /// allocations, which stops it for any other (W-1034).
    pub fn refuse_failed_allocations(&self, reason: Option<String>) {
        *self
            .allocation_refusal
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = reason;
    }

    /// An allocation failed in a kernel operation running under it, or
    /// under a monitor within it: cancels it, and those it is part of, where
    /// they refuse that ([`RecomputeMonitor::refuse_failed_allocations`]).
    /// Whether one did.
    pub fn allocation_failed(&self) -> bool {
        let reason = self
            .allocation_refusal
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        let mut refused = reason.is_some();
        if let Some(reason) = reason {
            self.cancel_because(&reason);
        }
        for parent in &self.parents {
            refused |= parent.allocation_failed();
        }
        if refused {
            self.allocation_refused.store(true, Ordering::Relaxed);
        }
        refused
    }

    /// Whether a failed allocation cancelled it or one of its parents
    /// ([`RecomputeMonitor::allocation_failed`]).
    pub fn refused_for_allocation(&self) -> bool {
        self.allocation_refused.load(Ordering::Relaxed)
            || self.parents.iter().any(|p| p.refused_for_allocation())
    }

    /// Whether it was cancelled, one of its parents was, or its deadline
    /// passed ([`RecomputeMonitor::within`]). Once true it stays so.
    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
            || self.past_deadline()
            || self.past_evaluation_time()
            || self.parents.iter().any(|p| p.is_cancelled())
    }

    /// Whether the evaluation running now is one of
    /// [`RecomputeMonitor::limit_evaluations`] past its time: it then
    /// cancels the monitor with [`EVALUATION_TOO_LONG`] (where it was not
    /// cancelled already, by a request or its deadline).
    fn past_evaluation_time(&self) -> bool {
        if !self.timed.load(Ordering::Relaxed) {
            return false;
        }
        let over = self
            .evaluation_deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .is_some_and(|(_, deadline)| now() >= deadline);
        if over {
            {
                let mut kept = self.reason.lock().unwrap_or_else(PoisonError::into_inner);
                if kept.is_none() && !self.cancel.load(Ordering::Relaxed) && !self.past_deadline() {
                    *kept = Some(EVALUATION_TOO_LONG.to_owned());
                }
            }
            self.cancel();
        }
        over
    }

    pub fn progress(&self) -> Progress {
        Progress {
            position: self.position.load(Ordering::Relaxed),
            total: self.total.load(Ordering::Relaxed),
            evaluated: self.evaluated.load(Ordering::Relaxed),
            feature: self
                .feature
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
            cancelled: self.is_cancelled(),
        }
    }

    /// For tests: every evaluation, and every result restored from the
    /// result store (mitcad#887), takes `ms` longer, so that a test can
    /// watch the progress and cancel a recompute of a small model. The
    /// delay ends early on a cancel, and the evaluation is then dropped as
    /// one cancelled while it ran. The recompute times leave it out.
    pub fn set_test_delay(&self, ms: u32) {
        self.delay_ms.store(ms, Ordering::Relaxed);
    }

    /// For tests: waits the test delay (`set_test_delay`), or until a
    /// cancel, where a job that evaluates no features does a step of its
    /// work (an item of a `.dwg` import, mitcad#589), so that a test can
    /// cancel it while it runs.
    pub fn test_pause(&self) {
        let delay = Duration::from_millis(u64::from(self.delay_ms.load(Ordering::Relaxed)));
        let mut slept = Duration::ZERO;
        while slept < delay && !self.is_cancelled() {
            let step = DELAY_STEP.min(delay - slept);
            thread::sleep(step);
            slept += step;
        }
    }

    /// For tests: cancel as soon as `evaluations` evaluations were kept in
    /// the cache, as a user who cancels between two features.
    pub fn cancel_after(&self, evaluations: usize) {
        self.cancel_after.store(evaluations, Ordering::Relaxed);
        if self.evaluated.load(Ordering::Relaxed) >= evaluations {
            self.cancel();
        }
    }

    /// Before the feature at `position` of the `total` before the marker:
    /// stops a cancelled recompute.
    pub fn enter(&self, position: usize, total: usize) -> Result<(), Cancelled> {
        self.position.store(position, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
        self.check()
    }

    /// A feature is about to be evaluated (a cache miss).
    pub fn evaluating(&self, name: &str) {
        let mut feature = self.feature.lock().unwrap_or_else(PoisonError::into_inner);
        feature.clear();
        feature.push_str(name);
    }

    /// An evaluation returned: after the test delay, tells whether it may
    /// be kept (no cancel came while it ran).
    pub fn evaluation_done(&self) -> Result<(), Cancelled> {
        let delay = Duration::from_millis(u64::from(self.delay_ms.load(Ordering::Relaxed)));
        let mut slept = Duration::ZERO;
        while slept < delay {
            self.check()?;
            let step = DELAY_STEP.min(delay - slept);
            thread::sleep(step);
            slept += step;
        }
        self.check()
    }

    /// Puts `question` to the job's user (the `.f3d` import asks what to do
    /// with the bodies it already imported, mitcad#283): the thread that
    /// shows the progress finds it with [`RecomputeMonitor::question`] and
    /// gives the user's answer with [`RecomputeMonitor::answer`], which the
    /// job takes with [`RecomputeMonitor::take_answer`]. A new question
    /// replaces one not answered and drops an answer not taken.
    pub fn ask(&self, question: &str) {
        let mut q = self.question.lock().unwrap_or_else(PoisonError::into_inner);
        q.asked = Some(question.to_owned());
        q.answer = None;
    }

    /// The question asked and not answered yet ([`RecomputeMonitor::ask`]).
    pub fn question(&self) -> Option<String> {
        self.question
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .asked
            .clone()
    }

    /// Answers the question asked; without one it does nothing.
    pub fn answer(&self, answer: &str) {
        let mut q = self.question.lock().unwrap_or_else(PoisonError::into_inner);
        if q.asked.take().is_some() {
            q.answer = Some(answer.to_owned());
        }
    }

    /// The answer given to the question, once (None before it is given).
    pub fn take_answer(&self) -> Option<String> {
        self.question
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .answer
            .take()
    }

    /// An evaluation went into the cache.
    pub fn kept(&self) {
        let kept = self.evaluated.fetch_add(1, Ordering::Relaxed) + 1;
        if kept >= self.cancel_after.load(Ordering::Relaxed) {
            self.cancel();
        }
    }

    /// The recompute went through all `total` features before the marker.
    pub fn finish(&self, total: usize) {
        self.position.store(total, Ordering::Relaxed);
        self.total.store(total, Ordering::Relaxed);
    }

    /// The recomputes it is given stop at the first of `features` that
    /// fails (from the cache or evaluated), cancelling it with
    /// [`MUST_BUILD_FAILED`] (mitcad#4795): a job whose change is of no use
    /// once one of them fails (the `.f3d` import's retry of an item with
    /// features suppressed long before it built again, which rebuilt every
    /// feature after them for minutes though the next one failed at once)
    /// gives up there, the command refused and the document as it was.
    /// Replaces the features given before; none (the start) stops nowhere.
    pub fn stop_at_failure_of(&self, features: impl IntoIterator<Item = FeatureUid>) {
        let mut must = self
            .must_build
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *must = features.into_iter().collect();
    }

    /// The feature `feature` failed in a recompute: stops it where the
    /// feature must build ([`RecomputeMonitor::stop_at_failure_of`]).
    pub fn feature_failed(&self, feature: FeatureUid) -> Result<(), Cancelled> {
        let must = self
            .must_build
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .contains(&feature);
        if must {
            self.failed_must_build
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .get_or_insert(feature);
            self.cancel_because(MUST_BUILD_FAILED);
            return Err(Cancelled);
        }
        Ok(())
    }

    /// The first feature that must build ([`RecomputeMonitor::stop_at_failure_of`])
    /// that failed, which cancelled it with [`MUST_BUILD_FAILED`]; none
    /// before (mitcad#5777: the `.f3d` import's trace names it, where a
    /// retry with the features suppressed before an item built again gave
    /// up).
    pub fn failed_must_build(&self) -> Option<FeatureUid> {
        *self
            .failed_must_build
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }

    /// An evaluation of one of `features` that runs longer than its time
    /// (on the clock of [`now`]) is cut short, as by a cancel, and the
    /// recompute stops, the monitor cancelled with [`EVALUATION_TOO_LONG`]
    /// (mitcad#4929): a job that takes a feature that took a second to
    /// build for failing once it takes many times that (the `.f3d`
    /// import's retry of an item with features suppressed before it built
    /// again, in which one chamfer that had built went through over a
    /// hundred tries in one evaluation, for minutes, without failing:
    /// [`RecomputeMonitor::stop_at_failure_of`] alone looks at a feature
    /// only once its evaluation returns). The kernel's long operations stop
    /// inside the evaluation (P7e, `Kernel::interruptible`). Replaces the
    /// times given before; none (the start) limits nothing.
    pub fn limit_evaluations(&self, features: impl IntoIterator<Item = (FeatureUid, Duration)>) {
        let mut limits = self.limits.lock().unwrap_or_else(PoisonError::into_inner);
        *limits = features.into_iter().collect();
    }

    /// The feature `feature` is about to be evaluated: its time
    /// ([`RecomputeMonitor::limit_evaluations`]) starts, if it has one.
    pub fn evaluating_feature(&self, feature: FeatureUid) {
        let limit = self
            .limits
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&feature)
            .copied();
        let Some(deadline) = limit.and_then(|limit| now().checked_add(limit)) else {
            return;
        };
        *self
            .evaluation_deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some((feature, deadline));
        self.timed.store(true, Ordering::Relaxed);
    }

    /// The evaluation of `feature` returned and was kept: its time
    /// ([`RecomputeMonitor::evaluating_feature`]) ends.
    pub fn evaluated_feature(&self, feature: FeatureUid) {
        let mut deadline = self
            .evaluation_deadline
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if deadline.is_some_and(|(uid, _)| uid == feature) {
            *deadline = None;
            self.timed.store(false, Ordering::Relaxed);
        }
    }

    fn check(&self) -> Result<(), Cancelled> {
        if self.is_cancelled() {
            Err(Cancelled)
        } else {
            Ok(())
        }
    }
}

/// The import's clock (mitcad#874): an instant that moves as the wall
/// clock does while the process's threads get the processors they want,
/// and more slowly while they wait for processors that other work holds.
/// The time limits of a design's import (an item's time and its shares,
/// a definition's own time, the deadlines of [`RecomputeMonitor::within`])
/// are on it, so that what an import decides does not hang on the load
/// beside it: on an idle machine it is the wall clock's time, and a
/// definition that takes 14 s alone still takes about 14 s of it when
/// other processes keep it waiting half the time. Its instants are only
/// compared with each other (and [`since`]); a wall clock's instant is not
/// one of them.
///
/// Linux measures it: every [`PACE_STEP`] the clock takes, over all the
/// process's threads (`/proc/self/task/*/schedstat`), the time they ran
/// and the time they waited runnable for a processor, and moves on by
/// that interval times the share they ran. A thread blocked (waiting for
/// a lock, a worker or the user) counts as the wall clock does. A thread
/// that runs while the other logical processor of its core is busy too
/// (simultaneous multithreading) runs slower without waiting: once more
/// logical processors are busy than the machine has cores
/// (`/proc/stat`), the clock moves more slowly by the share of the
/// processors that share a core, down to [`SHARED_CORE_SPEED`] when all
/// are busy. Elsewhere it is the wall clock.
pub fn now() -> Instant {
    if let Some(at) = PACE_FOR_TESTS.with(|p| p.get()).map(|(start, rate)| {
        start
            + Instant::now()
                .saturating_duration_since(start)
                .mul_f64(rate)
    }) {
        return at;
    }
    if WALL_FOR_TESTS.load(Ordering::Relaxed) {
        return Instant::now();
    }
    PACE.get_or_init(Pace::new).now()
}

/// The time the calling thread has run on a processor so far, without its
/// waits for one (Linux: `/proc/thread-self/schedstat`); None where it
/// cannot be read. For the import's trace (W-782): set beside the time on
/// [`now`]'s clock it tells work that has grown from a machine that is full.
pub fn thread_ran() -> Option<Duration> {
    #[cfg(target_os = "linux")]
    {
        let text = std::fs::read_to_string("/proc/thread-self/schedstat").ok()?;
        let ran = text.split_whitespace().next()?.parse::<u64>().ok()?;
        Some(Duration::from_nanos(ran))
    }
    #[cfg(not(target_os = "linux"))]
    {
        None
    }
}

/// For tests: [`now`] is the wall clock in the whole process from this
/// call on, on every thread (a thread's [`pace_for_tests`] still goes
/// first), so that a test whose outcome hangs on a time limit runs out of
/// it after the same wall time however busy the machine is.
#[doc(hidden)]
pub fn wall_pace_for_tests() {
    WALL_FOR_TESTS.store(true, Ordering::Relaxed);
}

static WALL_FOR_TESTS: AtomicBool = AtomicBool::new(false);

/// How fast [`now`]'s clock moves against the wall clock, as last measured
/// (mitcad#4917): 1 while the process gets the processors it wants, its
/// share of them under a load (never below [`PACE_FLOOR`]). A time on the
/// clock that bounds work keeping a wall-clock deadline of its own (the
/// geometry kernel's comparison of two bodies) is that time divided by it.
pub fn pace() -> f64 {
    if let Some((_, rate)) = PACE_FOR_TESTS.with(|p| p.get()) {
        return rate;
    }
    if WALL_FOR_TESTS.load(Ordering::Relaxed) {
        return 1.0;
    }
    PACE.get_or_init(Pace::new).pace()
}

/// The time on [`now`]'s clock since `instant` (one of its instants).
pub fn since(instant: Instant) -> Duration {
    now().saturating_duration_since(instant)
}

/// For tests: on the calling thread, [`now`] moves at `rate` times the
/// wall clock from this call on (as under a load that leaves the process
/// that share of the processors); None goes back to the measured clock.
#[doc(hidden)]
pub fn pace_for_tests(rate: Option<f64>) {
    PACE_FOR_TESTS.with(|p| p.set(rate.map(|r| (Instant::now(), r))));
}

thread_local! {
    static PACE_FOR_TESTS: std::cell::Cell<Option<(Instant, f64)>> =
        const { std::cell::Cell::new(None) };
}

/// How often [`now`]'s clock measures the process's share of the
/// processors at most (in between it moves at the share last measured).
pub const PACE_STEP: Duration = Duration::from_millis(100);

/// The least share [`now`]'s clock moves at: a process that gets no
/// processor at all for a while still has its limits pass in the end.
const PACE_FLOOR: f64 = 0.02;

/// The part of its share [`now`]'s clock moves at while the times it gave
/// out are ahead of the measured time: below 1, so that this catches up,
/// and above 0, so that the clock never stands still.
const PACE_CATCH_UP: f64 = 0.5;

/// How fast a thread runs, against a core to itself, while the other
/// logical processor of its core is busy (and the cores are clocked down
/// as when all are busy): a pattern of threads that took 34 s alone took
/// 66 s of the time it ran beside 32 busy processes on 16 cores with two
/// logical processors each (mitcad#874).
pub const SHARED_CORE_SPEED: f64 = 0.5;

static PACE: OnceLock<Pace> = OnceLock::new();

/// [`now`]'s clock.
struct Pace {
    /// Its instants are this plus the clock's time.
    base: Instant,
    state: Mutex<PaceState>,
}

struct PaceState {
    /// The wall clock at the last measurement, the clock's time then and
    /// the share of the processors the process got in the interval before.
    wall: Instant,
    at: Duration,
    rate: f64,
    /// The latest time given out, and the wall clock then: the clock never
    /// goes back.
    given: Duration,
    given_wall: Instant,
    /// The least time given out at the last measurement: the clock goes on
    /// from there at [`PACE_CATCH_UP`] of its share where it is ahead.
    from: Duration,
    /// Each thread's time run and time waited for a processor
    /// (nanoseconds) at the last measurement.
    threads: std::collections::HashMap<u64, (u64, u64)>,
    /// The machine's logical processors and cores, and its processors'
    /// busy and total time (`/proc/stat`) at the last measurement.
    logical: f64,
    cores: f64,
    machine: (u64, u64),
}

impl PaceState {
    /// The process got the share `rate` of the processors from the last
    /// measurement to `wall`.
    fn measured(&mut self, wall: Instant, rate: f64) {
        self.from = self.given
            + wall
                .saturating_duration_since(self.given_wall)
                .mul_f64(rate * PACE_CATCH_UP);
        self.at += wall.saturating_duration_since(self.wall).mul_f64(rate);
        self.wall = wall;
        self.rate = rate;
    }

    /// The clock's time at `wall`. Where the times given out since the
    /// measurement before went ahead of what was then measured, the clock
    /// goes on at [`PACE_CATCH_UP`] of its share until the measured time
    /// has come up to it. (It stood still until then: an item that
    /// started there took no time at all, whatever it did, and was tried
    /// however short its time was.)
    fn give(&mut self, wall: Instant) -> Duration {
        let past = wall.saturating_duration_since(self.wall);
        let measured = self.at + past.mul_f64(self.rate);
        let least = self.from + past.mul_f64(self.rate * PACE_CATCH_UP);
        // (Another thread may have read a later wall clock and come first.)
        self.given = self.given.max(measured).max(least);
        self.given_wall = self.given_wall.max(wall);
        self.given
    }
}

impl Pace {
    fn new() -> Self {
        let mut threads = std::collections::HashMap::new();
        sample_threads(&mut threads);
        let (logical, cores) = processors();
        let machine = machine_times();
        let wall = Instant::now();
        Self {
            base: wall,
            state: Mutex::new(PaceState {
                wall,
                at: Duration::ZERO,
                rate: 1.0,
                given: Duration::ZERO,
                given_wall: wall,
                from: Duration::ZERO,
                threads,
                logical,
                cores,
                machine,
            }),
        }
    }

    fn now(&self) -> Instant {
        let wall = Instant::now();
        let mut s = self.state.lock().unwrap_or_else(PoisonError::into_inner);
        if wall.saturating_duration_since(s.wall) >= PACE_STEP {
            let (ran, waited) = sample_threads(&mut s.threads);
            let machine = machine_times();
            let (busy, total) = (
                machine.0.saturating_sub(s.machine.0),
                machine.1.saturating_sub(s.machine.1),
            );
            s.machine = machine;
            let busy = if total == 0 {
                0.0
            } else {
                s.logical * busy as f64 / total as f64
            };
            let rate = (pace_rate(ran, waited) * core_speed(busy, s.logical, s.cores))
                .clamp(PACE_FLOOR, 1.0);
            s.measured(wall, rate);
        }
        self.base + s.give(wall)
    }

    /// The share the clock moves at (measured anew when [`PACE_STEP`] has
    /// passed).
    fn pace(&self) -> f64 {
        self.now();
        self.state
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .rate
    }
}

/// The share of the processors a process got whose threads ran `ran` and
/// waited runnable `waited` (nanoseconds, together) in an interval: 1
/// when they neither ran nor waited (all blocked), never below
/// [`PACE_FLOOR`].
pub fn pace_rate(ran: u64, waited: u64) -> f64 {
    let wanted = ran.saturating_add(waited);
    if wanted == 0 {
        return 1.0;
    }
    (ran as f64 / wanted as f64).clamp(PACE_FLOOR, 1.0)
}

/// How fast a thread runs against a core to itself when `busy` of the
/// machine's `logical` processors on its `cores` are busy: 1 while no
/// more are busy than there are cores (each can have one to itself), then
/// down to [`SHARED_CORE_SPEED`] as the busy ones beyond the cores share
/// them, all at `logical`.
pub fn core_speed(busy: f64, logical: f64, cores: f64) -> f64 {
    if logical <= cores || busy <= cores {
        return 1.0;
    }
    let shared = ((busy - cores) / (logical - cores)).clamp(0.0, 1.0);
    1.0 - (1.0 - SHARED_CORE_SPEED) * shared
}

/// The machine's logical processors and cores (Linux: the `cpuN` lines
/// of `/proc/stat` and the first one's siblings in its topology); the
/// same number twice where they cannot be read (no core is shared).
fn processors() -> (f64, f64) {
    #[cfg(target_os = "linux")]
    {
        let logical = std::fs::read_to_string("/proc/stat")
            .map(|t| {
                t.lines()
                    .filter(|l| {
                        l.starts_with("cpu") && l.as_bytes().get(3).is_some_and(u8::is_ascii_digit)
                    })
                    .count()
            })
            .unwrap_or(0);
        // "0,16" or "0-1": the logical processors of the first core.
        let siblings =
            std::fs::read_to_string("/sys/devices/system/cpu/cpu0/topology/thread_siblings_list")
                .map(|t| {
                    t.trim()
                        .split(',')
                        .map(|part| match part.split_once('-') {
                            Some((a, b)) => match (a.parse::<usize>(), b.parse::<usize>()) {
                                (Ok(a), Ok(b)) if b >= a => b - a + 1,
                                _ => 1,
                            },
                            None => 1,
                        })
                        .sum::<usize>()
                })
                .unwrap_or(1)
                .max(1);
        if logical > 0 {
            return (logical as f64, (logical / siblings).max(1) as f64);
        }
    }
    (1.0, 1.0)
}

/// The machine's processors' busy and total time so far (Linux: the
/// `cpu` line of `/proc/stat`, in its ticks; idle and waiting for
/// input are not busy); (0, 0) where it cannot be read.
fn machine_times() -> (u64, u64) {
    #[cfg(target_os = "linux")]
    {
        if let Ok(text) = std::fs::read_to_string("/proc/stat")
            && let Some(line) = text.lines().next()
            && line.starts_with("cpu ")
        {
            let fields: Vec<u64> = line
                .split_whitespace()
                .skip(1)
                .filter_map(|f| f.parse().ok())
                .collect();
            // user nice system idle iowait irq softirq steal (guest
            // times are counted in user and nice already).
            let total: u64 = fields.iter().take(8).sum();
            let idle = fields.get(3).copied().unwrap_or(0) + fields.get(4).copied().unwrap_or(0);
            return (total.saturating_sub(idle), total);
        }
    }
    (0, 0)
}

/// Reads every thread's time run and time waited for a processor into
/// `threads` (by thread id), and gives the growth of both, summed, since
/// the last reading (a new thread's from its start; the threads that
/// ended since are dropped). (0, 0) where it cannot be read.
fn sample_threads(threads: &mut std::collections::HashMap<u64, (u64, u64)>) -> (u64, u64) {
    #[cfg(target_os = "linux")]
    {
        let Ok(dir) = std::fs::read_dir("/proc/self/task") else {
            return (0, 0);
        };
        let mut seen = std::collections::HashMap::with_capacity(threads.len());
        let (mut ran, mut waited) = (0u64, 0u64);
        for entry in dir.flatten() {
            let Some(tid) = entry
                .file_name()
                .to_str()
                .and_then(|t| t.parse::<u64>().ok())
            else {
                continue;
            };
            let Ok(text) = std::fs::read_to_string(entry.path().join("schedstat")) else {
                continue;
            };
            let mut fields = text.split_whitespace().map(|f| f.parse::<u64>().ok());
            let (Some(Some(run)), Some(Some(wait))) = (fields.next(), fields.next()) else {
                continue;
            };
            let (run0, wait0) = threads.get(&tid).copied().unwrap_or((0, 0));
            ran = ran.saturating_add(run.saturating_sub(run0));
            waited = waited.saturating_add(wait.saturating_sub(wait0));
            seen.insert(tid, (run, wait));
        }
        *threads = seen;
        (ran, waited)
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = threads;
        (0, 0)
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use crate::monitor::{self, RecomputeMonitor};

    #[test]
    fn a_job_asks_its_user_and_takes_the_answer_once() {
        // mitcad#283: the import asks; the thread that shows the progress sees
        // the question until it answers; the job takes the answer once.
        let job = RecomputeMonitor::new();
        assert_eq!(job.question(), None);
        // An answer without a question is dropped.
        job.answer("keep");
        assert_eq!(job.take_answer(), None);
        job.ask("Keep the bodies?");
        assert_eq!(job.question().as_deref(), Some("Keep the bodies?"));
        assert_eq!(job.take_answer(), None);
        job.answer("replace");
        assert_eq!(job.question(), None);
        assert_eq!(job.take_answer().as_deref(), Some("replace"));
        assert_eq!(job.take_answer(), None);
        // A new question drops an answer not taken.
        job.ask("First?");
        job.answer("keep");
        job.ask("Second?");
        assert_eq!(job.take_answer(), None);
        assert_eq!(job.question().as_deref(), Some("Second?"));
    }

    #[test]
    fn the_import_s_clock_moves_at_the_share_of_the_processors_the_process_gets() {
        // (mitcad#874) All the time wanted ran: the wall clock's pace; half of
        // it waited for a processor: half the pace; nothing wanted (the
        // threads blocked): the wall clock's; never stopped altogether.
        assert_eq!(monitor::pace_rate(1_000, 0), 1.0);
        assert_eq!(monitor::pace_rate(500, 500), 0.5);
        assert_eq!(monitor::pace_rate(0, 0), 1.0);
        assert!(monitor::pace_rate(0, 1_000) > 0.0);
        // A core shared with another busy thread: no slower while no more
        // logical processors are busy than there are cores, at the shared
        // speed when all are busy, and between them in between.
        assert_eq!(monitor::core_speed(16.0, 32.0, 16.0), 1.0);
        assert_eq!(
            monitor::core_speed(32.0, 32.0, 16.0),
            monitor::SHARED_CORE_SPEED
        );
        let half = monitor::core_speed(24.0, 32.0, 16.0);
        assert!(half > monitor::SHARED_CORE_SPEED && half < 1.0);
        assert_eq!(monitor::core_speed(8.0, 8.0, 8.0), 1.0);
        // It never goes back, and moves with the wall clock on a machine with
        // processors to spare.
        let start = monitor::now();
        let wall = Instant::now();
        let mut last = start;
        while wall.elapsed() < 2 * monitor::PACE_STEP {
            let now = monitor::now();
            assert!(now >= last);
            last = now;
        }
        assert!(monitor::since(start) > Duration::ZERO);
        // Its pace against the wall clock (mitcad#4917): a share of the
        // processors, never none.
        let pace = monitor::pace();
        assert!(pace > 0.0 && pace <= 1.0, "{pace}");
        // A test's pace on its own thread.
        monitor::pace_for_tests(Some(0.25));
        assert_eq!(monitor::pace(), 0.25);
        let start = monitor::now();
        std::thread::sleep(Duration::from_millis(200));
        let paced = monitor::since(start);
        monitor::pace_for_tests(None);
        assert!(
            paced >= Duration::from_millis(45) && paced < Duration::from_millis(150),
            "{paced:?}"
        );
    }

    #[test]
    fn the_import_s_clock_never_stands_still_when_the_load_grows() {
        // The clock runs ahead at the wall clock's pace until a measurement
        // finds that the process got less; a time limit that starts there
        // must pass all the same.
        let ms = Duration::from_millis;
        let fresh = || super::Pace::new().state.into_inner().expect("no panic");
        let mut s = fresh();
        let start = s.wall;
        assert_eq!(s.give(start + ms(99)), ms(99));
        s.measured(start + ms(100), 0.5);
        let mut last = ms(99);
        for i in 0..1000 {
            let given = s.give(start + ms(100) + Duration::from_micros(10 * i));
            assert!(given > last, "{i}: {given:?} after {last:?}");
            last = given;
        }
        // What it was ahead is made up for: half of 1.1 s in the end.
        let off = s.give(start + ms(1100)).abs_diff(ms(550));
        assert!(off < Duration::from_micros(1), "{off:?}");
        // Asked less often than it measures, at the least share.
        let mut s = fresh();
        let start = s.wall;
        let mut last = s.give(start + ms(99));
        for i in 1..5 {
            let wall = start + ms(99 + 150 * i);
            s.measured(wall, super::PACE_FLOOR);
            let given = s.give(wall);
            assert!(given > last, "{i}: {given:?} after {last:?}");
            last = given;
        }
    }
}
