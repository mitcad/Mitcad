// SPDX-License-Identifier: MIT
//! The JSON Schemas of the saved Positions of an assembly (mitcad#3395):
//! the commands of `core/model-api/src/assembly_positions.rs`, written from
//! their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "capture_assembly_position",
    "recapture_assembly_position",
    "rename_assembly_position",
    "delete_assembly_position",
    "show_assembly_position",
    "set_projection_position",
];

const POSITION: &str = "The saved Position: its name, or its id";

const PARAMETERS: &str =
    "The parameters it keeps, by name (a configuration's options when left out; [] for none)";

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "capture_assembly_position" => json!({
            "description": "Capture Position: keeps the values of the joints' free motions (but those a motion link or an expression of other parameters drives) and of chosen parameters as a named Position of the assembly. A projection made in it (sketch.project with position) sees its source where the Position puts it, while the design moves on. One undo step. Result: id, name, joints {joint, name, motion, value; occurrence and occurrence_name for a flexible occurrence's own value}, parameters {name, value or text}, users (sketches).",
            "properties": {
                "name": {"type": "string", "description": "Its name; Position1, Position2, ... when left out"},
                "parameters": {"type": "array", "items": {"type": "string"}, "description": PARAMETERS}
            },
            "required": [],
            "examples": [{"cmd": "capture_assembly_position", "name": "Low", "parameters": ["travel"]}]
        }),
        "recapture_assembly_position" => json!({
            "description": "Captures a Position again where the design is now, keeping its id and name, so that the projections made in it follow. One undo step. Result: as capture_assembly_position.",
            "properties": {
                "position": {"type": "string", "description": POSITION},
                "parameters": {"type": "array", "items": {"type": "string"}, "description": "The parameters it keeps, by name; those it kept when left out"}
            },
            "required": ["position"],
            "examples": [{"cmd": "recapture_assembly_position", "position": "Low"}]
        }),
        "rename_assembly_position" => json!({
            "description": "Renames a Position; the projections made in it keep it. One undo step. Result: as capture_assembly_position.",
            "properties": {
                "position": {"type": "string", "description": POSITION},
                "new_name": {"type": "string", "description": "The new name"}
            },
            "required": ["position", "new_name"],
            "examples": [{"cmd": "rename_assembly_position", "position": "Low", "new_name": "Parked"}]
        }),
        "delete_assembly_position" => json!({
            "description": "Deletes a Position. The projections made in it keep their last geometry and say that it is gone. One undo step. Result: deleted (its id), users (the sketches that still name it).",
            "properties": {
                "position": {"type": "string", "description": POSITION}
            },
            "required": ["position"],
            "examples": [{"cmd": "delete_assembly_position", "position": "Low"}]
        }),
        "show_assembly_position" => json!({
            "description": "Show Position: drives the design's joints to a Position's values and sets its parameters, as one undo step. Projections made in Positions stay where their own Positions put their sources. Result: as capture_assembly_position.",
            "properties": {
                "position": {"type": "string", "description": POSITION}
            },
            "required": ["position"],
            "examples": [{"cmd": "show_assembly_position", "position": "Low"}]
        }),
        "set_projection_position" => json!({
            "description": "Changes the Position a linked projection of another component's body sees its source in; position left out or null: the design as it is. One undo step; the projected geometry follows. Result: sketch, projection, position, warnings.",
            "properties": {
                "sketch": {"type": "string", "description": "The sketch (F<n>)"},
                "projection": {"type": "integer", "minimum": 0, "description": "The projection's index in the sketch's projections"},
                "position": {"type": ["string", "null"], "description": POSITION}
            },
            "required": ["sketch", "projection"],
            "examples": [{"cmd": "set_projection_position", "sketch": "F7", "projection": 0, "position": "Low"}]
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
