// SPDX-License-Identifier: MIT
//! The `drafting_viewport_curve` query (mitcad#6831;
//! `reference/drawing-annotations.md` "Drawing sketches on a model space
//! view"): the drafted line, arc, circle or polyline segment a click on a
//! model space view of a sheet picks, as the open drawing sketch's Project
//! takes it (`edit_drawing_sketch`'s `project` with `drafted`), with where
//! the sheet shows it.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawing_sketches::{SketchOn, drafted_at};
use super::drawings::view_map;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::Seen;

/// The `drafting_viewport_curve` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct ViewportCurveQuery {
    drawing: String,
    /// The model space view.
    view: u32,
    /// The click, sheet mm.
    at: P2,
    /// How far from it a curve is taken, paper mm; left out, an edge
    /// pick's.
    #[serde(default)]
    reach: Option<f64>,
}

/// Answers it: `drafted` is null where nothing it takes is near.
pub(crate) fn query<K: Kernel>(
    doc: &Document<K>,
    query: &ViewportCurveQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    if !query.at.iter().all(|v| v.is_finite()) {
        return Err(ApiError("the click is a pair of numbers".to_owned()));
    }
    if query.reach.is_some_and(|r| !(r.is_finite() && r > 0.0)) {
        return Err(ApiError("the reach is a positive length".to_owned()));
    }
    let (si, view) = drawing
        .find_view(query.view)
        .ok_or_else(|| ApiError("there is no such view in the drawing".to_owned()))?;
    let on = SketchOn {
        drawing,
        si,
        view: query.view,
    };
    let map = view_map(&drawing.sheets[si], view);
    let found = drafted_at(on, &map, query.at, query.reach).map_err(ApiError)?;
    let Some((item, seen)) = found else {
        return Ok(
            json!({"drawing": drawing.uid, "sheet": si, "view": query.view,
                         "drafted": null}),
        );
    };
    // As the `drawing_pick` query marks an edge.
    let (what, mark) = match seen {
        Seen::Circle {
            center,
            radius,
            arc: Some((start, end)),
            ..
        } => (
            "arc",
            json!({"arc": {"center": map.at(center), "radius": radius * map.scale,
                           "start": start, "end": end}}),
        ),
        Seen::Circle { center, radius, .. } => (
            "circle",
            json!({"circle": {"center": map.at(center), "radius": radius * map.scale}}),
        ),
        Seen::Line(a, b) => ("line", json!({"line": [map.at(a), map.at(b)]})),
        _ => return Err(ApiError("the drafted item is no line there".to_owned())),
    };
    Ok(
        json!({"drawing": drawing.uid, "sheet": si, "view": query.view,
             "drafted": item, "seen": what, "items": [mark]}),
    )
}
