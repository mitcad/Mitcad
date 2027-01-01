// SPDX-License-Identifier: MIT
//! Inspection balloons, fiducials and inspection tables (mitcad#6963;
//! reference/drawing-annotations.md, "Inspection balloons and
//! tables"): the commands `add_inspection_balloons`,
//! `renumber_inspection_balloons`, `add_fiducial` and
//! `add_inspection_table`, their edits through `edit_drawing_annotation`,
//! and how a sheet draws them.
//!
//! They are laid out after everything else of their sheet
//! ([`lay_out`]): a balloon beside its annotation as it is drawn now, so
//! that it follows it, or broken when the annotation is gone or broken. A
//! table lists the items of every sheet: what the annotations of the other
//! sheets write is worked out as those sheets draw them, once per sheet
//! and only for a sheet with a table. The definitions and the numbering are
//! the model's (`mitcad_model::drawing::inspection_def`), the layout the
//! drawing crate's (`mitcad_model_drawing::inspection`).

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    Annotated, EditAnnotationCommand, TableEdit, WordUnits, add_annotation_notice, bounds_json,
    color_rows, drawn_table_edges, frame_words, grid_entry, table_dock, value_text_as,
};
use crate::ApiError;
use crate::drawing_tables::sorted;
use crate::prelude::*;
use mitcad_model::Document;
use mitcad_model::internal::drawing::DIMENSION_TEXT;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{AnnotationType, SketchItem, ViewAnnotation, group_bounds};
use mitcad_model_drawing::compose::Bounds;
use mitcad_model_drawing::def::{Drawing, DrawingDefaults};
use mitcad_model_drawing::inspection;
use mitcad_model_drawing::inspection_def::{
    Fiducial, HAND_COLUMNS, InspectionBalloon, InspectionKind, InspectionTable, SIGN_OFF_LABELS,
    inspection_header, known_columns, own_column_name,
};
use mitcad_model_drawing::sheet::Group;
use mitcad_model_drawing::tables::{
    HeaderRow, TAG_TEXT, TableData, TableSettings, check_fit, lay_out_table, place_keeping_corner,
    table_cells, title_room,
};
use mitcad_model_drawing::template::{InspectionTableFormat, TableFormats};
use mitcad_model_drawing::{P2, Units};

/// Why an item is broken: its annotation was deleted.
const GONE: &str = "the dimension or annotation this inspection balloon numbers was deleted: \
                    delete the balloon, or renumber the inspection balloons";
/// Why an item is broken: its annotation is.
const NOT_DRAWN: &str = "the dimension or annotation this inspection balloon numbers is broken: \
                         repair it first";
/// What a broken item's dimension cell shows, as a balloon of no row does.
const UNKNOWN: &str = "?";
/// The title of an inspection table without one of its own.
const OWN_TITLE: &str = "INSPECTION TABLE";

/// `add_inspection_balloons`: a balloon on each of these annotations, on
/// any of the drawing's sheets, numbered on in the order given.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddInspectionBalloonsCommand {
    drawing: String,
    annotations: Vec<u32>,
}

/// `add_fiducial`: an inspection item's number in a triangle on a sheet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddFiducialCommand {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    /// The number of the inspection item it shows.
    item: u32,
    /// Its middle on the sheet, mm.
    at: P2,
    /// The view of the sheet it moves with; none: the sheet's own.
    #[serde(default)]
    view: Option<u32>,
}

/// `add_inspection_table`: a table of the drawing's inspection items on a
/// sheet.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct AddInspectionTableCommand {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    /// Its upper left corner on the sheet, mm.
    at: P2,
    /// Settings over its sheet template's format or MitCad's.
    #[serde(default)]
    table: Option<TableEdit>,
    /// Its own columns' names.
    #[serde(default)]
    own_columns: Option<Vec<String>>,
    /// The final sign-off row; on when left out.
    #[serde(default)]
    sign_off: Option<bool>,
}

/// `inspection` of `edit_drawing_annotation`: what only an inspection
/// balloon or an inspection table has.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct InspectionEdit {
    /// A balloon's cells typed in the tables, by the columns' keys; `null`
    /// or blank clears one.
    #[serde(default)]
    cells: Option<BTreeMap<String, Option<String>>>,
    /// A table's own columns' names, all of them in their order.
    #[serde(default)]
    own_columns: Option<Vec<String>>,
    /// A table's final sign-off row, on or off.
    #[serde(default)]
    sign_off: Option<bool>,
}

// --- What an item's annotation writes ----------------------------------------

/// The annotations of a sheet that inspection balloons number: what those
/// write is worked out with their entries ([`write_entry`]).
pub(super) fn inspected(drawing: &Drawing, si: usize) -> HashSet<u32> {
    drawing.sheets[si]
        .inspection
        .balloons
        .iter()
        .map(|b| b.of)
        .collect()
}

/// What an inspection table writes of an annotation, into its entry
/// (`inspected`: `dimension` and `tolerance`, each null when it writes
/// none): a dimension's value with its own words and without its
/// tolerance, a hole callout's lines (`text`), a feature control frame's
/// tolerance.
#[allow(clippy::too_many_arguments)]
pub(super) fn write_entry(
    entry: &mut Value,
    annotation: &ViewAnnotation,
    value: Option<f64>,
    text: &str,
    units: WordUnits,
    defaults: &DrawingDefaults,
    thread: Option<&str>,
    datums: &[&str],
) {
    let kind = annotation.kind.measure_kind();
    let mut dimension: Option<String> = None;
    let mut tolerance: Option<String> = None;
    if annotation.kind.is_dimension()
        && let Some(value) = value
    {
        let mut format = annotation.format.clone();
        format.decimals = format.decimals.or(defaults.decimals);
        format.alternate_units = defaults.alternate_units(format.alternate_units);
        let (words, _) = value_text_as(kind, &format, None, value, units, thread);
        dimension = Some(words.text.replace('\n', " "));
        tolerance = annotation
            .tolerance
            .as_ref()
            .map(|t| crate::annotations::tolerance_text(kind, &format, t, value, units));
    } else if annotation.kind == AnnotationType::HoleCallout {
        dimension = Some(text.to_owned());
    } else if let Some(frame) = &annotation.frame {
        tolerance = frame_words(frame, units, datums).0.into_iter().nth(1);
    }
    entry["inspected"] = json!({"dimension": dimension, "tolerance": tolerance});
}

/// Whether an annotation writes the cell of this column itself, so that
/// nothing is typed in it: a dimension's value and tolerance, a hole
/// callout, a frame's tolerance.
fn writes_own(drawing: &Drawing, si: usize, of: u32, column: &str) -> bool {
    let sheet = &drawing.sheets[si];
    let Some(a) = sheet
        .views
        .iter()
        .flat_map(|v| &v.annotations)
        .chain(sheet.drawn_annotations.iter().map(|d| &d.annotation))
        .find(|a| a.id == of)
    else {
        return false;
    };
    match column {
        "dimension" => a.kind.is_dimension() || a.kind == AnnotationType::HoleCallout,
        "tolerance" => a.tolerance.is_some() || a.frame.is_some(),
        _ => false,
    }
}

/// Where a balloon's annotation is drawn on its sheet: the box it stands
/// beside and the way up from it; None while the annotation is hidden, or
/// why it is not there.
fn target(
    entries: &[Value],
    groups: &[Group],
    of: u32,
) -> Result<Option<(Bounds, P2)>, &'static str> {
    let entry = entries.iter().find(|e| e["id"] == of).ok_or(GONE)?;
    if entry["broken"] == true {
        return Err(NOT_DRAWN);
    }
    if entry["shown"] == false {
        return Ok(None);
    }
    // A table by its box, whatever it tags on its view.
    let corner = |k: usize| -> Option<P2> {
        let p = entry.get("table_box")?.get(k)?;
        Some([p.get(0)?.as_f64()?, p.get(1)?.as_f64()?])
    };
    if let (Some(min), Some(max)) = (corner(0), corner(1)) {
        return Ok(Some((Bounds { min, max }, [0.0, 1.0])));
    }
    let id = format!("A{of}");
    groups
        .iter()
        .find(|g| g.id.as_deref() == Some(id.as_str()))
        .and_then(inspection::target)
        .map(Some)
        .ok_or(NOT_DRAWN)
}

// --- A sheet's inspection items ----------------------------------------------

/// Lays the inspection items of a sheet out after its other annotations
/// (`out`), which its balloons stand beside: their groups, their entries
/// (`type` `inspection_balloon`, `fiducial` and `inspection_table`, their
/// `view` null) and a warning for each broken one.
pub(super) fn lay_out<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    title: Option<&str>,
    out: &mut Annotated,
) {
    let sheet = &drawing.sheets[si];
    let own = &sheet.inspection;
    if own.is_empty() {
        return;
    }
    let defaults = &drawing.defaults;
    // The broken ones are listed one over another at the sheet's lower
    // left, beside the drawn annotations' column.
    let mut broken_at = [25.0, 20.0];
    // A balloon is named by its item, as the sheet shows it.
    let mut broken = |entry: &mut Value, id: u32, number: u32, words: InspectionKind, why: &str| {
        entry["broken"] = json!(true);
        entry["error"] = json!(why);
        add_annotation_notice(entry, &id, &why);
        let at = broken_at;
        entry["box"] = json!([[at[0], at[1] - 6.0], [at[0] + 14.0, at[1]]]);
        broken_at = [at[0], at[1] + 8.0];
        format!("{} {number}: {why}", words.words())
    };
    let entry_of = |value: Value, kind: InspectionKind| {
        let mut entry = value;
        entry["type"] = json!(kind.key());
        // A fiducial's own view is its `on_view`: none of them is an
        // annotation of a view.
        if kind == InspectionKind::Fiducial {
            entry["on_view"] = entry["view"].clone();
        }
        entry["view"] = Value::Null;
        entry["hidden"] = json!(false);
        entry["shown"] = json!(true);
        entry["broken"] = json!(false);
        color_rows(&mut entry, None);
        entry
    };
    for b in &own.balloons {
        let mut entry = entry_of(
            serde_json::to_value(b).unwrap_or(Value::Null),
            InspectionKind::Balloon,
        );
        entry["label"] = json!(b.item.to_string());
        match target(&out.entries, &out.groups, b.of) {
            Ok(Some((bounds, _))) => {
                let mut laid =
                    inspection::balloon(b.id, b.item, &bounds, b.offset, defaults.text(b.height));
                laid.group.paint(b.color, b.text_color);
                entry["box"] = bounds_json(&laid.bounds);
                out.groups.push(laid.group);
            }
            Ok(None) => {
                entry["shown"] = json!(false);
                entry["box"] = Value::Null;
            }
            Err(why) => {
                let warning = broken(&mut entry, b.id, b.item, InspectionKind::Balloon, why);
                out.warnings.push(warning);
            }
        }
        out.entries.push(entry);
    }
    let items = drawing.inspection_balloons();
    for f in &own.fiducials {
        let mut entry = entry_of(
            serde_json::to_value(f).unwrap_or(Value::Null),
            InspectionKind::Fiducial,
        );
        let item = items.iter().find(|(_, b)| b.id == f.balloon);
        entry["item"] = json!(item.map(|(_, b)| b.item));
        entry["label"] = json!(item.map(|(_, b)| b.item.to_string()).unwrap_or_default());
        let view = f.view.map(|v| sheet.view(v));
        match (item, view) {
            (None, _) => {
                let why = "the inspection balloon whose number this fiducial shows is gone";
                let warning = broken(&mut entry, f.id, f.id, InspectionKind::Fiducial, why);
                out.warnings.push(warning);
            }
            (_, Some(None)) => {
                let why = "the view this fiducial was placed on is gone";
                let warning = broken(&mut entry, f.id, f.id, InspectionKind::Fiducial, why);
                out.warnings.push(warning);
            }
            (_, Some(Some(v))) if v.hidden => {
                entry["shown"] = json!(false);
                entry["box"] = Value::Null;
            }
            (Some((_, b)), _) => {
                let at = fiducial_at(drawing, si, f).unwrap_or(f.at);
                let mut laid = inspection::fiducial(f.id, b.item, at, defaults.text(f.height));
                laid.group.paint(f.color, f.text_color);
                entry["at"] = json!(at);
                entry["box"] = bounds_json(&laid.bounds);
                out.groups.push(laid.group);
            }
        }
        out.entries.push(entry);
    }
    if own.tables.is_empty() {
        return;
    }
    let rows = rows_of(doc, drawing, si, title, &out.entries);
    for t in &own.tables {
        let mut entry = entry_of(
            serde_json::to_value(t).unwrap_or(Value::Null),
            InspectionKind::Table,
        );
        let group = lay_out_items(drawing, si, t, &rows, &mut entry);
        entry["box"] = bounds_json(&group_bounds(&group));
        let lost = rows.iter().filter(|r| r.written.is_err()).count();
        if lost > 0 {
            let why = "a row's dimension or annotation is gone or broken: its dimension shows ?";
            entry["warning"] = json!(why);
            add_annotation_notice(&mut entry, &t.id, &why);
        }
        out.groups.push(group);
        out.entries.push(entry);
    }
}

/// Where a fiducial is on its sheet, sheet mm; None when its view is gone.
fn fiducial_at(drawing: &Drawing, si: usize, f: &Fiducial) -> Option<P2> {
    match f.view {
        None => Some(f.at),
        Some(v) => drawing.sheets[si]
            .view(v)
            .map(|v| [v.place[0] + f.at[0], v.place[1] + f.at[1]]),
    }
}

/// What the annotation of a row writes, each None where it writes none of
/// its own; `note`: a note's or a text's words.
#[derive(Debug, Clone, Default)]
struct Written {
    dimension: Option<String>,
    tolerance: Option<String>,
    note: Option<String>,
}

/// A row of the drawing's inspection tables.
struct Row<'a> {
    sheet: usize,
    balloon: &'a InspectionBalloon,
    /// Why not, when its annotation is gone or broken.
    written: Result<Written, &'static str>,
    /// Its fiducials' sheets and zones.
    fiducials: String,
}

impl Row<'_> {
    /// Its cell of a column.
    fn cell(&self, column: &str) -> String {
        let b = self.balloon;
        let typed = || b.cells.get(column).cloned();
        let written = self.written.as_ref().ok();
        match column {
            "item" => b.item.to_string(),
            "dimension" => match written {
                None => UNKNOWN.to_owned(),
                Some(w) => w
                    .dimension
                    .clone()
                    .or_else(typed)
                    .or_else(|| w.note.clone())
                    .unwrap_or_default(),
            },
            "tolerance" => written
                .and_then(|w| w.tolerance.clone())
                .or_else(typed)
                .unwrap_or_default(),
            "fiducial" => self.fiducials.clone(),
            c if HAND_COLUMNS.contains(&c) => String::new(),
            _ => typed().unwrap_or_default(),
        }
    }

    /// Whether a text is typed in its cell of a column: not where the
    /// annotation writes its own.
    fn takes(&self, column: &str) -> bool {
        match column {
            "name" => true,
            "dimension" => self.written.as_ref().is_ok_and(|w| w.dimension.is_none()),
            "tolerance" => self.written.as_ref().is_ok_and(|w| w.tolerance.is_none()),
            c => own_column_name(c).is_some(),
        }
    }
}

/// What an annotation writes, from its entry in its sheet's.
fn written_in(entries: &[Value], of: u32) -> Result<Written, &'static str> {
    let entry = entries.iter().find(|e| e["id"] == of).ok_or(GONE)?;
    if entry["broken"] == true {
        return Err(NOT_DRAWN);
    }
    let text = |value: &Value| value.as_str().map(str::to_owned);
    Ok(Written {
        dimension: text(&entry["inspected"]["dimension"]),
        tolerance: text(&entry["inspected"]["tolerance"]),
        note: matches!(entry["type"].as_str(), Some("note" | "text"))
            .then(|| text(&entry["label"]))
            .flatten(),
    })
}

/// The unit a sheet writes its values in, under its drawing's standard.
fn sheet_units<K: Kernel>(doc: &Document<K>, drawing: &Drawing, si: usize) -> Units {
    drawing.sheets[si]
        .units
        .as_deref()
        .and_then(Units::by_symbol)
        .unwrap_or_else(|| Units::of(doc.parameters().context().default_length_unit))
        .for_drawing(&drawing.defaults)
}

/// The rows of the drawing's inspection tables in the order of its items:
/// what the annotations of sheet `si` write from its entries, those of
/// another sheet as that sheet draws them.
fn rows_of<'a, K: Kernel>(
    doc: &Document<K>,
    drawing: &'a Drawing,
    si: usize,
    title: Option<&str>,
    entries: &[Value],
) -> Vec<Row<'a>> {
    let items = drawing.inspection_balloons();
    let others: BTreeSet<usize> = items.iter().map(|(i, _)| *i).filter(|i| *i != si).collect();
    let elsewhere: HashMap<usize, Vec<Value>> = others
        .into_iter()
        .map(|i| {
            let evaluated = doc.evaluate_views(drawing, i);
            let units = sheet_units(doc, drawing, i);
            let drawn = doc.annotate_items(drawing, i, &evaluated, units, &[], title);
            (i, drawn.entries)
        })
        .collect();
    items
        .into_iter()
        .map(|(sheet, balloon)| {
            let on = elsewhere.get(&sheet).map_or(entries, Vec::as_slice);
            Row {
                sheet,
                balloon,
                written: written_in(on, balloon.of),
                fiducials: fiducials_of(drawing, balloon.id),
            }
        })
        .collect()
}

/// Where the fiducials of an item are, each once: its sheet's name and its
/// zone there (`Sheet1 B3`), the one its frame marks (mitcad#7074).
fn fiducials_of(drawing: &Drawing, balloon: u32) -> String {
    let mut places: Vec<String> = Vec::new();
    for (i, sheet) in drawing.sheets.iter().enumerate() {
        for f in &sheet.inspection.fiducials {
            if f.balloon != balloon {
                continue;
            }
            let Some(at) = fiducial_at(drawing, i, f) else {
                continue;
            };
            let place = format!("{} {}", sheet.name, sheet.zone_at(at));
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    places.join(", ")
}

/// An inspection table laid out from the rows, with its entry: its columns
/// and those it can show, its grid and its cells, and where each cell that
/// is typed lies on the sheet.
fn lay_out_items(
    drawing: &Drawing,
    si: usize,
    t: &InspectionTable,
    rows: &[Row<'_>],
    entry: &mut Value,
) -> Group {
    let columns = t.shown_columns();
    let header_of = |column: &str| {
        t.table
            .column_format(column)
            .header
            .unwrap_or_else(|| inspection_header(column))
    };
    // In the order of the items unless another column is chosen (a stable
    // sort: rows alike keep the items' order).
    let sort = t.table.sort.clone().unwrap_or_else(|| "item".to_owned());
    let mut order: Vec<(usize, Vec<String>)> = rows
        .iter()
        .enumerate()
        .map(|(i, row)| (i, vec![row.cell(&sort)]))
        .collect();
    sorted(&mut order, Some(0), t.table.descending);
    let rows: Vec<&Row<'_>> = order.iter().map(|(i, _)| &rows[*i]).collect();
    let mut data = TableData {
        title: t
            .table
            .title
            .clone()
            .unwrap_or_else(|| OWN_TITLE.to_owned()),
        rows: rows
            .iter()
            .map(|row| columns.iter().map(|c| row.cell(c)).collect())
            .collect(),
        footer: if t.sign_off {
            SIGN_OFF_LABELS.iter().map(|l| (*l).to_owned()).collect()
        } else {
            Vec::new()
        },
        ..TableData::default()
    }
    .formatted(Some(&t.table), &columns);
    data.header = columns.iter().map(|c| header_of(c)).collect();
    let scale = drawing.defaults.text(t.height) / DIMENSION_TEXT;
    let place = table_dock::drawn_place(
        &drawing.sheets[si],
        Some(&t.table),
        &data,
        scale,
        &mut *entry,
    );
    grid_entry(entry, &data, place, scale);
    let laid = lay_out_table(t.id, "inspection-table", &data, place, scale);
    let mut group = laid.group;
    group.paint(t.color, t.text_color);
    let cells = table_cells(&data, place, scale);
    // The cells filled in by hand: the inspector's, and the table's own
    // columns' where nothing is typed.
    let mut blank: Vec<(usize, usize, String)> = Vec::new();
    let mut typed: Vec<Value> = Vec::new();
    for (r, row) in rows.iter().enumerate() {
        for (c, column) in columns.iter().enumerate() {
            let by_hand = HAND_COLUMNS.contains(&column.as_str())
                || (own_column_name(column).is_some() && data.rows[r][c].trim().is_empty());
            if by_hand {
                let name = format!("Item {} {}", row.balloon.item, data.header[c]);
                blank.push((r, c, name));
            }
            if row.takes(column) {
                typed.push(json!({
                    "balloon": row.balloon.id,
                    "item": row.balloon.item,
                    "column": column,
                    "text": row.balloon.cells.get(column).cloned().unwrap_or_default(),
                    "box": cells.rows[r].get(c),
                }));
            }
        }
    }
    group.fields = inspection::form_fields(&cells, &blank, TAG_TEXT * scale, scale);
    let label = if rows.is_empty() {
        "no inspection balloons".to_owned()
    } else {
        data.rows
            .iter()
            .map(|r| r.join(" ").trim().to_owned())
            .collect::<Vec<_>>()
            .join("; ")
    };
    entry["label"] = json!(label);
    entry["columns"] = json!(columns);
    entry["available"] = known_columns(&t.own_columns)
        .iter()
        .map(|c| json!({"column": c, "header": header_of(c), "default_header": inspection_header(c)}))
        .collect();
    entry["own_columns"] = json!(t.own_columns);
    entry["sign_off"] = json!(t.sign_off);
    entry["sort"] = json!(sort);
    entry["rows"] = json!(data.rows.len());
    entry["cells"] = json!(data.rows);
    entry["typed_cells"] = Value::Array(typed);
    entry["items"] = rows
        .iter()
        .enumerate()
        .map(|(r, row)| {
            let own = &cells.rows[r];
            let edges = own.first().zip(own.last()).map(|(a, b)| [a[0], b[1]]);
            json!({
                "balloon": row.balloon.id,
                "item": row.balloon.item,
                "sheet": row.sheet,
                "broken": row.written.is_err(),
                "box": edges,
            })
        })
        .collect();
    entry["shown_title"] = json!(data.title.trim());
    entry["default_title"] = json!(OWN_TITLE);
    group
}

/// The drawing's inspection items as the `drawing` query lists them, in
/// the order of their numbers: what a fiducial can show.
pub(crate) fn items_json(drawing: &Drawing) -> Value {
    drawing
        .inspection_balloons()
        .iter()
        .map(|(sheet, b)| {
            json!({
                "item": b.item,
                "balloon": b.id,
                "sheet": sheet,
                "of": b.of,
                "name": b.cells.get("name"),
                "lost": drawing.inspection_lost(*sheet, b),
            })
        })
        .collect()
}

// --- The commands --------------------------------------------------------------

/// The drawing a command changes, not a cut sheet.
fn drawing_of<K: Kernel>(doc: &Document<K>, name: &str) -> Result<Drawing, ApiError> {
    let drawing = doc.find_drawing(name)?;
    if drawing.cut_sheet.is_some() {
        return Err(ApiError(
            "a cut sheet holds components only: it takes no inspection items".to_owned(),
        ));
    }
    Ok(Drawing::clone(drawing))
}

/// Why an annotation takes no inspection balloon, if it takes none: a line,
/// an arc or a hatch is no annotation, an inspection item no item.
fn check_inspectable(drawing: &Drawing, id: u32) -> Result<usize, ApiError> {
    let (si, view) = drawing
        .find_annotation(id)
        .ok_or_else(|| ApiError(format!("{} has no annotation {id}", drawing.name)))?;
    if drawing.find_inspection(id).is_some() {
        return Err(ApiError(
            "an inspection balloon numbers a dimension or an annotation, not another inspection \
             item"
                .to_owned(),
        ));
    }
    if drawing.find_sketch(id).is_some() {
        let item: Option<SketchItem> = match view {
            Some(v) => drawing.sheets[si]
                .view(v)
                .and_then(|v| v.sketch.iter().find(|k| k.id() == id).cloned()),
            None => drawing.sheet_sketch_item(si, id),
        };
        if !matches!(item, Some(SketchItem::Text { .. })) {
            return Err(ApiError(
                "an inspection balloon numbers a dimension, a note or another annotation, not a \
                 line, an arc or a hatch"
                    .to_owned(),
            ));
        }
    }
    Ok(si)
}

/// `add_inspection_balloons`, one undo step. An annotation that already has
/// a balloon keeps it; refused when all of them have.
pub(crate) fn add_balloons<K: Kernel>(
    doc: &mut Document<K>,
    c: &AddInspectionBalloonsCommand,
) -> Result<Value, ApiError> {
    let old = drawing_of(doc, &c.drawing)?;
    if c.annotations.is_empty() {
        return Err(ApiError(
            "give the dimensions or annotations to inspect".to_owned(),
        ));
    }
    let mut numbered: HashSet<u32> = old
        .inspection_balloons()
        .iter()
        .map(|(_, b)| b.of)
        .collect();
    let mut changed = old.clone();
    // Each sheet as it is drawn now, and the boxes its texts and balloons
    // take, those added here too.
    let mut sheets: HashMap<usize, (Annotated, Vec<Bounds>)> = HashMap::new();
    let mut id = old.next_annotation_id();
    let mut item = old.next_inspection_item();
    let mut added: Vec<Value> = Vec::new();
    for of in &c.annotations {
        let si = check_inspectable(&old, *of)?;
        if !numbered.insert(*of) {
            continue;
        }
        let (drawn, taken) = sheets.entry(si).or_insert_with(|| {
            let evaluated = doc.evaluate_views(&old, si);
            let units = sheet_units(doc, &old, si);
            let drawn = doc.annotate_sheet(&old, si, &evaluated, units, &[], None);
            let taken = drawn
                .groups
                .iter()
                .filter_map(|g| match g.class {
                    // The mark, not its number alone.
                    "inspection-balloon" | "fiducial" => Some(group_bounds(g)),
                    _ => inspection::target(g).map(|(b, _)| b),
                })
                .filter(|b| !b.is_empty())
                .collect();
            (drawn, taken)
        });
        let (bounds, up) = target(&drawn.entries, &drawn.groups, *of)
            .map_err(|_| {
                ApiError(
                    "an inspection balloon goes on an annotation the sheet draws: this one is \
                     broken"
                        .to_owned(),
                )
            })?
            .ok_or_else(|| {
                ApiError(
                    "an inspection balloon goes on an annotation the sheet draws: show the hidden \
                     one first"
                        .to_owned(),
                )
            })?;
        let h = old.defaults.text(None);
        let offset = inspection::new_offset(&bounds, up, item, h, taken);
        taken.push(inspection::balloon(id, item, &bounds, offset, h).bounds);
        changed.sheets[si]
            .inspection
            .balloons
            .push(InspectionBalloon {
                id,
                item,
                of: *of,
                offset,
                cells: BTreeMap::new(),
                height: None,
                color: None,
                text_color: None,
            });
        added.push(json!({"annotation": id, "item": item, "of": of, "sheet": si}));
        id += 1;
        item += 1;
    }
    if added.is_empty() {
        return Err(ApiError(
            "each of these annotations already has its inspection balloon".to_owned(),
        ));
    }
    let label = match added.len() {
        1 => format!("Add inspection balloon {} to {}", item - 1, old.name),
        n => format!("Add {n} inspection balloons to {}", old.name),
    };
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({"drawing": old.uid, "balloons": added}))
}

/// `renumber_inspection_balloons`, one undo step; none when the numbers run
/// without gaps already.
pub(crate) fn renumber<K: Kernel>(doc: &mut Document<K>, drawing: &str) -> Result<Value, ApiError> {
    let old = drawing_of(doc, drawing)?;
    let mut changed = old.clone();
    let done = changed.renumber_inspection();
    if done.renumbered > 0 || !done.removed.is_empty() {
        let label = format!("Renumber Inspection Balloons of {}", old.name);
        doc.set_drawing(old.uid, label, changed)?;
    }
    Ok(json!({
        "drawing": old.uid,
        "renumbered": done.renumbered,
        "removed": done.removed,
    }))
}

/// `add_fiducial`, one undo step.
pub(crate) fn add_fiducial<K: Kernel>(
    doc: &mut Document<K>,
    c: &AddFiducialCommand,
) -> Result<Value, ApiError> {
    let old = drawing_of(doc, &c.drawing)?;
    let sheet = old
        .sheets
        .get(c.sheet)
        .ok_or_else(|| ApiError(format!("{} has no sheet {}", old.name, c.sheet)))?;
    let balloon = old
        .inspection_item(c.item)
        .ok_or_else(|| {
            ApiError(
                "a fiducial shows the number of an inspection balloon: there is no such item"
                    .to_owned(),
            )
        })?
        .id;
    // On a view it moves with it; a linked design's view is its own
    // drawing's.
    let view = match c.view {
        Some(v) if sheet.linked.iter().any(|l| l.id == v) => None,
        Some(v) => Some(
            sheet
                .view(v)
                .ok_or_else(|| ApiError(format!("the sheet has no view {v}")))?,
        ),
        None => None,
    };
    let id = old.next_annotation_id();
    let mut fiducial = Fiducial {
        id,
        balloon,
        view: view.map(|v| v.id),
        at: c.at,
        height: None,
        color: None,
        text_color: None,
    };
    if let Some(v) = view {
        fiducial.at = [c.at[0] - v.place[0], c.at[1] - v.place[1]];
    }
    fiducial.check().map_err(ApiError)?;
    let mut changed = old.clone();
    changed.sheets[c.sheet].inspection.fiducials.push(fiducial);
    let label = format!("Add fiducial of item {} to {}", c.item, old.name);
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({"drawing": old.uid, "annotation": id}))
}

/// `add_inspection_table`, one undo step: in the format its sheet's
/// template keeps for inspection tables, if it keeps one, and then as the
/// command says.
pub(crate) fn add_table<K: Kernel>(
    doc: &mut Document<K>,
    c: &AddInspectionTableCommand,
) -> Result<Value, ApiError> {
    let old = drawing_of(doc, &c.drawing)?;
    let sheet = old
        .sheets
        .get(c.sheet)
        .ok_or_else(|| ApiError(format!("{} has no sheet {}", old.name, c.sheet)))?;
    let id = old.next_annotation_id();
    let mut table = InspectionTable::at(id, c.at);
    if let Some(format) = sheet
        .template
        .as_ref()
        .and_then(|t| t.table_formats.inspection_table.as_ref())
    {
        table.table = format.format.placed(c.at);
        table.height = format.format.height;
        table.own_columns.clone_from(&format.own_columns);
        table.sign_off = format.sign_off;
    }
    if let Some(names) = &c.own_columns {
        table.set_own_columns(names);
    }
    if let Some(on) = c.sign_off {
        table.sign_off = on;
    }
    if let Some(edit) = &c.table {
        edit.apply(&mut table.table);
        if edit.sizes() {
            let scale = old.defaults.text(table.height) / DIMENSION_TEXT;
            check_fit(&table.table, scale).map_err(ApiError)?;
        }
    }
    table.check().map_err(ApiError)?;
    let mut changed = old.clone();
    changed.sheets[c.sheet].inspection.tables.push(table);
    let label = format!("Add inspection table {id} to {}", old.name);
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({"drawing": old.uid, "annotation": id}))
}

impl EditAnnotationCommand {
    /// Whether it gives what no inspection item has: only its place, its
    /// letters' height, its colors, a table's settings and `inspection`.
    pub(super) fn beyond_inspection(&self) -> bool {
        self.slide.is_some()
            || self.picks.is_some()
            || self.along.is_some()
            || self.reference.is_some()
            || self.format.is_some()
            || self.tolerance.is_some()
            || self.text.is_some()
            || self.letter.is_some()
            || self.frame.is_some()
            || self.finish.is_some()
            || self.weld.is_some()
            || self.line_offset.is_some()
            || self.text_offset.is_some()
            || self.points.is_some()
            || self.has_pen()
            || self.reach.is_some()
            || self.terminator.is_some()
            || self.hidden.is_some()
            || self.has_drawn_fields()
            || self.add_missing_balloons
            || self.edge_break.is_some()
            || self.arrows.is_some()
            || self.hide_end.is_some()
            || self.sets_sector()
            || self.sets_hole_circle()
            || self.inspection_outline.is_some()
            || self.sets_note_box()
            || self.rectangle.is_some()
            || self.style.is_some()
            || self.custom_table_edit.is_some()
            || self.center_text
    }

    /// Whether it moves the annotation.
    pub(super) fn moves(&self) -> bool {
        self.at.is_some() || self.shift.is_some()
    }
}

/// Where a move puts a point: at `at`, or by `move` from where it is.
fn moved_to(c: &EditAnnotationCommand, from: P2) -> P2 {
    let from = c.at.unwrap_or(from);
    c.shift.map_or(from, |d| [from[0] + d[0], from[1] + d[1]])
}

/// `edit_drawing_annotation` of an inspection balloon, a fiducial or an
/// inspection table on sheet `si`, one undo step: its place, its letters'
/// height and colors; a balloon's typed cells; a table's settings, own
/// columns and sign-off row.
pub(super) fn edit<K: Kernel>(
    doc: &mut Document<K>,
    old: &Drawing,
    c: &EditAnnotationCommand,
    si: usize,
    kind: InspectionKind,
) -> Result<Value, ApiError> {
    let id = c.annotation;
    if c.beyond_inspection() || (c.table.is_some() && kind != InspectionKind::Table) {
        return Err(ApiError(
            match kind {
                InspectionKind::Balloon => {
                    "an inspection balloon has its place, its typed cells, a text height and its \
                     colors only"
                }
                InspectionKind::Fiducial => {
                    "a fiducial has its place, a text height and its colors only"
                }
                InspectionKind::Table => {
                    "an inspection table has its place, its settings, its own columns, its \
                     sign-off row, a text height and its colors only"
                }
            }
            .to_owned(),
        ));
    }
    let none = InspectionEdit::default();
    let own = c.inspection.as_ref().unwrap_or(&none);
    if (own.cells.is_some() && kind != InspectionKind::Balloon)
        || ((own.own_columns.is_some() || own.sign_off.is_some()) && kind != InspectionKind::Table)
    {
        return Err(ApiError(
            "typed cells are an inspection balloon's; own columns and the sign-off row an \
             inspection table's"
                .to_owned(),
        ));
    }
    let mut changed = old.clone();
    let sheet = &mut changed.sheets[si];
    match kind {
        InspectionKind::Balloon => {
            let b = sheet
                .inspection
                .balloons
                .iter_mut()
                .find(|b| b.id == id)
                .expect("found by its id");
            if let Some(at) = c.at {
                let evaluated = doc.evaluate_views(old, si);
                let units = sheet_units(doc, old, si);
                let drawn = doc.annotate_items(old, si, &evaluated, units, &[], None);
                let (bounds, _) = target(&drawn.entries, &drawn.groups, b.of)
                    .ok()
                    .flatten()
                    .ok_or_else(|| {
                        ApiError(
                            "the balloon is placed beside its annotation, which the sheet does \
                             not draw"
                                .to_owned(),
                        )
                    })?;
                let middle = bounds.center();
                b.offset = [at[0] - middle[0], at[1] - middle[1]];
            }
            if let Some(d) = c.shift {
                b.offset = [b.offset[0] + d[0], b.offset[1] + d[1]];
            }
            for (column, text) in own.cells.iter().flatten() {
                let text = text.as_deref();
                if text.is_some_and(|t| !t.trim().is_empty()) && writes_own(old, si, b.of, column) {
                    return Err(ApiError(
                        "the dimension writes this cell itself: change its value or tolerance on \
                         the sheet"
                            .to_owned(),
                    ));
                }
                b.type_cell(column, text).map_err(ApiError)?;
            }
            b.height = c.height.unwrap_or(b.height);
            b.color = c.color.unwrap_or(b.color);
            b.text_color = c.text_color.unwrap_or(b.text_color);
            b.check().map_err(ApiError)?;
        }
        InspectionKind::Fiducial => {
            let f = sheet
                .inspection
                .fiducials
                .iter_mut()
                .find(|f| f.id == id)
                .expect("found by its id");
            if c.moves() {
                // On a view its place is kept from the view's.
                let from = fiducial_at(old, si, f)
                    .ok_or_else(|| ApiError("the view the fiducial is on is gone".to_owned()))?;
                let to = moved_to(c, from);
                f.at = [f.at[0] + to[0] - from[0], f.at[1] + to[1] - from[1]];
            }
            f.height = c.height.unwrap_or(f.height);
            f.color = c.color.unwrap_or(f.color);
            f.text_color = c.text_color.unwrap_or(f.text_color);
            f.check().map_err(ApiError)?;
        }
        InspectionKind::Table => {
            let t = sheet
                .inspection
                .tables
                .iter_mut()
                .find(|t| t.id == id)
                .expect("found by its id");
            edit_table(doc, old, c, si, t)?;
        }
    }
    let only_docks = c.table.as_ref().is_none_or(TableEdit::only_docks);
    let plain = c.height.is_none() && c.inspection.is_none() && only_docks;
    let verb = if c.moves() && plain && !c.sets_color() {
        "Move"
    } else if c.only_appearance() {
        "Color"
    } else {
        "Edit"
    };
    // An item by its number, as the sheet names it.
    let what = match kind {
        InspectionKind::Balloon => old
            .inspection_balloons()
            .iter()
            .find(|(_, b)| b.id == id)
            .map_or(id, |(_, b)| b.item),
        InspectionKind::Fiducial | InspectionKind::Table => id,
    };
    let step = c
        .step
        .clone()
        .unwrap_or_else(|| format!("{verb} {} {what} of {}", kind.words(), old.name));
    doc.set_drawing(old.uid, step, changed)?;
    Ok(json!({"drawing": old.uid, "annotation": id}))
}

/// An inspection table's edit: as another table's ([`edit_settings`]), with
/// its own columns and its sign-off row.
fn edit_table<K: Kernel>(
    doc: &Document<K>,
    old: &Drawing,
    c: &EditAnnotationCommand,
    si: usize,
    t: &mut InspectionTable,
) -> Result<(), ApiError> {
    if let Some(own) = &c.inspection {
        if let Some(names) = &own.own_columns {
            t.set_own_columns(names);
        }
        t.sign_off = own.sign_off.unwrap_or(t.sign_off);
    }
    edit_settings(doc, old, c, si, &mut t.table, &mut t.height)?;
    t.color = c.color.unwrap_or(t.color);
    t.text_color = c.text_color.unwrap_or(t.text_color);
    t.check().map_err(ApiError)
}

/// The edit of a table that is of its sheet and no view (an inspection
/// table, a parameter table), as another table's: its place, its settings
/// and its letters' height; its dock, its header row's side and its title
/// keep its grid where it is.
pub(super) fn edit_settings<K: Kernel>(
    doc: &Document<K>,
    old: &Drawing,
    c: &EditAnnotationCommand,
    si: usize,
    table: &mut TableSettings,
    height: &mut Option<f64>,
) -> Result<(), ApiError> {
    let id = c.annotation;
    let docks = c.table.as_ref().is_some_and(TableEdit::sets_dock);
    let side = c
        .table
        .as_ref()
        .and_then(TableEdit::header_row)
        .filter(|side| *side != table.header_row);
    let from_dock = (c.moves() || docks) && table.dock.is_some();
    // Where the sheet draws it now, when the edit starts from there.
    let evaluated = (from_dock || side.is_some()).then(|| doc.evaluate_views(old, si));
    if from_dock
        && let Some(evaluated) = &evaluated
        && let Some(place) = table_dock::drawn_table_place(doc, old, si, evaluated, id)
    {
        table.place = place;
    }
    *height = c.height.unwrap_or(*height);
    if let Some(edit) = &c.table {
        let scale = old.defaults.text(*height) / DIMENSION_TEXT;
        let edges = side
            .and(evaluated.as_ref())
            .and_then(|e| drawn_table_edges(doc, old, si, e, id));
        let (titled, header_row) = (table.has_title(), table.header_row);
        edit.apply(table);
        if let (Some(side), Some(edges)) = (side, edges) {
            table.place = place_keeping_corner(&edges, side, table.has_title(), scale);
        } else if titled != table.has_title() && header_row == HeaderRow::Top {
            let room = title_room(true, scale);
            table.place[1] += if titled { -room } else { room };
        }
        if edit.sizes() {
            check_fit(table, scale).map_err(ApiError)?;
        }
    }
    if c.moves() {
        // Moved without a dock of its own: free.
        if !docks {
            table.dock = None;
        }
        table.place = moved_to(c, table.place);
    }
    Ok(())
}

/// A drag of an inspection item snapped, for `drawing_snap`: a table's onto
/// the sheet's frame or title block, as every table's, unless the drag is
/// free or of several items together; else a table's corner or a fiducial's
/// middle on the grid of `step`. None: as dragged.
pub(crate) fn snap_drag<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    id: u32,
    delta: P2,
    dock: bool,
    step: Option<f64>,
) -> Option<Value> {
    let (si, kind) = drawing.find_inspection(id)?;
    let own = &drawing.sheets[si].inspection;
    match kind {
        InspectionKind::Balloon => None,
        InspectionKind::Fiducial => {
            let f = own.fiducials.iter().find(|f| f.id == id)?;
            Some(snap_on_grid(fiducial_at(drawing, si, f)?, delta, step?))
        }
        InspectionKind::Table => {
            let t = own.tables.iter().find(|t| t.id == id)?;
            snap_table(doc, drawing, si, (id, &t.table), delta, dock, step)
        }
    }
}

/// A drag of a table that is of its sheet and no view snapped: onto the
/// sheet's frame or title block when it may `dock`, else its corner on the
/// grid of `step`. None: as dragged.
pub(super) fn snap_table<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    (id, table): (u32, &TableSettings),
    delta: P2,
    dock: bool,
    step: Option<f64>,
) -> Option<Value> {
    if dock && let Some(value) = table_dock::snap_table_drag(doc, drawing, si, id, delta) {
        return Some(value);
    }
    let step = step?;
    let from = match table.dock {
        Some(_) => {
            let evaluated = doc.evaluate_views(drawing, si);
            table_dock::drawn_table_place(doc, drawing, si, &evaluated, id)?
        }
        None => table.place,
    };
    Some(snap_on_grid(from, delta, step))
}

/// A place dragged by `delta` on the grid of `step`.
fn snap_on_grid(from: P2, delta: P2, step: f64) -> Value {
    let to = mitcad_model_drawing::grid::snap_drag(from, delta, [0.0, 0.0], step, [true, true]);
    crate::drawing_spacing::on_the_grid("move", to, step)
}

// --- Its format in the sheet's template ------------------------------------------

/// `save_drawing_table_format` of an inspection table: None for any other
/// annotation.
pub(crate) fn save_format<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    id: u32,
) -> Option<Result<Value, ApiError>> {
    let old = Drawing::clone(doc.find_drawing(drawing).ok()?);
    let (si, InspectionKind::Table) = old.find_inspection(id)? else {
        return None;
    };
    let table = old.sheets[si]
        .inspection
        .tables
        .iter()
        .find(|t| t.id == id)?;
    let format = InspectionTableFormat::of(table);
    let shown = json!(format);
    let kind = InspectionKind::Table.key();
    Some(save_to_template(doc, &old, si, kind, shown, |formats| {
        formats.inspection_table = Some(format);
    }))
}

/// A table's format (`shown` in the answer, its type `kind`) kept by `keep`
/// in the template of its sheet `si`, one undo step.
pub(super) fn save_to_template<K: Kernel>(
    doc: &mut Document<K>,
    old: &Drawing,
    si: usize,
    kind: &str,
    shown: Value,
    keep: impl FnOnce(&mut TableFormats),
) -> Result<Value, ApiError> {
    let mut changed = old.clone();
    let sheet = &mut changed.sheets[si];
    let mut t = crate::drawing_templates::editable_template(sheet);
    keep(&mut t.table_formats);
    t.check().map_err(ApiError)?;
    let label = format!(
        "Save table format to template of {} of {}",
        sheet.name, old.name
    );
    sheet.template = Some(t);
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({"drawing": old.uid, "sheet": si, "type": kind, "format": shown}))
}

/// `apply_drawing_table_format` of an inspection table: its sheet
/// template's format, every setting, its own columns (those the format
/// lacks stay the table's) and the sign-off row. None for any other
/// annotation.
pub(crate) fn apply_format<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    id: u32,
) -> Option<Result<Value, ApiError>> {
    let old = Drawing::clone(doc.find_drawing(drawing).ok()?);
    let (si, InspectionKind::Table) = old.find_inspection(id)? else {
        return None;
    };
    let sheet = &old.sheets[si];
    let table = sheet.inspection.tables.iter().find(|t| t.id == id)?;
    let Some(format) = sheet
        .template
        .as_ref()
        .and_then(|t| t.table_formats.inspection_table.as_ref())
    else {
        return Some(Err(ApiError(
            "the sheet's template keeps no format for an Inspection Table: use Save Format to \
             Template on a formatted one first"
                .to_owned(),
        )));
    };
    let mut names = format.own_columns.clone();
    for name in &table.own_columns {
        if !names.contains(name) {
            names.push(name.clone());
        }
    }
    let whole = TableEdit::whole(&format.format.settings, &table.table);
    let step = format!(
        "Apply template format to Inspection Table {id} of {}",
        old.name
    );
    let command =
        EditAnnotationCommand::table_format(drawing, id, whole, format.format.height, step);
    let mut command = match command {
        Ok(command) => command,
        Err(e) => return Some(Err(e)),
    };
    command.inspection = Some(InspectionEdit {
        cells: None,
        own_columns: Some(names),
        sign_off: Some(format.sign_off),
    });
    Some(edit(doc, &old, &command, si, InspectionKind::Table))
}
