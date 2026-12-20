// SPDX-License-Identifier: MIT
//! Edit Polyline of 2D drafting as JSON (mitcad#5221; `reference/drafting.md` "2D
//! drafting: Edit Polyline"): `drafting_edit_polyline` closes, opens,
//! joins, widens, fits, spline-fits, decurves or reverses polylines, sets
//! their line type generation, or edits one's vertices and segments (the
//! command line's Edit vertex and the polyline grips' Add Vertex, Remove
//! Vertex and Convert), as one undo step.
//!
//! The work is the drafting crate's (`mitcad_drafting::pedit`), which the
//! command line's Edit Polyline (`pedit`) and the grips share.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::constraint;
use mitcad_model::drafting::pedit::{EditValues, edit_polylines};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingPeditCommand {
        "drafting_edit_polyline" => EditPolyline {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// A sheet (from 0): the polylines are in its paper space;
            /// else in the model space.
            #[serde(default)]
            sheet: Option<usize>,
            /// The polylines (lines and arcs become polylines first).
            handles: Vec<Handle>,
            /// What is done: `close`, `open`, `join`, `width`, `fit`,
            /// `spline`, `decurve`, `reverse`, `ltype_gen`,
            /// `insert_vertex`, `move_vertex`, `remove_vertex`,
            /// `straighten`, `break`, `tangent`, `vertex_width`,
            /// `add_vertex`, `convert_segment`.
            operation: String,
            /// Whether a line or an arc given becomes a polyline (true);
            /// false refuses them.
            #[serde(default = "yes")]
            convert: bool,
            #[serde(default)]
            vertex: Option<usize>,
            #[serde(default)]
            to_vertex: Option<usize>,
            #[serde(default)]
            segment: Option<usize>,
            #[serde(default)]
            at: Option<[f64; 2]>,
            #[serde(default)]
            width: Option<f64>,
            #[serde(default)]
            start_width: Option<f64>,
            #[serde(default)]
            end_width: Option<f64>,
            #[serde(default)]
            angle: Option<f64>,
            #[serde(default)]
            on: Option<bool>,
            #[serde(default)]
            spline_type: Option<String>,
            #[serde(default)]
            segments: Option<u32>,
            #[serde(default)]
            objects: Vec<Handle>,
            #[serde(default)]
            fuzz: Option<f64>,
            #[serde(default)]
            join_type: Option<String>,
        },
    }
}

/// The default of `convert`.
fn yes() -> bool {
    true
}

/// An operation as its undo step names it.
fn operation_name(operation: &str) -> &'static str {
    match operation {
        "close" => "Close",
        "open" => "Open",
        "join" => "Join",
        "width" => "Width",
        "fit" => "Fit",
        "spline" => "Spline",
        "decurve" => "Decurve",
        "reverse" => "Reverse",
        "ltype_gen" => "Ltype gen",
        "insert_vertex" => "Insert",
        "move_vertex" => "Move vertex",
        "remove_vertex" => "Remove Vertex",
        "straighten" => "Straighten",
        "break" => "Break",
        "tangent" => "Tangent",
        "vertex_width" => "Vertex width",
        "add_vertex" => "Add Vertex",
        "convert_segment" => "Convert segment",
        _ => "Edit",
    }
}

/// Runs Edit Polyline as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingPeditCommand,
) -> Result<Value, ApiError> {
    let DraftingPeditCommand::EditPolyline {
        drawing,
        sheet,
        handles,
        operation,
        convert,
        vertex,
        to_vertex,
        segment,
        at,
        width,
        start_width,
        end_width,
        angle,
        on,
        spline_type,
        segments,
        objects,
        fuzz,
        join_type,
    } = command;
    let values = EditValues {
        vertex,
        to_vertex,
        segment,
        at,
        width,
        start_width,
        end_width,
        angle,
        on,
        spline_type,
        segments,
        objects,
        fuzz,
        join_type,
    };
    let old = doc.find_drawing(&drawing)?;
    let uid = old.uid;
    let space = match sheet.and_then(|si| old.sheets.get(si)) {
        Some(s) => format!("the paper space of {}", s.name),
        None => "the model space".to_owned(),
    };
    let label = format!(
        "Edit Polyline ({}) in {space} of {}",
        operation_name(&operation),
        old.name
    );
    let id = old.space_id(sheet).map_err(ApiError)?;
    let mut changed = old.clone();
    let drafting = changed.drafting_mut().map_err(ApiError)?;
    let before = drafting.clone();
    let done =
        edit_polylines(drafting, &id, &handles, &operation, &values, convert).map_err(ApiError)?;
    constraint::keep(&before, drafting);
    doc.set_drawing(uid, label, changed)?;
    let mut result = json!(done);
    result["drawing"] = json!(uid);
    Ok(result)
}
