// SPDX-License-Identifier: MIT
//! The JSON Schema of Optimize Design's removal of unused resources
//! (mitcad#5143): the command of `core/model-api/src/unused_resources.rs`,
//! written from its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["remove_unused_resources"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "remove_unused_resources" => json!({
            "description": "Removes items the design keeps that nothing in it uses, as the unused_resources query lists them, in one undo step (Optimize Design) that recomputes nothing. Each item is checked again: one in use (other than by the items removed with it), an unknown kind or id, or no item at all is refused and nothing is removed. A material takes its hand-set purge volumes with it. Result: removed (kind, id) and bytes, what they added to the design file.",
            "properties": {
                "items": {
                    "type": "array",
                    "minItems": 1,
                    "description": "The items to remove",
                    "items": {
                        "type": "object",
                        "properties": {
                            "kind": {"type": "string", "enum": ["library_texture", "appearance", "material", "print_profile", "sketch_block", "property_type", "cam_machine", "cam_post", "cam_holder", "table", "parameter"], "description": "The item's kind"},
                            "id": {"type": "string", "description": "The item's id as unused_resources lists it (a parameter's or a table's name, a sketch block's number)"}
                        },
                        "required": ["kind", "id"],
                        "additionalProperties": false
                    }
                }
            },
            "required": ["items"],
            "examples": [{"cmd": "remove_unused_resources", "items": [{"kind": "material", "id": "oak_copy"}, {"kind": "library_texture", "id": "wood_walnut"}]}]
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
