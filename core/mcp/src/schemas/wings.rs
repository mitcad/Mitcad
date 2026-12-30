// SPDX-License-Identifier: MIT
//! The JSON Schema of the edits of a wing's sections (mitcad#7196): the
//! command of `core/model-api/src/wings.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["edit_wing_sections", "nest_wing_production"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "edit_wing_sections" => json!({
            "description": "Edits the sections of a Wing, each a panel and the station at its outer end, keeping the formulas, parameters and names of what the edit does not touch. A wing with one panel in span and tip_chord becomes one with sections, its panel p1. add: a section outside the last; insert: one before `section`, at half its span; split: the panel in two at at_ratio, the shape kept (each part has its part of an elliptical chord distribution), `section` the outer part; remove; duplicate: a copy after it with values of its own; rename: name and station_name; move: to the place `to`; copy_profile: an own airfoil with the values of the station `from`; reset_profile: the airfoil of the previous station or the root again. An edit the wing cannot have is refused and changes nothing. One undo step. Result: section (the one to go on with: the new one, the one edited, or the neighbor of one removed), parameters, and user_parameters, notes and warnings when there are any.",
            "properties": {
                "uid": {"type": "string", "description": "The wing, by uid (F2)"},
                "op": {"type": "string", "enum": ["add", "insert", "split", "remove", "duplicate", "rename", "move", "copy_profile", "reset_profile"], "description": "The edit"},
                "section": {"type": "string", "pattern": "^(root|p[1-9][0-9]*)$", "description": "The section by its id (p2); every edit but add needs it. The root only to rename its station"},
                "at_ratio": {"type": ["number", "string"], "default": 0.5, "description": "split: where, as a share of the panel's span from its inner end: 0.25, \"25 %\" or an expression"},
                "name": {"type": "string", "description": "rename: the panel's name; empty: the automatic one again"},
                "station_name": {"type": "string", "description": "rename: the station's name; empty: the automatic one again"},
                "to": {"type": "integer", "minimum": 0, "description": "move: the section's place in the order, 0 next to the root"},
                "from": {"type": "string", "pattern": "^(root|p[1-9][0-9]*)$", "description": "copy_profile: the station whose airfoil is copied"},
                "profile": {"type": "string", "enum": ["previous", "root"], "description": "reset_profile: the station whose airfoil the section follows"}
            },
            "required": ["uid", "op"],
            "examples": [
                {"cmd": "edit_wing_sections", "uid": "F1", "op": "add"}
            ]
        }),
        "nest_wing_production" => json!({
            "description": "Nests the flat parts of a Wing Structure on sheets, one nest for each material, thickness and grain, named by them; the grain runs along the sheet's width. Run again after an edit it nests the same nests again and deletes those of groups that are gone. Result: nests (each as nest_parts gives it, with name and marks) and removed (names).",
            "properties": {
                "uid": {"type": "string", "description": "The Wing Structure, by uid (F2)"},
                "width": {"type": ["number", "string"], "description": "The sheets' width, along the grain, mm or an expression"},
                "height": {"type": ["number", "string"], "description": "The sheets' height, mm or an expression"},
                "spacing": {"type": ["number", "string"], "description": "Between parts; 6 mm when left out"},
                "edge": {"type": ["number", "string"], "description": "Between a part and the sheet's edge; 10 mm when left out"}
            },
            "required": ["uid", "width", "height"],
            "examples": [
                {"cmd": "nest_wing_production", "uid": "F2", "width": 1000, "height": 300}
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
