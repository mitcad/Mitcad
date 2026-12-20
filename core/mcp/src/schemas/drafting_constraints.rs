// SPDX-License-Identifier: MIT
//! The JSON Schemas of the optional constraints of 2D drafting
//! (mitcad#4753): the commands of
//! `core/model-api/src/drafting_constraints.rs`, written from their fields
//! as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_add_constraint",
    "drafting_edit_constraint",
    "drafting_delete_constraints",
    "drafting_convert_dimensions",
];

fn drawing() -> Value {
    json!({"type": "string", "description": "The drawing, by id (D1) or name"})
}

fn sheet() -> Value {
    json!({"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the model space"})
}

fn form() -> Value {
    json!({"enum": ["dynamic", "annotational"], "description": "Dynamic: shown at a fixed size on the screen, not plotted; annotational: drawn with a dimension style and plotted"})
}

fn style() -> Value {
    json!({"type": "string", "description": "An annotational constraint's dimension style, by name or handle"})
}

fn text_at() -> Value {
    json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "Where its value is shown, in the space's coordinates"})
}

fn handles(what: &str) -> Value {
    json!({"type": "array", "items": {"type": "string"}, "description": what})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_add_constraint" => json!({
            "description": "Adds a constraint to entities of a drawing's 2D drafting (mitcad#4753) and solves its group, one undo step. Geometric: coincident, collinear, concentric, fix, parallel, perpendicular, horizontal, vertical, tangent, symmetric (two parts and a line), equal. Dimensional: aligned, horizontal_distance, vertical_distance, angular, radius, diameter, named d1, ang1, rad1, dia1 with an expression of the design's parameters and the drawing's other dimensional constraints (lengths in the drawing's unit, angles in degrees). Refused when it cannot hold with the constraints there or they hold it already. Result: drawing, constraint, groups (dof, fully_constrained, redundant, conflicting, solved).",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet(),
                "kind": {"enum": ["coincident", "collinear", "concentric", "fix", "parallel", "perpendicular", "horizontal", "vertical", "tangent", "symmetric", "equal", "aligned", "horizontal_distance", "vertical_distance", "angular", "radius", "diameter"]},
                "refs": {
                    "type": "array",
                    "minItems": 1,
                    "maxItems": 3,
                    "description": "The parts it holds, in order",
                    "items": {
                        "type": "object",
                        "properties": {
                            "entity": {"type": "string", "description": "The entity's handle"},
                            "part": {"type": "string", "description": "start, end, middle, center, vertex N or segment N (a polyline's, from 0); left out, the entity itself"}
                        },
                        "required": ["entity"]
                    }
                },
                "expression": {"type": "string", "description": "A dimensional constraint's value or expression (width/2, d1*2); left out, its value as drawn"},
                "name": {"type": "string", "description": "A dimensional constraint's name; left out, the next free one (d3)"},
                "form": form(),
                "style": style(),
                "text_at": text_at()
            },
            "required": ["drawing", "kind", "refs"],
            "examples": [
                {"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "horizontal", "refs": [{"entity": "2A"}]},
                {"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned", "refs": [{"entity": "2A", "part": "start"}, {"entity": "2B", "part": "end"}], "expression": "width/2"}
            ]
        }),
        "drafting_edit_constraint" => json!({
            "description": "Changes a dimensional constraint of a drawing's 2D drafting (mitcad#4753), one undo step: its expression (its group solved again with the new value, refused when the geometry cannot reach it), its name (the expressions that use it follow), its form, dimension style or label place. Result: drawing, constraint, groups.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet(),
                "constraint": {"type": "string", "description": "The constraint, by handle or name (d1)"},
                "expression": {"type": "string", "description": "Its new value or expression"},
                "name": {"type": "string", "description": "Its new name"},
                "form": form(),
                "style": style(),
                "text_at": text_at()
            },
            "required": ["drawing", "constraint"],
            "examples": [{"cmd": "drafting_edit_constraint", "drawing": "D1", "constraint": "d1", "expression": "40"}]
        }),
        "drafting_delete_constraints" => json!({
            "description": "Deletes constraints of a drawing's 2D drafting (mitcad#4753), one undo step: those named, and every constraint on the entities given; the entities stay. Result: drawing, removed (how many).",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet(),
                "constraints": handles("Constraints, by handle or name"),
                "entities": handles("Entities whose every constraint goes, by handle")
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_delete_constraints", "drawing": "D1", "entities": ["2A"]}]
        }),
        "drafting_convert_dimensions" => json!({
            "description": "Converts associative dimensions of a drawing's 2D drafting into annotational dimensional constraints of their values, styles and text places (mitcad#4753), one undo step; the dimensions go. Refused for one not tied to what it measures. Result: drawing, constraints.",
            "properties": {
                "drawing": drawing(),
                "sheet": sheet(),
                "dimensions": handles("The dimensions, by handle")
            },
            "required": ["drawing", "dimensions"],
            "examples": [{"cmd": "drafting_convert_dimensions", "drawing": "D1", "dimensions": ["3C"]}]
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
