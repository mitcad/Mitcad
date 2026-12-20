// SPDX-License-Identifier: MIT
//! The JSON Schema of the named views of 2D drafting (mitcad#5226): the
//! command of `core/model-api/src/drafting_views.rs`, written from its
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_named_view"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_named_view" => json!({
            "description": "Saves, edits or deletes a named view of a drawing's 2D drafting (mitcad#5226), one undo step: a window of the model space (or with sheet of that sheet's paper space, millimetres) saved under a name by its center and height (width the height when left out) or by two window corners, the view of that name saved again; rename, category, description and layer_state change a view; delete removes it. Restoring a view is the user's (View on the command line, the drawing panel): read the windows with drafting_named_views. Result: drawing, name, handle, space, sheet, center, height, width, window, twist, ucs, category, description, layer_state; deleted for a deleted view.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "name": {"type": "string", "description": "The view's name (any case finds it)"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the view saved is of its paper space; left out, of the model space"},
                "center": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "The window's middle, with height: saves the view"},
                "height": {"type": "number", "exclusiveMinimum": 0, "description": "The window's height"},
                "width": {"type": "number", "exclusiveMinimum": 0, "description": "The window's width; the height when left out"},
                "window": {"type": "array", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "minItems": 2, "maxItems": 2, "description": "Two opposite corners of the window: saves the view"},
                "twist": {"type": "number", "description": "How far the view is turned, radians counter-clockwise, saved with the window"},
                "category": {"type": "string", "description": "The view's category"},
                "description": {"type": "string", "description": "The view's description"},
                "layer_state": {"type": "string", "description": "The layer state restored with it, by name"},
                "rename": {"type": "string", "description": "A new name for the view"},
                "delete": {"type": "boolean", "description": "Deletes the view"}
            },
            "required": ["drawing", "name"],
            "examples": [
                {"cmd": "drafting_named_view", "drawing": "D1", "name": "Detail A", "window": [[0, 0], [200, 120]]},
                {"cmd": "drafting_named_view", "drawing": "D1", "name": "Title block", "sheet": 0, "center": [380, 30], "height": 60, "width": 80},
                {"cmd": "drafting_named_view", "drawing": "D1", "name": "Detail A", "rename": "Detail B", "category": "Details"},
                {"cmd": "drafting_named_view", "drawing": "D1", "name": "Detail B", "delete": true}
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
