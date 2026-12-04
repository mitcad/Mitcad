// SPDX-License-Identifier: MIT
//! The JSON Schema of the design's decimals of masses, areas and volumes
//! (mitcad#3189): the command of `core/model-api/src/physical_decimals.rs`,
//! written from its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["set_physical_decimals"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_physical_decimals" => json!({
            "description": "Sets how many decimals the design shows masses, areas and volumes with in Physical Properties and in drawing title blocks, rounded in the unit shown (1.2 kg with 2 decimals reads 1.20 kg). Saved with the design; values and calculations do not change, and a stored text such as a weighed mass is shown as written. One undo step that recomputes nothing. Result: decimals.",
            "properties": {
                "decimals": {"type": ["integer", "null"], "minimum": 0, "maximum": 6, "description": "Decimals, or null (left out) for the automatic texts"}
            },
            "required": [],
            "examples": [{"cmd": "set_physical_decimals", "decimals": 2}, {"cmd": "set_physical_decimals", "decimals": null}]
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
