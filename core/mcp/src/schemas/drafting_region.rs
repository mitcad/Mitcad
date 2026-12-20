// SPDX-License-Identifier: MIT
//! The JSON Schema of regions of 2D drafting (mitcad#5218): the commands
//! of `core/model-api/src/drafting_region.rs`, written from their fields
//! as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_boundary",
    "drafting_region",
    "drafting_region_boolean",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let sheet = json!({"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the model space"});
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let spec = match name {
        "drafting_boundary" => json!({
            "description": "Makes the boundary of the area around each point (mitcad#5218), one undo step: the smallest area closed by lines, arcs, circles, polylines, ellipses and splines (regions too) that holds the point, as Hatch finds it, and with islands the islands bordering it, each loop a closed polyline (arcs as bulges, elliptical and spline pieces as arcs within 0.01 mm) or a region of its own, on the current layer with the current properties. A point outside every closed area is refused. Result: drawing, handles (the objects made).",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "points": {"type": "array", "minItems": 1, "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "Points inside the areas, in the space's unit"},
                "object_type": {"type": "string", "enum": ["polyline", "region"], "description": "What each loop becomes; polyline when left out"},
                "islands": {"type": "boolean", "description": "Whether the islands bordering each area make boundaries too; true when left out"}
            },
            "required": ["drawing", "points"],
            "examples": [
                {"cmd": "drafting_boundary", "drawing": "D1", "points": [[50, 30]]},
                {"cmd": "drafting_boundary", "drawing": "D1", "points": [[50, 30]], "object_type": "region", "islands": false}
            ]
        }),
        "drafting_region" => json!({
            "description": "Makes regions of closed objects (mitcad#5218), one undo step: each closed polyline, circle, full ellipse and closed spline, and each chain of lines, arcs, open polylines, elliptical arcs and open splines meeting end to end that closes, becomes a region on the current layer; the objects used are erased. Refused when nothing closes. Result: drawing, handles (the regions), erased, not_closed (how many objects form no closed loop).",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handles": {"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "The objects, by their handles"}
            },
            "required": ["drawing", "handles"],
            "examples": [
                {"cmd": "drafting_region", "drawing": "D1", "handles": ["2A", "2B"]}
            ]
        }),
        "drafting_region_boolean" => json!({
            "description": "Unites, subtracts or intersects regions (mitcad#5218), one undo step, also regions that touch or overlap along edges: the result goes into the first region of handles (its handle and properties), the others are erased. union and intersect take two regions or more; subtract takes the regions to subtract from in handles and those to take away in subtract. Another entity, a region whose shape MitCad cannot read and an empty result are refused, nothing changed. Result: drawing, handle (the result), area.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "operation": {"type": "string", "enum": ["union", "subtract", "intersect"], "description": "The boolean"},
                "handles": {"type": "array", "items": {"type": "string"}, "minItems": 1, "description": "The regions to unite or intersect, or to subtract from, by their handles"},
                "subtract": {"type": "array", "items": {"type": "string"}, "description": "subtract's regions to take away, by their handles"}
            },
            "required": ["drawing", "operation", "handles"],
            "examples": [
                {"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "union", "handles": ["2A", "2B"]},
                {"cmd": "drafting_region_boolean", "drawing": "D1", "operation": "subtract", "handles": ["2A"], "subtract": ["2B"]}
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
