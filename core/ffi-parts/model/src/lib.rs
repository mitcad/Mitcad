// SPDX-License-Identifier: MIT
//! The commands that belong to no subject with a part of its own (W-156):
//! features, sketches, parameters, printing; previews and scripts. For the
//! OCCT kernel.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::Document;
use mitcad_model_api::parts::{CommandEntry, Families};
use mitcad_model_api::script_export::{self, Exported, RoundTrip};
use mitcad_model_api::{ApiError, PrintImportApi, PrintImportReader, ScriptApi};
use serde_json::Value;

type Model = Document<OcctKernel>;

/// What reads and runs a command, and previews.
pub fn entry() -> CommandEntry<OcctKernel> {
    CommandEntry::here()
}

/// The families of commands of this part.
pub fn families() -> Families<OcctKernel> {
    Families::model()
}

/// [`PrintImportApi::command_with_print_reader`].
pub fn command_with_print_reader(
    doc: &mut Model,
    json: &str,
    reader: &dyn PrintImportReader,
) -> Result<String, ApiError> {
    doc.command_with_print_reader(json, reader)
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

/// [`mitcad_model_api::script_export::export_script`].
pub fn export_script(doc: &Model, upto: Option<&str>) -> Result<Exported, ApiError> {
    mitcad_model_api::script_export::export_script(doc, upto)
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
