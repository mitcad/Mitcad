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
    "pose_occurrences",
    "undo_pose",
    "redo_pose",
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
                // The placement schema of `transform` (mitcad#4403: an
                // angle with its unit too).
                "by": super::assembly::transform("The motion in the design's coordinates")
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
        "pose_occurrences" => json!({
            "description": "Moves occurrences that no joint, constraint or rigid group holds together from where they are shown, for this session only: a drag's release, as pose_occurrence for each, all or none. One step of the poses' history: undo_pose takes it back, and so does the application's Undo while it is the newest change. No step of the design's undo, not saved. Result: step (its number; null when by moves nothing, and nothing is posed then), occurrences (each with occurrence and assembly_pose).",
            "properties": {
                "occurrences": {"type": "array", "items": {"type": "string", "description": OCCURRENCE}, "minItems": 1, "description": "The occurrences moved together"},
                "by": super::assembly::transform("The motion in the design's coordinates")
            },
            "required": ["occurrences", "by"],
            "examples": [{"cmd": "pose_occurrences", "occurrences": ["Arm:1", "Cover:1"], "by": {"translation": [0, 40, 0]}}]
        }),
        "undo_pose" => json!({
            "description": "Takes the newest pose_occurrences back, unless a step of the design came after it (undo takes that one): each occurrence posed as it was before, or not posed. An occurrence posed otherwise since, or held by a joint now, is left as it is. Result: label, step, occurrences (uids); label and step null when there was nothing to take back.",
            "properties": {
                "step": {"type": "integer", "minimum": 1, "description": "The step to take back, also when it is not the newest; it is then not kept for redo_pose. The newest when left out"}
            },
            "required": [],
            "examples": [{"cmd": "undo_pose"}]
        }),
        "redo_pose" => json!({
            "description": "Makes the pose that undo_pose took back last again, unless a step of the design comes first (redo). Result: as undo_pose.",
            "properties": {},
            "required": [],
            "examples": [{"cmd": "redo_pose"}]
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
