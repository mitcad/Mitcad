// SPDX-License-Identifier: MIT
//! The progress of a body's build in the geometry kernel: the kernel's
//! healing reports it face by face (`kernel/exchange.rs`), the .f3d
//! import's watchdog and its trace read it (`core/ffi-imports`,
//! `f3d_import.rs`).

use std::cell::Cell;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Instant;

thread_local! {
    /// While a body is built: when it last made progress, and the longest
    /// time it made none so far (for the trace).
    pub static BUILD_PROGRESS: Cell<Option<(Instant, f64)>> = const { Cell::new(None) };
}

/// Moves whenever a body's build makes progress, on any thread: a try
/// waiting for a build ahead of it ticks its watchdog with it.
pub static BUILD_TICKS: AtomicU64 = AtomicU64::new(0);

/// The build of a body advanced (`f3d_build_body`'s healing, face by face):
/// the import's progress, so that its watchdog takes only a kernel call
/// that does not return for a hang (mitcad#82: a body of 23 000 faces took
/// 84 s to heal).
pub(crate) fn build_progress() {
    mitcad_import::tick();
    BUILD_TICKS.fetch_add(1, Ordering::Relaxed);
    BUILD_PROGRESS.with(|p| {
        if let Some((last, longest)) = p.get() {
            let now = Instant::now();
            p.set(Some((now, longest.max((now - last).as_secs_f64()))));
        }
    });
}
