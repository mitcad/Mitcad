// SPDX-License-Identifier: MIT
//! Stopping a running calculation, following it, and what it may use of the
//! computer.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::error::AcousticsError;

/// How far a calculation is.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Progress {
    /// The share of the work done, 0 to 1.
    pub fraction: f64,
    /// Seconds to its end, from the work done so far.
    pub seconds_left: Option<f64>,
    /// The frequency being solved, Hz.
    pub frequency: Option<f64>,
}

/// What the caller passes to a calculation; everything is optional.
#[derive(Clone, Copy, Default)]
pub struct Control<'a> {
    cancel: Option<&'a AtomicBool>,
    progress: Option<&'a dyn Fn(Progress)>,
    cpu_only: bool,
    memory: Option<u64>,
    threads: usize,
}

impl<'a> Control<'a> {
    /// No cancel flag, no progress, the GPU allowed.
    pub fn none() -> Self {
        Self::default()
    }

    /// Stops soon after `flag` is set.
    pub fn with_cancel(mut self, flag: &'a AtomicBool) -> Self {
        self.cancel = Some(flag);
        self
    }

    /// Calls `progress` as the work goes on, on the calling thread.
    pub fn with_progress(mut self, progress: &'a dyn Fn(Progress)) -> Self {
        self.progress = Some(progress);
        self
    }

    /// Whether the GPU may be used (the user's preference).
    pub fn with_gpu(mut self, allowed: bool) -> Self {
        self.cpu_only = !allowed;
        self
    }

    /// The most memory the calculation may take (bytes): the computer's
    /// free memory, or the part of it the study may use.
    pub fn with_memory(mut self, most: u64) -> Self {
        self.memory = Some(most);
        self
    }

    /// The most threads on the CPU (0: the computer's cores).
    pub fn with_threads(mut self, threads: usize) -> Self {
        self.threads = threads;
        self
    }

    /// Whether the GPU may be used.
    pub fn gpu_allowed(&self) -> bool {
        !self.cpu_only
    }

    /// The memory that may be used; without one given, [`MEMORY`].
    pub fn memory(&self) -> u64 {
        self.memory.unwrap_or(MEMORY)
    }

    /// The threads to use, at least one.
    pub fn threads(&self) -> usize {
        if self.threads > 0 {
            return self.threads;
        }
        std::thread::available_parallelism().map_or(1, |count| count.get())
    }

    /// Whether the caller wants it stopped.
    pub fn cancelled(&self) -> bool {
        self.cancel.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// The cancel flag and the memory alone, for the threads: the progress
    /// is the calling thread's.
    pub(crate) fn brake(&self) -> Brake<'a> {
        Brake {
            flag: self.cancel,
            memory: self.memory(),
        }
    }

    /// An error once the caller wants it stopped.
    pub(crate) fn check(&self) -> Result<(), AcousticsError> {
        if self.cancelled() {
            return Err(AcousticsError::Cancelled);
        }
        Ok(())
    }

    pub(crate) fn report(&self, progress: Progress) {
        if let Some(call) = self.progress {
            call(progress);
        }
    }
}

/// The memory a calculation keeps within when the caller names none.
pub const MEMORY: u64 = 2 << 30;

/// What the threads of a calculation look at: whether to stop, and the most
/// memory.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Brake<'a> {
    flag: Option<&'a AtomicBool>,
    pub(crate) memory: u64,
}

impl Brake<'_> {
    /// Whether the caller wants it stopped.
    pub(crate) fn pressed(&self) -> bool {
        self.flag.is_some_and(|flag| flag.load(Ordering::Relaxed))
    }

    /// An error once the caller wants it stopped.
    pub(crate) fn check(&self) -> Result<(), AcousticsError> {
        if self.pressed() {
            return Err(AcousticsError::Cancelled);
        }
        Ok(())
    }
}
