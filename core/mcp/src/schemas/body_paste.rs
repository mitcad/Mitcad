// SPDX-License-Identifier: MIT
//! The JSON Schema of Paste of copied bodies (mitcad#4094): the command of
//! `core/model-api/src/body_paste.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["paste_bodies"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "paste_bodies" => json!({
            "description": "Paste: bodies the copy_bodies query copied (from this design or another) as the bodies of one new base feature in the active component, at the timeline marker, each placed in the active component's coordinates as it was in the copied design's, with its name, material and appearances. No link and no history. One undo step. Result: feature, feature_name, bodies, names, component.",
            "properties": {
                "bodies": {"type": "array", "items": {"type": "object"}, "description": "The bodies as the copy_bodies query gives them (each with name, brep and what the design gave it; a wing with reference stays one only beside a body of its structure, which has the same wing number)"},
                "source": {"type": "string", "description": "The name of the design copied from (copy_bodies' source), a label only"}
            },
            "required": ["bodies"],
            "examples": [
                {"cmd": "paste_bodies", "bodies": [], "source": "Hardware"}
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
