// SPDX-License-Identifier: MIT
//! Background computation (P7): the progress and cancel request of a job,
//! shared by the thread that computes a document and the thread that shows
//! the progress.
//!
//! The application attaches a new [`JobControl`] to the document before it
//! hands the document to its worker thread, and detaches it when the job is
//! back; every recompute of the job reports to it and stops between two
//! features once it is cancelled, and the geometry's long operations stop
//! inside the feature being evaluated (P7e, `kernel/cancel.rs`). A
//! cancelled command, undo, redo, preview or `update_links` fails with "the
//! computation was cancelled" and changes nothing
//! (`core/model-api/src/reference/core.md`, "Progress and cancellation"); a
//! cancelled `import_f3d` stops early and keeps what it imported (T1e).

use std::sync::Arc;

use mitcad_model::RecomputeMonitor;

use crate::Document;
use crate::ffi::JobProgress;

/// A job's [`RecomputeMonitor`]. It is `Sync` (atomics and a mutex), so
/// both threads may use it through `&JobControl` at once. A cancelled
/// control stays cancelled: every job takes a new one.
pub struct JobControl(Arc<RecomputeMonitor>);

pub fn new_job_control() -> Box<JobControl> {
    Box::new(JobControl(Arc::new(RecomputeMonitor::new())))
}

impl JobControl {
    /// Asks the job to stop: its recompute stops before the next feature,
    /// or when the evaluation running now returns, which the geometry's
    /// long operations cut short (P7e).
    pub fn cancel(&self) {
        self.0.cancel();
    }

    pub fn is_cancelled(&self) -> bool {
        self.0.is_cancelled()
    }

    /// Why the job was cancelled when not on the user's request: the
    /// memory guard of model commands (mitcad#1480, `command_memory.rs`)
    /// stops a command that would run the process out of memory, and the
    /// application reports the command's error instead of a cancel. Empty
    /// otherwise.
    pub fn cancel_reason(&self) -> String {
        self.0.cancel_reason().unwrap_or_default()
    }

    pub fn progress(&self) -> JobProgress {
        let progress = self.0.progress();
        JobProgress {
            position: progress.position,
            total: progress.total,
            evaluated: progress.evaluated,
            feature: progress.feature,
            cancelled: progress.cancelled,
        }
    }

    /// For tests: every evaluation of the job takes `ms` longer.
    pub fn set_test_delay(&self, ms: u32) {
        self.0.set_test_delay(ms);
    }

    /// For tests: cancel once `evaluations` evaluations of the job were
    /// kept, as between two features (`RecomputeMonitor::cancel_after`).
    pub fn set_test_cancel_after(&self, evaluations: usize) {
        self.0.cancel_after(evaluations);
    }

    /// The job's question to the user waiting for an answer, empty when
    /// none waits (`RecomputeMonitor::ask`; the `.f3d` import asks what to
    /// do with the bodies it imported, mitcad#283).
    pub fn question(&self) -> String {
        self.0.question().unwrap_or_default()
    }

    /// Answers the question waiting.
    pub fn answer(&self, answer: &str) {
        self.0.answer(answer);
    }

    /// The monitor, for work that reports to the control beside a document
    /// (the background evaluation, mitcad#1267, `background.rs`).
    pub(crate) fn monitor(&self) -> Arc<RecomputeMonitor> {
        Arc::clone(&self.0)
    }
}

impl Document {
    /// The document's recomputes report to `control` until
    /// [`Document::detach_job`].
    pub(crate) fn attach_job(&mut self, control: &JobControl) {
        self.0.set_monitor(Some(Arc::clone(&control.0)));
    }

    pub(crate) fn detach_job(&mut self) {
        self.0.set_monitor(None);
    }

    /// The Flat Patterns the job changed, worked out and kept for the
    /// queries after it (mitcad#6624); a cancelled job keeps none.
    pub(crate) fn keep_flat_patterns(&self) -> usize {
        mitcad_ffi_queries::keep_flat_patterns(&self.0)
    }

    /// How many sheets were unfolded so far (mitcad#6624).
    pub(crate) fn flat_unfolds(&self) -> u64 {
        self.0.flat_unfolds()
    }
}
