// SPDX-License-Identifier: MIT
//! Edit Spline of 2D drafting (mitcad#5220; `reference/drafting.md` "2D drafting:
//! Edit Spline"): `drafting_edit_spline` makes one change of a spline's
//! fit data or control data as one undo step: closed or opened, objects
//! joined, fit points added, deleted, moved and kinked, the end tangents
//! and the fit tolerance set, the fit data purged or made, control points
//! added, deleted, moved and weighted, the order raised, reversed, or
//! converted to a polyline. A fit spline's control points are worked out
//! again from its fit data after each change.
//!
//! The work is the drafting crate's (`mitcad_drafting::spline_edit`),
//! which the command line's Edit Spline uses too.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::spline_edit::{SplineEdit, edit_spline};
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingSplineCommand {
        "drafting_edit_spline" => EditSpline {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The spline, by its handle.
            spline: Handle,
            /// The change: `close`, `open`, `join`, `add_fit`,
            /// `delete_fit`, `kink`, `move_fit`, `purge_fit`, `tangents`,
            /// `tolerance`, `to_fit`, `add_control`, `delete_control`,
            /// `elevate_order`, `move_control`, `weight`, `reverse`,
            /// `to_polyline`.
            edit: String,
            /// A fit or control point, by its place from 0 (`add_fit`,
            /// `delete_fit`, `move_fit`, `delete_control`, `move_control`,
            /// `weight`).
            #[serde(default)]
            index: Option<usize>,
            /// A point: the new fit point (`add_fit`), a point on the
            /// spline (`kink`, `add_control`) or where a point moves to
            /// (`move_fit`, `move_control`).
            #[serde(default)]
            at: Option<[f64; 2]>,
            /// `add_fit`: the new point goes before `index` (else after).
            #[serde(default)]
            before: bool,
            /// `tangents`: the direction at the start; left out, free of
            /// bend.
            #[serde(default)]
            start_tangent: Option<[f64; 2]>,
            /// `tangents`: the direction at the end, likewise.
            #[serde(default)]
            end_tangent: Option<[f64; 2]>,
            /// `tolerance` (0: through the fit points), `weight` (above
            /// 0), `elevate_order` (the new order), `to_polyline` (the
            /// precision, 0 to 99: segments per knot span).
            #[serde(default)]
            value: Option<f64>,
            /// `join`: the lines, arcs, open polylines and open splines
            /// to join, by their handles.
            #[serde(default)]
            objects: Vec<Handle>,
            /// A sheet (from 0): the spline is in its paper space; else in
            /// the model space.
            #[serde(default)]
            sheet: Option<usize>,
        },
    }
}

fn needs(edit: &str, what: &str) -> ApiError {
    ApiError(format!("The edit {edit} needs {what}."))
}

/// The edit the fields give.
#[allow(clippy::too_many_arguments)]
fn edit_of(
    edit: &str,
    index: Option<usize>,
    at: Option<[f64; 2]>,
    before: bool,
    start_tangent: Option<[f64; 2]>,
    end_tangent: Option<[f64; 2]>,
    value: Option<f64>,
    objects: Vec<Handle>,
) -> Result<SplineEdit, ApiError> {
    let index = || index.ok_or_else(|| needs(edit, "the point's index"));
    let at = || at.ok_or_else(|| needs(edit, "a point (at)"));
    let value = || value.ok_or_else(|| needs(edit, "a value"));
    let whole = |v: f64, what: &str| -> Result<u32, ApiError> {
        if v.is_finite() && v >= 0.0 && v.fract() == 0.0 && v <= f64::from(u32::MAX) {
            Ok(v as u32)
        } else {
            Err(ApiError(format!("The {what} is a whole number.")))
        }
    };
    Ok(match edit {
        "close" => SplineEdit::Close,
        "open" => SplineEdit::Open,
        "join" => SplineEdit::Join(objects),
        "add_fit" => SplineEdit::AddFit {
            index: index()?,
            before,
            at: at()?,
        },
        "delete_fit" => SplineEdit::DeleteFit { index: index()? },
        "kink" => SplineEdit::Kink { at: at()? },
        "move_fit" => SplineEdit::MoveFit {
            index: index()?,
            to: at()?,
        },
        "purge_fit" => SplineEdit::PurgeFit,
        "tangents" => SplineEdit::Tangents {
            start: start_tangent,
            end: end_tangent,
        },
        "tolerance" => SplineEdit::Tolerance(value()?),
        "to_fit" => SplineEdit::ToFit,
        "add_control" => SplineEdit::AddControl { at: at()? },
        "delete_control" => SplineEdit::DeleteControl { index: index()? },
        "elevate_order" => SplineEdit::ElevateOrder(whole(value()?, "order")?),
        "move_control" => SplineEdit::MoveControl {
            index: index()?,
            to: at()?,
        },
        "weight" => SplineEdit::Weight {
            index: index()?,
            weight: value()?,
        },
        "reverse" => SplineEdit::Reverse,
        "to_polyline" => SplineEdit::ToPolyline {
            precision: whole(value()?, "precision")?,
        },
        other => {
            return Err(ApiError(format!(
                "There is no spline edit {other}: close, open, join, add_fit, delete_fit, \
                 kink, move_fit, purge_fit, tangents, tolerance, to_fit, add_control, \
                 delete_control, elevate_order, move_control, weight, reverse or to_polyline."
            )));
        }
    })
}

/// Runs an Edit Spline command as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingSplineCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingSplineCommand::EditSpline {
            drawing,
            spline,
            edit,
            index,
            at,
            before,
            start_tangent,
            end_tangent,
            value,
            objects,
            sheet,
        } => {
            let change = edit_of(
                &edit,
                index,
                at,
                before,
                start_tangent,
                end_tangent,
                value,
                objects,
            )?;
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let mut changed = old.clone();
            let id = changed.space_id(sheet).map_err(ApiError)?;
            let drafting = changed.drafting_mut().map_err(ApiError)?;
            let done = edit_spline(drafting, &id, spline, &change).map_err(ApiError)?;
            let label = format!("Edit Spline: {}", change.name());
            doc.set_drawing(uid, label, changed)?;
            let mut result = json!(done);
            result["drawing"] = json!(uid);
            result["edit"] = json!(edit);
            Ok(result)
        }
    }
}
