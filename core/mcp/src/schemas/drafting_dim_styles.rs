// SPDX-License-Identifier: MIT
//! The JSON Schema of a dimension style's own variables in 2D drafting
//! (mitcad#5031): the command of `core/model-api/src/drafting_dim_styles.rs`,
//! written from its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_edit_dim_style"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_edit_dim_style" => json!({
            "description": "Sets dimension variables of a drawing's 2D drafting dimension style (mitcad#5031) in one undo step, by their DXF names: DIMTXT, DIMASZ, DIMEXO, DIMEXE, DIMGAP, DIMSCALE, DIMDEC, DIMZIN, DIMTOL with DIMTP and DIMTM, DIMLIM, DIMTDEC, DIMTZIN and the others Dimension Override takes; all checked first. The style's dimensions are drawn again with them; one with an override of a variable keeps its own. Lengths in the drawing's unit. Result: drawing, style, name, variables, redrawn.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "style": {"type": "string", "description": "The dimension style, by name or handle; left out, the current one"},
                "set": {
                    "type": "object",
                    "minProperties": 1,
                    "description": "Variables by their DXF names with their values: numbers (0 or 1 for a switch such as DIMTOL), the DIMPOST text, the DIMDSEP character",
                    "additionalProperties": {"type": ["number", "string", "boolean"]}
                }
            },
            "required": ["drawing", "set"],
            "examples": [{"cmd": "drafting_edit_dim_style", "drawing": "D1", "style": "Standard",
                          "set": {"DIMTXT": 3.5, "DIMTOL": 1, "DIMTP": 0.1, "DIMTM": 0.05}}]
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
