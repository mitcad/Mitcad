// SPDX-License-Identifier: MIT
//! The JSON Schemas of 2D drafting's sketch interop (mitcad#4754):
//! `drafting_from_sketch` and `drafting_to_sketch` of
//! `core/model-api/src/drafting_sketch.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_from_sketch", "drafting_to_sketch"];

/// A point `[x, y]`.
fn point(description: &str) -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2,
           "description": description})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_from_sketch" => json!({
            "description": "Copies a 2D sketch's curves into a drawing's model space, or with sheet into that sheet's paper space, as one undo step: lines, circles, arcs, ellipses and splines as the drafting entities of their shape, lone points as points, texts as their glyph outlines; construction curves and points and center lines on the layer construction, marked with MitCad's extended data MITCAD_SKETCH (construction or centerline), the rest on layer 0; scaled into the drawing's unit; nothing constrained. Result: drawing, handles (in draw order), left_out (curves no drafting entity holds).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the drawing's model space"},
                "sketch": {"type": "string", "description": "The 2D sketch's feature id (F1)"},
                "items": {"type": "array", "items": {"type": "string"}, "description": "Its points, curves and texts to copy (p3, c4, t5), as sketch_fragment takes them; left out, every curve, point and text but the axes and the origin"},
                "at": point("Where the base point goes, in the space's unit (the first item's first point, or the sketch's origin for the whole sketch); left out, at the base point itself")
            },
            "required": ["drawing", "sketch"],
            "examples": [{"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F1"}]
        }),
        "drafting_to_sketch" => json!({
            "description": "Pastes a drafting clip (from the drafting_copy query, the clipboard a drafting_command_line copy gave, or a sketch_fragment's clip) into a 2D sketch through the sketch's own DXF import, as one undo step: lines, polylines, circles, arcs, ellipses, splines, points and texts, block references broken into their blocks' entities, scaled to millimeters; an entity marked MITCAD_SKETCH (as drafting_from_sketch marks a sketch's) as construction geometry or a center line, whatever its layer; hatches, dimensions, leaders and the like left out and counted. Result: the sketch edit's report with made, curves, points, text_count, construction, center_lines, construction_points, left_out, skipped (what the import skipped) and warnings.",
            "properties": {
                "sketch": {"type": "string", "description": "The 2D sketch's feature id (F1)"},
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
                "at": point("Where the clip's base point goes, in millimeters of the sketch; left out, at the base point itself")
            },
            "required": ["sketch", "clip"],
            "examples": [{"cmd": "drafting_to_sketch", "sketch": "F1", "clip": {"version": 1, "base": [0, 0], "entities": []}, "at": [10, 0]}]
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
