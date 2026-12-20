// SPDX-License-Identifier: MIT
//! The JSON Schemas of annotation scaling in 2D drafting (mitcad#4901):
//! the commands of `core/model-api/src/drafting_annotation.rs`, written
//! from their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_annotation_scale",
    "drafting_scale_list",
    "drafting_object_scales",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let scales = json!({"type": "array", "items": {"type": "string"}});
    let spec = match name {
        "drafting_annotation_scale" => json!({
            "description": "Sets a drawing's current annotation scale ($CANNOSCALE, mitcad#4901) in one undo step: a scale of its scale list, by name or ratio. New text, dimensions, leaders, hatches and block references of an annotative style or block take it, and the model space's own view shows their representations at it. Result: drawing, scales, current, own_list.",
            "properties": {
                "drawing": drawing,
                "scale": {"type": "string", "description": "A scale of the list, by name or ratio (1:50)"}
            },
            "required": ["drawing", "scale"],
            "examples": [{"cmd": "drafting_annotation_scale", "drawing": "D1", "scale": "1:50"}]
        }),
        "drafting_scale_list" => json!({
            "description": "Edits a drawing's scale list (mitcad#4901) in one undo step: the standard list of its measurement back first (reset), then scales added (typed 1:25 or 3/8\" = 1'-0\") and taken out by name. The current annotation scale is not taken out; objects keep their representations. Result: drawing, scales, current, own_list.",
            "properties": {
                "drawing": drawing,
                "add": scales.clone(),
                "remove": scales,
                "reset": {"type": "boolean", "description": "The standard list of the drawing's measurement back first"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_scale_list", "drawing": "D1", "add": ["1:25"]}]
        }),
        "drafting_object_scales" => json!({
            "description": "Edits the annotation scales of entities of a drawing's space (mitcad#4901) in one undo step: makes them annotative at the current scale or not, adds scales of the list, takes scales (each keeps one), and puts moved representations back at the default one's place, in that order. Entities not annotative are passed over. Result: drawing, changed, skipped, entities (handle, annotative, scales).",
            "properties": {
                "drawing": drawing,
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; else the model space"},
                "handles": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "Entities' handles (hexadecimal digits)"},
                "annotative": {"type": "boolean", "description": "Makes them annotative at the current scale, or not"},
                "add": scales.clone(),
                "remove": scales,
                "reset_positions": {"type": "boolean", "description": "Every representation back at its default one's place"}
            },
            "required": ["drawing", "handles"],
            "examples": [{"cmd": "drafting_object_scales", "drawing": "D1", "handles": ["2A"], "add": ["1:5", "1:10"]}]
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
