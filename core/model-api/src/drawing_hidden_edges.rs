// SPDX-License-Identifier: MIT
//! The single edges a drawing's view leaves out (mitcad#6952;
//! reference/drawing-views.md, "Hide one edge of a view"): what the
//! `drawing` query tells of them (`hidden_edges`), for the view's panel to
//! list them in words and bring them back one by one.
//!
//! They are the view's line choices of an edge with `shown` false
//! (`DrawingView::lines`, `drawing_lines.rs`), which Hide Edge in a view's
//! menu and Edit Line's Show line make with `edit_drawing_line`.

use serde_json::{Value, json};

use super::prelude::*;
use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::Units;
use mitcad_model_drawing::annotate;
use mitcad_model_drawing::def::{Drawing, DrawingSheet, LineStyle};

use super::drawings::Shown;

/// What an edge is and its size as the drawing writes lengths: a line and
/// its length, a circle and its diameter, an arc and its radius, another
/// curve without one.
fn kind_and_size(curve: &CurveGeometry, units: Units) -> (&'static str, Option<String>) {
    match curve {
        CurveGeometry::Line { start, end } => (
            "line",
            Some(units.length(mitcad_vec3::distance(*start, *end))),
        ),
        CurveGeometry::Circle {
            center,
            normal,
            radius,
            start,
            end,
        } => {
            let turn = annotate::arc_sweep(*center, *normal, *radius, *start, *end);
            if turn >= std::f64::consts::TAU - 1e-9 {
                ("circle", Some(format!("Ø{}", units.length(2.0 * radius))))
            } else {
                ("arc", Some(format!("R{}", units.length(*radius))))
            }
        }
        CurveGeometry::Other { .. } => ("curve", None),
    }
}

/// One hidden edge of a view that shows the bodies `shown`; None for one
/// the design has no more, or of a body the view shows no more: its choice
/// is kept, and it stays hidden when it comes back.
fn hidden_edge<K: Kernel>(
    doc: &Document<K>,
    shown: &[Shown],
    line: &LineStyle,
    units: Units,
) -> Option<Value> {
    let (body, edge) = (line.body?, line.edge.as_ref()?);
    let s = shown
        .iter()
        .find(|s| s.body == body && s.path.as_slice() == line.path())?;
    let shape = doc.shown_shape(s).ok()?;
    let curve = doc.kernel().edge_geometry(&shape, edge).ok()?;
    let (kind, size) = kind_and_size(&curve, units);
    Some(json!({
        "body": body,
        "occurrence": line.occurrence,
        "edge": edge,
        "kind": kind,
        "size": size,
        "name": doc.body_name(body),
        "occurrence_name": line.path().last().map(|o| doc.assembly().occurrence_name(*o)),
    }))
}

/// Adds `hidden_edges` to the views the `drawing` query lists of a sheet:
/// the edges each leaves out one by one that it could draw, in the order
/// they were hidden; left out of a view without any.
pub(super) fn add_hidden_edges<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    sheet: &DrawingSheet,
    units: Units,
    views: &mut [Value],
) {
    for (view, value) in sheet.views.iter().zip(views) {
        let mut lines = view
            .lines
            .iter()
            .filter(|l| l.edge.is_some() && !l.shown)
            .peekable();
        if lines.peek().is_none() {
            continue;
        }
        let Ok((shown, _)) = doc.view_bodies(drawing.component, sheet, view) else {
            continue;
        };
        let edges: Vec<Value> = lines
            .filter_map(|line| hidden_edge(doc, &shown, line, units))
            .collect();
        if !edges.is_empty() {
            value["hidden_edges"] = Value::Array(edges);
        }
    }
}
