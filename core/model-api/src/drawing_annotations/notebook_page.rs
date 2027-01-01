// SPDX-License-Identifier: MIT
//! A page of the Notebook, or one section of it, on a sheet (mitcad#8137;
//! reference/drawing-annotations.md, "Pages of the Notebook on drawings"):
//! the type `notebook_page` of `add_drawing_annotation` and
//! `edit_drawing_annotation`, and how a sheet draws it. The note keeps which
//! page it shows and its frame; the words are read from the page on every
//! draw (`crate::notebook::drawn_page`).

use serde::Deserialize;
use serde_json::{Value, json};

use super::{
    AddAnnotationCommand, Annotated, EditAnnotationCommand, add_annotation_notice, bounds_json,
    color_rows, present,
};
use crate::ApiError;
use crate::notebook::{drawn_page, no_section};
use mitcad_model::Document;
use mitcad_model::drawing::notebook_page_def::{PAGE_FRAME, PlacedPage};
use mitcad_model::kernel::Kernel;
use mitcad_model::notebook;
use mitcad_model_drawing::annotate::{self, SheetNote};
use mitcad_model_drawing::def::{Drawing, DrawingDefaults};
use mitcad_model_drawing::notebook_page::PageContent;
use mitcad_model_drawing::{DecimalSeparator, P2};

/// The annotation type.
pub(super) const KIND: &str = "notebook_page";

/// `notebook_page` of `add_drawing_annotation`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PageIn {
    /// The page's id, `N3`.
    page: String,
    /// The heading whose section is shown; the whole page when left out.
    #[serde(default)]
    section: Option<String>,
    /// The frame's width and height, mm on the sheet.
    #[serde(default)]
    size: Option<P2>,
}

/// `notebook_page` of `edit_drawing_annotation`: what is given changes.
/// Another page is shown whole unless its section is given too.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct PageEdit {
    #[serde(default)]
    page: Option<String>,
    /// `null`: the whole page.
    #[serde(default, deserialize_with = "present")]
    section: Option<Option<String>>,
    #[serde(default)]
    size: Option<P2>,
}

/// The number and the name of the page `id`, which has the heading `section`
/// once.
fn found<K: Kernel>(
    doc: &Document<K>,
    id: &str,
    section: Option<&str>,
) -> Result<(u32, String), ApiError> {
    let page = doc.page(id)?;
    if let Some(heading) = section {
        notebook::section(&page.text, heading).map_err(|why| ApiError(no_section(why, heading)))?;
    }
    Ok((page.id, page.name.clone()))
}

/// Puts a page on a sheet: one undo step.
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
        || c.text.is_some()
        || c.letter.is_some()
        || c.frame.is_some()
        || c.finish.is_some()
        || c.weld.is_some()
        || c.table.is_some()
        || c.custom_table.is_some();
    let given = c.notebook_page.as_ref().filter(|_| !refused);
    let (Some(given), Some(at)) = (given, c.at) else {
        return Err(ApiError(
            "a page is on the sheet: give its `sheet`, `at` (its frame's upper left corner) and \
             `notebook_page` with the page's id, no view, picks, points, pen or text"
                .to_owned(),
        ));
    };
    if c.sheet >= old.sheets.len() {
        return Err(ApiError(format!("{} has no sheet {}", old.name, c.sheet)));
    }
    let section = given.section.as_deref().map(str::trim);
    let (page, name) = found(doc, &given.page, section)?;
    let mut note = SheetNote::text(id, "", at);
    note.height = c.height;
    note.style = c.style.unwrap_or_default();
    note.color = c.color.flatten();
    note.notebook_page = Some(PlacedPage {
        page,
        section: section.map(str::to_owned),
        size: given.size.unwrap_or(PAGE_FRAME),
    });
    note.check().map_err(ApiError)?;
    let mut changed = old.clone();
    changed.sheets[c.sheet].notes.push(note);
    doc.set_drawing(old.uid, format!("Add page {name} to {}", old.name), changed)?;
    Ok(json!({"drawing": old.uid, "annotation": id, "annotations": [id]}))
}

/// Why an edit of annotation `id` gives a page's fields to what shows none,
/// or a text of its own to a page, if it does.
pub(super) fn refused(old: &Drawing, c: &EditAnnotationCommand) -> Option<&'static str> {
    let shows = old
        .sheets
        .iter()
        .flat_map(|s| &s.notes)
        .any(|n| n.id == c.annotation && n.notebook_page.is_some());
    if !shows {
        return c
            .notebook_page
            .is_some()
            .then_some("only a page on a sheet takes another page, section or frame");
    }
    (c.text.is_some() || c.finish.is_some() || c.custom_table_edit.is_some()).then_some(
        "a page on a sheet shows the page as it is: edit the page itself to change its words",
    )
}

/// The page, the section or the frame of a note changed.
pub(super) fn edit<K: Kernel>(
    doc: &Document<K>,
    note: &mut SheetNote,
    edit: &PageEdit,
) -> Result<(), ApiError> {
    let Some(placed) = &mut note.notebook_page else {
        return Ok(());
    };
    if edit.page.is_some() || edit.section.is_some() {
        let section = edit
            .section
            .clone()
            .unwrap_or_else(|| placed.section.clone().filter(|_| edit.page.is_none()))
            .map(|s| s.trim().to_owned());
        let id = edit
            .page
            .clone()
            .unwrap_or_else(|| format!("N{}", placed.page));
        placed.page = found(doc, &id, section.as_deref())?.0;
        placed.section = section;
    }
    if let Some(size) = edit.size {
        placed.size = size;
    }
    Ok(())
}

/// What a page on a sheet is called in an undo step.
pub(super) fn name<K: Kernel>(doc: &Document<K>, placed: &PlacedPage) -> String {
    doc.notebook()
        .pages
        .iter()
        .find(|p| p.id == placed.page)
        .map(|p| p.name.clone())
        .unwrap_or_default()
}

/// Draws a page on its sheet: its group, its entry and its warnings. Its
/// entry's `pieces` and `files` are what it shows, for what an assistant may
/// be given (`mitcad_mcp::agent_content`).
pub(super) fn draw<K: Kernel>(
    doc: &Document<K>,
    note: &SheetNote,
    placed: &PlacedPage,
    defaults: &DrawingDefaults,
    separator: DecimalSeparator,
    out: &mut Annotated,
) {
    let mut entry = serde_json::to_value(note).unwrap_or(Value::Null);
    entry["view"] = Value::Null;
    entry["broken"] = json!(false);
    color_rows(&mut entry, None);
    entry["type"] = json!(KIND);
    let mut shown = json!({
        "page": format!("N{}", placed.page),
        "section": placed.section,
        "size": placed.size,
    });
    // Each in full for its entry, and without the page's words for the
    // sheet's warnings.
    let mut messages: Vec<(String, &str)> = Vec::new();
    let page_name = name(doc, placed);
    let mut label = page_name.clone();
    let content = match drawn_page(doc, placed, separator) {
        Ok(page) => {
            label = match &placed.section {
                Some(section) => format!("{}: {section}", page.name),
                None => page.name.clone(),
            };
            shown["name"] = json!(page.name);
            shown["headings"] = json!(page.headings);
            shown["pieces"] = page.pieces;
            shown["files"] = page.files;
            if !page.gone.is_empty() {
                let why = "it shows values or pictures that are not in the design, or whose name \
                           fits more than one";
                messages.push((format!("{why}: {}", page.gone.join(", ")), why));
            }
            page.content
        }
        Err(why) => {
            messages.push((why, "what it shows is not in the Notebook"));
            PageContent::default()
        }
    };
    let Some((laid, overflows)) = annotate::lay_out_page(note, &content, defaults.text(None))
    else {
        return;
    };
    if overflows {
        entry["overflows"] = json!(true);
        let why = "it does not fit its frame: make the frame larger or the text smaller";
        messages.push((why.to_owned(), why));
    }
    entry["label"] = json!(label);
    entry["notebook_page"] = shown;
    entry["box"] = bounds_json(&laid.bounds);
    if !messages.is_empty() {
        let all: Vec<&str> = messages.iter().map(|(full, _)| full.as_str()).collect();
        entry["warning"] = json!(all.join("; "));
    }
    for (full, short) in &messages {
        add_annotation_notice(&mut entry, &note.id, full);
        out.warnings.push(format!("page {page_name}: {short}"));
    }
    out.groups.push(laid.group);
    out.entries.push(entry);
}
