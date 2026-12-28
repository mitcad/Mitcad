// SPDX-License-Identifier: MIT
//! The model API's commands compiled for the OCCT kernel, here once
//! (mitcad#6633): what changes a document or evaluates its features
//! (commands, previews, scripts, designs read from their files), beside the
//! queries' instance in `mitcad-ffi-queries`, which this crate stands on.
//!
//! Plain functions, called by the crates above instead of the traits'
//! methods, for the reason `mitcad-ffi-queries` gives: in an optimised
//! build every crate that calls a generic function of the model compiles it
//! and all it reaches again.
//!
//! A new function of the api that runs a command, or of the model that
//! evaluates features, gets its line here.

use mitcad_model_commands::prelude::*;
use std::path::Path;

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::build::BuildMeta;
use mitcad_model::{BlobStore, DesignError, Document, FileError, FileFormat};
use mitcad_model_api::script_export::{self, RoundTrip};
use mitcad_model_api::{
    ApiError, DocumentApi, DrawingApi, ExportOnSaveRun, PreparedRange, PrintImportApi,
    PrintImportReader, ScriptApi, UrdfExportApi,
};
use mitcad_model_commands::RolledBackRun;
use mitcad_model_commands::file::{CopiedDesign, LinkedDesigns, PreviewedSave};
use mitcad_vcs::{ProjectRepo, VcsError};
use serde_json::Value;

pub use mitcad_ffi_queries::Model;

/// [`DocumentApi::command`].
pub fn command(doc: &mut Model, json: &str) -> Result<String, ApiError> {
    doc.command(json)
}

/// [`DocumentApi::preview`].
pub fn preview(doc: &mut Model, json: &str) -> Result<String, ApiError> {
    doc.preview(json)
}

/// [`PrintImportApi::command_with_print_reader`].
pub fn command_with_print_reader(
    doc: &mut Model,
    json: &str,
    reader: &dyn PrintImportReader,
) -> Result<String, ApiError> {
    doc.command_with_print_reader(json, reader)
}

/// Whether an output file may be written: an error in words when not.
pub type OutputCheck<'a> = &'a dyn Fn(&str) -> Result<(), String>;

/// [`UrdfExportApi::export_urdf_checked`].
pub fn export_urdf_checked(
    doc: &mut Model,
    request: &str,
    check: OutputCheck<'_>,
) -> Result<Value, ApiError> {
    doc.export_urdf_checked(request, check)
}

/// [`DrawingApi::export_drawing_checked`].
pub fn export_drawing_checked(
    doc: &Model,
    request: &str,
    check: OutputCheck<'_>,
) -> Result<Value, ApiError> {
    doc.export_drawing_checked(request, check)
}

/// [`ScriptApi::run_script_timed`].
pub fn run_script(
    doc: &mut Model,
    json: &str,
    times: Option<&mut String>,
) -> Result<String, ApiError> {
    doc.run_script_timed(json, times)
}

/// [`ScriptApi::run_script_steps`].
pub fn run_script_steps(
    doc: &mut Model,
    json: &str,
    times: Option<&mut String>,
) -> Result<Vec<Option<Value>>, ApiError> {
    doc.run_script_steps(json, times)
}

/// The design's timeline as a script, run on a new document and compared
/// with it ([`script_export::round_trip`]).
pub fn script_round_trip(doc: &Model) -> Result<RoundTrip, ApiError> {
    script_export::round_trip(doc, &mut Document::new(OcctKernel))
}

/// [`mitcad_model_api::export_pack_items`].
pub fn export_pack_items(doc: &mut Model, request: &str) -> Result<String, ApiError> {
    mitcad_model_api::export_pack_items(doc, request)
}

/// [`mitcad_model_api::in_place_target`].
pub fn in_place_target(holder: &Model, request: &str) -> Result<String, ApiError> {
    mitcad_model_api::in_place_target(holder, request)
}

/// [`mitcad_model_api::begin_edit_in_place`].
pub fn begin_edit_in_place(
    linked: &mut Model,
    holder: &Model,
    request: &str,
) -> Result<String, ApiError> {
    mitcad_model_api::begin_edit_in_place(linked, holder, request)
}

/// [`mitcad_model_api::finish_edit_in_place`].
pub fn finish_edit_in_place(
    holder: &mut Model,
    linked: &mut Model,
    request: &str,
) -> Result<String, ApiError> {
    mitcad_model_api::finish_edit_in_place(holder, linked, request)
}

/// [`mitcad_model_api::prepare_simulation_range`].
pub fn prepare_simulation_range(
    doc: &Model,
    request: &str,
) -> Result<PreparedRange<OcctKernel>, ApiError> {
    mitcad_model_api::prepare_simulation_range(doc, request)
}

/// [`PreparedRange::run`].
pub fn run_simulation_range(range: &PreparedRange<OcctKernel>) -> Result<Value, ApiError> {
    range.run()
}

/// [`Document::from_json`].
pub fn from_json(json: &str) -> Result<Model, FileError> {
    Document::from_json(json, OcctKernel)
}

/// [`Document::from_json_at`].
pub fn from_json_at(json: &str, path: &Path) -> Result<Model, FileError> {
    Document::from_json_at(json, path, OcctKernel)
}

/// [`Document::from_json_in`].
pub fn from_json_in(json: &str, store: &dyn BlobStore) -> Result<Model, FileError> {
    Document::from_json_in(json, store, OcctKernel)
}

/// [`Document::load_design`].
pub fn load_design(path: &Path) -> Result<Model, DesignError> {
    Document::load_design(path, OcctKernel)
}

/// [`Document::duplicate_file`].
pub fn duplicate_file(
    source: &Path,
    path: &Path,
    linked: LinkedDesigns,
) -> Result<CopiedDesign, DesignError> {
    Document::duplicate_file(source, path, OcctKernel, linked)
}

/// [`ProjectRepo::load_version`].
pub fn load_version(project: &ProjectRepo, rev: &str, file: &Path) -> Result<Model, VcsError> {
    project.load_version(rev, file, OcctKernel)
}

/// [`Document::save_file_drawing_preview`].
pub fn save_file_drawing_preview(
    doc: &mut Model,
    path: &Path,
    format: FileFormat,
) -> Result<PreviewedSave, DesignError> {
    doc.save_file_drawing_preview(path, format)
}

/// [`RolledBackRun::run`].
pub fn run_rolled_back(run: &mut RolledBackRun<OcctKernel>) -> bool {
    run.run()
}

/// The hole frames of a library's connector that lie on no hole of its
/// design ([`mitcad_model::build::hole_frame_problems`]), the design
/// evaluated; none for a design that cannot be read or evaluated, which the
/// rest of the library's check names.
pub fn hole_frame_problems(design: &str, meta: &BuildMeta) -> Vec<String> {
    let Ok(doc) = from_json(design) else {
        return Vec::new();
    };
    let Ok(evaluated) = mitcad_model::internal::features::evaluate_source(&OcctKernel, doc.state())
    else {
        return Vec::new();
    };
    mitcad_model_commands::build::hole_frame_problems(
        &OcctKernel,
        meta,
        &evaluated.mounts,
        &evaluated.bodies,
    )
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
