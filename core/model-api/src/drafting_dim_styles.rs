// SPDX-License-Identifier: MIT
//! Dimension styles of a drawing's 2D drafting (mitcad#5031; `reference/drafting.md`
//! "2D drafting: a dimension style's own variables"): the command
//! `drafting_edit_dim_style` sets variables of a named style by their DXF
//! names, one undo step; the query `drafting_dim_styles` lists the styles
//! with the variables their dimensions are drawn with. The work is the
//! drafting crate's (`mitcad_drafting::dimension::style_edit`): the
//! style's dimensions are drawn again with the new values, those with an
//! override of a variable keep their own.

use serde::Deserialize;
use serde_json::{Map, Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::drafting::dimension::style::{DimVars, VARIABLES, variable_code, variable_value};
use mitcad_model::drafting::dimension::style_edit::{set_variable, shown_value, style_named};
use mitcad_model::drafting::tables::DxfValue;
use mitcad_model::drafting::{Drafting, Handle};
use mitcad_model::kernel::Kernel;
use mitcad_model_drawing::def::Drawing;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DraftingDimStyleCommand {
        "drafting_edit_dim_style" => EditDimStyle {
            /// The drawing, by id (`D1`) or name.
            drawing: String,
            /// The style, by name or handle; left out, the current one.
            #[serde(default)]
            style: Option<String>,
            /// The variables by their DXF names (`DIMTXT`) with their
            /// values: numbers, the DIMPOST text, the DIMDSEP character.
            set: Map<String, Value>,
        },
    }
}

/// The `drafting_dim_styles` query: a drawing's dimension styles.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DraftingDimStylesQuery {
    drawing: String,
}

fn err(text: impl Into<String>) -> ApiError {
    ApiError(text.into())
}

/// A value given in JSON as the command line would take it typed.
fn typed(value: &Value) -> Option<String> {
    match value {
        Value::Number(n) => Some(n.to_string()),
        Value::String(s) => Some(s.clone()),
        Value::Bool(b) => Some(if *b { "1" } else { "0" }.to_owned()),
        _ => None,
    }
}

/// A style's own name for an undo label (the text given when the drawing
/// has no such style: the edit is refused then).
fn style_label(drawing: &Drawing, text: Option<&str>) -> String {
    let Some(d) = drawing.drafting.get() else {
        return text.unwrap_or("Standard").to_owned();
    };
    let handle = match text {
        Some(t) => style_named(d, t),
        None => Some(d.tables.current_dim_style),
    };
    handle
        .and_then(|h| d.tables.dim_styles.get(h))
        .map_or_else(|| text.unwrap_or_default().to_owned(), |s| s.name.clone())
}

/// A style's variables as its dimensions are drawn with them, by DXF name.
fn variables_json(vars: &DimVars) -> Value {
    let mut out = Map::new();
    for (name, code) in VARIABLES {
        if let Some(v) = shown_value(vars, *code) {
            let v = match v {
                DxfValue::Int(i) => json!(i),
                DxfValue::Real(r) => json!(r),
                DxfValue::Text(t) => json!(t),
            };
            out.insert((*name).to_owned(), v);
        }
    }
    Value::Object(out)
}

/// The variables of a style of a drawing, in its unit.
fn style_vars(drafting: &Drafting, handle: Handle) -> Option<DimVars> {
    let style = drafting.tables.dim_styles.get(handle)?;
    let mut vars = DimVars::of_style(style);
    vars.units = *drafting.units();
    Some(vars)
}

/// Runs a command of the family as one undo step.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DraftingDimStyleCommand,
) -> Result<Value, ApiError> {
    match command {
        DraftingDimStyleCommand::EditDimStyle {
            drawing,
            style,
            set,
        } => {
            let old = doc.find_drawing(&drawing)?;
            let uid = old.uid;
            let label = format!(
                "Edit dimension style {} of {}",
                style_label(old, style.as_deref()),
                old.name
            );
            if set.is_empty() {
                return Err(err("drafting_edit_dim_style changes nothing: give set"));
            }
            // Every variable and value checked before anything changes.
            let mut values = Vec::with_capacity(set.len());
            for (name, value) in &set {
                let code = variable_code(name).ok_or_else(|| {
                    err(format!(
                        "{name} is no dimension variable MitCad draws with (DIMTXT, DIMDEC, …)"
                    ))
                })?;
                let text =
                    typed(value).ok_or_else(|| err(format!("{name} takes a number or a text")))?;
                let value = variable_value(code, &text).map_err(err)?;
                values.push((code, value));
            }
            let mut changed = old.clone();
            let drafting = changed.drafting_for_commands().map_err(ApiError)?;
            let handle = match &style {
                Some(text) => style_named(drafting, text)
                    .ok_or_else(|| err(format!("the drawing has no dimension style {text}")))?,
                None => drafting.tables.current_dim_style,
            };
            let mut redrawn = 0;
            for (code, value) in &values {
                redrawn += set_variable(drafting, handle, *code, value).map_err(err)?;
            }
            let name = drafting
                .tables
                .dim_styles
                .get(handle)
                .map(|s| s.name.clone())
                .unwrap_or_default();
            let variables = style_vars(drafting, handle)
                .map(|v| variables_json(&v))
                .unwrap_or(Value::Null);
            doc.set_drawing(uid, label, changed)?;
            Ok(json!({
                "drawing": uid,
                "style": handle.to_string(),
                "name": name,
                "variables": variables,
                "redrawn": redrawn,
            }))
        }
    }
}

/// Runs `drafting_dim_styles`: every dimension style (`Standard` first,
/// then by name) with its variables, and the current one.
pub(crate) fn dim_styles<K: Kernel>(
    doc: &Document<K>,
    query: &DraftingDimStylesQuery,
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
    let mut styles: Vec<_> = tables.dim_styles.iter().collect();
    styles.sort_by_key(|s| {
        (
            !s.name.eq_ignore_ascii_case("Standard"),
            s.name.to_lowercase(),
        )
    });
    let styles: Vec<Value> = styles
        .into_iter()
        .map(|s| {
            let variables = style_vars(drafting, s.handle)
                .map(|v| variables_json(&v))
                .unwrap_or(Value::Null);
            json!({
                "handle": s.handle.to_string(),
                "name": s.name,
                "variables": variables,
            })
        })
        .collect();
    let current = tables
        .dim_styles
        .get(tables.current_dim_style)
        .map(|s| s.name.clone());
    Ok(json!({
        "drawing": drawing.uid,
        "styles": styles,
        "current": current,
    }))
}
