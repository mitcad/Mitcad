// SPDX-License-Identifier: MIT
//! The JSON Schemas of the leaders and offsets between a sheet's views
//! (mitcad#5816): the commands of `core/model-api/src/view_links.rs`,
//! written from their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_drawing_link",
    "edit_drawing_link",
    "delete_drawing_link",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let point = |text: &str| json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": text});
    let end = |text: &str| {
        json!({
            "type": "object",
            "description": text,
            "properties": {
                "view": {"type": "integer", "minimum": 1, "description": "The view the point is on; left out, a point of the sheet"},
                "pick": {"type": "object", "description": "On a design view: a pick of its model, as the drawing_pick query answers it (a centre line's point along it too)"},
                "at": point("A click on the view (sheet millimetres): the pick nearest it on a design view, the drafting's snap point on a model space view; without view, the point of the sheet"),
                "entity": {"type": "string", "description": "On a model space view: a drafted item of the model space by its handle, with point"},
                "point": point("On a model space view: the item's point in the model space (the drawing's unit), with entity")
            },
            "additionalProperties": false
        })
    };
    let text = json!({"type": "string", "description": "A leader's text at its second end; an empty one takes it away"});
    let axis = json!({"type": "string", "enum": ["x", "y"], "description": "An offset's axis on the sheet"});
    let distance = json!({"type": "number", "description": "An offset's distance from the first point to the second along its axis, signed, in the first point's space: the drafting's unit on a model space view, model millimetres on a design view, paper millimetres on the sheet"});
    let link =
        json!({"type": "integer", "minimum": 1, "description": "The leader or offset, by its id"});
    let spec = match name {
        "add_drawing_link" => json!({
            "description": "Links what two views of a sheet show (mitcad#5816), one undo step (Add Linked Leader, Add Offset). A leader: a thin line from the second point to an arrowhead on the first, its text at the second, both ends following their views and drafted items whenever they move. An offset: drives the second point's view along the sheet's x or y so that the second point lies distance from the first (the distance there is now when left out), held after every later change; two offsets of a view along both axes hold it in place. Each point is a pick of a design view, a point of the drafting a model space view shows (a block reference's too), or a point of the sheet. Result: drawing, sheet, link (its id) and entry (as drawing_links lists it).",
            "properties": {
                "drawing": drawing,
                "sheet": {"type": "integer", "minimum": 0, "description": "The sheet (from 0) both points are on"},
                "type": {"type": "string", "enum": ["leader", "offset"], "description": "A linked leader or a driving offset"},
                "first": end("A leader's arrowhead; an offset's fixed point"),
                "second": end("A leader's other end; the point whose view an offset moves"),
                "text": text,
                "axis": axis,
                "distance": distance
            },
            "required": ["drawing", "sheet", "type", "first", "second"],
            "examples": [
                {"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "leader", "first": {"view": 1, "at": [120, 140]}, "second": {"view": 2, "entity": "2A", "point": [10, 5]}},
                {"cmd": "add_drawing_link", "drawing": "D1", "sheet": 0, "type": "offset", "first": {"view": 2, "entity": "2A", "point": [0, 0]}, "second": {"view": 1, "at": [120, 140]}, "axis": "x", "distance": 1000}
            ]
        }),
        "edit_drawing_link" => json!({
            "description": "Changes a leader or an offset between a sheet's views (mitcad#5816), one undo step (Edit Linked Leader, Edit Offset): a new first or second point, a leader's text (empty takes it away), an offset's axis or distance; the offset's view moves to hold it. Refused in words for an offset whose view cannot move along its axis, one another offset holds there already, or whose first point would move with its view. Result as add_drawing_link's.",
            "properties": {
                "drawing": drawing,
                "link": link,
                "first": end("A new first point"),
                "second": end("A new second point"),
                "text": text,
                "axis": axis,
                "distance": distance
            },
            "required": ["drawing", "link"],
            "examples": [
                {"cmd": "edit_drawing_link", "drawing": "D1", "link": 1, "distance": 1200},
                {"cmd": "edit_drawing_link", "drawing": "D1", "link": 2, "text": "Valve"}
            ]
        }),
        "delete_drawing_link" => json!({
            "description": "Removes a leader or an offset between a sheet's views (mitcad#5816), one undo step (Delete Linked Leader, Delete Offset); the views stay where they are. Result: drawing, sheet, deleted (its id).",
            "properties": {
                "drawing": drawing,
                "link": link
            },
            "required": ["drawing", "link"],
            "examples": [{"cmd": "delete_drawing_link", "drawing": "D1", "link": 1}]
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
