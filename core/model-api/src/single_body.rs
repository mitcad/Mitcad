// SPDX-License-Identifier: MIT
//! Save as Single Body (mitcad#3421, see `reference/import-export.md`, "Saving an
//! assembly as a single body"): the command `save_as_single_body`, run by
//! `Document::save_as_single_body`, and the query of the same name, by
//! `Document::single_body_plan`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use super::wing_structures::WingStructuresOps;
use mitcad_model::kernel::Kernel;
use mitcad_model::{Document, SingleBodyPlan};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum SingleBodyCommand {
        "save_as_single_body" => Save {
            /// The occurrence path from the root (uids `O1/O4` or names
            /// `Arm:1/Pin:2`); empty or left out: the root.
            #[serde(default)]
            occurrence: String,
            /// The design file to write.
            path: String,
            /// The body's name; left out: the design's name (the root) or
            /// the occurrence's component's.
            #[serde(default)]
            name: Option<String>,
        },
    }
}

/// The `save_as_single_body` query: what saving would take and leave out.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct SingleBodyQuery {
    #[serde(default)]
    occurrence: String,
}

/// The occurrence path a command or query names; the empty text is the
/// root.
fn path_of<K: Kernel>(
    doc: &Document<K>,
    text: &str,
) -> Result<Vec<mitcad_model::ids::OccurrenceUid>, ApiError> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(Vec::new());
    }
    doc.assembly()
        .find_path(text)
        .ok_or_else(|| ApiError(format!("no occurrence path {text}")))
}

/// `left_out`: each body left out with why, null when none is.
fn plan_json<K: Kernel>(doc: &Document<K>, plan: &SingleBodyPlan) -> Value {
    let left_out: Vec<Value> = plan
        .left_out
        .iter()
        .map(|(body, why)| doc.left_out_row(*body, why))
        .collect();
    json!({"name": plan.name, "solids": plan.solids, "surfaces": plan.surfaces,
           "meshes": plan.meshes, "left_out": (!left_out.is_empty()).then_some(left_out)})
}

/// Runs the command; the answer has the file written (`path`, absolute)
/// and what went into it.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: SingleBodyCommand,
) -> Result<Value, ApiError> {
    let SingleBodyCommand::Save {
        occurrence,
        path,
        name,
    } = command;
    let occurrences = path_of(doc, &occurrence)?;
    let saved =
        doc.save_as_single_body(&occurrences, std::path::Path::new(&path), name.as_deref())?;
    let mut value = plan_json(doc, &saved.plan);
    value["path"] = json!(saved.path.to_string_lossy());
    value["occurrence"] = json!(occurrence.trim());
    Ok(value)
}

/// The query's answer: the plan, or `blocked` with why nothing can be
/// saved (for the application's menu and dialog).
pub(crate) fn plan<K: Kernel>(
    doc: &Document<K>,
    query: &SingleBodyQuery,
) -> Result<Value, ApiError> {
    let occurrences = path_of(doc, &query.occurrence)?;
    Ok(match doc.single_body_plan(&occurrences) {
        Ok(plan) => {
            let mut value = plan_json(doc, &plan);
            value["blocked"] = Value::Null;
            value
        }
        Err(e) => json!({"name": null, "solids": 0, "surfaces": 0, "meshes": 0,
                         "left_out": null, "blocked": e.to_string()}),
    })
}
