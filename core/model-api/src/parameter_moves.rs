// SPDX-License-Identifier: MIT
//! Move to User Parameters of any model parameter (mitcad#4788, GitHub
//! mitcad/Mitcad#1640; `reference/parameters.md` "Move to User Parameters"): the
//! command `move_to_user_parameters`, run by `Document::move_to_user_parameters`.

use mitcad_model_commands::prelude::*;
use serde::Deserialize;
use serde_json::{Value, json};

use super::ApiError;
use super::dispatch::named_enum;
use mitcad_model::Document;
use mitcad_model::kernel::Kernel;

named_enum! {
    #[derive(Debug, Deserialize)]
    #[serde(tag = "cmd", rename_all = "snake_case", deny_unknown_fields)]
    pub(crate) enum ParameterMoveCommand {
        "move_to_user_parameters" => Move {
            /// The model parameters, one undo step for all of them.
            names: Vec<String>,
        },
    }
}

/// Runs a `move_to_user_parameters` command: `user_parameters`, each moved
/// parameter's `name`, the `feature` that owned it (uid and
/// `feature_name`; absent for one no feature owned) and the `slot` of that
/// feature that uses it (empty when none does).
pub(crate) fn run<K: Kernel>(
    doc: &mut Document<K>,
    command: ParameterMoveCommand,
) -> Result<Value, ApiError> {
    let ParameterMoveCommand::Move { names } = command;
    let moved = doc.move_to_user_parameters(&names)?;
    let moved: Vec<Value> = moved
        .into_iter()
        .map(|m| {
            let mut one = json!({"name": m.name, "slot": m.slot});
            if let Some(feature) = m.feature {
                one["feature"] = json!(feature.to_string());
                one["feature_name"] = json!(m.feature_name);
            }
            one
        })
        .collect();
    Ok(json!({"user_parameters": moved}))
}
