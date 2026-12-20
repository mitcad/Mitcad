// SPDX-License-Identifier: MIT
//! Tables docked to the sheet's frame or title block (mitcad#5473): where
//! the sheet draws a table (a docked table's place worked out from its
//! dock and its box as it is drawn now, so that it stays flush as its rows
//! and columns change; a free table's `place` as it is), and a table's
//! drag snapped onto the outlines for `drawing_snap`. The geometry is
//! `mitcad_model_drawing::table_dock`. The `drawing` query's entry of a
//! table gives its box on the sheet (`table_box`: its title and its grid),
//! and a docked one's the place it is drawn at in its `table`'s `place`.

use serde_json::{Value, json};

use super::{Evaluated, bounds_json};
use crate::prelude::*;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::compose::Bounds;
use mitcad_model_drawing::def::{Drawing, DrawingSheet};
use mitcad_model_drawing::table_dock::{Outlines, REACH, docked_place, snap, table_box};
use mitcad_model_drawing::tables::{TableData, TableSettings};
use mitcad_model_drawing::{P2, Units};

/// The outlines of a sheet a table docks to: its template's frame and
/// title block, each when the template draws it.
fn sheet_outlines(sheet: &DrawingSheet) -> Outlines {
    let (width, height) = sheet.dimensions();
    Outlines::of(sheet.template.as_ref(), width, height)
}

/// The place a table is drawn at on `sheet`: worked out from its dock
/// when it has one (its box laid out with `data` at `scale`), its `place`
/// otherwise; the sheet's origin without settings. Its entry is given its
/// box there (`table_box`), a docked one's `table.place` that place.
pub(super) fn drawn_place(
    sheet: &DrawingSheet,
    table: Option<&TableSettings>,
    data: &TableData,
    scale: f64,
    entry: &mut Value,
) -> P2 {
    let Some(table) = table else {
        return [0.0; 2];
    };
    let b = table_box(data, table.place, scale);
    if b.is_empty() {
        return table.place;
    }
    let place = match table.dock {
        Some(dock) => docked_place(dock, table.place, &b, &sheet_outlines(sheet)),
        None => table.place,
    };
    let (dx, dy) = (place[0] - table.place[0], place[1] - table.place[1]);
    let drawn = Bounds {
        min: [b.min[0] + dx, b.min[1] + dy],
        max: [b.max[0] + dx, b.max[1] + dy],
    };
    entry["table_box"] = bounds_json(&drawn);
    if table.dock.is_some() && entry.get("table").is_some_and(Value::is_object) {
        entry["table"]["place"] = json!(place);
    }
    place
}

/// A table's entry as the sheet draws it now.
fn drawn_entry<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    id: u32,
) -> Option<Value> {
    let units = match &drawing.sheets.get(si)?.units {
        Some(symbol) => Units::by_symbol(symbol)?,
        None => Units::of(doc.parameters().context().default_length_unit),
    }
    .for_drawing(&drawing.defaults);
    let drawn = doc.annotate_sheet(drawing, si, evaluated, units, &[], None);
    drawn.entries.into_iter().find(|e| e["id"] == id)
}

/// The place the sheet draws a table at now (its docked place); None when
/// it cannot be drawn.
pub(crate) fn drawn_table_place<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    evaluated: &Evaluated,
    id: u32,
) -> Option<P2> {
    let entry = drawn_entry(doc, drawing, si, evaluated, id)?;
    let place = entry.get("table")?.get("place")?.as_array()?;
    Some([place.first()?.as_f64()?, place.get(1)?.as_f64()?])
}

/// A table's drag by `delta` snapped onto the sheet's frame or title block
/// (mitcad#5473) when its box comes within reach of them: the answer's
/// `move` puts it flush there and its `dock` says where (`outline` and
/// `at`), for the drop's `table.dock`. None when no outline is within
/// reach, the sheet draws none, or the table cannot be drawn.
pub(crate) fn snap_table_drag<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    id: u32,
    delta: P2,
) -> Option<Value> {
    let outlines = sheet_outlines(drawing.sheets.get(si)?);
    if outlines.frame.is_none() && outlines.title.is_none() {
        return None;
    }
    let evaluated = doc.evaluate_views(drawing, si);
    let entry = drawn_entry(doc, drawing, si, &evaluated, id)?;
    let corner = |k: usize| -> Option<P2> {
        let p = entry.get("table_box")?.get(k)?;
        Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?])
    };
    let (min, max) = (corner(0)?, corner(1)?);
    let dragged = Bounds {
        min: [min[0] + delta[0], min[1] + delta[1]],
        max: [max[0] + delta[0], max[1] + delta[1]],
    };
    let s = snap(&dragged, &outlines, REACH)?;
    Some(json!({
        "move": [delta[0] + s.shift[0], delta[1] + s.shift[1]],
        "snapped": true,
        "dock": s.dock,
    }))
}
