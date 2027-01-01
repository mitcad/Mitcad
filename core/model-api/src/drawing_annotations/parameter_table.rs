// SPDX-License-Identifier: MIT
//! A table of the design's parameters on a sheet (mitcad#8220;
//! reference/drawing-annotations.md, "Parameter tables on drawings"): the
//! type `parameter_table` of `add_drawing_annotation`, its edits through
//! `edit_drawing_annotation`, its format in the sheet's template, and how a
//! sheet draws it. The definition is the model's
//! (`mitcad_model::drawing::parameter_table_def`). Its rows are worked out
//! from the parameters on every draw, their values as a title block field
//! shows them, so that the table follows Edit Parameters.

use std::cmp::Ordering;

use serde::Deserialize;
use serde_json::{Value, json};

use super::inspection::{edit_settings, save_to_template, snap_table};
use super::{
    AddAnnotationCommand, Annotated, EditAnnotationCommand, TableEdit, bounds_json, color_rows,
    grid_entry, table_dock,
};
use crate::ApiError;
use mitcad_model::Document;
use mitcad_model::configurations::natural_cmp;
use mitcad_model::drawing::parameter_table_def::{
    ParameterRows, SheetParameterTable, parameter_header,
};
use mitcad_model::drawing::tables_def::PARAMETER_COLUMNS;
use mitcad_model::expr::{Dims, ParamKind, Parameter};
use mitcad_model::internal::drawing::DIMENSION_TEXT;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::group_bounds;
use mitcad_model_drawing::def::Drawing;
use mitcad_model_drawing::tables::{TableData, check_fit, lay_out_table};
use mitcad_model_drawing::template::TableFormat;
use mitcad_model_drawing::{DecimalSeparator, P2};

/// The annotation type.
pub(super) const KIND: &str = "parameter_table";
/// The title of a parameter table without one of its own.
const OWN_TITLE: &str = "PARAMETERS";

/// `parameter_table` of `add_drawing_annotation` and
/// `edit_drawing_annotation`: which parameters it lists. What is given
/// changes.
#[derive(Debug, Default, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RowsEdit {
    #[serde(default)]
    rows: Option<ParameterRows>,
    /// The chosen parameters' names, all of them.
    #[serde(default)]
    parameters: Option<Vec<String>>,
}

impl RowsEdit {
    /// The table's rows changed as it says. A name the design does not have
    /// is refused, unless the table has it already (a deleted parameter's).
    fn apply<K: Kernel>(
        &self,
        doc: &Document<K>,
        table: &mut SheetParameterTable,
    ) -> Result<(), ApiError> {
        if let Some(names) = &self.parameters {
            let before = std::mem::take(&mut table.parameters);
            table.choose(names);
            if let Some(unknown) = table
                .parameters
                .iter()
                .find(|n| doc.parameters().find(n).is_none() && !before.contains(n))
            {
                return Err(ApiError(format!(
                    "the design has no parameter {unknown} to list in the table"
                )));
            }
        }
        table.rows = self.rows.unwrap_or(table.rows);
        Ok(())
    }
}

// --- The commands --------------------------------------------------------------

/// Puts a parameter table on a sheet, one undo step: in the format its
/// sheet's template keeps for parameter tables, if it keeps one, and then as
/// the command says. Parameters given without `rows` are the rows.
pub(super) fn add<K: Kernel>(
    doc: &mut Document<K>,
    old: &Drawing,
    c: &AddAnnotationCommand,
    id: u32,
) -> Result<Value, ApiError> {
    let refused = c.view.is_some()
        || !c.picks.is_empty()
        || !c.points.is_empty()
        || c.has_pen()
        || c.has_drawn_fields()
        || c.format.is_some()
        || c.tolerance.is_some()
        || c.text.is_some()
        || c.letter.is_some()
        || c.frame.is_some()
        || c.finish.is_some()
        || c.weld.is_some()
        || c.style.is_some()
        || c.balloons
        || c.custom_table.is_some()
        || c.notebook_page.is_some();
    let Some(at) = c.at.filter(|_| !refused) else {
        return Err(ApiError(
            "a parameter table is on the sheet: give its `sheet`, `at` (its upper left corner), \
             `table` and `parameter_table`, no view, picks, points, pen or text"
                .to_owned(),
        ));
    };
    let sheet = old
        .sheets
        .get(c.sheet)
        .ok_or_else(|| ApiError(format!("{} has no sheet {}", old.name, c.sheet)))?;
    let mut table = SheetParameterTable::at(id, at);
    if let Some(format) = sheet
        .template
        .as_ref()
        .and_then(|t| t.table_formats.parameter_table.as_ref())
    {
        table.table = format.placed(at);
        table.height = format.height;
    }
    table.height = c.height.or(table.height);
    table.color = c.color.flatten();
    if let Some(rows) = &c.parameter_table {
        rows.apply(doc, &mut table)?;
        if rows.rows.is_none() && rows.parameters.is_some() {
            table.rows = ParameterRows::Chosen;
        }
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
    changed.sheets[c.sheet].parameter_tables.push(table);
    let label = format!("Add parameter table {id} to {}", old.name);
    doc.set_drawing(old.uid, label, changed)?;
    Ok(json!({"drawing": old.uid, "annotation": id, "annotations": [id]}))
}

/// `edit_drawing_annotation` of the parameter table on sheet `si`, one undo
/// step: its place, its rows, its settings, its letters' height and colors.
pub(super) fn edit<K: Kernel>(
    doc: &mut Document<K>,
    old: &Drawing,
    c: &EditAnnotationCommand,
    si: usize,
) -> Result<Value, ApiError> {
    let id = c.annotation;
    if c.beyond_inspection() || c.inspection.is_some() {
        return Err(ApiError(
            "a parameter table has its place, its rows, its settings, a text height and its \
             colors only"
                .to_owned(),
        ));
    }
    let mut changed = old.clone();
    let t = changed.sheets[si]
        .parameter_tables
        .iter_mut()
        .find(|t| t.id == id)
        .expect("found by its id");
    if let Some(rows) = &c.parameter_table {
        rows.apply(doc, t)?;
    }
    edit_settings(doc, old, c, si, &mut t.table, &mut t.height)?;
    t.color = c.color.unwrap_or(t.color);
    t.text_color = c.text_color.unwrap_or(t.text_color);
    t.check().map_err(ApiError)?;
    let only_docks = c.table.as_ref().is_none_or(TableEdit::only_docks);
    let plain = c.height.is_none() && c.parameter_table.is_none() && only_docks;
    let verb = if c.moves() && plain && !c.sets_color() {
        "Move"
    } else if c.only_appearance() {
        "Color"
    } else {
        "Edit"
    };
    let step = c
        .step
        .clone()
        .unwrap_or_else(|| format!("{verb} parameter table {id} of {}", old.name));
    doc.set_drawing(old.uid, step, changed)?;
    Ok(json!({"drawing": old.uid, "annotation": id}))
}

/// A drag of a parameter table snapped, for `drawing_snap`, as an
/// inspection table's. None: as dragged.
pub(crate) fn snap_drag<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    id: u32,
    delta: P2,
    dock: bool,
    step: Option<f64>,
) -> Option<Value> {
    let si = drawing.find_parameter_table(id)?;
    let table = drawing.sheets[si].parameter_table(id)?;
    snap_table(doc, drawing, si, (id, &table.table), delta, dock, step)
}

/// `save_drawing_table_format` of a parameter table: None for any other
/// annotation.
pub(crate) fn save_format<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    id: u32,
) -> Option<Result<Value, ApiError>> {
    let old = Drawing::clone(doc.find_drawing(drawing).ok()?);
    let si = old.find_parameter_table(id)?;
    let table = old.sheets[si].parameter_table(id)?;
    let format = TableFormat::of(&table.table, table.height);
    let shown = json!(format);
    Some(save_to_template(doc, &old, si, KIND, shown, |formats| {
        formats.parameter_table = Some(format);
    }))
}

/// `apply_drawing_table_format` of a parameter table: its sheet template's
/// format, every setting; which parameters it lists stays its own. None for
/// any other annotation.
pub(crate) fn apply_format<K: Kernel>(
    doc: &mut Document<K>,
    drawing: &str,
    id: u32,
) -> Option<Result<Value, ApiError>> {
    let old = Drawing::clone(doc.find_drawing(drawing).ok()?);
    let si = old.find_parameter_table(id)?;
    let sheet = &old.sheets[si];
    let table = sheet.parameter_table(id)?;
    let Some(format) = sheet
        .template
        .as_ref()
        .and_then(|t| t.table_formats.parameter_table.as_ref())
    else {
        return Some(Err(ApiError(
            "the sheet's template keeps no format for a Parameter Table: use Save Format to \
             Template on a formatted one first"
                .to_owned(),
        )));
    };
    let whole = TableEdit::whole(&format.settings, &table.table);
    let step = format!(
        "Apply template format to Parameter Table {id} of {}",
        old.name
    );
    let command = EditAnnotationCommand::table_format(drawing, id, whole, format.height, step);
    Some(command.and_then(|c| edit(doc, &old, &c, si)))
}

// --- On its sheet --------------------------------------------------------------

/// Whether the table lists this parameter.
fn lists<K: Kernel>(doc: &Document<K>, t: &SheetParameterTable, p: &Parameter) -> bool {
    match t.rows {
        ParameterRows::User => matches!(p.kind(), ParamKind::User | ParamKind::Linked),
        ParameterRows::Published => doc.is_favorite_parameter(p.name()),
        ParameterRows::All => true,
        ParameterRows::Chosen => t.parameters.iter().any(|n| n == p.name()),
    }
}

/// A parameter's cell of a column. Its expression has its units, whether or
/// not the Unit column is shown.
fn cell<K: Kernel>(
    doc: &Document<K>,
    p: &Parameter,
    column: &str,
    separator: DecimalSeparator,
) -> String {
    match column {
        "name" => p.name().to_owned(),
        "value" => doc
            .parameter_shown_text(p.name(), separator)
            .unwrap_or_default(),
        "expression" => p.expression().to_owned(),
        "unit" => p.unit().to_string(),
        "comment" => p.comment().to_owned(),
        _ => String::new(),
    }
}

/// Lengths before angles, other measures and numbers without a unit, texts
/// last: values are compared within one of these only.
fn measure(p: &Parameter) -> (u8, String) {
    if p.is_text() {
        return (4, String::new());
    }
    let dims = p.unit().dims();
    if dims == Dims::LENGTH {
        (0, String::new())
    } else if dims == Dims::ANGLE {
        (1, String::new())
    } else if dims.is_dimensionless() {
        (3, String::new())
    } else {
        (2, dims.to_string())
    }
}

/// The order of two parameters by a column, as Edit Parameters sorts by it:
/// values by their size whatever their units, texts by their words and the
/// numbers in them (`d2` before `d10`), an empty cell last either way.
fn order(a: (&Parameter, &str), b: (&Parameter, &str), column: &str, descending: bool) -> Ordering {
    let blank = |cell: &str| cell.trim().is_empty();
    let blanks = blank(a.1).cmp(&blank(b.1));
    if blanks != Ordering::Equal {
        return blanks;
    }
    let sorted = if column == "value" {
        measure(a.0)
            .cmp(&measure(b.0))
            .then_with(|| a.0.value().total_cmp(&b.0.value()))
            .then_with(|| match (a.0.is_text(), b.0.is_text()) {
                (true, true) => natural_cmp(a.1, b.1),
                _ => Ordering::Equal,
            })
    } else {
        natural_cmp(a.1, b.1)
    };
    if descending { sorted.reverse() } else { sorted }
}

/// Lays the parameter tables of a sheet out: their groups and their entries
/// (`type` `parameter_table`, their `view` null).
pub(super) fn lay_out<K: Kernel>(
    doc: &Document<K>,
    drawing: &Drawing,
    si: usize,
    separator: DecimalSeparator,
    out: &mut Annotated,
) {
    let sheet = &drawing.sheets[si];
    for t in &sheet.parameter_tables {
        let columns = t.shown_columns();
        let sort = t.table.sort.clone().unwrap_or_else(|| "name".to_owned());
        let mut rows: Vec<(&Parameter, String)> = doc
            .parameters()
            .iter()
            .filter(|p| lists(doc, t, p))
            .map(|p| (p, cell(doc, p, &sort, separator)))
            .collect();
        // A stable sort: rows alike keep the order they were made in.
        rows.sort_by(|a, b| order((a.0, &a.1), (b.0, &b.1), &sort, t.table.descending));
        let header_of = |column: &str| {
            t.table
                .column_format(column)
                .header
                .unwrap_or_else(|| parameter_header(column).to_owned())
        };
        let mut data = TableData {
            title: t
                .table
                .title
                .clone()
                .unwrap_or_else(|| OWN_TITLE.to_owned()),
            rows: rows
                .iter()
                .map(|(p, _)| columns.iter().map(|c| cell(doc, p, c, separator)).collect())
                .collect(),
            ..TableData::default()
        }
        .formatted(Some(&t.table), &columns);
        data.header = columns.iter().map(|c| header_of(c)).collect();
        let mut entry = json!({
            "id": t.id,
            "type": KIND,
            "view": null,
            "hidden": false,
            "shown": true,
            "broken": false,
            "table": t.table,
            "height": t.height,
            "color": t.color,
            "text_color": t.text_color,
            "parameter_table": {"rows": t.rows, "parameters": t.parameters},
        });
        color_rows(&mut entry, None);
        let scale = drawing.defaults.text(t.height) / DIMENSION_TEXT;
        let place = table_dock::drawn_place(sheet, Some(&t.table), &data, scale, &mut entry);
        grid_entry(&mut entry, &data, place, scale);
        let mut group = lay_out_table(t.id, "parameter-table", &data, place, scale).group;
        group.paint(t.color, t.text_color);
        entry["box"] = bounds_json(&group_bounds(&group));
        let label = if data.rows.is_empty() {
            "no parameters".to_owned()
        } else {
            data.rows
                .iter()
                .map(|r| r.join(" ").trim().to_owned())
                .collect::<Vec<_>>()
                .join("; ")
        };
        entry["label"] = json!(label);
        entry["columns"] = json!(columns);
        entry["available"] = PARAMETER_COLUMNS
            .iter()
            .map(|c| {
                json!({"column": c, "header": header_of(c), "default_header": parameter_header(c)})
            })
            .collect();
        entry["sort"] = json!(sort);
        entry["rows"] = json!(data.rows.len());
        entry["cells"] = json!(data.rows);
        entry["shown_title"] = json!(data.title.trim());
        entry["default_title"] = json!(OWN_TITLE);
        out.groups.push(group);
        out.entries.push(entry);
    }
}
