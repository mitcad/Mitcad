// SPDX-License-Identifier: MIT
//! Stopping a running solve, following it, and whether it may use the GPU.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use crate::results::Results;

/// How far a solve is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Progress {
    /// The share of the longest solve done (0 to 1): it may end sooner.
    pub fraction: f64,
    /// Lengths of the body the wind has travelled.
    pub travel: f64,
    /// Seconds to the end of the longest solve, from the steps taken.
    pub seconds_left: Option<f64>,
    /// The mean drag so far (N).
    pub drag: Option<f64>,
    /// The hottest body's highest temperature so far (°C), of a cooling
    /// solve.
    pub hottest: Option<f64>,
}

/// What the caller passes to a solve; everything is optional.
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn Fn(Progress)>,
    live: Option<&'a dyn Fn(Results)>,
    cpu_only: bool,
    memory: Option<u64>,
    threads: usize,
}

impl<'a> Control<'a> {
    /// No cancel flag, no progress, the GPU allowed.
    pub fn none() -> Self {
        Self::default()
    }

    /// Stops soon after `flag` is set, with the results so far once the
    /// flow has passed the bodies ([`crate::solve`]).
    pub fn with_cancel(mut self, flag: &'a AtomicBool) -> Self {
        self.cancel = Some(flag);
        self
    }

    /// Calls `progress` a few times a second.
    pub fn with_progress(mut self, progress: &'a dyn Fn(Progress)) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Hands over the flow so far after a second and then every few
    /// seconds, as it develops.
    pub fn with_live(mut self, live: &'a dyn Fn(Results)) -> Self {
        self.live = Some(live);
        self
    }

    /// Whether the GPU may be used (the user's preference).
    pub fn with_gpu(mut self, allowed: bool) -> Self {
        self.cpu_only = !allowed;
        self
    }

    /// The most memory the solve may take on the CPU (bytes).
    pub fn with_memory(mut self, most: u64) -> Self {
        self.memory = Some(most);
        self
    }

    /// The most threads on the CPU (0: the computer's cores).
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    pub fn gpu_allowed(&self) -> bool {
        !self.cpu_only
    }

    pub fn threads(&self) -> usize {
        self.threads
    }

    pub fn memory(&self) -> Option<u64> {
        self.memory
    }

    pub fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// The cancel flag, for a device that looks at it between the boxes'
    /// steps (mitcad#6426).
    pub(crate) fn flag(&self) -> Option<&'a AtomicBool> {
        self.cancel
    }

    pub fn report(&self, progress: Progress) {
        if let Some(call) = self.progress {
            call(progress);
        }
    }

    /// The receiver of the flow so far.
    pub(crate) fn live(&self) -> Option<&'a dyn Fn(Results)> {
        self.live
    }
}

/// The cells a device steps in a second, as the last solve on it measured:
/// the CPU's and the GPU's, of an airflow and then of a cooling, whose steps
/// do more (0: none yet in this session).
static SPEEDS: [AtomicU64; 4] = [const { AtomicU64::new(0) }; 4];

/// Keeps a device's measured speed.
pub(crate) fn measured(gpu: bool, warm: bool, updates_per_second: f64) {
    if updates_per_second.is_finite() && updates_per_second > 0.0 {
        SPEEDS[usize::from(gpu) + 2 * usize::from(warm)]
            .store(updates_per_second as u64, Ordering::Relaxed);
    }
}

/// A device's cell updates a second as the last solve on it in this
/// session measured, none before one.
pub fn speed(gpu: bool, warm: bool) -> Option<f64> {
    let speed = SPEEDS[usize::from(gpu) + 2 * usize::from(warm)].load(Ordering::Relaxed);
    (speed > 0).then_some(speed as f64)
}
