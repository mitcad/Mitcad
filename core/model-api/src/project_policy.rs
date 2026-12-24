// SPDX-License-Identifier: MIT
//! A project's design policy in an open design (mitcad#4973, `reference/core.md`
//! "A project's design policy and own presets"): the application's command
//! `set_project_policy`, which gives the document the policy of the project
//! it is in, and the `project_policy` query.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;
use mitcad_model::project_policy::{ProjectPolicy, preset_label, preset_of, project_policy_json};

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ProjectPolicyCommand {
        "set_project_policy" => Set {
            /// The project's `design_policy` as its settings hold it; null
            /// or left out: none (outside a project).
            #[serde(default)]
            policy: Option<Value>,
        },
    }
}

/// Runs `set_project_policy`: answers as the `project_policy` query.
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ProjectPolicyCommand,
) -> Result<Value, ApiError> {
    let ProjectPolicyCommand::Set { policy } = command;
    let policy = match policy {
        None | Some(Value::Null) => None,
        // As the settings hold it: an own preset stored under a name a
        // built-in preset has taken since is read renamed (mitcad#5953).
        Some(value) => Some(ProjectPolicy::from_stored_json(&value).map_err(ApiError)?.0),
    };
    doc.set_project_policy(policy);
    Ok(query(doc))
}

/// The `project_policy` query: `policy` (the project's design policy with
/// its `summary`, or null), the root's `preset` (a built-in preset's id,
/// an own preset's name, or null), its `preset_label`, and `fits` (false
/// only for a root that does not match an enforced policy).
pub(crate) fn query<K: Kernel>(doc: &Document<K>) -> Value {
    let project = doc.project_policy();
    let root = doc.policy(mitcad_model::ids::ComponentUid::ROOT);
    let preset = preset_of(&root, project);
    json!({
        "policy": project_policy_json(project),
        "preset": preset,
        "preset_label": preset.as_deref().map(preset_label),
        "fits": doc.fits_project_policy(),
    })
}
