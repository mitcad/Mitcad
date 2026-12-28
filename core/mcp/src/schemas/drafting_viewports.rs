// SPDX-License-Identifier: MIT
//! The JSON Schemas of the model space put on a sheet (mitcad#5584): the
//! commands of `core/model-api/src/drafting_viewports.rs`, written from
//! their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_add_viewport", "drafting_edit_viewport"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let corners = |text: &str| json!({"type": "array", "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "minItems": 2, "maxItems": 2, "description": text});
    let point = |text: &str| json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": text});
    let scale = |text: &str| json!({"type": "number", "exclusiveMinimum": 0, "description": text});
    let own_scale = |text: &str| json!({"type": ["number", "string"], "exclusiveMinimum": 0, "description": text});
    let anchor = |text: &str| {
        json!({
            "type": "object",
            "description": text,
            "properties": {
                "model": point("The point of the model space, in the drawing's unit"),
                "at": point("Where it goes on the sheet, millimeters")
            },
            "required": ["model", "at"],
            "additionalProperties": false
        })
    };
    let spec = match name {
        "drafting_add_viewport" => json!({
            "description": "Puts a window of a drawing's 2D model space on a sheet as a model space viewport (mitcad#5584), one undo step (Add Model Space View): the window at a scale (sheet millimeters per model millimeter, 0.1 is 1:10) with its frame's middle at place (the sheet's middle when left out), or fitted into a frame on the sheet (fit: the largest scale at which it fits, in the frame's middle); give scale or fit. Its frame is a paper space VIEWPORT on layer (the current layer when left out), written to DXF and DWG as a file's own viewport. Result: drawing, sheet, view, handle (the frame's VIEWPORT), window, scale, place, frame (two corners, sheet millimeters), locked, sheet_scale (whether it follows the sheet's scale).",
            "properties": {
                "drawing": drawing,
                "sheet": {"type": "integer", "minimum": 0, "description": "The sheet (from 0) the view goes on"},
                "window": corners("Two opposite corners of the window of the model space it shows, in the drawing's unit"),
                "place": point("The frame's middle on the sheet, millimeters, with scale; the sheet's middle when left out"),
                "scale": own_scale("Sheet millimeters per model millimeter: 0.1 is 1:10, 2 is 2:1; or \"sheet\": the sheet's scale, its first base view's, which the view then follows (mitcad#6965)"),
                "fit": corners("Instead of scale: two opposite corners of a frame on the sheet, millimeters, into which the window is fitted"),
                "layer": {"type": "string", "description": "The paper space layer of its frame, by name (any case) or handle"},
                "anchor": anchor("Instead of place (mitcad#5816): the view placed so that a point of the model space lies on a sheet point, at the scale given or fitted")
            },
            "required": ["drawing", "sheet", "window"],
            "examples": [
                {"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0, "window": [[0, 0], [200, 100]], "place": [210, 148.5], "scale": 0.1},
                {"cmd": "drafting_add_viewport", "drawing": "D1", "sheet": 0, "window": [[0, 0], [200, 100]], "fit": [[20, 20], [400, 277]]}
            ]
        }),
        "drafting_edit_viewport" => json!({
            "description": "Changes a model space viewport of a sheet (mitcad#5584), one undo step (Edit Model Space View): window (a new window, the scale kept: the frame follows about its place), scale (the window kept, the frame follows), zoom (a factor about the window's middle, the frame kept), pan (moves the window by model units), frame (a new frame on the sheet, the scale kept: the window follows, the model staying where it is on the sheet), place (moves the frame's middle), show_frame (mitcad#5813: false hides the frame's outline on the sheet, in prints, PDF and SVG, a DXF or DWG file writing it on Defpoints; true shows it again; alone its undo step is Hide or Show Model Space View Frame). A viewport whose display is locked refuses window, scale, zoom, pan and frame; place and show_frame change it. Its paper space VIEWPORT follows. Result as drafting_add_viewport's, with show_frame.",
            "properties": {
                "drawing": drawing,
                "sheet": {"type": "integer", "minimum": 0, "description": "The sheet (from 0) the view is on; found by view when left out"},
                "view": {"type": "integer", "minimum": 1, "description": "The model space viewport's view id"},
                "window": corners("A new window of the model space (two opposite corners, the drawing's unit)"),
                "place": point("A new place of the frame's middle on the sheet, millimeters"),
                "scale": own_scale("A new scale, sheet millimeters per model millimeter (0.1 is 1:10); or \"sheet\": the sheet's scale, followed as it changes"),
                "frame": corners("A new frame on the sheet (two opposite corners, millimeters)"),
                "pan": point("Moves the window by these model units"),
                "zoom": scale("Zooms about the window's middle by this factor: 2 shows half the window twice as large"),
                "show_frame": {"type": "boolean", "description": "Show Frame: false hides the frame's outline on the sheet and in prints and files, true shows it again"},
                "anchor": anchor("Instead of place or frame (mitcad#5816): the view moved, after the other changes, so that a point of the model space lies on a sheet point")
            },
            "required": ["drawing", "view"],
            "examples": [
                {"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1, "scale": 0.2},
                {"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1, "frame": [[100, 100], [160, 140]]},
                {"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1, "pan": [10, 0], "zoom": 2},
                {"cmd": "drafting_edit_viewport", "drawing": "D1", "view": 1, "show_frame": false}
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
