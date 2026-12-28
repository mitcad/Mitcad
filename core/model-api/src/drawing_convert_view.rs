// SPDX-License-Identifier: MIT
//! `convert_drawing_view` (mitcad#6966; `reference/drawing-views.md`
//! "Converting views"): a projected view made a base view of its own, so
//! that its old parent may go, and a base view made a projected view of
//! another, moved onto its line. The view keeps what it draws and all that
//! is on it (`core/model/src/drawing/convert_view_def.rs`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawings::{LINKED_IS_ITS_DRAWINGS, align_followers, aligned_place, place_revolved};
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::DrawingSheet;

/// What a view is converted to.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
enum ConvertTo {
    Base,
    Projected,
}

/// The `convert_drawing_view` command.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ConvertViewCommand {
    drawing: String,
    view: u32,
    to: ConvertTo,
    /// The view a projected view is to come from.
    #[serde(default)]
    parent: Option<u32>,
}

/// Moves a view kept in line with its parent onto its parent's line, along
/// the axis across it alone, and the views from it with it, as a drag of it
/// does.
fn move_into_line(sheet: &mut DrawingSheet, id: u32) {
    let Some(k) = sheet.aligned_axis(id) else {
        return; // from a corner of its parent: it stays where it is
    };
    let (Some(to), Some(i)) = (aligned_place(sheet, id, k), sheet.view_index(id)) else {
        return;
    };
    let delta = to - sheet.views[i].place[k];
    sheet.views[i].place[k] = to;
    // One made from a view on another sheet stays where it is (mitcad#6961).
    for dependent in sheet.moving_along(id) {
        if let Some(j) = sheet.view_index(dependent) {
            sheet.views[j].place[k] += delta;
        }
    }
    place_revolved(sheet);
}

/// Runs `convert_drawing_view`: one undo step, or refused in words with the
/// drawing as it was.
pub(super) fn convert_view<K: Kernel>(
    doc: &mut Document<K>,
    c: &ConvertViewCommand,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(&c.drawing)?.clone();
    if old.cut_sheet.is_some() {
        return Err(ApiError(
            "a cut sheet's components are not projected from one another".to_owned(),
        ));
    }
    let id = c.view;
    if [Some(id), c.parent]
        .into_iter()
        .flatten()
        .any(|view| old.find_linked(view).is_some())
    {
        return Err(ApiError(LINKED_IS_ITS_DRAWINGS.to_owned()));
    }
    let (si, _) = old
        .find_view(id)
        .ok_or_else(|| ApiError(format!("{} has no view {id}", old.name)))?;
    let mut changed = old.clone();
    let sheet = &mut changed.sheets[si];
    let (label, answer) = match (c.to, c.parent) {
        (ConvertTo::Base, None) => {
            sheet.convert_to_base(id).map_err(ApiError)?;
            (
                format!("Convert view {id} of {} to a base view", old.name),
                json!({"drawing": old.uid, "view": id, "type": "base"}),
            )
        }
        (ConvertTo::Base, Some(_)) => {
            return Err(ApiError("a base view has no parent".to_owned()));
        }
        (ConvertTo::Projected, None) => {
            return Err(ApiError(
                "a projected view needs the view it comes from".to_owned(),
            ));
        }
        (ConvertTo::Projected, Some(parent)) => {
            let side = sheet.convert_to_projected(id, parent).map_err(ApiError)?;
            move_into_line(sheet, id);
            (
                format!("Convert view {id} of {} to a projected view", old.name),
                json!({"drawing": old.uid, "view": id, "type": "projected",
                       "parent": parent, "side": side}),
            )
        }
    };
    // What the other sheets show of the converted view (mitcad#6961).
    align_followers(&mut changed, &old);
    doc.set_drawing(old.uid, label, changed)?;
    Ok(answer)
}
