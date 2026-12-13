// SPDX-License-Identifier: MIT
//! The JSON Schema of where a sketch of a component placed several times
//! was made (mitcad#4478): the command of
//! `core/model-api/src/sketch_places.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

use super::feature_uid;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["set_sketch_place"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_sketch_place" => json!({
            "description": "Keeps the occurrence a sketch of a component placed several times was made on, saved with the design: the application draws the sketch there while that occurrence is shown. Display state: an undo step that recomputes nothing. The timeline gives it as the sketch's place.",
            "properties": {
                "sketch": feature_uid("The sketch (either kind)"),
                "occurrence": {"type": "string", "description": "The occurrence path from the root that leads to the sketch's component (O2, O1/O4); empty or left out: none kept"}
            },
            "required": ["sketch"],
            "examples": [
                {"cmd": "set_sketch_place", "sketch": "F2", "occurrence": "O2"},
                {"cmd": "set_sketch_place", "sketch": "F2"}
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
