// SPDX-License-Identifier: MIT
//! A sheet's own items and what is drawn in its views, for the Drawings
//! card's rows (mitcad#7451; reference/drawing-views.md, "The sheets'
//! contents"): the sheet's text notes, surface finish symbols and custom
//! tables, what is drawn in its paper space, and the dimensions, center
//! marks and centerlines of that; a view's lines, arcs, texts and hatches
//! (a hatch is always a view's).

use std::collections::BTreeMap;

use serde_json::{Value, json};

use mitcad_model_drawing::P2;
use mitcad_model_drawing::annotate::SketchItem;
use mitcad_model_drawing::def::{Drawing, DrawingView};
use mitcad_model_drawing::drawn_def::whole_turn;

/// How near a rectangle's side ends to the next one's start, sheet mm: the
/// sheet in the application takes four sides as one rectangle by the same
/// measure (`DrawingSheetView::rectangleSides`).
const JOINED: f64 = 1e-3;

/// The sheet's own items in the order they were made, each `{"annotation",
/// "type"}` with the type the `drawing` query gives it; a circle an `arc`
/// with `"circle": true`, a drawn rectangle one item of the type
/// `rectangle` with its four `sides`, its first side its `annotation`.
pub(super) fn sheet_items(drawing: &Drawing, si: usize) -> Vec<Value> {
    let Some(sheet) = drawing.sheets.get(si) else {
        return Vec::new();
    };
    let mut rows: Vec<(u32, Value)> = Vec::new();
    for note in &sheet.notes {
        let kind = if note.notebook_page.is_some() {
            "notebook_page"
        } else if note.table.is_some() {
            "custom_table"
        } else if note.finish.is_some() {
            "finish"
        } else {
            "text"
        };
        rows.push((note.id, json!({"annotation": note.id, "type": kind})));
    }
    for table in &sheet.parameter_tables {
        rows.push((
            table.id,
            json!({"annotation": table.id, "type": "parameter_table"}),
        ));
    }
    rows.extend(drawn_rows(&drawing.sheet_sketch(si)));
    for drawn in &sheet.drawn_annotations {
        let id = drawn.id();
        rows.push((
            id,
            json!({"annotation": id, "type": drawn.annotation.kind.key()}),
        ));
    }
    in_order(rows)
}

/// What is drawn in a view, outside the model, as [`sheet_items`] gives a
/// sheet's.
pub(super) fn view_items(view: &DrawingView) -> Vec<Value> {
    in_order(drawn_rows(&view.sketch))
}

/// The rows by their numbers: the drawing numbers its items as they are
/// made.
fn in_order(mut rows: Vec<(u32, Value)>) -> Vec<Value> {
    rows.sort_by_key(|(id, _)| *id);
    rows.into_iter().map(|(_, row)| row).collect()
}

/// Drawn lines, arcs, texts and hatches with their numbers, a whole
/// rectangle's sides as one.
fn drawn_rows(sketch: &[SketchItem]) -> Vec<(u32, Value)> {
    let mut rows = Vec::new();
    let rectangles = whole_rectangles(sketch);
    for item in sketch {
        let id = item.id();
        if let Some(sides) = item.rectangle().and_then(|r| rectangles.get(&r)) {
            if sides.first() == Some(&id) {
                rows.push((
                    id,
                    json!({"annotation": id, "type": "rectangle", "sides": sides}),
                ));
            }
            continue;
        }
        let mut row = json!({"annotation": id, "type": item.key()});
        if let SketchItem::Arc { start, end, .. } = item
            && whole_turn(*start, *end)
        {
            row["circle"] = json!(true);
        }
        rows.push((id, row));
    }
    rows
}

/// The drawn rectangles that still are one, by their number: four sides,
/// each ending where the next one starts. One that lost a side is lines.
fn whole_rectangles(sketch: &[SketchItem]) -> BTreeMap<u32, Vec<u32>> {
    let mut sides: BTreeMap<u32, Vec<(u32, P2, P2)>> = BTreeMap::new();
    for item in sketch {
        if let SketchItem::Line {
            id,
            from,
            to,
            rectangle: Some(rectangle),
            ..
        } = item
        {
            sides.entry(*rectangle).or_default().push((*id, *from, *to));
        }
    }
    let mut whole = BTreeMap::new();
    for (rectangle, mut lines) in sides {
        lines.sort_by_key(|(id, _, _)| *id);
        let joined = lines.len() == 4
            && (0..4).all(|k| {
                let end = lines[k].2;
                let start = lines[(k + 1) % 4].1;
                (end[0] - start[0]).hypot(end[1] - start[1]) <= JOINED
            });
        if joined {
            whole.insert(rectangle, lines.iter().map(|(id, _, _)| *id).collect());
        }
    }
    whole
}
