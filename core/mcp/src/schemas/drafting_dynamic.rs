// SPDX-License-Identifier: MIT
//! The JSON Schema of a dynamic block reference's values of 2D drafting
//! (mitcad#5191): the command of `core/model-api/src/drafting_dynamic.rs`,
//! written from its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_set_dynamic_value"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_set_dynamic_value" => json!({
            "description": "Sets a dynamic block reference's value of a parameter of its block (mitcad#5191), one undo step, keeping its other values: a distance, an XY parameter's two, a flip's state, the visibility state or a lookup row. The reference then shows a new anonymous block with the parameters' actions applied; the value goes into the reference's own record, or MitCad's extended data when it has none. A value outside the parameter's list, a parameter the block's constraints drive and one whose actions MitCad does not apply are refused. The parameters and values: drafting_dynamic_blocks. Result: drawing, reference, parameter, value, representation (the anonymous block), record, reset.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "reference": {"type": "string", "description": "The dynamic block's reference, by its handle"},
                "parameter": {"type": "string", "description": "The parameter, by its name or label (any case)"},
                "value": {
                    "description": "A distance, an XY parameter's [horizontal, vertical] distances, or a text: a flip's state (or 0, 1), a visibility state, a lookup row",
                    "anyOf": [
                        {"type": "number"},
                        {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2},
                        {"type": "string"}
                    ]
                },
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the reference is in its paper space; left out, in the model space"}
            },
            "required": ["drawing", "reference", "parameter", "value"],
            "examples": [
                {"cmd": "drafting_set_dynamic_value", "drawing": "D1", "reference": "2A0", "parameter": "Door Size", "value": 36},
                {"cmd": "drafting_set_dynamic_value", "drawing": "D1", "reference": "2A0", "parameter": "Hinge", "value": "Right"}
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
