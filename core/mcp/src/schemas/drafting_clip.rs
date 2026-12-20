// SPDX-License-Identifier: MIT
//! The JSON Schema of the drafting clipboard's command (mitcad#4750):
//! `drafting_paste` of `core/model-api/src/drafting_clip.rs`, written from
//! its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_paste"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_paste" => json!({
            "description": "Pastes a drafting clip (from the drafting_copy query, or the clipboard a drafting_command_line copy gave) into a drawing's model space, or with sheet into that sheet's paper space, as one undo step: its base point at at, scaled by the two spaces' units, layers, styles and blocks merged by name (the drawing's own win), every entity with a new handle. Result: drawing, handles (the pasted entities, in draw order).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the drawing's model space"},
                "clip": {
                    "type": "object",
                    "description": "The clip as drafting_copy gives it: version, base, entities and the table entries they need",
                    "properties": {
                        "version": {"type": "integer"},
                        "base": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                        "entities": {"type": "array", "items": {"type": "object"}}
                    },
                    "required": ["version", "base", "entities"]
                },
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "Where the base point goes, in the space's unit; left out, at the base point itself"}
            },
            "required": ["drawing", "clip"],
            "examples": [{"cmd": "drafting_paste", "drawing": "D1", "clip": {"version": 1, "base": [0, 0], "entities": []}, "at": [100, 0]}]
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
