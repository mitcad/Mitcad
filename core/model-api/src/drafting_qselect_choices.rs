// SPDX-License-Identifier: MIT
//! Quick Select's dialog (mitcad#5453; `reference/drafting.md`, "2D drafting:
//! the Quick Select dialog's choices"): the query
//! `drafting_quick_select_choices` gives what the dialog offers for its
//! choices so far, as the command line's Quick Select offers them as
//! options (`mitcad_drafting::command::select_cmds`): how many entities
//! are selected (Current Selection is offered with a selection), the object
//! types of the space or the selection, the type's properties, the
//! operators that compare the property chosen, and the values the
//! property has a set of (`mitcad_drafting::quick_select::choices`). The
//! dialog selects through `drafting_select` with `how` `filter`, as the
//! command line does.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::drafting_line;
use mitcad_model::Document;
use mitcad_model::drafting::Handle;
use mitcad_model::drafting::quick_select::choices::values;
use mitcad_model::drafting::quick_select::{
    Scope, operators, properties, type_name, types_present,
};
use mitcad_model::kernel::Kernel;

/// The `drafting_quick_select_choices` query.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct QuickSelectChoicesQuery {
    /// The drawing, by id (`D1`) or name.
    drawing: String,
    /// A sheet (from 0): its paper space; else the model space.
    #[serde(default)]
    sheet: Option<usize>,
    /// What Quick Select applies to: the space or the selection.
    #[serde(default)]
    scope: Scope,
    /// The object type chosen (a DXF type); left out or `multiple`, every
    /// type.
    #[serde(default, rename = "type")]
    kind: Option<String>,
    /// The property chosen; left out (or one the type has not), the first
    /// of the type's.
    #[serde(default)]
    property: Option<String>,
}

/// Runs the query: `selected` (how many are selected in the space),
/// `types` (`type`, `name`), `type` (the type chosen, null for every
/// type), `properties` (`id`, `label`), `property` (the one chosen),
/// `operators` (`id`, `label`) and `values` (texts; empty where the value
/// is typed).
pub(crate) fn choices<K: Kernel>(
    doc: &Document<K>,
    query: &QuickSelectChoicesQuery,
) -> Result<Value, ApiError> {
    let drawing = doc.find_drawing(&query.drawing)?;
    let uid = drawing.uid;
    let mut out =
        drafting_line::with_selection(doc, drawing, query.sheet, |line, drafting, space| {
            let selected: Vec<Handle> = line.line.selection().handles().to_vec();
            let within = (query.scope == Scope::Selection).then_some(selected.as_slice());
            let kind = query
                .kind
                .as_deref()
                .map(str::trim)
                .filter(|k| !k.is_empty() && !k.eq_ignore_ascii_case("multiple"))
                .map(str::to_uppercase);
            let types: Vec<Value> = types_present(drafting, space, within)
                .iter()
                .map(|t| json!({"type": t, "name": type_name(t)}))
                .collect();
            let offered = properties(drafting, space, kind.as_deref());
            let asked = query
                .property
                .as_deref()
                .map(|p| p.trim().to_lowercase())
                .filter(|p| offered.iter().any(|(id, _)| id == p));
            let property = asked
                .or_else(|| offered.first().map(|(id, _)| id.clone()))
                .unwrap_or_default();
            let compared: Vec<Value> = operators(drafting, space, kind.as_deref(), &property)
                .into_iter()
                .map(|o| json!({"id": o.id(), "label": o.label()}))
                .collect();
            json!({
                "selected": selected.len(),
                "scope": query.scope,
                "types": types,
                "type": kind,
                "properties": offered
                    .iter()
                    .map(|(id, label)| json!({"id": id, "label": label}))
                    .collect::<Vec<_>>(),
                "property": property,
                "operators": compared,
                "values": values(drafting, space, kind.as_deref(), &property, within),
            })
        })?;
    out["drawing"] = json!(uid.to_string());
    Ok(out)
}
