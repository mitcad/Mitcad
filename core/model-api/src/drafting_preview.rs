// SPDX-License-Identifier: MIT
//! Live previews of the drafting command line's running command
//! (mitcad#5542; `reference/drafting.md` "2D drafting: live previews of the running
//! command"): the query `drafting_preview` gives what the running
//! command's next step would add, change and remove with the pointer as
//! its value, drawn as the view draws them, and the step's base point
//! for the rubber band. Nothing of the design changes
//! (`mitcad_drafting::command::CommandLine::preview_at`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drafting_line;
use mitcad_model::Document;
use mitcad_model::drafting::render::{ViewSpec, render_entities};
use mitcad_model::drafting::{Handle, Rect, SpaceId};
use mitcad_model::kernel::Kernel;

/// The `drafting_preview` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingPreviewQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// A sheet (from 0): its paper space, or with `view` one of its model
    /// space viewports (the model space); else the model space.
    #[serde(default)]
    sheet: Option<usize>,
    /// A model space viewport of the sheet, by its view's id.
    #[serde(default)]
    view: Option<u32>,
    /// The pointer, snapped, in the space's coordinates.
    at: [f64; 2],
    /// The entity under the pointer, for a step that asks for one; left
    /// out, the nearest one to `at` as a typed pick finds it. At a point
    /// step that takes an object too (mitcad#5562): the object a click
    /// there takes (`drafting_snap`'s `object`).
    #[serde(default)]
    handle: Option<Handle>,
    /// Two opposite corners of the window the view shows, in the space's
    /// coordinates.
    window: [[f64; 2]; 2],
    /// The length of one pixel in the space's coordinates.
    pixel: f64,
    /// The height of the window the screen shows (a point's size in
    /// percent); the window's own when left out.
    #[serde(default)]
    view_height: Option<f64>,
}

/// Runs `drafting_preview`: `command`, `ask`, `base`, `previewed`,
/// `added`, `changed`, `removed`, `draw` (the added and changed entities
/// in their new form), `hide` (the changed and removed ones as they are),
/// `drawn`, `more`, a refusal's `message`, and the object a click would
/// pick at a step that takes some types (`picked`, drawn as `picked_draw`;
/// mitcad#5562).
pub(crate) fn preview<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingPreviewQuery,
) -> Result<Value, ApiError> {
    let finite = |p: &[f64; 2]| p.iter().all(|v| v.is_finite());
    if !finite(&query.at) {
        return Err(ApiError("the pointer is a pair of numbers".to_owned()));
    }
    let [a, b] = query.window;
    if !finite(&a) || !finite(&b) {
        return Err(ApiError(
            "the window's corners are pairs of numbers".to_owned(),
        ));
    }
    if !query.pixel.is_finite() || query.pixel <= 0.0 {
        return Err(ApiError("the pixel is a length above 0".to_owned()));
    }
    let drawing = doc.find_drawing(&query.drawing)?;
    // A model space viewport's command runs in the model space, with no
    // sheet (as `drafting_command_line` runs it).
    let (sheet, space) = match query.view {
        Some(id) => {
            let Some(si) = query.sheet else {
                return Err(ApiError("a view is on a sheet: give its sheet".to_owned()));
            };
            let Some(on_sheet) = drawing.sheets.get(si) else {
                return Err(ApiError(format!("{} has no sheet {si}", drawing.name)));
            };
            if on_sheet.view(id).is_none() {
                return Err(ApiError(format!("there is no view {id} on the sheet")));
            }
            (None, SpaceId::Model)
        }
        None => (
            query.sheet,
            drawing.space_id(query.sheet).map_err(ApiError)?,
        ),
    };
    let spec = ViewSpec {
        window: Rect::new(
            [a[0].min(b[0]), a[1].min(b[1])],
            [a[0].max(b[0]), a[1].max(b[1])],
        ),
        pixel: query.pixel,
        viewport_scale: None,
        frozen_layers: Vec::new(),
        view_height: query.view_height.filter(|h| h.is_finite() && *h > 0.0),
    };
    let answer = drafting_line::with_running(doc, drawing, sheet, |line, drafting| {
        let preview = line.preview_at(drafting, &space, query.at, query.handle);
        let mut out = json!({
            "command": preview.command,
            "ask": preview.ask,
            "base": preview.base,
            "previewed": preview.previewed(),
            "added": preview.added,
            "changed": preview.changed,
            "removed": preview.removed,
        });
        if let Some(message) = &preview.message {
            out["message"] = json!(message);
        }
        let mut drawn = 0;
        let mut more = false;
        if let Some(after) = &preview.after {
            let new: Vec<Handle> = preview
                .added
                .iter()
                .chain(&preview.changed)
                .copied()
                .collect();
            let gone: Vec<Handle> = preview
                .changed
                .iter()
                .chain(&preview.removed)
                .copied()
                .collect();
            if let Some(h) = render_entities(after, &space, &spec, &new) {
                out["draw"] = json!(h.group);
                drawn += h.drawn;
                more |= h.more;
            }
            if let Some(h) = render_entities(drafting, &space, &spec, &gone) {
                out["hide"] = json!(h.group);
                drawn += h.drawn;
                more |= h.more;
            }
        }
        out["drawn"] = json!(drawn);
        out["more"] = json!(more);
        // The object a click would pick, to highlight (mitcad#5562).
        if let Some((handle, holding)) = &preview.picked {
            out["picked"] = json!(handle);
            if let Some(h) = render_entities(holding, &space, &spec, &[*handle]) {
                out["picked_draw"] = json!(h.group);
            }
        }
        out
    });
    let mut out = answer.unwrap_or_else(|| {
        json!({
            "command": null,
            "ask": null,
            "base": null,
            "previewed": false,
            "added": [],
            "changed": [],
            "removed": [],
            "drawn": 0,
            "more": false,
        })
    });
    if out.get("draw").is_none() {
        out["draw"] = json!({});
        out["hide"] = json!({});
    }
    out["drawing"] = json!(drawing.uid.to_string());
    Ok(out)
}
