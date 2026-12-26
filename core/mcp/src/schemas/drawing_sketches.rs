// SPDX-License-Identifier: MIT
//! The JSON Schemas of drawing sketches (mitcad#5811): the commands of
//! `core/model-api/src/drawing_sketches.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_drawing_sketch",
    "edit_drawing_sketch",
    "delete_drawing_sketch",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing by uid or name"});
    let view =
        json!({"type": "integer", "minimum": 1, "description": "The view's number on the drawing"});
    let sketch = json!({"type": "integer", "minimum": 1, "description": "The sketch's number in the view (the add_drawing_sketch result's sketch)"});
    let spec = match name {
        "add_drawing_sketch" => json!({
            "description": "Adds an empty parametric sketch under a drawing view, in true size (the view's scale, place and turn are applied when it is drawn); nothing of it drives the design. With project, the lines, circles and arcs the view draws come in as linked reference curves that follow their edges; on a model space view the lines, arcs, circles and polyline segments of its 2D drafting, block references' contents too. One undo step. Result: the new sketch's number and name.",
            "properties": {
                "drawing": drawing,
                "view": view,
                "name": {"type": "string", "description": "Its name; left out: Sketch1, Sketch2 and so on"},
                "project": {"type": "boolean", "description": "Project the view's lines, circles and arcs into it", "default": false}
            },
            "required": ["drawing", "view"],
            "examples": [
                {"cmd": "add_drawing_sketch", "drawing": "Drawing1", "view": 1, "project": true}
            ]
        }),
        "edit_drawing_sketch" => json!({
            "description": "Edits a sketch under a drawing view: the edits in order, then the sketch solved in true size. One undo step, refused as a whole when the sketch no longer solves or a new constraint contradicts or repeats the others. Points are sheet points in millimetres, or a sketch point's id (p3). Result: what was made and removed, the freedom left and warnings (a projected line whose edge or drafted line the view no longer shows).",
            "properties": {
                "drawing": drawing,
                "view": view,
                "sketch": sketch,
                "edits": {
                    "type": "array",
                    "description": "The edits, each an object with its op: line {points, construction}, circle {center, through}, arc {center, start, end}, rectangle {corners}, project {at or pick; on a model space view at or drafted, as the drafting_viewport_curve query gives it}, constraint {constraint}, dimension {dimension, value, driven, text}, set_value {dimension, value}, move {point, to}, delete {items or at}, pen {curves or at, width, pattern}, hide {curves or at, hidden}, construction {curves or at, construction}, constrain {kind, at}, dimension_at {at, value, text}, hatch {at, angle, spacing}",
                    "items": {
                        "type": "object",
                        "properties": {
                            "op": {"enum": ["line", "circle", "arc", "rectangle", "project", "constraint", "dimension", "set_value", "move", "delete", "pen", "hide", "construction", "constrain", "dimension_at", "hatch"]}
                        },
                        "required": ["op"]
                    }
                },
                "name": {"type": "string", "description": "A new name for the sketch"},
                "shown": {"type": "boolean", "description": "Draw the sketch on the sheet, or not (its eye)"}
            },
            "required": ["drawing", "view", "sketch"],
            "examples": [
                {"cmd": "edit_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1, "edits": [{"op": "line", "points": [[40, 50], [60, 50]]}, {"op": "dimension_at", "at": [[50, 50]], "value": "10 mm"}]},
                {"cmd": "edit_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1, "shown": false}
            ]
        }),
        "delete_drawing_sketch" => json!({
            "description": "Deletes a sketch under a drawing view. One undo step.",
            "properties": {
                "drawing": drawing,
                "view": view,
                "sketch": sketch
            },
            "required": ["drawing", "view", "sketch"],
            "examples": [
                {"cmd": "delete_drawing_sketch", "drawing": "Drawing1", "view": 1, "sketch": 1}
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
