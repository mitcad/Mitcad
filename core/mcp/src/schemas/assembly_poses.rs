// SPDX-License-Identifier: MIT
//! The JSON Schemas of Assembly Pose (mitcad#3494): the commands of
//! `core/model-api/src/assembly_poses.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "set_assembly_pose",
    "pose_occurrence",
    "reset_assembly_pose",
    "pose_by_move",
];

const OCCURRENCE: &str =
    "The occurrence: a path from the root (\"O1/O3\", \"Hinge:1/Arm:1\") or a uid or name";

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_assembly_pose" => json!({
            "description": "Turns an occurrence's Assembly Pose on or off for this session. On, a posed occurrence shows where it is posed and one that joints or constraints hold where they place it; off, it shows where it is built. Not saved, no undo step, no timeline feature; the design is recomputed. A Joint or Constraint added to an occurrence turns it on. Result: occurrence, assembly_pose {on, posed, joined}.",
            "properties": {
                "occurrence": {"type": "string", "description": OCCURRENCE},
                "on": {"type": "boolean", "description": "Assembly Pose on"}
            },
            "required": ["occurrence", "on"],
            "examples": [{"cmd": "set_assembly_pose", "occurrence": "Arm:1", "on": true}]
        }),
        "pose_occurrence" => json!({
            "description": "Moves an occurrence that no joint, constraint or rigid group holds from where it is shown, for this session only: its pose. Its Assembly Pose turns on. Not saved, no undo step, no timeline feature; refused for a joined, grounded, patterned or linked occurrence. Result: occurrence, assembly_pose {on, posed, joined}.",
            "properties": {
                "occurrence": {"type": "string", "description": OCCURRENCE},
                "by": {
                    "description": "The motion in the design's coordinates: 3 or 4 rows of 4 numbers (a rotation and a translation in mm), or {\"translation\": [x, y, z] (mm, default 0), \"rotation\": {\"axis\": [x, y, z], \"angle\": radians, right-handed}} (the rotation about an axis through the origin, applied first)",
                    "oneOf": [
                        {"type": "array", "minItems": 3, "maxItems": 4,
                         "items": {"type": "array", "minItems": 4, "maxItems": 4, "items": {"type": "number"}}},
                        {"type": "object",
                         "properties": {
                             "translation": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}},
                             "rotation": {"type": "object",
                                          "properties": {
                                              "axis": {"type": "array", "minItems": 3, "maxItems": 3, "items": {"type": "number"}},
                                              "angle": {"type": "number"}
                                          },
                                          "required": ["axis", "angle"],
                                          "additionalProperties": false}
                         },
                         "additionalProperties": false}
                    ]
                }
            },
            "required": ["occurrence", "by"],
            "examples": [{"cmd": "pose_occurrence", "occurrence": "Arm:1", "by": {"translation": [0, 40, 0]}}]
        }),
        "reset_assembly_pose" => json!({
            "description": "Takes an occurrence's pose away: it shows where it is built again; its Assembly Pose stays on. Result: occurrence, assembly_pose, reset (false when it had no pose).",
            "properties": {
                "occurrence": {"type": "string", "description": OCCURRENCE}
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "reset_assembly_pose", "occurrence": "Arm:1"}]
        }),
        "pose_by_move" => json!({
            "description": "Poses the occurrences a move_occurrence definition moves where it would put them, for this session, without adding the Move (Pose Component). Its preview is the Move's. Result: posed (uids), names.",
            "properties": {
                "def": {"type": "object", "description": "A move_occurrence feature definition: occurrences and transform"},
                "component": {"type": "string", "description": "The component the Move would be in (uid or name); the active one when left out"}
            },
            "required": ["def"],
            "examples": [{"cmd": "pose_by_move", "def": {"type": "move_occurrence", "occurrences": ["O1"], "transform": {"type": "translate_xyz", "x": 0, "y": 40, "z": 0}}}]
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
