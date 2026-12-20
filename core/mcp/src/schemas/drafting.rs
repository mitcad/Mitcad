// SPDX-License-Identifier: MIT
//! The JSON Schemas of 2D drafting in a drawing's spaces (mitcad#4734):
//! the commands of `core/model-api/src/drafting.rs`, written from their
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_add",
    "drafting_modify",
    "drafting_erase",
    "drafting_units",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let sheet = json!({"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the drawing's model space"});
    let spec = match name {
        "drafting_add" => json!({
            "description": "Adds 2D drafting entities to a drawing's model space, or with sheet to that sheet's paper space, in one undo step. Each entity is written as the design file keeps it: type (LINE, CIRCLE, ARC, LWPOLYLINE, TEXT, HATCH and the others of the drafting_query result) with its fields, its layer by name or handle (the current layer when left out); its handle is given. Result: drawing, handles.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "entities": {"type": "array", "minItems": 1, "items": {"type": "object"}, "description": "The entities, without handles"}
            },
            "required": ["drawing", "entities"],
            "examples": [{"cmd": "drafting_add", "drawing": "D1", "entities": [{"type": "LINE", "start": [0, 0], "end": [100, 0]}]}]
        }),
        "drafting_modify" => json!({
            "description": "Replaces entities of a drawing's model space, or with sheet of that sheet's paper space, in one undo step: each whole, named by its handle, its layer kept when left out. Refused for a handle the space lacks. Result: drawing, handles.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "entities": {"type": "array", "minItems": 1, "items": {"type": "object", "required": ["handle"]}, "description": "The entities, each with its handle"}
            },
            "required": ["drawing", "entities"],
            "examples": [{"cmd": "drafting_modify", "drawing": "D1", "entities": [{"handle": "2A", "type": "LINE", "start": [0, 0], "end": [50, 0]}]}]
        }),
        "drafting_erase" => json!({
            "description": "Erases entities of a drawing's model space, or with sheet of that sheet's paper space, by their handles, in one undo step. Refused for a handle the space lacks. Result: drawing, erased.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handles": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The entities' handles (hexadecimal digits)"}
            },
            "required": ["drawing", "handles"],
            "examples": [{"cmd": "drafting_erase", "drawing": "D1", "handles": ["2A"]}]
        }),
        "drafting_units" => json!({
            "description": "Sets a drawing's 2D drafting unit and formats (mitcad#4900) in one undo step: the unit its model space's lengths are in, which the drafting commands and queries take and give (a sheet's paper space stays in millimetres), and how lengths and angles are typed and shown. The values stay as they are. Fields left out keep theirs. Result: drawing, units.",
            "properties": {
                "drawing": drawing,
                "unit": {"type": "string", "enum": ["unitless", "inches", "feet", "miles", "millimeters", "centimeters", "meters", "kilometers", "microinches", "mils", "yards", "angstroms", "nanometers", "microns", "decimeters", "decameters", "hectometers", "gigameters", "astronomical_units", "light_years", "parsecs", "us_survey_feet", "us_survey_inches", "us_survey_yards", "us_survey_miles"], "description": "The unit"},
                "length_format": {"type": "string", "enum": ["scientific", "decimal", "engineering", "architectural", "fractional"]},
                "length_precision": {"type": "integer", "minimum": 0, "maximum": 8, "description": "Decimal places, or the fraction's denominator as a power of 2"},
                "angle_format": {"type": "string", "enum": ["degrees", "degrees_minutes_seconds", "gradians", "radians", "surveyor"]},
                "angle_precision": {"type": "integer", "minimum": 0, "maximum": 8},
                "angle_base": {"type": "number", "description": "The direction of angle 0, radians"},
                "angle_clockwise": {"type": "boolean", "description": "Angles grow clockwise"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_units", "drawing": "D1", "unit": "inches", "length_format": "architectural", "length_precision": 4}]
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
