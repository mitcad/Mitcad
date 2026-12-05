// SPDX-License-Identifier: MIT
//! The JSON Schema of how the design shows lengths (mitcad#3252): the
//! command of `core/model-api/src/length_display.rs`, written from its
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["set_length_display"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "set_length_display" => json!({
            "description": "Sets how the design shows lengths in sketch dimension values and Measure: decimals of its length unit (the default), fractional inches (122 1/2\") or feet and fractional inches (10' 2 1/2\"), rounded to 1/64 inch. Saved with the design; the length unit, stored lengths, expressions and values do not change. One undo step that recomputes nothing. Result: display.",
            "properties": {
                "display": {"type": "string", "enum": ["decimal", "fractional_inches", "feet_inches"], "description": "How lengths are shown"}
            },
            "required": ["display"],
            "examples": [{"cmd": "set_length_display", "display": "fractional_inches"}, {"cmd": "set_length_display", "display": "decimal"}]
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
