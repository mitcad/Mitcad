// SPDX-License-Identifier: MIT
//! Insert Sheet Parts (mitcad#5795; reference `sheet-metal.md`, "Insert
//! Sheet Parts"; `app/COMMANDS.md`): sheet parts in components of their own
//! from a DXF, DWG or SVG drawing, in two commands so that the profiles can
//! be picked by hand in between, as Extrude's are:
//!
//! - `sheet.insert_source` reads the drawing into one source sketch with a
//!   record of which entity and layer became which curve, and says which
//!   profiles the automatic recognition takes and where outlines do not
//!   close (`source.rs`);
//! - `sheet.parts_from_sketch` makes a component of each chosen profile
//!   with its Sheet Rules, material, Face and Folds, the parts of one shape
//!   as occurrences of one component, and with Keep Layout a cut sheet and
//!   nests with the parts where the drawing has them (`parts.rs`).
//!
//! The `sheet_source_info` query tells a drawing's layers, texts and unit
//! before anything is made.

use serde::Deserialize;
use serde_json::Value;

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

// The source sketch from the drawing (step 1).
mod source;
// The parts, their folds, their shapes and their layout (steps 2 and 4 to 6).
mod parts;
// The geometry of both without a document.
mod shapes;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", deny_unknown_fields)]
    pub(crate) enum SheetPartsCommand {
        "sheet.insert_source" => InsertSource(Box<source::SourceInput>),
        "sheet.parts_from_sketch" => PartsFromSketch(Box<parts::PartsCommand>),
    }
}

/// Runs an Insert Sheet Parts command.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SheetPartsCommand,
) -> Result<Value, ApiError> {
    match command {
        SheetPartsCommand::InsertSource(input) => source::insert_source(doc, *input),
        SheetPartsCommand::PartsFromSketch(c) => parts::parts_from_sketch(doc, &c),
    }
}

/// The `sheet_source_info` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SheetSourceInfoQuery {
    path: String,
    #[serde(default)]
    unit: Option<String>,
    #[serde(default)]
    scale: Option<f64>,
}

/// Answers `sheet_source_info`: the drawing's format, whether it names a
/// unit, its layers with how many entities and texts each, its texts and
/// its box (mm).
pub(crate) fn source_info(query: &SheetSourceInfoQuery) -> Result<Value, ApiError> {
    source::info_json(&query.path, query.unit.as_deref(), query.scale)
}
