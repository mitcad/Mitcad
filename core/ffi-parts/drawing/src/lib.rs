// SPDX-License-Identifier: MIT
//! Drawings (W-156): sheets, 2D drafting, annotations, cut sheets, symbols
//! and the Notebook, their queries and commands compiled for the OCCT
//! kernel; the files a save writes beside the design.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::Document;
use mitcad_model_api::parts::{Answers, Families};
use mitcad_model_api::{ApiError, DrawingApi, ExportOnSaveRun};
use serde_json::Value;

type Model = Document<OcctKernel>;

/// Whether an output file may be written: an error in words when not.
pub type OutputCheck<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// What answers the queries of this part.
pub fn answers() -> Answers<OcctKernel> {
    Answers::drawing()
}

/// The families of commands of this part.
pub fn families() -> Families<OcctKernel> {
    Families::drawing()
}

/// [`DrawingApi::export_drawing_checked`].
pub fn export_drawing_checked(
    doc: &Model,
    request: &str,
    check: OutputCheck<'_>,
) -> Result<Value, ApiError> {
    doc.export_drawing_checked(request, check)
}

/// [`mitcad_model_api::prepare_export_on_save`] (mitcad#7241).
pub fn prepare_export_on_save(
    doc: &Model,
    request: &str,
    monitor: std::sync::Arc<mitcad_model::RecomputeMonitor>,
) -> Result<ExportOnSaveRun<OcctKernel>, ApiError> {
    mitcad_model_api::prepare_export_on_save(doc, request, Some(monitor))
}

/// [`ExportOnSaveRun::run`].
pub fn run_export_on_save(
    run: &mut ExportOnSaveRun<OcctKernel>,
    stopped: &dyn Fn() -> bool,
) -> String {
    run.run(stopped).to_string()
}
