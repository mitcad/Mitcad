// SPDX-License-Identifier: MIT
//! Cancellation and progress of a running calculation. It takes far below
//! a second, but it runs as a job like every other study's solve.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::PumpError;

/// What the caller passes to a calculation: a cancel flag and a progress
/// callback, both optional.
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn Fn(f64)>,
}

impl<'a> Control<'a> {
    /// No cancel flag, no progress.
    pub fn none() -> Self {
        Self::default()
    }

    /// Stops with [`PumpError::Cancelled`] soon after `flag` is set.
    pub fn with_cancel(mut self, flag: &'a AtomicBool) -> Self {
        self.cancel = Some(flag);
        self
    }

    /// Calls `progress` with the fraction done (0 to 1).
    pub fn with_progress(mut self, progress: &'a dyn Fn(f64)) -> Self {
        self.progress = Some(progress);
        self
    }

    /// `Err(Cancelled)` once the flag is set.
    pub fn check(&self) -> Result<(), PumpError> {
        match self.cancel {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(PumpError::Cancelled),
            _ => Ok(()),
        }
    }

    /// Reports progress.
    pub fn report(&self, fraction: f64) {
        if let Some(progress) = self.progress {
            progress(fraction.clamp(0.0, 1.0));
        }
    }
}
