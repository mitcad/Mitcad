// SPDX-License-Identifier: MIT
//! Cancellation and progress of a running analysis (mitcad#1335, section 6:
//! every long loop checks the cancel flag often enough to stop within a
//! second).

use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

use crate::error::FeaError;
use crate::kept_steps::StepKeeper;
use crate::system_note::SystemNote;

/// The stage an analysis is in, for its progress row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// Meshing the bodies (the study's solve, before the solver's own
    /// stages; mitcad#2630).
    Mesh,
    /// Checking the set-up (materials, supports, rigid-body motion).
    Check,
    /// Building the element matrices into the system.
    Assembly,
    /// Factorising (direct solver) or preparing the preconditioner.
    Factorisation,
    /// Solving a load case.
    Solve,
    /// Stresses, strains and reactions.
    Recovery,
    /// A topology optimisation's design iterations (mitcad#3281); the
    /// fraction is of the most iterations.
    Optimise,
}

/// Where a nonlinear analysis is (mitcad#6789): the load step it solves,
/// how much of the load it carries and Newton's iteration.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LoadStep {
    /// The load step being solved (from 1) and how many there are.
    pub step: usize,
    pub steps: usize,
    /// The load factor reached (1: the full load).
    pub reached: f64,
    /// The increment tried: from and to which load factor.
    pub from: f64,
    pub to: f64,
    /// The iteration within the increment (from 1) and the most it may take.
    pub iteration: usize,
    pub max_iterations: usize,
    /// How many times the increment is halved from a whole load step, and
    /// the most it may be.
    pub halvings: usize,
    pub max_halvings: usize,
}

/// How a nonlinear analysis' increment ended (mitcad#6789).
#[derive(Clone, Debug, PartialEq)]
pub struct IncrementEnd {
    /// The load step it belongs to (from 1).
    pub step: usize,
    /// From and to which load factor.
    pub from: f64,
    pub to: f64,
    /// The iterations it took.
    pub iterations: usize,
    /// The relative residual of each iteration, as the results' history has
    /// them ([`crate::nonlinear::Increment::residuals`], mitcad#7002).
    pub residuals: Vec<f64>,
    /// Why it did not converge, in words; none when it did.
    pub failed: Option<String>,
    /// Whether it is halved and tried again.
    pub halved: bool,
    /// How long its elements' forces and stiffnesses took, and the linear
    /// solver (mitcad#7009).
    pub elements: Duration,
    pub solver: Duration,
    /// The stiffnesses the linear solver made ready, how long of its time
    /// that took, and the iterations of its own, none with the direct solver
    /// (mitcad#7338).
    pub stiffnesses: usize,
    pub preparing: Duration,
    pub linear_iterations: usize,
}

/// Where the contacts' solve is (mitcad#6789).
#[derive(Clone, Debug, PartialEq)]
pub struct ContactStep {
    /// The load case; none while the bolts are preloaded.
    pub load_case: Option<String>,
    /// The step being solved (from 1) and how many there are.
    pub step: usize,
    pub steps: usize,
    /// The iteration within the step (from 1).
    pub iteration: usize,
}

/// What an analysis that runs the linear solver inside its own loop tells
/// of that loop (mitcad#6789): each of the solver's runs would otherwise
/// report its own stages from 0 to 1 over the loop's.
#[derive(Clone, Debug, PartialEq)]
pub enum LoopProgress {
    /// An iteration of a nonlinear analysis starts.
    Load(LoadStep),
    /// An increment of a nonlinear analysis ended.
    Increment(IncrementEnd),
    /// An iteration of the contacts' solve starts.
    Contact(ContactStep),
    /// An iteration of a heat conduction with radiation starts (from 1), of
    /// at most so many.
    Radiation {
        iteration: usize,
        max_iterations: usize,
    },
    /// The contacts' or the radiation's loop is done; the analysis goes on
    /// with its other stages.
    Done,
}

/// A corner that pressed, or presses, in a [`ContactRound`].
#[derive(Clone, Debug, PartialEq)]
pub struct RoundCorner {
    /// The corner's node.
    pub corner: usize,
    /// The nodes of the other side it is paired with.
    pub other_side: Vec<usize>,
    /// Its pressure at the round's start and end (per undeformed area).
    pub was: f64,
    pub pressure: f64,
    /// Its gap at the end, by the round's pairing.
    pub gap: f64,
}

/// An iteration within a [`ContactRound`].
#[derive(Clone, Debug, PartialEq)]
pub struct RoundIteration {
    /// The relative residual before its correction.
    pub residual: f64,
    /// The share of the correction taken; 0 without one.
    pub share: f64,
    /// The work the forces out of balance do along the whole correction at its
    /// start: below 0 the stiffness is not positive along it.
    pub work: f64,
    /// The least share of the tangent that is the bodies' own along a direction
    /// its solve looked at, the rest being the help for bodies held by contacts;
    /// near 0 they are free to move there, below 0 they give way.
    pub own: f64,
    /// In how many directions the bodies give way by themselves (the tangent's
    /// negative pivots).
    pub negative: usize,
    /// The corners that opened, closed, or began or ceased to slide since the
    /// iteration before.
    pub switched: Vec<usize>,
}

/// A round of pairing the contacts of a nonlinear analysis (mitcad#7034): why
/// contacts do not settle shows only in the rounds one after another.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactRound {
    /// The increment: from and to which load factor.
    pub from: f64,
    pub to: f64,
    /// The round within it (from 1).
    pub round: usize,
    /// The share of the way from the last round's pairing to its end that this
    /// one was paired at; 1: at its end.
    pub share: f64,
    /// The relative residual a fresh pairing at the last round's end left.
    pub imbalance: f64,
    /// The largest displacement from where it was paired to where it ended.
    pub moved: f64,
    /// The corners that press at its start or its end (only at its start when
    /// it failed).
    pub corners: Vec<RoundCorner>,
    /// Its iterations.
    pub iterations: Vec<RoundIteration>,
    /// Why it did not converge, in words; none when it did.
    pub failed: Option<String>,
}

/// How long an analysis' direct solver took (mitcad#7084): its
/// factorisations, and the solves with them, which an eigen analysis makes
/// by the dozen for each.
#[derive(Debug, Default)]
pub struct DirectTimes {
    factorisations: Spent,
    solves: Spent,
}

/// How many of something there were, and their time together.
#[derive(Debug, Default)]
struct Spent {
    count: AtomicUsize,
    nanoseconds: AtomicU64,
}

impl Spent {
    fn add(&self, count: usize, took: Duration) {
        self.count.fetch_add(count, Ordering::Relaxed);
        let took = u64::try_from(took.as_nanos()).unwrap_or(u64::MAX);
        self.nanoseconds.fetch_add(took, Ordering::Relaxed);
    }

    fn read(&self) -> (usize, Duration) {
        (
            self.count.load(Ordering::Relaxed),
            Duration::from_nanos(self.nanoseconds.load(Ordering::Relaxed)),
        )
    }
}

impl DirectTimes {
    /// The factorisations' number and time.
    pub fn factorisations(&self) -> (usize, Duration) {
        self.factorisations.read()
    }

    /// The number of right-hand sides solved, and their time.
    pub fn solves(&self) -> (usize, Duration) {
        self.solves.read()
    }

    pub(crate) fn factorised(&self, took: Duration) {
        self.factorisations.add(1, took);
    }

    pub(crate) fn solved(&self, sides: usize, took: Duration) {
        self.solves.add(sides, took);
    }
}

/// What the caller passes to a running analysis: a cancel flag and a
/// progress callback, both optional, and whether the GPU may be used
/// (mitcad#3282: the user's preference; allowed unless turned off).
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn Fn(Stage, f64)>,
    loops: Option<&'a dyn Fn(LoopProgress)>,
    steps: Option<&'a dyn StepKeeper>,
    rounds: Option<&'a dyn Fn(ContactRound)>,
    direct: Option<&'a DirectTimes>,
    notes: Option<&'a dyn Fn(SystemNote)>,
    cpu_only: bool,
}

/// A running analysis' cancel flag, if it has one ([`Control::cancel_flag`]).
#[derive(Clone, Copy)]
pub(crate) struct CancelFlag<'a>(Option<&'a AtomicBool>);

impl CancelFlag<'_> {
    /// `Err(Cancelled)` once the flag is set.
    pub(crate) fn check(self) -> Result<(), FeaError> {
        match self.0 {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(FeaError::Cancelled),
            _ => Ok(()),
        }
    }
}

impl<'a> Control<'a> {
    /// No cancel flag, no progress.
    pub fn none() -> Self {
        Self::default()
    }

    /// Stops with [`FeaError::Cancelled`] soon after `flag` is set.
    pub fn with_cancel(mut self, flag: &'a AtomicBool) -> Self {
        self.cancel = Some(flag);
        self
    }

    /// Calls `progress(stage, fraction)` with the fraction of the stage
    /// done (0 to 1).
    pub fn with_progress(mut self, progress: &'a dyn Fn(Stage, f64)) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Calls `told` as an analysis with a loop of its own goes through it
    /// (mitcad#6789).
    pub fn with_loops(mut self, told: &'a dyn Fn(LoopProgress)) -> Self {
        self.loops = Some(told);
        self
    }

    /// Keeps a nonlinear analysis' load steps in `keeper` while it runs
    /// (mitcad#6969).
    pub fn with_steps(mut self, keeper: &'a dyn StepKeeper) -> Self {
        self.steps = Some(keeper);
        self
    }

    /// Calls `told` after each round of pairing the contacts of a nonlinear
    /// analysis (mitcad#7034): for finding out why they do not settle.
    pub fn with_rounds(mut self, told: &'a dyn Fn(ContactRound)) -> Self {
        self.rounds = Some(told);
        self
    }

    /// Adds up the direct solver's times in `times`, those of the solves
    /// inside an analysis' own iterations ([`Self::quiet`]) too
    /// (mitcad#7084).
    pub fn with_direct_times(mut self, times: &'a DirectTimes) -> Self {
        self.direct = Some(times);
        self
    }

    /// Calls `told` with what becomes known of the system solved, for the log
    /// (mitcad#7364).
    pub fn with_notes(mut self, told: &'a dyn Fn(SystemNote)) -> Self {
        self.notes = Some(told);
        self
    }

    /// The same cancel flag and device without progress: the steps of an
    /// analysis over time, which reports the time reached itself
    /// (mitcad#6152), and the linear solver inside an analysis' own
    /// iterations (mitcad#6789).
    pub fn quiet(mut self) -> Self {
        self.progress = None;
        self.loops = None;
        self.steps = None;
        self.rounds = None;
        self.notes = None;
        self
    }

    /// Whether the GPU backend may be used (the preference; mitcad#3282).
    /// Allowed by default: the solver still keeps small models and the
    /// direct solver on the CPU ([`crate::compute`]).
    pub fn with_gpu(mut self, allowed: bool) -> Self {
        self.cpu_only = !allowed;
        self
    }

    /// Whether the GPU backend may be used.
    pub fn gpu_allowed(&self) -> bool {
        !self.cpu_only
    }

    /// `Err(Cancelled)` once the flag is set.
    pub fn check(&self) -> Result<(), FeaError> {
        self.cancel_flag().check()
    }

    /// The cancel flag alone, for the threads of one step (the progress is
    /// reported by the analysis' own thread).
    pub(crate) fn cancel_flag(&self) -> CancelFlag<'a> {
        CancelFlag(self.cancel)
    }

    /// The cancel flag, for work on several threads (mitcad#6433).
    pub(crate) fn flag(&self) -> Option<&'a AtomicBool> {
        self.cancel
    }

    /// Where a nonlinear analysis keeps its load steps, if not by itself.
    pub(crate) fn steps(&self) -> Option<&'a dyn StepKeeper> {
        self.steps
    }

    /// Where the direct solver's times are added up, if wanted.
    pub(crate) fn direct_times(&self) -> Option<&'a DirectTimes> {
        self.direct
    }

    /// Reports progress.
    pub fn report(&self, stage: Stage, fraction: f64) {
        if let Some(progress) = self.progress {
            progress(stage, fraction.clamp(0.0, 1.0));
        }
    }

    /// Tells what became known of the system.
    pub(crate) fn note(&self, note: SystemNote) {
        if let Some(notes) = self.notes {
            notes(note);
        }
    }

    /// Reports where an analysis' own loop is.
    pub fn report_loop(&self, progress: LoopProgress) {
        if let Some(loops) = self.loops {
            loops(progress);
        }
    }

    /// Whether someone listens to the contact rounds.
    pub(crate) fn tells_rounds(&self) -> bool {
        self.rounds.is_some()
    }

    /// Reports a contact round, put together only when someone listens.
    pub(crate) fn report_round(&self, round: impl FnOnce() -> ContactRound) {
        if let Some(rounds) = self.rounds {
            rounds(round());
        }
    }
}
