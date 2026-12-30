// SPDX-License-Identifier: MIT
//! The JSON Schemas of Convert Solids to Sheet Parts and of saw plans: the
//! commands of `core/model-api/src/plates.rs` and
//! `core/model-api/src/cut_sheets/saw.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API. `export_saw_plan` writes a file and has none.

use serde_json::{Value, json};

use super::{number, text, value_input};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    // The plates first, then the plans of them.
    "convert_sheet_parts",
    "plan_saw_cuts",
    "search_saw_savings",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "convert_sheet_parts" => json!({
            "description": "Convert Solids to Sheet Parts: a Convert to Sheet Metal step for each given solid that is a plate, in its own component, with that component's Sheet Rules of the same thickness or new ones that follow the parameter its thickness was made with. A body keeps its id, name and place; a repeated component is converted once. A body that cannot be converted stays as it was and is listed; sheet parts are left alone. One undo step. The query detect_sheet_parts lists the solids. Result: converted (body, name, feature, rules), failed (body, name, reason), already, rules.",
            "properties": {
                "bodies": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The solids to convert, by uid (F3.b0)"},
                "limits": {
                    "type": "object",
                    "description": "What counts as a plate, as the query detect_sheet_parts takes it",
                    "properties": {
                        "min_thickness": value_input("The thinnest plate; 1 mm when left out"),
                        "max_thickness": value_input("The thickest plate; 50 mm when left out"),
                        "min_width_ratio": number("A plate's least shorter side in thicknesses; 3 when left out")
                    },
                    "additionalProperties": false
                }
            },
            "required": ["bodies"],
            "examples": [
                {"cmd": "convert_sheet_parts", "bodies": ["F3.b0", "F4.b0"]}
            ]
        }),
        "plan_saw_cuts" => json!({
            "description": "A saw plan: rectangular sheet parts cut from sheets with straight cuts from edge to edge, for a table or panel saw, on the fewest sheets; then the largest useful piece is left over in one, with the least sawing (sheets ripped into strips, few cuts and fence settings). Without drawing a new plan of every visible sheet part of the design, kept in the component's Drawings folder with a page for each different sheet; with drawing that plan with the given fields changed. With drawing alone the plan is computed again from the design as it is now. Parts of each thickness and material get sheets of their own. The grain runs along a sheet's longer side. Result: drawing, name, component, count, groups (thickness, material, count, bound, optimal, used, largest_left_over, sheets with their parts, steps and notes), warnings.",
            "properties": {
                "drawing": text("The saw plan to change, by id or name; left out, a new one"),
                "component": text("The component whose Drawings folder a new plan goes to; the root when left out"),
                "name": text("Its name"),
                "stocks": {"type": "array", "minItems": 1, "description": "The sheets there are; one of 1220 x 2440 when a new plan gives none", "items": {
                    "type": "object",
                    "properties": {
                        "width": value_input("The sheet's width"),
                        "height": value_input("The sheet's length"),
                        "count": {"type": "integer", "minimum": 1, "description": "How many there are for each thickness and material; as many as needed when left out"},
                        "thickness": value_input("Only for parts of this thickness")
                    },
                    "required": ["width", "height"],
                    "additionalProperties": false
                }},
                "kerf": value_input("The saw's kerf; 4 mm in a new plan"),
                "trim": value_input("What is trimmed off each edge of a sheet first; 0 in a new plan"),
                "narrow": value_input("A strip over narrower than this is warned about; 10 mm in a new plan"),
                "parts": {"type": ["array", "null"], "description": "The parts; null, or left out of a new plan, for every visible sheet part of the design", "items": {
                    "type": "object",
                    "properties": {
                        "body": {"type": "string", "description": "The sheet part's body, by uid"},
                        "count": {"type": "integer", "minimum": 0, "description": "How many; as many as the design places when left out"},
                        "grain": {"type": "string", "enum": ["length", "width", "free"], "description": "The part's side along the sheet's grain: its longer side, its shorter side, or either (the default)"},
                        "left_out": {"type": "boolean", "description": "Made of other material: listed, not cut"},
                        "around": {"type": "boolean", "description": "A part that is no rectangle is sawn as the rectangle around it"}
                    },
                    "required": ["body"],
                    "additionalProperties": false
                }}
            },
            "examples": [
                {"cmd": "plan_saw_cuts", "stocks": [{"width": 1220, "height": 2440}]},
                {"cmd": "plan_saw_cuts", "drawing": "Saw Plan 1"}
            ]
        }),
        "search_saw_savings" => json!({
            "description": "Tries a length parameter's values and tells how many sheets the saw plan takes at each; the design and its undo history are as before afterwards. To take a value, set the parameter and compute the plan again. Result: values (value, sheets, bound, or problem), changes (last, sheets, next, next_sheets: the last value of each number of sheets).",
            "properties": {
                "drawing": text("The saw plan, by id or name"),
                "parameter": text("The parameter's name"),
                "from": value_input("The first value"),
                "to": value_input("The last value"),
                "step": value_input("The step between values; at most 200 values")
            },
            "required": ["drawing", "parameter", "from", "to", "step"],
            "examples": [
                {"cmd": "search_saw_savings", "drawing": "Saw Plan 1", "parameter": "depth", "from": 600, "to": 610, "step": 1}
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
