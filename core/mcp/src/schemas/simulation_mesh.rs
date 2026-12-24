// SPDX-License-Identifier: MIT
//! The JSON Schemas of a study's mesh made before its solve and of a
//! load's direction (mitcad#6149): the command of
//! `core/model-api/src/simulation_mesh.rs`, and the `direction` a load of
//! [`super::simulation`] takes. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks the command
//! against the API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["mesh_simulation_study"];

/// A load's `direction`.
pub(super) fn direction() -> Value {
    json!({
        "type": "object",
        "description": "force, remote, bearing: where the force points, by the design's geometry instead of by its three numbers, so that it turns with the design; the length of force is then its size. Not together with frame, except on a remote load",
        "properties": {
            "type": {"type": "string", "enum": ["normal", "along"], "description": "normal (a force on flat faces only): straight into its own faces, out of them with flip; along: along reference"},
            "reference": {"description": "along: a straight edge, an axis, a sketch line, a round face (its axis), a flat face or a plane (its normal), in a feature's form: {\"body\": \"F1.b0\", \"face\": \"F1:top\"}, {\"body\": \"F1.b0\", \"edge\": \"E{F1:top|F1:side0}\"}, \"z\", \"F5\""},
            "occurrence": text("along: the occurrence path the reference is in (O1/O4), when its component is placed more than once"),
            "flip": {"type": "boolean", "default": false, "description": "The other way"}
        },
        "required": ["type"],
        "additionalProperties": false
    })
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "mesh_simulation_study" => json!({
            "description": "Meshes a simulation study's bodies without solving it, so that the mesh can be looked at first (simulation_mesh); solve_simulation_study then uses this mesh as long as the bodies, their places and the study's mesh sizes stay as they are. The study needs no supports or loads for it. Ask simulation_mesh_estimate first how many elements the sizes give. The design is not changed. Result: study, nodes, elements, bodies (each body's checks), idealised (the beams and shells, which only the solve divides), from_cache (the mesh was there already).",
            "properties": {"name": text("The study")},
            "required": ["name"],
            "examples": [{"cmd": "mesh_simulation_study", "name": "Bracket"}]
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
