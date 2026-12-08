// SPDX-License-Identifier: MIT
//! The JSON Schemas of an assembly's datums and patterns of components
//! (mitcad#3657): the commands of `core/model-api/src/assembly_policy.rs`,
//! written from their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["release_pattern_copy", "freeze_datum"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "release_pattern_copy" => json!({
            "description": "Releases one copy made by a Rectangular, Circular or Path Pattern, a Mirror or a Pattern at Points of components: it becomes an ordinary occurrence at its current placement, which can be moved, jointed, deleted or made unique, and the pattern no longer makes it, also after its quantities change. One undo step; undo gives the copy back to the pattern. Result: occurrence, name, pattern.",
            "properties": {
                "occurrence": {"type": "string", "description": "The copy: an occurrence uid (O7), name (Bolt:3) or path from the root (O1/O7)"}
            },
            "required": ["occurrence"],
            "examples": [{"cmd": "release_pattern_copy", "occurrence": "O7"}]
        }),
        "freeze_datum" => json!({
            "description": "Freeze in Place: a construction plane, axis or point that references other components' geometry is fixed where it is now and keeps no reference to them, so it stays when they are deleted. One undo step. Result: feature.",
            "properties": {
                "feature": {"type": "string", "description": "The construction plane, axis or point (F4)"}
            },
            "required": ["feature"],
            "examples": [{"cmd": "freeze_datum", "feature": "F4"}]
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
