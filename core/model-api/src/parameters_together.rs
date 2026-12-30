// SPDX-License-Identifier: MIT
//! The `set_parameters_together` command (mitcad#7909; see
//! `reference/parameters.md`, "Several values with one rebuild"): a run of
//! an agent's `set_parameter` commands with plain values, set with one
//! rebuild. Internal: both MCP servers make it from the entries of a
//! command array (`mitcad_mcp::parameter_run`), and set the entries one by
//! one where it answers `"together": false`.

use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::features::ValueInput;
use mitcad_model::kernel::Kernel;

/// One parameter's `value` as `set_parameter` takes it: a number in
/// millimetres or radians, or a text (`"60 mm"`).
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct GivenValue {
    name: String,
    value: ValueInput,
}

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum TogetherCommand {
        "set_parameters_together" => Set { values: Vec<GivenValue> },
    }
}

pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: TogetherCommand,
) -> Result<Value, ApiError> {
    let TogetherCommand::Set { values } = command;
    let values: Vec<(String, ValueInput)> = values
        .into_iter()
        .map(|given| (given.name, given.value))
        .collect();
    Ok(match doc.set_parameters_together(&values)? {
        Some(changed) => json!({"together": true, "changed": changed}),
        None => json!({"together": false}),
    })
}
