// SPDX-License-Identifier: MIT
//! Sheet templates and revisions of drawings (mitcad#707 phase 4,
//! `mitcad_model_drawing::template`; reference/drawing-views.md, "Drawing templates and
//! revisions"): the template a command chooses, the title block's fields
//! filled in from the design whenever a sheet is drawn, the revision
//! commands, saving a sheet's template to the user's or the project's
//! library and the `drawing_templates` query.
//!
//! A field's names: `title` (the sheet's own title, else the component's
//! property `Title`, which for the root is the design's summary's
//! `Summary/Title` (mitcad#1088), else the component's or the design's
//! name), `name` (that name), `drawing` (the drawing's name),
//! `number` (the sheet's drawing number, else the part number),
//! `part_number`, `part_name` and `sheet_part_number` (the name and the
//! part number of the component the sheet's views show, mitcad#8131: empty
//! when they show several or none; a property so named goes first),
//! `description` (the property `Description`, else
//! `Summary/Comments`, the component's, else the design's),
//! `material` (the component's property, else
//! the materials of the bodies the drawing shows), `mass` (the stored
//! property `Mass`, else worked out from the bodies the drawing's
//! component shows, in the design's mass unit; a number with the design's
//! decimals of physical quantities when it has them, mitcad#3189, a stored
//! text as written),
//! `author` (the sheet's, else the property `Author`, else the design's
//! `Summary/Author`), `date` (the sheet's,
//! else today's), `scale`, `sheet` (`1/2`), `sheet_number`, `sheets`,
//! `size`, `units`, `projection`, `revision` (the latest one's letter, `-`
//! before the first), `release` (the name of the version history's release
//! whose content the design shown is, mitcad#3548: empty for any other
//! state, so a design changed since a release never shows it; not in the
//! built-in templates, a field opts in); `param:Name` the value of the design's parameter
//! `Name` (mitcad#2483, as the sheet's notes show it:
//! [`Document::parameter_shown_text`], an area or a volume with the
//! design's decimals of physical quantities, mitcad#3370, grouped by the
//! design's Thousands separator, mitcad#5434; the reference
//! itself when the design has no such parameter); any other name is the
//! sheet's value of it (Sheet…, the sheet's `title_block.properties`),
//! else the default of the template's own property of that name
//! (mitcad#4505, `SheetTemplate::properties`), else a property of the
//! drawing's component (`Key` or `Set/Key`), empty when it has none (a
//! mass, area or volume number with the design's decimals, mitcad#3189).
//! The numbers filled in (a property's number value, a mass, a
//! parameter's number, the scale) are written with the drawing's Decimal
//! Separator (mitcad#4118); a text property or parameter as typed.
//!
//! A sheet's notes and texts show the same values for the same names
//! (mitcad#5145, [`DrawingTemplatesOps::with_parameters`]), but a name
//! that names nothing stays as written in them.

use std::path::Path;

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::annotations::present;
use super::prelude::*;
use mitcad_model::drawing::parameter_text;
use mitcad_model::drawing::parameter_text::Named;
use mitcad_model::ids::ComponentUid;
use mitcad_model::internal::fingerprint::Fingerprint;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, MassTarget};
use mitcad_model_drawing::compose::TitleInfo;
use mitcad_model_drawing::def::{Drawing, DrawingSheet, Subject};
use mitcad_model_drawing::template::{
    self, BlockLayout, Filled, Revision, RevisionLayout, SheetTemplate, TableFormats,
    TemplateProperty, next_revision_letter,
};
use mitcad_model_drawing::{DecimalSeparator, Projection, Units, scale_text, today};

/// `add_drawing_revision` and `edit_drawing_revision`: what is given
/// changes (`revision`: the one edited, by its letter).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RevisionCommand {
    drawing: String,
    #[serde(default)]
    revision: Option<String>,
    #[serde(default)]
    letter: Option<String>,
    #[serde(default)]
    description: Option<String>,
    /// YYYY-MM-DD; today's for a new one when left out, and when an edit
    /// clears it.
    #[serde(default)]
    date: Option<String>,
    #[serde(default)]
    author: Option<String>,
}

/// `save_drawing_template`: a sheet's template saved to the user's or the
/// project's library under a name (its id from the name when left out).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SaveTemplateCommand {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    /// `user` or `project`.
    library: String,
    name: String,
    #[serde(default)]
    id: Option<String>,
    /// The project's folder, when the design is in one.
    #[serde(default)]
    project: Option<String>,
}

/// `edit_drawing_title_block` (mitcad#1625): a sheet's title block as the
/// title block editor leaves it, its lines, fields and images, stored in
/// the sheet's copy of its template; and whether the template draws its
/// frame and its title block (mitcad#2325), as they are when left out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TitleBlockCommand {
    drawing: String,
    #[serde(default)]
    sheet: usize,
    title_block: BlockLayout,
    #[serde(default)]
    show_frame: Option<bool>,
    #[serde(default)]
    show_title_block: Option<bool>,
    /// Whether the template marks its frame with zones (mitcad#6959), off
    /// without its frame; as it is when left out.
    #[serde(default)]
    zones: Option<bool>,
    /// The template's own properties (mitcad#4505), replacing its list;
    /// as they are when left out.
    #[serde(default)]
    properties: Option<Vec<TemplateProperty>>,
    /// The template's revision table (mitcad#5159): its rows and columns,
    /// `null` for none; as it is when left out.
    #[serde(default, deserialize_with = "present")]
    revision_table: Option<Option<RevisionLayout>>,
    /// The template's tables' formats by kind (mitcad#5676), replacing
    /// them (`{}`: none); as they are when left out.
    #[serde(default)]
    table_formats: Option<TableFormats>,
}

/// The `drawing_templates` query.
#[derive(Debug, Default, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TemplatesQuery {
    /// The project's folder, when the design is in one.
    #[serde(default)]
    project: Option<String>,
}

/// A template a command chooses: a built-in one by its id (`iso`, `ansi`,
/// `blank`: mitcad#2325),
/// a template's data (as `drawing_templates` lists it: a user's or a
/// project's), or `""` for the simple title block.
pub(super) fn template_choice(value: &Value) -> Result<Option<SheetTemplate>, ApiError> {
    match value {
        Value::Null => Ok(None),
        Value::String(id) if id.trim().is_empty() => Ok(None),
        Value::String(id) => template::built_in()
            .into_iter()
            .find(|t| t.id == id.trim())
            .map(Some)
            .ok_or_else(|| {
                ApiError(format!(
                    "there is no built-in template {id}: iso, ansi or blank (a user's or a \
                     project's is given as its data, as drawing_templates lists it)"
                ))
            }),
        Value::Object(_) => {
            let t: SheetTemplate = serde_json::from_value(value.clone())
                .map_err(|e| ApiError(format!("invalid template: {e}")))?;
            t.check().map_err(ApiError)?;
            Ok(Some(t.for_sheet()))
        }
        _ => Err(ApiError(
            "a template is a built-in one's id or a template's data".to_owned(),
        )),
    }
}

/// A sheet's title block fields as drawn, each `{"label", "text"}`: a
/// template's (none when it draws no title block, mitcad#2325), or the
/// simple block's.
pub(super) fn title_fields(info: &TitleInfo) -> Vec<Value> {
    match &info.template {
        Some(filled) if !filled.template.show_title_block => Vec::new(),
        Some(filled) => filled
            .template
            .title_block
            .fields
            .iter()
            .zip(&filled.values)
            .map(|(f, v)| json!({"label": f.label, "text": v}))
            .collect(),
        None => {
            let (label, number) = match &info.number {
                Some(n) => ("DRAWING NO.", n.clone()),
                None => ("BODY", info.bodies.join(", ")),
            };
            vec![
                json!({"label": "TITLE", "text": info.title}),
                json!({"label": label, "text": number}),
                json!({"label": "DATE", "text": info.date}),
                json!({"label": "DRAWN BY", "text": info.author.clone().unwrap_or_default()}),
            ]
        }
    }
}

/// The template whose title block the title block editor edits on a
/// sheet (mitcad#1625): the sheet's own copy; for the simple title block,
/// which has no layout, a copy of the ISO template (`custom`, "Custom"),
/// whose frame and block the edit starts from.
pub(super) fn editable_template(sheet: &DrawingSheet) -> SheetTemplate {
    match &sheet.template {
        Some(t) => t.clone(),
        None => {
            let mut t = template::built_in()
                .into_iter()
                .find(|t| t.id == "iso")
                .expect("the built-in ISO template");
            t.id = "custom".to_owned();
            t.name = "Custom".to_owned();
            t.library = None;
            t.size = None;
            t.projection = None;
            t.standard = None;
            t.dimension_color = None;
            t.for_sheet()
        }
    }
}

/// A slug of a name for a template's id: its letters and digits in lower
/// case, other runs as `-`.
fn slug(name: &str) -> String {
    let mut out = String::new();
    for c in name.trim().chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c.to_ascii_lowercase());
        } else if !out.ends_with('-') && !out.is_empty() {
            out.push('-');
        }
    }
    let out = out.trim_end_matches('-').to_owned();
    if out.is_empty() {
        "template".to_owned()
    } else {
        out
    }
}

/// What a sheet's fields are filled in from, and the names in braces of
/// its notes and texts (mitcad#5145).
pub(super) struct TitleContext<'a> {
    drawing: &'a Drawing,
    si: usize,
    title: Option<&'a str>,
    scale: f64,
    units: Units,
}

impl<'a> TitleContext<'a> {
    /// The sheet `si` of `drawing`, its title block's scale
    /// ([`title_scale`]); `title` the design's file title, `units` the
    /// sheet's (in the drawing's standard and decimal separator).
    pub(super) fn new(
        drawing: &'a Drawing,
        si: usize,
        title: Option<&'a str>,
        units: Units,
    ) -> Self {
        Self {
            drawing,
            si,
            title,
            scale: title_scale(&drawing.sheets[si]),
            units,
        }
    }
}

/// The scale a sheet's title block shows: its first base view's, else its
/// first view's, else the one chosen for the sheet (mitcad#8198), else 1:1.
pub(super) fn title_scale(sheet: &DrawingSheet) -> f64 {
    sheet.sheet_scale().unwrap_or(1.0)
}

/// The document's methods of this module used across the api, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
pub(super) trait DrawingTemplatesOps<K: Kernel> {
    /// A sheet's template with its fields filled in from the design, if
    /// the sheet has a template.
    fn filled_template(
        &self,
        drawing: &Drawing,
        si: usize,
        title: Option<&str>,
        scale: f64,
        units: Units,
    ) -> Option<Filled>;

    fn add_drawing_revision(&mut self, c: RevisionCommand) -> Result<Value, ApiError>;

    fn edit_drawing_revision(&mut self, c: RevisionCommand) -> Result<Value, ApiError>;

    fn delete_drawing_revision(&mut self, drawing: &str, revision: &str)
    -> Result<Value, ApiError>;

    /// Writes a sheet's template, under a name of the user's, to the
    /// user's or the project's library; the design does not change.
    fn save_drawing_template(&mut self, c: SaveTemplateCommand) -> Result<Value, ApiError>;

    /// `drawing_templates`: the built-in templates, the user's and the
    /// project's, each with its data and its `choice`; and what could not
    /// be read.
    fn drawing_templates_json(&self, query: &TemplatesQuery) -> Value;

    /// Stores a sheet's title block as edited on the sheet (mitcad#1625):
    /// in its template's copy, or in a copy of the ISO template's frame
    /// for a sheet of the simple title block; with the template's
    /// `show_frame`, `show_title_block` (mitcad#2325) and `zones`
    /// (mitcad#6959) when given, and
    /// its revision table when given (mitcad#5159: added, changed or, as
    /// null, removed). A sheet without a title block is refused unless the
    /// command puts it back.
    fn edit_drawing_title_block(&mut self, c: TitleBlockCommand) -> Result<Value, ApiError>;

    /// A note's or a text's words with their parameter references
    /// (`{param:Name}`) filled in; the parameters it refers to that the
    /// design lacks, each once, go to `missing` (their references stay as
    /// written). Its other names in braces show what a title block field
    /// of its `sheet` shows for them (mitcad#5145): the sheet's and the
    /// drawing's values (`{Checked By}`, `{date}`, `{scale}`, …) and
    /// `component`'s properties (mitcad#5049: `{Mass}`, `{Area}`,
    /// `{Volume}` and the other computed values, `{Set/Key}`,
    /// [`Document::component_property_for_title`]); a text about another
    /// component than the drawing's takes that component's properties
    /// first, and the drawing's component's are not its. A name with an
    /// empty value shows empty, as the field does; one that names nothing
    /// (a mass while a body has no material too) stays as written. The
    /// values filled in with the drawing's decimal separator (mitcad#4118);
    /// the words typed around them as typed.
    fn with_parameters(
        &self,
        text: &str,
        sheet: &TitleContext<'_>,
        component: Option<ComponentUid>,
        missing: &mut Vec<String>,
    ) -> String;

    /// The parameters a sheet's title block refers to that the design
    /// lacks, each once; none when the sheet draws no title block.
    fn missing_title_parameters(&self, sheet: &DrawingSheet) -> Vec<String>;
}

impl<K: Kernel> DrawingTemplatesOps<K> for Document<K> {
    fn filled_template(
        &self,
        drawing: &Drawing,
        si: usize,
        title: Option<&str>,
        scale: f64,
        units: Units,
    ) -> Option<Filled> {
        let sheet = &drawing.sheets[si];
        let own = sheet.template.as_ref()?;
        let context = TitleContext {
            drawing,
            si,
            title,
            scale,
            units,
        };
        // Each name worked out once (a mass measures the bodies).
        let mut known: Vec<(String, String)> = Vec::new();
        let values = own
            .title_block
            .fields
            .iter()
            .map(|field| {
                template::fill(&field.text, &mut |key| {
                    if let Some((_, v)) = known.iter().find(|(k, _)| k == key) {
                        return v.clone();
                    }
                    let v = self.title_value(&context, key);
                    known.push((key.to_owned(), v.clone()));
                    v
                })
            })
            .collect();
        Some(Filled {
            template: own.clone(),
            values,
            revisions: drawing.revisions.clone(),
            projection: sheet.projection,
        })
    }

    fn add_drawing_revision(&mut self, c: RevisionCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        if c.revision.is_some() {
            return Err(ApiError(
                "a new revision has no `revision`: give its `letter`".to_owned(),
            ));
        }
        let letter = match &c.letter {
            Some(l) if !l.trim().is_empty() => l.trim().to_owned(),
            _ => next_revision_letter(&old.revisions),
        };
        if old.revisions.iter().any(|r| r.letter == letter) {
            return Err(ApiError(format!(
                "{} has a revision {letter} already",
                old.name
            )));
        }
        let revision = Revision {
            letter: letter.clone(),
            description: c
                .description
                .as_deref()
                .map(str::trim)
                .unwrap_or_default()
                .to_owned(),
            date: Some(
                c.date
                    .as_deref()
                    .map(str::trim)
                    .filter(|d| !d.is_empty())
                    .map_or_else(today, str::to_owned),
            ),
            author: c
                .author
                .as_deref()
                .map(str::trim)
                .filter(|a| !a.is_empty())
                .map(str::to_owned),
        };
        revision.check().map_err(ApiError)?;
        let mut changed = old.clone();
        changed.revisions.push(revision);
        self.set_drawing(
            old.uid,
            format!("Add revision {letter} to {}", old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "revision": letter}))
    }

    fn edit_drawing_revision(&mut self, c: RevisionCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let which = c
            .revision
            .as_deref()
            .ok_or_else(|| ApiError("give the `revision` to edit, by its letter".to_owned()))?;
        let mut changed = old.clone();
        let i = changed
            .revisions
            .iter()
            .position(|r| r.letter == which.trim())
            .ok_or_else(|| ApiError(format!("{} has no revision {which}", old.name)))?;
        let revision = &mut changed.revisions[i];
        let field = |value: &Option<String>| value.as_deref().map(str::trim).map(str::to_owned);
        if let Some(letter) = field(&c.letter) {
            revision.letter = letter;
        }
        if let Some(description) = field(&c.description) {
            revision.description = description;
        }
        // A date cleared is today's, as for a new revision (mitcad#722:
        // the dialog and the guide say so).
        if let Some(date) = field(&c.date) {
            revision.date = Some(if date.is_empty() { today() } else { date });
        }
        if let Some(author) = field(&c.author) {
            revision.author = (!author.is_empty()).then_some(author);
        }
        let letter = revision.letter.clone();
        self.set_drawing(
            old.uid,
            format!("Edit revision {which} of {}", old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid, "revision": letter}))
    }

    fn delete_drawing_revision(
        &mut self,
        drawing: &str,
        revision: &str,
    ) -> Result<Value, ApiError> {
        let old = self.find_drawing(drawing)?.clone();
        let mut changed = old.clone();
        let before = changed.revisions.len();
        changed.revisions.retain(|r| r.letter != revision.trim());
        if changed.revisions.len() == before {
            return Err(ApiError(format!("{} has no revision {revision}", old.name)));
        }
        self.set_drawing(
            old.uid,
            format!("Delete revision {} of {}", revision.trim(), old.name),
            changed,
        )?;
        Ok(json!({"drawing": old.uid}))
    }

    fn save_drawing_template(&mut self, c: SaveTemplateCommand) -> Result<Value, ApiError> {
        let drawing = self.find_drawing(&c.drawing)?;
        let sheet = drawing
            .sheets
            .get(c.sheet)
            .ok_or_else(|| ApiError(format!("{} has no sheet {}", drawing.name, c.sheet)))?;
        let mut t = sheet.template.clone().ok_or_else(|| {
            ApiError(format!(
                "{} has the simple title block: give it a template first",
                sheet.name
            ))
        })?;
        if c.name.trim().is_empty() {
            return Err(ApiError("a template needs a name".to_owned()));
        }
        t.name = c.name.trim().to_owned();
        t.id =
            c.id.as_deref()
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map_or_else(|| slug(&c.name), str::to_owned);
        t.size = Some(sheet.size);
        t.projection = Some(sheet.projection);
        t.standard = Some(drawing.defaults.standard);
        // Its New Dimension Color too, or none (mitcad#6704).
        t.dimension_color = drawing.defaults.dimension_color;
        t.library = None;
        let project = c.project.as_deref().map(Path::new);
        let path = template::save(&t, c.library.trim(), project).map_err(ApiError)?;
        t.library = Some(c.library.trim().to_owned());
        Ok(json!({
            "path": path.to_string_lossy(),
            "id": t.id,
            "choice": t.choice(),
        }))
    }

    fn drawing_templates_json(&self, query: &TemplatesQuery) -> Value {
        let (templates, problems) = template::list(query.project.as_deref().map(Path::new));
        let list: Vec<Value> = templates
            .iter()
            .map(|t| {
                let mut value = serde_json::to_value(t).unwrap_or(Value::Null);
                value["choice"] = json!(t.choice());
                value
            })
            .collect();
        json!({"templates": list, "problems": problems})
    }

    fn edit_drawing_title_block(&mut self, c: TitleBlockCommand) -> Result<Value, ApiError> {
        let old = self.find_drawing(&c.drawing)?.clone();
        let mut changed = old.clone();
        let sheet = changed
            .sheets
            .get_mut(c.sheet)
            .ok_or_else(|| ApiError(format!("{} has no sheet {}", old.name, c.sheet)))?;
        let mut t = editable_template(sheet);
        // A sheet whose template draws no title block has none to edit,
        // unless the command puts it back (mitcad#2325).
        if !t.show_title_block && c.show_title_block.is_none() {
            return Err(ApiError(format!(
                "{} of {} has no title block: its template {} leaves it out \
                 (show_title_block true puts it back)",
                sheet.name, old.name, t.name
            )));
        }
        t.title_block = c.title_block;
        if let Some(shown) = c.show_frame {
            t.show_frame = shown;
        }
        if let Some(shown) = c.show_title_block {
            t.show_title_block = shown;
        }
        // The zones stand along the frame: none is kept without it
        // (mitcad#6959).
        t.zones = c.zones.unwrap_or(t.zones) && t.show_frame;
        if let Some(table) = c.revision_table {
            t.revision_table = table;
        }
        if let Some(formats) = c.table_formats {
            t.table_formats = formats;
        }
        if let Some(properties) = c.properties {
            let before = t.clone();
            t.properties = properties
                .into_iter()
                .map(|p| TemplateProperty {
                    name: p.name.trim().to_owned(),
                    default_value: p.default_value.trim().to_owned(),
                })
                .collect();
            // A new one has no name filled in by itself; one the template
            // had before the name was is kept (mitcad#8131).
            for p in &t.properties {
                if before.property(&p.name).is_none() {
                    template::property_name_problem(&p.name).map_err(ApiError)?;
                }
            }
        }
        t.check().map_err(ApiError)?;
        let (width, height) = sheet.dimensions();
        t.fits(width, height).map_err(ApiError)?;
        let label = format!("Edit title block of {} of {}", sheet.name, old.name);
        sheet.template = Some(t);
        self.set_drawing(old.uid, label, changed)?;
        Ok(json!({"drawing": old.uid, "sheet": c.sheet}))
    }

    fn with_parameters(
        &self,
        text: &str,
        sheet: &TitleContext<'_>,
        component: Option<ComponentUid>,
        missing: &mut Vec<String>,
    ) -> String {
        let separator = sheet.units.separator;
        fill_names(self, text, separator, missing, |key| {
            self.note_value(sheet, component, key)
        })
    }

    fn missing_title_parameters(&self, sheet: &DrawingSheet) -> Vec<String> {
        let Some(t) = sheet.template.as_ref().filter(|t| t.show_title_block) else {
            return Vec::new();
        };
        let mut missing: Vec<String> = Vec::new();
        for field in &t.title_block.fields {
            for key in template::keys(&field.text) {
                if let Some(name) = parameter_text::referenced(&key)
                    && self.parameters().find(name).is_none()
                    && !missing.iter().any(|m| m == name)
                {
                    missing.push(name.to_owned());
                }
            }
        }
        missing
    }
}

/// `text` with its names in braces filled in: a parameter's value, and what
/// `property` gives for any other name. One of nothing stays as written; the
/// parameters the design has not are added to `missing`.
fn fill_names<K: Kernel>(
    doc: &Document<K>,
    text: &str,
    separator: DecimalSeparator,
    missing: &mut Vec<String>,
    property: impl Fn(&str) -> Option<String>,
) -> String {
    // Each name worked out once (a mass measures the bodies).
    let mut known: Vec<(String, Option<String>)> = Vec::new();
    parameter_text::fill_names(text, &mut |named| match named {
        // As a title block field shows it (mitcad#5434: an area or a
        // volume with the design's decimals, grouped by three when the
        // design says so).
        Named::Parameter(name) => {
            let value = doc.title_parameter_text(name, separator);
            if value.is_none() && !missing.iter().any(|m| m == name) {
                missing.push(name.to_owned());
            }
            value
        }
        Named::Property(key) => {
            if let Some((_, v)) = known.iter().find(|(k, _)| k == key) {
                return v.clone();
            }
            let v = property(key);
            known.push((key.to_owned(), v.clone()));
            v
        }
    })
}

/// A note's text on the model (mitcad#8137), filled in as a drawing's is, with
/// the properties of the `component` it is about. The names of a sheet
/// (`{scale}`) are none here.
pub(super) fn model_note_text<K: Kernel>(
    doc: &Document<K>,
    text: &str,
    component: ComponentUid,
    missing: &mut Vec<String>,
) -> String {
    let separator = DecimalSeparator::default();
    fill_names(doc, text, separator, missing, |key| {
        doc.title_text(Some(component), key, separator)
            .or_else(|| doc.component_property_for_title(component, key, separator))
    })
}

/// The document's methods used only in this module, as an
/// extension trait (mitcad#777): the api can then live in a crate above
/// the model.
trait DrawingTemplatesLocal<K: Kernel> {
    /// The value of one of a title block's names.
    fn title_value(&self, c: &TitleContext<'_>, key: &str) -> String;

    /// What a name in braces of a note or a text on the sheet `c` shows
    /// (mitcad#5145): what a field of its title block shows for it, a text
    /// about another component than the drawing's (`component`) with that
    /// component's properties first and in place of the drawing's
    /// component's; none when the name names nothing.
    fn note_value(
        &self,
        c: &TitleContext<'_>,
        component: Option<ComponentUid>,
        key: &str,
    ) -> Option<String>;

    /// The value of a title block's name other than a parameter's, with
    /// `component`'s properties (none: no component's), and with the
    /// materials and the mass of the bodies the drawing shows when
    /// `shown`; empty when what it names is empty, none when the name
    /// names nothing (a name of the component's while there is none, a
    /// property nothing has, a mass that cannot be told without the
    /// bodies shown).
    fn title_lookup(
        &self,
        c: &TitleContext<'_>,
        component: Option<ComponentUid>,
        shown: bool,
        key: &str,
    ) -> Option<String>;

    /// The component every view shown on a sheet shows (mitcad#8131), each
    /// as [`super::drawing_annotations::view_component`] tells it for the
    /// view's texts: the drawing's component for a view of several
    /// components. None when they show different ones, when that of one
    /// cannot be told (a view that is not drawn, one of a linked design's
    /// own drawing) and on a sheet without views. Hidden views do not count.
    fn sheet_component(&self, drawing: &Drawing, si: usize) -> Option<ComponentUid>;

    /// The materials of the bodies a drawing's component shows, each once.
    fn shown_materials(&self, drawing: &Drawing) -> String;

    /// The mass of the bodies a drawing's component shows, each where an
    /// occurrence places it: their volumes (kept by shape version) times
    /// their materials' densities; empty when none can be measured. Mass
    /// overrides count instead (mitcad#5822): the component's own for all
    /// it holds, else one below it once for its bodies, a body's for the
    /// body. With the drawing's decimal `separator` (mitcad#4118).
    fn shown_mass(&self, drawing: &Drawing, separator: DecimalSeparator) -> String;

    /// A parameter's value as a title block field, a note and a text on
    /// the sheet show it (mitcad#3370, mitcad#5434): an area or a volume
    /// with exactly the design's decimals of physical quantities when it
    /// has them, rounded in the parameter's unit; every other number in
    /// its unit as Edit Parameters shows it (`120 mm`, an angle's degrees
    /// as `°`), a text parameter's text as typed; a number grouped by three
    /// when the design's Thousands separator is on
    /// ([`Document::parameter_shown_text`]). None when the design has no
    /// such parameter. A number with the drawing's decimal `separator`
    /// (mitcad#4118).
    fn title_parameter_text(&self, name: &str, separator: DecimalSeparator) -> Option<String>;
}

impl<K: Kernel> DrawingTemplatesLocal<K> for Document<K> {
    fn title_parameter_text(&self, name: &str, separator: DecimalSeparator) -> Option<String> {
        // As a property's reference fills it in (mitcad#5434): grouped by
        // three when the design's Thousands separator is on.
        self.parameter_shown_text(name, separator)
    }

    fn title_value(&self, c: &TitleContext<'_>, key: &str) -> String {
        // A parameter's value (mitcad#2483), its reference as written
        // when the design has no such parameter; an area or a volume
        // with the design's decimals (mitcad#3370); a number with the
        // drawing's decimal separator (mitcad#4118).
        if let Some(name) = parameter_text::referenced(key) {
            return self
                .title_parameter_text(name, c.units.separator)
                .unwrap_or_else(|| parameter_text::reference(name));
        }
        // A name that names nothing shows empty in a field.
        self.title_lookup(c, Some(c.drawing.component), true, key)
            .unwrap_or_default()
    }

    fn note_value(
        &self,
        c: &TitleContext<'_>,
        component: Option<ComponentUid>,
        key: &str,
    ) -> Option<String> {
        let own = c.drawing.component;
        // A text about another component: its own properties first
        // (mitcad#5049), its empty one empty unless the sheet has a value.
        let mut named = false;
        if let Some(other) = component.filter(|k| *k != own) {
            match self.component_property_for_title(other, key, c.units.separator) {
                Some(v) if !v.trim().is_empty() => return Some(v),
                Some(_) => named = true,
                None => {}
            }
        }
        self.title_lookup(c, component, component == Some(own), key)
            .or_else(|| named.then(String::new))
    }

    fn title_lookup(
        &self,
        c: &TitleContext<'_>,
        component: Option<ComponentUid>,
        shown: bool,
        key: &str,
    ) -> Option<String> {
        let sheet = &c.drawing.sheets[c.si];
        let block = &sheet.title_block;
        // A mass, area or volume with the design's decimals (mitcad#3189);
        // a number with the drawing's decimal separator, a text as typed
        // (mitcad#4118).
        let separator = c.units.separator;
        // The component's property as stored or worked out, empty or not.
        let stored = |key: &str| {
            component
                .and_then(|component| self.component_property_for_title(component, key, separator))
        };
        // One with a value, or the design's summary's in its place
        // (mitcad#1088), as the CNC setup sheet reads it (mitcad#7224).
        let property = |key: &str| self.title_text(component, key, separator);
        // The sheet's value (Sheet…), else the template's own default
        // (mitcad#4505), else the component's property: the first that is
        // not empty, empty when each of them it names is (mitcad#5145),
        // none when none names it.
        let custom = |key: &str| {
            let sheet_value = block
                .properties
                .iter()
                .find(|(k, _)| k.trim().eq_ignore_ascii_case(key))
                .map(|(_, v)| v.clone());
            let default = sheet
                .template
                .as_ref()
                .and_then(|t| t.property(key))
                .map(|p| p.default_value.clone());
            let named = sheet_value.is_some() || default.is_some();
            if let Some(v) = sheet_value
                .into_iter()
                .chain(default)
                .find(|v| !v.trim().is_empty())
            {
                return Some(v);
            }
            match stored(key) {
                Some(v) if !v.trim().is_empty() => Some(v),
                Some(_) => Some(String::new()),
                None if named => Some(String::new()),
                None => None,
            }
        };
        let value = match key {
            // A component's own Title (the root's: the summary's), else
            // its name: the design's summary names the design, not each
            // of its components.
            "title" => block
                .title
                .clone()
                .or_else(|| property("Title"))
                .unwrap_or_else(|| self.drawing_title(c.drawing, c.title)),
            "name" => self.drawing_title(c.drawing, c.title),
            "drawing" => c.drawing.name.clone(),
            "number" => block
                .number
                .clone()
                .or_else(|| property("Part number"))
                .unwrap_or_default(),
            // Only a component's: none for a text whose component cannot
            // be told.
            "part_number" | "description" if component.is_none() => return None,
            "part_number" => property("Part number").unwrap_or_default(),
            "description" => property("Description").unwrap_or_default(),
            "author" => block
                .author
                .clone()
                .or_else(|| property("Author"))
                .unwrap_or_default(),
            "date" => block.date.clone().unwrap_or_else(today),
            // An architectural scale as it was chosen (mitcad#5022).
            "scale" => sheet
                .sheet_scale_notation()
                .filter(|_| {
                    sheet
                        .sheet_scale()
                        .is_some_and(|scale| (scale - c.scale).abs() <= 1e-12 * c.scale)
                })
                .unwrap_or_else(|| separator.write(&scale_text(c.scale))),
            "sheet" => format!("{}/{}", c.si + 1, c.drawing.sheets.len()),
            "sheet_number" => (c.si + 1).to_string(),
            "sheets" => c.drawing.sheets.len().to_string(),
            "size" => sheet.size.name().replace('_', " "),
            "units" => c.units.symbol.to_owned(),
            "projection" => match sheet.projection {
                Projection::ThirdAngle => "THIRD ANGLE".to_owned(),
                Projection::FirstAngle => "FIRST ANGLE".to_owned(),
            },
            "revision" => c
                .drawing
                .revisions
                .last()
                .map_or_else(|| "-".to_owned(), |r| r.letter.clone()),
            // The release of the version history the design shown is
            // (mitcad#3548), apart from the drawing's own revision; empty
            // for a design that is no release's content.
            "release" => self.version_release().unwrap_or_default().to_owned(),
            // The component's property, else the materials of the bodies
            // the drawing shows (not a text's about another component).
            "material" => match property("Material") {
                Some(v) => v,
                None if shown => self.shown_materials(c.drawing),
                None => return stored("Material").map(|_| String::new()),
            },
            // A stored `Mass` as a stored `Material` (mitcad#722), else
            // worked out from the bodies shown (not for a text about
            // another component); a number either way with the design's
            // decimals, a stored text as written (mitcad#3189).
            "mass" => match component
                .and_then(|component| {
                    self.component_stored_property_for_title(component, "Mass", separator)
                })
                .filter(|v| !v.trim().is_empty())
            {
                Some(v) => v,
                None if shown => self.shown_mass(c.drawing, separator),
                None => return None,
            },
            // The component the sheet's views show (mitcad#8131), empty when
            // they show several or none; a property so named, which designs
            // and templates could have before, goes first.
            "part_name" | "sheet_part_number" => match custom(key) {
                Some(v) => v,
                None => match self.sheet_component(c.drawing, c.si) {
                    None => String::new(),
                    Some(shown) if key == "sheet_part_number" => self
                        .title_text(Some(shown), "Part number", separator)
                        .unwrap_or_default(),
                    Some(shown) if shown == c.drawing.component => {
                        self.drawing_title(c.drawing, c.title)
                    }
                    Some(shown) => self.assembly().name(shown),
                },
            },
            other => return custom(other),
        };
        Some(value)
    }

    fn sheet_component(&self, drawing: &Drawing, si: usize) -> Option<ComponentUid> {
        let sheet = &drawing.sheets[si];
        if sheet.linked.iter().any(|v| !v.hidden) {
            return None;
        }
        let mut common: Option<ComponentUid> = None;
        // Each subject once: a base view's derived views show the same.
        let mut told: Vec<Subject> = Vec::new();
        for view in sheet.views.iter().filter(|v| !v.hidden) {
            let subject = sheet.subject(view.id);
            if told.contains(&subject) {
                continue;
            }
            let (shown, _) = self.subject_shown(drawing.component, &subject).ok()?;
            let component = super::drawing_annotations::view_component(
                self,
                drawing,
                sheet,
                view.id,
                Some(&shown),
            )?;
            if common.is_some_and(|c| c != component) {
                return None;
            }
            common = Some(component);
            told.push(subject);
        }
        common
    }

    fn shown_materials(&self, drawing: &Drawing) -> String {
        // What its views show (mitcad#1293), not what the 3D view shows.
        let shown = self.drawing_shown(drawing);
        let mut names: Vec<String> = Vec::new();
        // As the parts list, without a wing that is only its structure's
        // reference (mitcad#7196).
        for s in shown.iter().filter(|s| !self.is_reference_body(s.body)) {
            // A body without a material names none (mitcad#1817), never steel.
            let (material, source) = self.body_material_under(s.body, drawing.component, &s.path);
            if source == mitcad_model::MaterialSource::Default {
                continue;
            }
            let name = material.name.clone();
            if !names.contains(&name) {
                names.push(name);
            }
        }
        names.join(", ")
    }

    fn shown_mass(&self, drawing: &Drawing, separator: DecimalSeparator) -> String {
        // The drawn component's own mass override stands for all it holds
        // (mitcad#5822).
        if !drawing.component.is_root()
            && let Some(manual) = self.mass_in_effect(&MassTarget::Component(drawing.component))
        {
            return self.mass_text(manual.mass, separator);
        }
        let shown = self.drawing_shown(drawing);
        let mut kg = 0.0;
        let mut measured = 0;
        // The overridden placements counted (mitcad#5822): a component's or
        // an occurrence's override once for the bodies it covers.
        let mut overridden = std::collections::BTreeSet::new();
        // (Not a wing that is only its structure's reference, mitcad#7196.)
        for s in shown.iter().filter(|s| !self.is_reference_body(s.body)) {
            if let Some(manual) =
                self.applied_mass_override_under(s.body, drawing.component, &s.path)
            {
                let first = manual
                    .group(&s.path)
                    .is_none_or(|group| overridden.insert(group));
                if first {
                    kg += manual.value.mass;
                }
                measured += 1;
                continue;
            }
            let mut fp = Fingerprint::new("drawing-body-volume-v1");
            fp.str(&s.body.to_string())
                .u128(self.body_version(s.body).unwrap_or(0));
            let key = fp.finish();
            let volume = match self.drawing_cache().volume(key) {
                Some(volume) => volume,
                None => {
                    let Some(shape) = self.body_shape(s.body) else {
                        continue;
                    };
                    let Ok(mass) = self.kernel().mass_properties(shape) else {
                        continue;
                    };
                    self.drawing_cache().keep_volume(key, mass.volume);
                    mass.volume
                }
            };
            // A body without a material has no mass, and so has the
            // drawing (mitcad#1817): never a default's.
            let (material, source) = self.body_material_under(s.body, drawing.component, &s.path);
            if source == mitcad_model::MaterialSource::Default {
                return String::new();
            }
            kg += volume * material.density * 1e-6;
            measured += 1;
        }
        if measured == 0 {
            String::new()
        } else {
            self.mass_text(kg, separator)
        }
    }
}

/// `import_drawing_template` (mitcad#3855, Import Template…): a template
/// made from a DWG or DXF drawing of one, or from a template file holding
/// such a drawing; checked only (`save` false) or saved to the user's or
/// the project's library under an id no template of that library has.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ImportTemplateCommand {
    /// The file read.
    path: String,
    /// Its name; the file's name without its extension when left out.
    #[serde(default)]
    name: Option<String>,
    /// `user` or `project`; needed to save.
    #[serde(default)]
    library: Option<String>,
    /// The project's folder, when the design is in one.
    #[serde(default)]
    project: Option<String>,
    /// False: the template and its notes only, nothing written.
    #[serde(default = "yes")]
    save: bool,
}

fn yes() -> bool {
    true
}

/// An id from `name` that no template file of `folder` has: its slug, else
/// the slug with `-2`, `-3`, … (an import never replaces a template).
fn free_id(name: &str, folder: Option<&Path>) -> String {
    let base = slug(name);
    let taken = |id: &str| {
        folder.is_some_and(|f| f.join(format!("{id}.json")).exists())
            || template::built_in().iter().any(|t| t.id == id)
    };
    if !taken(&base) {
        return base;
    }
    (2..)
        .map(|n| format!("{base}-{n}"))
        .find(|id| !taken(id))
        .unwrap_or(base)
}

/// `import_drawing_template`: `{template, notes, properties, id}` and,
/// when saved, `path` and `choice`. Nothing is written when the file is
/// refused, so the library's templates stay as they are.
pub(super) fn import_drawing_template(c: ImportTemplateCommand) -> Result<Value, ApiError> {
    use mitcad_model_drawing::template_import::{self, MAX_IMPORT};
    let path = Path::new(&c.path);
    let size = std::fs::metadata(path)
        .map_err(|_| ApiError("The template file could not be opened.".to_owned()))?
        .len();
    if size > MAX_IMPORT {
        return Err(ApiError(
            "This file is too large to be a drawing template.".to_owned(),
        ));
    }
    let bytes = std::fs::read(path)
        .map_err(|_| ApiError("The template file could not be read.".to_owned()))?;
    let name = c
        .name
        .as_deref()
        .map(str::trim)
        .filter(|n| !n.is_empty())
        .map(str::to_owned)
        .or_else(|| {
            path.file_stem()
                .map(|s| s.to_string_lossy().trim().to_owned())
        })
        .filter(|n| !n.is_empty())
        .ok_or_else(|| ApiError("a template needs a name".to_owned()))?;
    let project = c.project.as_deref().map(Path::new);
    let library = c.library.as_deref().map(str::trim);
    let folder = match library {
        Some(library) => Some(template::library_folder(library, project).map_err(ApiError)?),
        None if c.save => {
            return Err(ApiError(
                "a template is saved to the 'user' or the 'project' library".to_owned(),
            ));
        }
        None => None,
    };
    let id = free_id(&name, folder.as_deref());
    let imported = template_import::import(&bytes, &name, &id).map_err(ApiError)?;
    let mut t = imported.template;
    let mut out = json!({
        "id": t.id,
        "notes": imported.notes,
        "properties": imported.properties,
    });
    if c.save
        && let Some(library) = library
    {
        let written = template::save(&t, library, project).map_err(ApiError)?;
        t.library = Some(library.to_owned());
        out["path"] = json!(written.to_string_lossy());
        out["choice"] = json!(t.choice());
    }
    let mut value = serde_json::to_value(&t).unwrap_or(Value::Null);
    if t.library.is_some() {
        value["choice"] = json!(t.choice());
    }
    out["template"] = value;
    Ok(out)
}
