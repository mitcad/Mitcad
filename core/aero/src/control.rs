// SPDX-License-Identifier: MIT
//! Cancellation and progress of a running calculation.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::AeroError;

/// What the calculation is doing, for its progress row.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Stage {
    /// The strips' effect on each other.
    Lattice,
    /// The highest lift and the stall speed.
    Stall,
    /// The lift, drag and moment by angle of attack.
    Angles,
    /// Balanced flight by speed.
    Speeds,
    /// Stability and the control surfaces' effect.
    Stability,
}

/// What the caller passes to a running calculation: a cancel flag and a
/// progress callback, both optional.
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn Fn(Stage, f64)>,
}

impl<'a> Control<'a> {
    /// No cancel flag, no progress.
    pub fn none() -> Self {
        Self::default()
    }

    /// Stops with [`AeroError::Cancelled`] soon after `flag` is set.
    pub fn with_cancel(mut self, flag: &'a AtomicBool) -> Self {
        self.cancel = Some(flag);
        self
    }

    /// Calls `progress(stage, fraction)` with the share of the stage done
    /// (0 to 1).
    pub fn with_progress(mut self, progress: &'a dyn Fn(Stage, f64)) -> Self {
        self.progress = Some(progress);
        self
    }

    /// `Err(Cancelled)` once the flag is set.
    pub fn check(&self) -> Result<(), AeroError> {
        match self.cancel {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(AeroError::Cancelled),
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
