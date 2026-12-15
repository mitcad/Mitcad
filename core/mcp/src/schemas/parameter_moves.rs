// SPDX-License-Identifier: MIT
//! The JSON Schema of Move to User Parameters of any model parameter
//! (mitcad#4788): the command of `core/model-api/src/parameter_moves.rs`,
//! written from its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["move_to_user_parameters"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "move_to_user_parameters" => json!({
            "description": "Moves model parameters (a feature's value, a sketch dimension's) to the user parameters in one undo step that recomputes nothing: each keeps its name, expression and value, and the value that used it uses it by name. Refused for a user parameter, a measured value (a driven dimension's) or a parameter more than one value uses. Result: user_parameters (name, feature, feature_name, slot).",
            "properties": {
                "names": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The model parameters"}
            },
            "required": ["names"],
            "examples": [{"cmd": "move_to_user_parameters", "names": ["depth"]}]
        }),
        _ => return None,
    };
    Some(spec)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_command_here_has_its_spec() {
        for name in COMMANDS {
            assert!(spec(name).is_some(), "{name}");
        }
    }
}
