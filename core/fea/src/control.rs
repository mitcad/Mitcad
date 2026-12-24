// SPDX-License-Identifier: MIT
//! Cancellation and progress of a running analysis (mitcad#1335, section 6:
//! every long loop checks the cancel flag often enough to stop within a
//! second).

use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::FeaError;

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

/// What the caller passes to a running analysis: a cancel flag and a
/// progress callback, both optional, and whether the GPU may be used
/// (mitcad#3282: the user's preference; allowed unless turned off).
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn Fn(Stage, f64)>,
    cpu_only: bool,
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

    /// The same cancel flag and device without progress: the steps of an
    /// analysis over time, which reports the time reached itself
    /// (mitcad#6152).
    pub fn quiet(mut self) -> Self {
        self.progress = None;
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
        match self.cancel {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(FeaError::Cancelled),
            _ => Ok(()),
        }
    }

    /// Reports progress.
    pub fn report(&self, stage: Stage, fraction: f64) {
        if let Some(progress) = self.progress {
            progress(stage, fraction.clamp(0.0, 1.0));
        }
    }
}
