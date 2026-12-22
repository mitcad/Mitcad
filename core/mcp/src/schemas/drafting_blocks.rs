// SPDX-License-Identifier: MIT
//! The JSON Schemas of the block commands of 2D drafting (mitcad#4747):
//! the commands of `core/model-api/src/drafting_blocks.rs`, written from
//! their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_define_block",
    "drafting_insert_block",
    "drafting_set_attributes",
    "drafting_explode",
    "drafting_edit_block",
    "drafting_close_block",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let sheet = json!({"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the model space"});
    let point = json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2});
    let handle = json!({"type": "string", "description": "An entity's handle, hexadecimal"});
    let values = json!({"type": "object", "additionalProperties": {"type": "string"}, "description": "Attribute values by tag (any case)"});
    let spec = match name {
        "drafting_define_block" => json!({
            "description": "Defines a 2D drafting block (mitcad#4747) of entities of a drawing's model space or a sheet's paper space, in their draw order, with the base point its references are placed by; its attribute definitions (ATTDEF entities) become the values its references ask for. The entities become a reference of the new block (convert), stay (keep) or are removed (delete). One undo step. Result: drawing, block (its handle), reference (convert's).",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "name": {"type": "string", "description": "The block's name: unique (any case), at most 255 letters, none of < > / \\ \" : ; ? * | , = `"},
                "base": point,
                "handles": {"type": "array", "items": handle, "minItems": 1, "description": "The entities it is made of"},
                "originals": {"type": "string", "enum": ["convert", "keep", "delete"], "description": "What becomes of the entities; convert by default"},
                "description": {"type": "string", "description": "The block's description"}
            },
            "required": ["drawing", "name", "base", "handles"],
            "examples": [{"cmd": "drafting_define_block", "drawing": "D1", "name": "Door", "base": [0, 0], "handles": ["2A", "2B"], "originals": "convert"}]
        }),
        "drafting_insert_block" => json!({
            "description": "Inserts a reference of a 2D drafting block (mitcad#4747) on top of a drawing's model space or a sheet's paper space: its insertion point, scale, rotation and a rectangular array of copies, and its attributes' values (those left out take their defaults). The block stays one definition however many references show it. One undo step. Result: drawing, handle.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "block": {"type": "string", "description": "The block, by name or handle"},
                "at": point,
                "scale": {"oneOf": [{"type": "number"}, {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}], "description": "One scale for both directions, or [x, y]; not 0; 1 by default"},
                "rotation": {"type": "number", "description": "Radians, counter-clockwise"},
                "columns": {"type": "integer", "minimum": 1},
                "rows": {"type": "integer", "minimum": 1},
                "column_spacing": {"type": "number", "description": "Between the columns, in the reference's own directions"},
                "row_spacing": {"type": "number"},
                "values": values,
                "layer": {"type": "string", "description": "Its layer, by name or handle; left out, the current one"},
                "file": {"type": "string", "description": "A .dxf, .dwg or .mitcad file the block is taken from by its name there, copied in with what it needs (mitcad#5810). File IO: MCP refuses it; leave it out"},
                "base": {"type": "string", "description": "The design's folder a relative file is read against. Goes with file; leave it out"},
                "file_drawing": {"type": "string", "description": "The drawing of a .mitcad file holding the block, by id or name. Goes with file; leave it out"}
            },
            "required": ["drawing", "block", "at"],
            "examples": [{"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door", "at": [100, 0], "scale": 2, "rotation": 0.5, "values": {"NUMBER": "D7"}}]
        }),
        "drafting_set_attributes" => json!({
            "description": "Sets attribute values of a 2D drafting block reference by tag (mitcad#4747). One undo step. Result: drawing, handle.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handle": handle,
                "values": values
            },
            "required": ["drawing", "handle", "values"],
            "examples": [{"cmd": "drafting_set_attributes", "drawing": "D1", "handle": "2C", "values": {"NUMBER": "D8"}}]
        }),
        "drafting_explode" => json!({
            "description": "Explodes 2D drafting block references (mitcad#4747) into their blocks' entities, placed where the references show them, every copy of an array, keeping the look: an entity on layer 0 goes onto the reference's layer and by-block properties become the reference's; attribute values become texts. One undo step. Result: drawing, handles (the new entities).",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handles": {"type": "array", "items": handle, "minItems": 1, "description": "The block references"}
            },
            "required": ["drawing", "handles"],
            "examples": [{"cmd": "drafting_explode", "drawing": "D1", "handles": ["2C"]}]
        }),
        "drafting_edit_block" => json!({
            "description": "Opens a 2D drafting block for editing in place (mitcad#4747): its entities are copied into the space where a reference shows them (reference), or at the block's own coordinates (block), to edit with every drafting command; the reference is hidden and the rest of the space faded until drafting_close_block. One block at a time. One undo step. Result: drawing, editing.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "reference": handle,
                "block": {"type": "string", "description": "The block, by name or handle, instead of a reference"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_edit_block", "drawing": "D1", "reference": "2C"}]
        }),
        "drafting_close_block" => json!({
            "description": "Closes the 2D drafting block edited in place (mitcad#4747): saved, its working entities and those drawn since it opened become the block's entities and every reference follows; or discarded. Either way they leave the space. One undo step. Result: drawing, block, saved.",
            "properties": {
                "drawing": drawing,
                "save": {"type": "boolean", "description": "Save the changes (the default), or discard them"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_close_block", "drawing": "D1", "save": true}]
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
