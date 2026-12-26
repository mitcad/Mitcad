// SPDX-License-Identifier: MIT
//! Discard History (mitcad#3720, see `reference/core.md`, "Discard History"):
//! the command `discard_history`, run by `Document::discard_history`, and
//! the query of the same name, by `Document::discard_history_plan`.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::components::ComponentsCrateOps;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model_commands::{DiscardHistoryOptions, DiscardHistoryPlan};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum DiscardHistoryCommand {
        "discard_history" => Discard {
            /// The component by uid (`C3`) or name; left out or empty: the
            /// root (the design).
            #[serde(default)]
            component: String,
            /// The bodies of the occurrences inside it become its own.
            #[serde(default)]
            flatten: bool,
            /// With `flatten`: each placed component's bodies as one
            /// compound body.
            #[serde(default)]
            one_body_per_component: bool,
        },
    }
}

/// The `discard_history` query: what the command would remove, keep and
/// leave alone.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct DiscardHistoryQuery {
    #[serde(default)]
    component: String,
    #[serde(default)]
    flatten: bool,
    #[serde(default)]
    one_body_per_component: bool,
}

/// The component a command or query names; the empty text is the root.
fn component_of<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<mitcad_model::ids::ComponentUid, ApiError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(mitcad_model::ids::ComponentUid::ROOT);
    }
    doc.component_ref(text)
}

fn plan_json(plan: &DiscardHistoryPlan) -> Value {
    json!({
        "name": plan.name,
        "features": plan.features,
        "sketches": plan.sketches,
        "construction": plan.construction,
        "assembly_features": plan.assembly_items,
        "suppressed": plan.suppressed,
        "after_marker": plan.after_marker,
        "new_bodies": plan.new_bodies,
        "kept_bodies": plan.kept_bodies,
        "components": plan.components,
        "occurrences": plan.occurrences,
        "sheet_bodies": plan.sheet_bodies,
        "build_parts": plan.build_parts,
        "kept_components": plan.kept_components,
        "lost": plan.lost_message(),
        "left_alone": plan.left_alone_message(),
    })
}

/// Runs the command; the answer is the plan it carried out.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: DiscardHistoryCommand,
) -> Result<Value, ApiError> {
    let DiscardHistoryCommand::Discard {
        component,
        flatten,
        one_body_per_component,
    } = command;
    let uid = component_of(doc, &component)?;
    let options = DiscardHistoryOptions {
        flatten,
        one_body_per_component: flatten && one_body_per_component,
    };
    let plan = doc.discard_history(uid, options)?;
    let mut value = plan_json(&plan);
    value["component"] = json!(uid.to_string());
    Ok(value)
}

/// The query's answer: the plan, or `blocked` with why it cannot run (for
/// the application's menu and confirmation).
pub(crate) fn plan<K: Kernel>(
    doc: &Document<K>,
    query: &DiscardHistoryQuery,
) -> Result<Value, ApiError> {
    let uid = component_of(doc, &query.component)?;
    let options = DiscardHistoryOptions {
        flatten: query.flatten,
        one_body_per_component: query.flatten && query.one_body_per_component,
    };
    Ok(match doc.discard_history_plan(uid, options) {
        Ok(plan) => {
            let mut value = plan_json(&plan);
            value["component"] = json!(uid.to_string());
            value["blocked"] = Value::Null;
            value
        }
        Err(e) => json!({"component": uid.to_string(), "blocked": e.to_string()}),
    })
}
