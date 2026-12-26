// SPDX-License-Identifier: MIT
//! The model API's queries compiled for the OCCT kernel, here once
//! (mitcad#6633): what reads a document and changes nothing.
//!
//! The model and its api are generic over the kernel, so the crate that
//! calls them on a `Document<OcctKernel>` compiles all it reaches. These
//! functions make that instance here, apart from the commands'
//! (`mitcad-ffi-commands`), so that no single crate holds the whole; the
//! light check `tools/light-checks/query-commands.py` keeps the queries
//! from reaching a command. They are plain functions and the crates above
//! call them, not the traits' methods: a debug build shares an upstream
//! crate's instance of a generic function (`share-generics`, opt-level 0
//! and 1), an optimised build compiles it again wherever it is called.
//!
//! A new function of the api that reads a document gets its line here.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_flight::FlightSession;
use mitcad_model::{Document, Kernel};
use mitcad_model_api::script_export::Exported;
use mitcad_model_api::{
    AnalysisApi, ApiError, DocumentApi, PreparedClips, PreparedFlight, PreparedMeshEstimate,
    PreparedMeshing, PreparedQuery, PreparedSolve, ReportApi,
};
use serde_json::Value;

/// The application's document.
pub type Model = Document<OcctKernel>;
/// A shape of its kernel.
pub type ModelShape = <OcctKernel as Kernel>::Shape;

/// [`DocumentApi::query`].
pub fn query(doc: &Model, json: &str) -> Result<String, ApiError> {
    doc.query(json)
}

/// [`ReportApi::report`].
pub fn report(doc: &Model, as_json: bool) -> Result<String, ApiError> {
    doc.report(as_json)
}

/// [`AnalysisApi::analysis`].
pub fn analysis(doc: &Model, json: &str, as_json: bool) -> Result<String, ApiError> {
    doc.analysis(json, as_json)
}

/// [`AnalysisApi::analysis_shape`].
pub fn analysis_shape(doc: &Model, json: &str) -> Result<Option<ModelShape>, ApiError> {
    doc.analysis_shape(json)
}

/// [`AnalysisApi::analysis_clips`].
pub fn analysis_clips(
    doc: &Model,
    json: &str,
) -> Result<Vec<Result<ModelShape, ApiError>>, ApiError> {
    doc.analysis_clips(json)
}

/// [`AnalysisApi::prepare_clips`].
pub fn prepare_clips(doc: &Model, json: &str) -> Result<PreparedClips<OcctKernel>, ApiError> {
    doc.prepare_clips(json)
}

/// [`PreparedClips::run`].
pub fn run_clips(clips: &PreparedClips<OcctKernel>) -> Vec<Result<ModelShape, ApiError>> {
    clips.run(&OcctKernel)
}

/// [`AnalysisApi::prepare_query`].
pub fn prepare_query(doc: &Model, json: &str) -> Result<PreparedQuery<OcctKernel>, ApiError> {
    doc.prepare_query(json)
}

/// [`PreparedQuery::run`].
pub fn run_query(query: &PreparedQuery<OcctKernel>) -> Result<Value, ApiError> {
    query.run(&OcctKernel)
}

/// [`mitcad_model_api::prepare_simulation_solve`].
pub fn prepare_simulation_solve(doc: &Model, request: &str) -> Result<PreparedSolve, ApiError> {
    mitcad_model_api::prepare_simulation_solve(doc, request)
}

/// [`mitcad_model_api::prepare_simulation_mesh`].
pub fn prepare_simulation_mesh(doc: &Model, request: &str) -> Result<PreparedMeshing, ApiError> {
    mitcad_model_api::prepare_simulation_mesh(doc, request)
}

/// [`mitcad_model_api::prepare_simulation_mesh_estimate`].
pub fn prepare_simulation_mesh_estimate(
    doc: &Model,
    request: &str,
) -> Result<PreparedMeshEstimate<OcctKernel>, ApiError> {
    mitcad_model_api::prepare_simulation_mesh_estimate(doc, request)
}

/// [`PreparedMeshEstimate::run`].
pub fn run_mesh_estimate(estimate: &PreparedMeshEstimate<OcctKernel>) -> Value {
    estimate.run(&OcctKernel)
}

/// [`mitcad_model_api::tutorial_query`].
pub fn tutorial_query(
    doc: &Model,
    request: &str,
    open_sketch: &str,
    design: &str,
) -> Result<String, ApiError> {
    mitcad_model_api::tutorial_query(doc, request, open_sketch, design)
}

/// [`mitcad_model_api::pack_items`].
pub fn pack_items(doc: &Model, request: &str) -> Result<String, ApiError> {
    mitcad_model_api::pack_items(doc, request)
}

/// [`mitcad_model_api::prepare_flight`].
pub fn prepare_flight(doc: &Model, study: &str) -> Result<FlightSession, ApiError> {
    mitcad_model_api::prepare_flight(doc, study)
}

/// [`mitcad_model_api::prepare_simulation_flight`].
pub fn prepare_simulation_flight(doc: &Model, request: &str) -> Result<PreparedFlight, ApiError> {
    mitcad_model_api::prepare_simulation_flight(doc, request)
}

/// [`mitcad_model_api::script_export::export_script`].
pub fn export_script(doc: &Model, upto: Option<&str>) -> Result<Exported, ApiError> {
    mitcad_model_api::script_export::export_script(doc, upto)
}

/// [`Document::keep_flat_patterns`].
pub fn keep_flat_patterns(doc: &Model) -> usize {
    doc.keep_flat_patterns()
}
