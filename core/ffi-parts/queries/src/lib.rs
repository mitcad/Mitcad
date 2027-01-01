// SPDX-License-Identifier: MIT
//! The queries that belong to no subject with a part of its own (W-156):
//! the timeline, bodies, faces and edges, measuring, printing, sketches,
//! parameters; the reports and analyses beside them. For the OCCT kernel.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::{Document, Kernel};
use mitcad_model_api::parts::QueryEntry;
use mitcad_model_api::{AnalysisApi, ApiError, PreparedClips, PreparedQuery, ReportApi};
use serde_json::Value;

type Model = Document<OcctKernel>;
/// A shape of the kernel.
pub type ModelShape = <OcctKernel as Kernel>::Shape;

/// What reads and answers a query.
pub fn entry() -> QueryEntry<OcctKernel> {
    QueryEntry::here()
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
