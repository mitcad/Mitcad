// SPDX-License-Identifier: MIT
//! The JSON Schema of Detach from Library of sheet rules (mitcad#6984): the
//! one command of `core/model-api/src/sheet_rules_library.rs` that reads and
//! writes no file, written from its fields as [`super`] writes the others.
//! The drift test `core/model-tests/api/src/mcp_schema_tests.rs` checks it
//! against the API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["sheet_rules_library.detach"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "sheet_rules_library.detach" => json!({
            "description": "Detach from Library: sheet rules of the design that came from a library forget where they came from and are never offered its changes. Their values stay. One undo step. Result: features.",
            "properties": {
                "feature": {"type": "string", "description": "The sheet_rules feature, by uid (F2)"}
            },
            "required": ["feature"],
            "examples": [{"cmd": "sheet_rules_library.detach", "feature": "F2"}]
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
