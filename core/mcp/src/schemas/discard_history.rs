// SPDX-License-Identifier: MIT
//! The JSON Schema of Discard History (mitcad#3720): the command of
//! `core/model-api/src/discard_history.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["discard_history"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "discard_history" => json!({
            "description": "Discard History: the bodies a component's timeline leaves become bodies of one new base feature and the sketches, construction geometry and modelling features that made them are removed; what refers to the bodies follows them. Linked and library components are refused; BUILD parts and sheet metal bodies keep their features. With flatten, the bodies of the visible occurrences inside become the component's own and those occurrences go. One undo step; the discard_history query tells what it would do first. Result: the plan carried out (counts, lost, left_alone).",
            "properties": {
                "component": {"type": "string", "description": "The component by uid (C3) or name; empty or left out: the design's root"},
                "flatten": {"type": "boolean", "description": "Also take in the bodies of every visible occurrence inside, placed as they are now", "default": false},
                "one_body_per_component": {"type": "boolean", "description": "With flatten: each placed component's bodies as one body", "default": false}
            },
            "required": [],
            "examples": [
                {"cmd": "discard_history", "component": "Part"},
                {"cmd": "discard_history", "flatten": true, "one_body_per_component": true}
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
