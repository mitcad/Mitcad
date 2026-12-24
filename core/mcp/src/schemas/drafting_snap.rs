// SPDX-License-Identifier: MIT
//! The JSON Schema of a drawing's snap settings (mitcad#4738): the command
//! of `core/model-api/src/drafting_snap.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_snap_settings"];

/// The object snaps, as the API names them.
const SNAP_KINDS: [&str; 14] = [
    "endpoint",
    "midpoint",
    "center",
    "node",
    "quadrant",
    "intersection",
    "apparent_intersection",
    "extension",
    "insertion",
    "perpendicular",
    "tangent",
    "nearest",
    "parallel",
    "origin",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_snap_settings" => json!({
            "description": "Sets a drawing's snaps (mitcad#4738) in one undo step: whether the running object snaps are on and which run, object snap tracking, polar tracking and its increment angle, ortho, and snapping to the grid with its spacing. They hold in the drawing's model space and its sheets' paper spaces, for clicks in the view and the drafting_snap query. Fields left out keep theirs. Result: drawing, snaps.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "object_snaps": {"type": "boolean", "description": "The running object snaps are on"},
                "running": {"type": "array", "items": {"type": "string", "enum": SNAP_KINDS}, "description": "The running object snaps"},
                "tracking": {"type": "boolean", "description": "Object snap tracking: points acquired by resting on them send horizontal and vertical paths"},
                "polar": {"type": "boolean", "description": "Polar tracking from the base point"},
                "polar_angle": {"type": "number", "exclusiveMinimum": 0, "description": "The polar increment angle, radians"},
                "ortho": {"type": "boolean", "description": "Ortho: points held to the axes through the base point"},
                "grid_snap": {"type": "boolean", "description": "Snap to the grid where nothing else holds"},
                "grid": {"type": "array", "items": {"type": "number", "exclusiveMinimum": 0}, "minItems": 2, "maxItems": 2, "description": "The grid's spacing along x and y, in the space's unit"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_snap_settings", "drawing": "D1", "running": ["endpoint", "midpoint", "intersection"], "polar_angle": 0.5235987755982988}]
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
