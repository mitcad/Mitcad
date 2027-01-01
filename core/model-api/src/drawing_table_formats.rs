// SPDX-License-Identifier: MIT
//! Tables' formats kept in a sheet's template (mitcad#5676;
//! reference/drawing-annotations.md, "Table formats kept in the sheet
//! template"): `save_drawing_table_format` (a table's context menu's Save
//! Format to Template) keeps a Bill of Materials', a Hole Table's or a Bend
//! Table's format for its kind in the sheet's copy of its template;
//! `apply_drawing_table_format` (Apply Template Format) gives a table
//! placed before its sheet template's format. A new table of a kind its
//! sheet's template keeps a format of starts with it
//! (`add_drawing_annotation`, `drawing_annotations.rs`); Save as Template…
//! then keeps the formats in the library with the rest of the template.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drawing_annotations::{
    DrawingAnnotationsOps, EditAnnotationCommand, apply_inspection_format, apply_parameter_format,
    save_inspection_format, save_parameter_format,
};
use super::drawing_tables::TableEdit;
use super::drawing_templates::editable_template;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::annotate::{AnnotationType, ViewAnnotation};
use mitcad_model_drawing::def::Drawing;
use mitcad_model_drawing::template::TableFormat;

/// `save_drawing_table_format` and `apply_drawing_table_format`: the table
/// whose format is kept in its sheet's template, or which takes the
/// template's.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TableFormatCommand {
    drawing: String,
    annotation: u32,
}

/// A table's kind as the menus name it.
fn table_name(kind: AnnotationType) -> &'static str {
    match kind {
        AnnotationType::PartsList => "Bill of Materials",
        AnnotationType::HoleTable => "Hole Table",
        _ => "Bend Table",
    }
}

/// The sheet a table is on and the table, or why the annotation is none.
fn table_of(drawing: &Drawing, id: u32) -> Result<(usize, &ViewAnnotation), ApiError> {
    let (si, view) = drawing
        .find_annotation(id)
        .ok_or_else(|| ApiError(format!("{} has no annotation {id}", drawing.name)))?;
    let annotation = view
        .and_then(|v| drawing.sheets[si].view(v))
        .and_then(|v| v.annotations.iter().find(|a| a.id == id))
        .filter(|a| a.kind.is_table() && a.table.is_some())
        .ok_or_else(|| {
            ApiError(
                "only a Bill of Materials, a Hole Table, a Bend Table, an Inspection Table or a \
                 Parameter Table has a format a template keeps"
                    .to_owned(),
            )
        })?;
    Ok((si, annotation))
}

/// The document's methods of this module used across the api (mitcad#777).
pub(super) trait DrawingTableFormatsOps<K: Kernel> {
    /// `save_drawing_table_format`: the table's settings but its place,
    /// with its letters' height, kept as its kind's format in its sheet's
    /// copy of its template (a sheet of the simple title block takes a
    /// copy of the ISO template first, as Edit Title Block does); one undo
    /// step (`Save table format to template of Sheet1 of Drawing1`).
    fn save_drawing_table_format(&mut self, c: TableFormatCommand) -> Result<Value, ApiError>;

    /// `apply_drawing_table_format`: the table takes its sheet template's
    /// format for its kind, every setting and its letters' height, its
    /// rows from its own view; it stays where it is unless the format is
    /// docked. One undo step (`Apply template format to Bill of Materials
    /// 3 of Drawing1`); refused when the template keeps no format for its
    /// kind.
    fn apply_drawing_table_format(&mut self, c: TableFormatCommand) -> Result<Value, ApiError>;
}

impl<K: Kernel> DrawingTableFormatsOps<K> for Document<K> {
    fn save_drawing_table_format(&mut self, c: TableFormatCommand) -> Result<Value, ApiError> {
        // An inspection table's (mitcad#6963), of its sheet and no view.
        if let Some(saved) = save_inspection_format(self, &c.drawing, c.annotation) {
            return saved;
        }
        // A parameter table's (mitcad#8220).
        if let Some(saved) = save_parameter_format(self, &c.drawing, c.annotation) {
            return saved;
        }
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, annotation) = table_of(&old, c.annotation)?;
        let kind = annotation.kind;
        let settings = annotation.table.as_ref().expect("a table has its settings");
        let format = TableFormat::of(settings, annotation.height);
        let mut changed = old.clone();
        let sheet = &mut changed.sheets[si];
        let mut t = editable_template(sheet);
        t.table_formats
            .set(kind, Some(format.clone()))
            .map_err(ApiError)?;
        t.check().map_err(ApiError)?;
        let label = format!(
            "Save table format to template of {} of {}",
            sheet.name, old.name
        );
        sheet.template = Some(t);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({
            "drawing": old.uid,
            "sheet": si,
            "type": kind.key(),
            "format": format,
        }))
    }

    fn apply_drawing_table_format(&mut self, c: TableFormatCommand) -> Result<Value, ApiError> {
        if let Some(applied) = apply_inspection_format(self, &c.drawing, c.annotation) {
            return applied;
        }
        if let Some(applied) = apply_parameter_format(self, &c.drawing, c.annotation) {
            return applied;
        }
        let old = self.find_drawing(&c.drawing)?.clone();
        let (si, annotation) = table_of(&old, c.annotation)?;
        let kind = annotation.kind;
        let format = old.sheets[si]
            .template
            .as_ref()
            .and_then(|t| t.table_formats.get(kind))
            .ok_or_else(|| {
                ApiError(format!(
                    "the sheet's template keeps no format for a {}: use Save Format to \
                     Template on a formatted one first",
                    table_name(kind)
                ))
            })?;
        let current = annotation.table.as_ref().expect("a table has its settings");
        let edit = TableEdit::whole(&format.settings, current);
        let step = format!(
            "Apply template format to {} {} of {}",
            table_name(kind),
            c.annotation,
            old.name
        );
        let command = EditAnnotationCommand::table_format(
            &c.drawing,
            c.annotation,
            edit,
            format.height,
            step,
        )?;
        self.edit_drawing_annotation(command)
    }
}
