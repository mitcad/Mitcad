// SPDX-License-Identifier: MIT
//! The JSON Schema of `paste_sketch` (mitcad#2904): a planar sketch pasted
//! as a sketch of its own, the command of
//! `core/model-api/src/sketch_paste.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["paste_sketch"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "paste_sketch" => json!({
            "description": "Pastes a copy of a planar sketch as a new sketch of its own at the timeline marker, in the source's component, on the source's plane or face with its placement, geometry, constraints and dimensions. The copy's dimensions are parameters of its own (new names), so editing, moving (sketch.redefine_plane) or deleting the copy leaves the source and its features as they are; the design's parameters it uses are shared. One undo step. Result: uid, name, parameters (made for the copy), status, and error or warnings when a reference taken from the source does not resolve at the marker.",
            "properties": {
                "sketch": text("The planar sketch to copy (its uid, F1)")
            },
            "required": ["sketch"],
            "examples": [{"cmd": "paste_sketch", "sketch": "F1"}]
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
