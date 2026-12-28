// SPDX-License-Identifier: MIT
//! Why a flow was refused or stopped, in words.

use std::fmt;

/// Why a flow was refused or stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum FlowError {
    /// The set-up cannot be solved: what is wrong with it.
    Setup(String),
    /// The cells do not fit in the memory that may be used, or in the
    /// GPU's.
    TooLarge,
    /// The cells need more memory than the computer has free.
    Memory {
        /// Bytes the solve needs.
        needed: u64,
        /// Bytes allowed.
        limit: u64,
    },
    /// The flow grew without bound: the cells are too coarse for it.
    Unstable,
    /// The caller cancelled the solve before it had a result to keep.
    Cancelled,
    /// No GPU that computes was there when one was asked for.
    NoGpu,
    /// The GPU reported an error or was lost: its own words, for the log
    /// (the message says what to do instead).
    GpuStopped(String),
    /// A stored results file cannot be read: what is wrong with it.
    Damaged(String),
}

impl FlowError {
    /// The same in a cooling study's words, whose fluid is always air.
    pub fn of_air(&self) -> String {
        match self {
            Self::TooLarge => "the airflow does not fit in memory: choose less detail".to_owned(),
            Self::Memory { needed, limit } => format!(
                "the airflow needs {} MiB of memory and {} MiB may be used: choose less detail",
                needed.div_ceil(1 << 20),
                limit / (1 << 20)
            ),
            other => other.to_string(),
        }
    }
}

impl fmt::Display for FlowError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Setup(text) => f.write_str(text),
            Self::TooLarge => f.write_str("the flow does not fit in memory: choose less detail"),
            Self::Memory { needed, limit } => write!(
                f,
                "the flow needs {} MiB of memory and {} MiB may be used: choose less detail",
                needed.div_ceil(1 << 20),
                limit / (1 << 20)
            ),
            Self::Unstable => f.write_str(
                "the flow could not be followed with cells this large: choose more detail or a lower speed",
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

impl std::error::Error for FlowError {}

#[cfg(feature = "gpu")]
impl From<mitcad_gpu::Failure> for FlowError {
    fn from(failure: mitcad_gpu::Failure) -> Self {
        match failure {
            mitcad_gpu::Failure::TooLarge => Self::TooLarge,
            mitcad_gpu::Failure::Stopped(why) => Self::GpuStopped(why),
        }
    }
}
