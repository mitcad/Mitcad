// SPDX-License-Identifier: MIT
//! The JSON Schemas of Nest Parts (mitcad#3362): the commands of
//! `core/model-api/src/cut_sheets/nest.rs` an external client may run,
//! written from their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API. `export_nest_pdf` writes a file and has none.

use serde_json::{Value, json};

use super::{length, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["nest_parts", "delete_nest"];

fn grain(description: &str, values: &[&str]) -> Value {
    json!({"type": "string", "enum": values, "description": description})
}

/// A part of a nest.
fn part() -> Value {
    json!({
        "type": "object",
        "description": "A body to nest, as an occurrence places it",
        "properties": {
            "body": text("The body's uid (F2.b0)"),
            "occurrence": text("The occurrence path from the root that places it (O1/O4); left out for the root's bodies and a component placed once"),
            "count": {"type": "integer", "minimum": 1, "description": "How many copies; 1 when left out"},
            "face": text("The planar face machined from above; its largest when left out"),
            "grain": grain("Its grain: along the longer side of its outline, the shorter side, or free; left out, a BUILD panel's grain, else free", &["length", "width", "free"])
        },
        "required": ["body"],
        "additionalProperties": false
    })
}

/// A kind of stock.
fn stock() -> Value {
    json!({
        "type": "object",
        "description": "A rectangle of a size, or an offcut drawn as a closed sketch profile without holes (filled before new sheets)",
        "properties": {
            "kind": {"type": "string", "enum": ["rectangle", "offcut"]},
            "width": length("A rectangle's width"),
            "height": length("A rectangle's height"),
            "count": {"type": "integer", "minimum": 1, "description": "How many rectangles there are; as many as needed when left out"},
            "sketch": text("An offcut's sketch (F7)"),
            "region": text("An offcut's profile region key in the sketch"),
            "grain": grain("Which way its grain runs; along the width when left out", &["width", "height"])
        },
        "required": ["kind"],
        "additionalProperties": false
    })
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "nest_parts" => json!({
            "description": "Nests parts of the design on stock sheets for a CNC router and keeps the layout with the design: each part seen along its machined face, its outer outline packed on the stock with the spacing between parts and the clearance from the stock's edges, turned only along the stock's grain when it has one; one job thickness, parts of another thickness or without a flat top and underside listed. Each sheet (S01, S02, ...) gets a milling setup of its own named by the nest and the sheet; new setups copy the template setup's machine, post settings and operations. A new nest when nest is left out, else the nest given nested again with the fields given changed. One undo step. Result: nest, thickness, sheets, used (how much of each sheet the parts cover, 0 to 1), setups, copies, issues, warnings.",
            "properties": {
                "nest": {"type": "integer", "description": "The nest to nest again; a new nest when left out"},
                "name": text("Its name; Nest 1, Nest 2, ... for a new nest"),
                "parts": {"type": "array", "minItems": 1, "items": part(), "description": "The parts with their counts"},
                "stocks": {"type": "array", "minItems": 1, "items": stock(), "description": "The stock: rectangles and offcuts"},
                "spacing": length("Between parts; 6 mm when left out"),
                "edge": length("Between a part and its stock's boundary; 10 mm when left out"),
                "thickness": {"type": ["number", "string", "null"], "description": "The job's thickness, mm or an expression; null or left out for the parts' most common one"},
                "template": {"type": ["integer", "string"], "description": "A setup (its id or name) whose machine, post settings and operations the new sheets' setups copy"},
                "places": {"type": "array", "description": "Fixed places, one per copy of each part: nothing is packed, every copy lies on one sheet of the first stock (a rectangle) where its place puts it. Each {part (the part's index), middle ([x, y] mm from the stock's lower left corner: where the middle of the copy's outline box goes), rotation (degrees counter-clockwise about that middle, 0 when left out)}. An empty list takes the places away; left out, a nest nested again keeps them unless parts are given",
                           "items": {"type": "object", "properties": {"part": {"type": "integer", "minimum": 0}, "middle": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "rotation": {"type": "number"}}, "required": ["part", "middle"], "additionalProperties": false}}
            },
            "required": [],
            "examples": [{"cmd": "nest_parts", "parts": [{"body": "F2.b0", "count": 4, "grain": "length"}],
                          "stocks": [{"kind": "rectangle", "width": 2440, "height": 1220}], "spacing": 8}]
        }),
        "delete_nest" => json!({
            "description": "Deletes a nest with its sheets' setups. One undo step. Result: nest.",
            "properties": {
                "nest": {"type": "integer", "description": "The nest's id"}
            },
            "required": ["nest"],
            "examples": [{"cmd": "delete_nest", "nest": 1}]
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
