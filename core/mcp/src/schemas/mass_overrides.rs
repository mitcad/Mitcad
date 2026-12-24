// SPDX-License-Identifier: MIT
//! The JSON Schemas of the mass property overrides (mitcad#5822): the
//! commands of `core/model-api/src/mass_overrides.rs`, written from its
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["override_mass_properties", "restore_mass_properties"];

/// The target's fields, shared by both commands.
fn target_fields() -> serde_json::Map<String, Value> {
    let mut fields = serde_json::Map::new();
    fields.insert(
        "body".to_owned(),
        json!({"type": "string", "pattern": "^F(0|[1-9][0-9]*)\\.b(0|[1-9][0-9]*)$",
               "description": "A body (F2.b0): its override counts wherever it is placed, or only at `occurrence` when that is given"}),
    );
    fields.insert(
        "component".to_owned(),
        json!({"type": "string", "description": "A placed component by uid (C2) or name: its definition's override, for every occurrence of it with all it holds"}),
    );
    fields.insert(
        "occurrence".to_owned(),
        json!({"type": "string", "description": "An occurrence path by uids (O1/O4) or names (Arm:1): that occurrence's own override, or with `body` the body's at that placement"}),
    );
    fields
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "override_mass_properties" => {
            let mut properties = target_fields();
            properties.insert(
                "mass".to_owned(),
                json!({"type": "number", "exclusiveMinimum": 0, "description": "The measured mass, in `unit`"}),
            );
            properties.insert(
                "unit".to_owned(),
                json!({"type": "string", "enum": ["kg", "g"], "default": "kg", "description": "The mass's unit"}),
            );
            properties.insert(
                "center".to_owned(),
                json!({"type": "array", "items": {"type": "number"}, "minItems": 3, "maxItems": 3,
                       "description": "The center of mass, mm, in the target's own coordinates (the body's component's, or the component's); left out: the calculated center"}),
            );
            properties.insert(
                "inertia".to_owned(),
                json!({"type": "object", "additionalProperties": false, "required": ["ixx", "iyy", "izz"],
                       "properties": {
                           "ixx": {"type": "number"}, "iyy": {"type": "number"}, "izz": {"type": "number"},
                           "ixy": {"type": "number", "default": 0}, "ixz": {"type": "number", "default": 0},
                           "iyz": {"type": "number", "default": 0}},
                       "description": "Moments of inertia about the center of mass along the target's own axes, kg mm², as the tensor's entries (products as -∫xy dm, the properties query's inertia); left out: the calculated inertia scaled with the mass"}),
            );
            json!({
                "description": "Overrides the mass properties of a body, a placed component's definition or one occurrence with measured values: the mass, and optionally the center of mass and the moments of inertia, independent of the geometry, the density and the material. Physical Properties, the Center of Mass marker, Property Sets, bills of materials, drawings and URDF links count them; a component's or an occurrence's stands once for all it holds (an occurrence's own before its definition's), a body's for the body. Refused for a mass that is not greater than zero, a value that is not finite and moments no object has. One undo step that recomputes nothing. Result: target (with name), stored, changed.",
                "properties": properties,
                "required": ["mass"],
                "examples": [
                    {"cmd": "override_mass_properties", "component": "Battery", "mass": 250, "unit": "g", "center": [0, 0, 0]},
                    {"cmd": "override_mass_properties", "occurrence": "Motor:2", "mass": 0.75,
                     "inertia": {"ixx": 120, "iyy": 120, "izz": 80}}
                ]
            })
        }
        "restore_mass_properties" => json!({
            "description": "Takes the mass override of a body, a component's definition or an occurrence away (Restore Automatic): the calculated values from the current geometry and materials, or an override above it, count again; the material assignments are untouched. One undo step, none when it had none. Result: target (with name), changed.",
            "properties": target_fields(),
            "required": [],
            "examples": [{"cmd": "restore_mass_properties", "component": "Battery"}]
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
