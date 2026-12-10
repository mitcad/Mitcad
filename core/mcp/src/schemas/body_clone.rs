// SPDX-License-Identifier: MIT
//! The JSON Schema of Clone Body (mitcad#3834): the command of
//! `core/model-api/src/body_clone.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["clone_body"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "clone_body" => json!({
            "description": "Clone Body: a copy of a body at the timeline marker that becomes the only body of a new component inside the body's component, where the body is, with its own occurrence. Changes before that step change both bodies; later features change the one they work on. One undo step. Result: feature (the copy step), body, body_name, component_feature, component, name, occurrence.",
            "properties": {
                "body": {"type": "string", "description": "The body to clone, by uid (F3.b0); it must exist at the timeline marker"}
            },
            "required": ["body"],
            "examples": [
                {"cmd": "clone_body", "body": "F3.b0"}
            ]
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
