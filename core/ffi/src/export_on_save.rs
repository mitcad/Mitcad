// SPDX-License-Identifier: MIT
//! Export on Save (mitcad#7241): the application's side of
//! `mitcad_model_api::ExportOnSaveRun`.
//!
//! After a save the application makes an [`ExportRun`] of its idle document
//! on the document's thread and runs it on a worker thread of its own
//! (`app/files/ExportOnSaveWriter.cpp`), while the document is edited,
//! computed and drawn.

use std::sync::Arc;

use mitcad_model::RecomputeMonitor;
use mitcad_model_api::ExportOnSaveRun;

use crate::jobs::JobControl;
use crate::kernel::OcctKernel;
use crate::{ApiError, Document};

/// The files of one save, written from a copy of the document.
///
/// SAFETY (threads): as [`Document`], a run crosses threads only as a
/// handover through the worker's mutex (`app/framework/ModelWorker.hpp`).
/// Its document is a fork whose exported bodies share no sub-shape with the
/// window's (`mitcad_model::Document::fork_for_export`), so the view and a
/// model job may mesh the window's bodies while it runs.
pub struct ExportRun {
    run: ExportOnSaveRun<OcctKernel>,
    monitor: Arc<RecomputeMonitor>,
}

impl Document {
    /// Whether a save writes other files besides the design.
    pub(crate) fn exports_on_save(&self) -> bool {
        !self.0.export_on_save().written().is_empty()
    }

    /// The files of a save; `request` as `write_export_on_save` takes it.
    /// Reports to `control` and is stopped through it.
    pub(crate) fn export_on_save_run(
        &self,
        request: &str,
        control: &JobControl,
    ) -> Result<Box<ExportRun>, ApiError> {
        let monitor = control.monitor();
        let run =
            mitcad_ffi_commands::prepare_export_on_save(&self.0, request, Arc::clone(&monitor))?;
        Ok(Box::new(ExportRun { run, monitor }))
    }
}

impl ExportRun {
    /// Whether every file is as it was: nothing to write.
    pub(crate) fn is_settled(&self) -> bool {
        self.run.is_settled()
    }

    /// Writes the files not written yet; returns the command's answer.
    pub(crate) fn run(&mut self) -> String {
        let monitor = Arc::clone(&self.monitor);
        mitcad_ffi_commands::run_export_on_save(&mut self.run, &|| monitor.is_cancelled())
    }

    /// Takes the files written since the run was made, as the request's
    /// `written`.
    pub(crate) fn know(&mut self, written: &str) -> Result<(), ApiError> {
        self.run.know(written)
    }

    /// The next run writes the files left alone because MitCad did not
    /// write those that are there.
    pub(crate) fn replace(&mut self) {
        self.run.replace();
    }
}
