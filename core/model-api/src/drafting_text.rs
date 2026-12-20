// SPDX-License-Identifier: MIT
//! Text styles of a drawing's 2D drafting (mitcad#4744; `reference/drafting.md`
//! "Texts, multileaders, tables and text styles"): a new text style, a
//! style's edit (font, fixed height, width factor, oblique angle,
//! mirroring, current), one undo step each; the query
//! `drafting_text_styles`. The texts, leaders, multileaders and tables
//! themselves are drawn and edited by the command line's commands
//! (`drafting_command_line`: Text, Multiline Text, Leader, Multileader,
//! Table, Text Style, Edit Text).
//!
//! Styles are named by name (without case) or handle. A command touches
//! only the style table: nothing here walks a space.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::Drafting;
use mitcad_model::drafting::text::{FontKind, TextStyleEdit, free_text_style_name};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingTextCommand {
        "drafting_add_text_style" => AddTextStyle {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// Its name; left out, the next free `StyleN`.
            #[serde(default)]
            name: Option<String>,
            /// Make it the current text style.
            #[serde(default)]
            current: bool,
        },
        "drafting_edit_text_style" => EditTextStyle {
            drawing: String,
            /// The style, by name or handle.
            style: String,
            #[serde(default)]
            name: Option<String>,
            /// A font file or family; empty for the sheets' font.
            #[serde(default)]
            font: Option<String>,
            /// A shape file's big font (mitcad#4903 draws it).
            #[serde(default)]
            big_font: Option<String>,
            /// Its fixed height in the drawing's unit; 0 lets each text
            /// give its own.
            #[serde(default)]
            height: Option<f64>,
            #[serde(default)]
            width_factor: Option<f64>,
            /// Radians, at most 85° either way.
            #[serde(default)]
            oblique: Option<f64>,
            #[serde(default)]
            backwards: Option<bool>,
            #[serde(default)]
            upside_down: Option<bool>,
            /// Make it the current text style.
            #[serde(default)]
            current: bool,
        },
    }
}

/// The `drafting_text_styles` query: a drawing's text styles.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingTextStylesQuery {
    drawing: String,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

/// Changes a drawing's drafting as one undo step: `edit` on a copy, its
/// result with `drawing` added.
fn change<K: Kernel>(
    doc: &mut Document<K>,
    text: &str,
    label: impl FnOnce(&Drawing) -> String,
    edit: impl FnOnce(&mut Drawing) -> Result<Value, ApiError>,
) -> Result<Value, ApiError> {
    let old = doc.find_drawing(text)?;
    let uid = old.uid;
    let label = label(old);
    let mut changed = old.clone();
    let mut result = edit(&mut changed)?;
    doc.set_drawing(uid, label, changed)?;
    if let Value::Object(fields) = &mut result {
        fields.insert("drawing".to_owned(), json!(uid));
    }
    Ok(result)
}

/// A style's own name for an undo label (the text given when the drawing
/// has no such style: the edit is refused then).
fn style_name(drawing: &Drawing, text: &str) -> String {
    drawing
        .drafting
        .get()
        .and_then(|d| {
            d.tables
                .text_style_named(text)
                .and_then(|h| d.tables.text_styles.get(h))
        })
        .map_or_else(|| text.to_owned(), |s| s.name.clone())
}

/// Runs a command of the family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingTextCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingTextCommand::AddTextStyle {
            drawing,
            name,
            current,
        } => {
            let label_name = name.clone();
            change(
                doc,
                &drawing,
                |d| match &label_name {
                    Some(name) => format!("Add text style {name} to {}", d.name),
                    None => format!("Add a text style to {}", d.name),
                },
                |d| {
                    let drafting = d.drafting_for_commands().map_err(ApiError)?;
                    let name = name.unwrap_or_else(|| free_text_style_name(&drafting.tables));
                    let mut seed = drafting.seed;
                    let handle = drafting
                        .tables_mut()
                        .add_text_style(&mut seed, &name)
                        .map_err(ApiError)?;
                    drafting.seed = seed;
                    if current {
                        drafting
                            .tables_mut()
                            .set_current_text_style(handle)
                            .map_err(ApiError)?;
                    }
                    Ok(json!({"style": handle.to_string(), "name": name}))
                },
            )
        }
        DraftingTextCommand::EditTextStyle {
            drawing,
            style,
            name,
            font,
            big_font,
            height,
            width_factor,
            oblique,
            backwards,
            upside_down,
            current,
        } => change(
            doc,
            &drawing,
            |d| format!("Edit text style {} of {}", style_name(d, &style), d.name),
            |d| {
                let drafting = d.drafting_for_commands().map_err(ApiError)?;
                let handle = drafting
                    .tables
                    .text_style_named(&style)
                    .ok_or_else(|| err(format!("the drawing has no text style {style}")))?;
                let edit = TextStyleEdit {
                    name,
                    font,
                    big_font,
                    height,
                    width_factor,
                    oblique,
                    backwards,
                    upside_down,
                    current,
                };
                // Its texts' boxes follow its font and look (mitcad#5015).
                drafting.edit_text_style(handle, &edit).map_err(ApiError)?;
                Ok(json!({"style": handle.to_string()}))
            },
        ),
    }
}

/// What a style's font is, as the list says it.
fn kind_name(kind: FontKind) -> &'static str {
    match kind {
        FontKind::Sheet => "sheet",
        FontKind::TrueType => "true_type",
        FontKind::Shx => "shape",
        FontKind::Named => "named",
    }
}

/// Runs `drafting_text_styles`: every text style with its font, height,
/// width factor, oblique angle and mirroring, and the current one.
pub(crate) fn text_styles<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingTextStylesQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    // A drawing without drafting yet shows a new one's tables.
    let fresh;
    let drafting = match drawing.drafting.get() {
        Some(d) => d,
        None => {
            fresh = Drafting::new();
            &fresh
        }
    };
    let tables = &drafting.tables;
    let mut styles: Vec<_> = tables.text_styles.iter().collect();
    styles.sort_by_key(|s| {
        (
            !s.name.eq_ignore_ascii_case("Standard"),
            s.name.to_lowercase(),
        )
    });
    let styles: Vec<Value> = styles
        .into_iter()
        .map(|s| {
            let style = tables.text_style_for(s.handle);
            json!({
                "handle": s.handle.to_string(),
                "name": s.name,
                "font": s.font,
                "font_kind": kind_name(style.kind),
                "big_font": s.big_font,
                "height": style.height,
                "width_factor": style.look.width_factor,
                "oblique": style.look.oblique,
                "backwards": s.flags & 2 != 0,
                "upside_down": s.flags & 4 != 0,
            })
        })
        .collect();
    let current = tables
        .text_styles
        .get(tables.current_text_style)
        .map(|s| s.name.clone());
    Ok(json!({
        "drawing": drawing.uid,
        "styles": styles,
        "current": current,
    }))
}
