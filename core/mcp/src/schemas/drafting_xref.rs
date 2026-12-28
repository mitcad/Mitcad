// SPDX-License-Identifier: MIT
//! The JSON Schemas of the external references of 2D drafting
//! (mitcad#4755): the commands of `core/model-api/src/drafting_xref.rs`
//! an external client may run, written from their fields as [`super`]
//! writes the others. Attach, reload and bind read the reference's file
//! and have none. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order. Since
/// mitcad#5215 clipping, the clip frame and opening and discarding a
/// reference edited in place; saving it back and Open Reference read or
/// write files and have none.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_detach_xref",
    "drafting_set_visibility_state",
    "drafting_clip_xref",
    "drafting_set_clip_frame",
    "drafting_edit_xref",
    "drafting_close_xref_edit",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_detach_xref" => json!({
            "description": "Detaches an external reference of a drawing's 2D drafting (mitcad#4755), one undo step: its block, every reference of it in the spaces and the blocks, and the layers, styles and blocks its drawing brought that nothing else uses go. Result: drawing, xref (the block's handle), references (how many went).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "xref": {"type": "string", "description": "The external reference, by name or handle"}
            },
            "required": ["drawing", "xref"],
            "examples": [{"cmd": "drafting_detach_xref", "drawing": "D1", "xref": "Site"}]
        }),
        "drafting_set_visibility_state" => json!({
            "description": "Sets the visibility state a dynamic block's reference shows (mitcad#4755), one undo step: the reference then shows a new anonymous block of the dynamic block's entities that the state shows; the state's name is written into the reference's own record, or MitCad's extended data when it has none. Its other dynamic values (distances, flips, mitcad#5191) are kept. The states: drafting_dynamic_blocks. Result: drawing, reference, state, representation (the anonymous block), record, reset.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "reference": {"type": "string", "description": "The dynamic block's reference, by its handle"},
                "state": {"type": "string", "description": "The visibility state, by its name (any case)"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the reference is in its paper space; left out, in the model space"}
            },
            "required": ["drawing", "reference", "state"],
            "examples": [{"cmd": "drafting_set_visibility_state", "drawing": "D1", "reference": "2A0", "state": "Open"}]
        }),
        "drafting_clip_xref" => json!({
            "description": "Clips a block reference or an external reference of a drawing's 2D drafting (mitcad#5215), one undo step: a new boundary (two points: a rectangle's corners; three or more: a polygon whose sides do not cross) in the space's coordinates replaces an old one and is kept in the reference's block coordinates, so it moves, turns and scales with the reference; the reference then shows only what lies inside it (outside with invert), curves and fills cut at the boundary. Without a boundary: on turns clipping on or off (the boundary kept), invert inverts the reference's own boundary, delete takes it out, generate_polyline draws it as a closed polyline on the current layer. Result: drawing, reference, clip (boundary in block coordinates, inverted, on; null without one), polyline.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the reference is in its paper space; left out, in the model space"},
                "reference": {"type": "string", "description": "The block reference or external reference, by its handle"},
                "boundary": {"type": "array", "minItems": 2, "items": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2}, "description": "A new boundary in the space's coordinates: two corners of a rectangle, or three or more points of a polygon"},
                "invert": {"type": "boolean", "description": "Keep what lies outside the boundary; without a boundary, the reference's own boundary inverted (true) or not"},
                "on": {"type": "boolean", "description": "Clipping on or off, the boundary kept"},
                "delete": {"type": "boolean", "description": "Take the boundary out"},
                "generate_polyline": {"type": "boolean", "description": "Draw the boundary as a closed polyline"}
            },
            "required": ["drawing", "reference"],
            "examples": [
                {"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "boundary": [[0, 0], [40, 30]]},
                {"cmd": "drafting_clip_xref", "drawing": "D1", "reference": "2A0", "on": false}
            ]
        }),
        "drafting_set_clip_frame" => json!({
            "description": "Sets a drawing's clip frame (mitcad#5215), one undo step: whether the boundaries of clipped references are drawn, on the reference's layer: hidden (not shown), plotted (shown and plotted) or shown (shown, not plotted: a new drawing's). Written to and read from DXF and DWG files. Result: drawing, frame.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "frame": {"type": "string", "enum": ["hidden", "plotted", "shown"], "description": "The clip frame"}
            },
            "required": ["drawing", "frame"],
            "examples": [{"cmd": "drafting_set_clip_frame", "drawing": "D1", "frame": "plotted"}]
        }),
        "drafting_edit_xref" => json!({
            "description": "Opens an external reference of a drawing's 2D drafting for editing in place (mitcad#5215), one undo step: the reference is hidden and its entities copied into the space where it shows them as the working set; every other entity of the drawing is locked (drawn faded, snapped to, but not selected, changed or erased) until drafting_close_xref_edit. A nested reference is reached through nested. Saving it back writes the reference's file, which MCP refuses; MCP may discard the edit. Result: drawing, editing (block, name, path, reference, working).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): the reference is in its paper space; left out, in the model space"},
                "reference": {"type": "string", "description": "The external reference picked, by its handle in the space"},
                "nested": {"type": "array", "items": {"type": "string"}, "description": "Nested references under it to go through, outermost first, by their handles in the blocks holding them; the last is edited"},
                "base": {"type": "string", "description": "The design's folder, to check the reference's file first. File IO: MCP refuses it; leave it out"},
                "unsaved": {"type": "array", "items": {"type": "string"}, "description": "Drawing files open with changes not saved, which are refused; the app gives them"}
            },
            "required": ["drawing", "reference"],
            "examples": [{"cmd": "drafting_edit_xref", "drawing": "D1", "reference": "2A0"}]
        }),
        "drafting_close_xref_edit" => json!({
            "description": "Closes the external reference edited in place in a drawing's 2D drafting (mitcad#5215), one undo step. save false discards the changes and writes nothing. Save (the default) writes the working set back into the reference's file and reloads every reference of it: file IO, which MCP refuses; give save false. Result: drawing, saved (null when discarded).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "save": {"type": "boolean", "description": "Save back (the default, file IO: refused through MCP) or discard (false)"},
                "base": {"type": "string", "description": "The design's folder, which Save needs. File IO: MCP refuses it; leave it out"},
                "leave_out_bodies": {"type": "boolean", "description": "Save also without the 3D content of a .dwg that cannot be put back into it unchanged (default false: such a save is refused, nothing written)"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_close_xref_edit", "drawing": "D1", "save": false}]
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
