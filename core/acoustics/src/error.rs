// SPDX-License-Identifier: MIT
//! Why a calculation was refused or stopped, in words.

use std::fmt;

/// Why a calculation was refused or stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum AcousticsError {
    /// The set-up cannot be calculated: what is wrong with it.
    Setup(String),
    /// A line of a file cannot be read: its number (from 1) and what is
    /// wrong with it.
    Line {
        /// The line's number.
        line: usize,
        /// What is wrong.
        what: String,
    },
    /// The elements need more memory than may be used.
    Memory {
        /// Bytes needed.
        needed: u64,
        /// Bytes allowed.
        limit: u64,
    },
    /// The iterative solver did not reach its tolerance.
    NotConverged {
        /// The frequency it stopped at, Hz.
        frequency: f64,
        /// The relative residual reached.
        residual: f64,
    },
    /// The caller stopped the calculation before it had a result to keep.
    Cancelled,
    /// No GPU that computes was there when one was asked for.
    NoGpu,
    /// The GPU reported an error or was lost: its own words, for the log.
    GpuStopped(String),
    /// Stored results cannot be read: what is wrong with them.
    Damaged(String),
}

impl fmt::Display for AcousticsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(text) => f.write_str(text),
            Self::Line { line, what } => write!(f, "line {line}: {what}"),
            Self::Memory { needed, limit } => write!(
                f,
                "the radiation needs {} MiB of memory and {} MiB may be used: choose a lower highest frequency",
                needed.div_ceil(1 << 20),
                limit / (1 << 20)
            ),
            Self::NotConverged {
                frequency,
                residual,
            } => write!(
                f,
                "the radiation at {frequency:.0} Hz did not converge (relative residual {residual:.1e})"
            ),
            Self::Cancelled => f.write_str("the analysis was canceled"),
            Self::NoGpu => f.write_str("no GPU that can solve is available on this computer"),
            Self::GpuStopped(_) => f.write_str(
                "the GPU stopped while solving: turn off the GPU for simulation in Preferences to solve on the CPU",
            ),
            Self::Damaged(text) => write!(f, "the stored results are damaged: {text}"),
        }
    }
}

impl std::error::Error for AcousticsError {}

/// A set-up refused with `text`.
pub(crate) fn setup<T>(text: impl Into<String>) -> Result<T, AcousticsError> {
    Err(AcousticsError::Setup(text.into()))
}

#[cfg(feature = "gpu")]
impl From<mitcad_gpu::Failure> for AcousticsError {
    fn from(failure: mitcad_gpu::Failure) -> Self {
        match failure {
            mitcad_gpu::Failure::TooLarge => {
                Self::GpuStopped("its memory did not hold the elements".to_owned())
            }
            mitcad_gpu::Failure::Stopped(why) => Self::GpuStopped(why),
        }
    }
}
