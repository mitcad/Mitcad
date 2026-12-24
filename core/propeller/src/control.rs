// SPDX-License-Identifier: MIT
//! Cancelling, progress and the errors of a propeller's calculation.

use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};

/// Why a propeller is not calculated.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropellerError {
    /// The caller asked to stop.
    Cancelled,
    /// What is wrong, in words.
    Refused(String),
}

impl fmt::Display for PropellerError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PropellerError::Cancelled => f.write_str("the analysis was cancelled"),
            PropellerError::Refused(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for PropellerError {}

/// A refusal in words.
pub(crate) fn refused<T>(why: impl Into<String>) -> Result<T, PropellerError> {
    Err(PropellerError::Refused(why.into()))
}

/// What the caller passes to a running calculation: a cancel flag and a
/// progress callback, both optional.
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

    /// Stops with [`PropellerError::Cancelled`] soon after `flag` is set.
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
    pub fn check(&self) -> Result<(), PropellerError> {
        match self.cancel {
            Some(flag) if flag.load(Ordering::Relaxed) => Err(PropellerError::Cancelled),
            _ => Ok(()),
        }
    }

    /// Reports the fraction done.
    pub fn report(&self, fraction: f64) {
        if let Some(progress) = self.progress {
            progress(fraction.clamp(0.0, 1.0));
        }
    }
}
