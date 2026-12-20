// SPDX-License-Identifier: MIT
//! The JSON Schemas of 2D drafting's text styles (mitcad#4744): the
//! commands of `core/model-api/src/drafting_text.rs`, written from their
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_add_text_style", "drafting_edit_text_style"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let current = json!({"type": "boolean", "description": "Make it the current text style, the one new texts are written in"});
    let spec = match name {
        "drafting_add_text_style" => json!({
            "description": "Adds a text style to a drawing's 2D drafting (mitcad#4744) as Standard is: the sheets' font, each text's own height, width factor 1, upright, in one undo step. A name is refused when empty, with one of < > / \\ \" : ; ? * | , = ` or another style's (without case). Result: drawing, style (its handle), name.",
            "properties": {
                "drawing": drawing,
                "name": {"type": "string", "description": "Its name; left out, the next free StyleN"},
                "current": current
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_add_text_style", "drawing": "D1", "name": "Notes", "current": true}]
        }),
        "drafting_edit_text_style" => json!({
            "description": "Changes a text style of a drawing's 2D drafting (mitcad#4744) in one undo step: the fields given, checked all first. Standard keeps its name. A single-line text copies the width factor and oblique angle when written; a multiline text takes them when drawn. Result: drawing, style.",
            "properties": {
                "drawing": drawing,
                "style": {"type": "string", "description": "The style, by name (any case) or handle"},
                "name": {"type": "string", "description": "A new name"},
                "font": {"type": "string", "description": "A font file (.ttf, .otf, .shx) or an installed family; empty for the sheets' font"},
                "big_font": {"type": "string", "description": "A shape font's big font file"},
                "height": {"type": "number", "minimum": 0, "description": "Its fixed height in the drawing's unit; 0 lets each text give its own"},
                "width_factor": {"type": "number", "exclusiveMinimum": 0, "maximum": 100, "description": "The letters' width, 1 as the font has it"},
                "oblique": {"type": "number", "minimum": -1.4835298641951802, "maximum": 1.4835298641951802, "description": "The letters' slant in radians, at most 85° either way"},
                "backwards": {"type": "boolean", "description": "Mirrored left to right"},
                "upside_down": {"type": "boolean", "description": "Mirrored top to bottom"},
                "current": current
            },
            "required": ["drawing", "style"],
            "examples": [{"cmd": "drafting_edit_text_style", "drawing": "D1", "style": "Notes", "font": "DejaVu Sans", "height": 3.5, "width_factor": 0.8}]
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
