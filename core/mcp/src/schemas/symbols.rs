// SPDX-License-Identifier: MIT
//! The JSON Schemas of the Symbol Library's commands (mitcad#6225): the
//! commands of `core/model-api/src/symbols.rs`, written from their fields
//! as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API. `symbol.import` and `symbol.export` name a file, which an external
//! client cannot: they have none.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "symbol.add",
    "symbol.place",
    "symbol.update",
    "symbol.edit",
    "symbol.delete",
    "symbol.copy",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "A drawing, by id (D1) or name"});
    let sheet = json!({"type": "integer", "minimum": 0, "description": "A sheet of the drawing (from 0): its paper space; left out, the model space"});
    let sketch = json!({"type": "string", "description": "A 2D sketch's feature id (F1)"});
    let point = json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2});
    let handle = json!({"type": "string", "description": "An entity's handle, hexadecimal"});
    let own = json!({"type": "string", "enum": ["design", "my"], "description": "This Design's library (design) or My Library (my)"});
    let any = json!({"type": "string", "enum": ["design", "my", "mitcad"], "description": "This Design's library (design), My Library (my) or MitCad's (mitcad)"});
    let ids = json!({"type": "array", "items": {"type": "string"}, "description": "The symbols' ids, as the symbols query lists them"});
    let clash = json!({"type": "string", "enum": ["refuse", "replace", "keep_both", "skip"], "description": "What becomes of a symbol whose name the library has: refused (the default), it replaces the library's, it gets a free name, or it is left out"});
    let spec = match name {
        "symbol.add" => json!({
            "description": "Export as Symbol: saves 2D geometry of a sketch (sketch and items) or of a drawing (drawing, sheet and handles) in a symbol library, where it is found by its name, group and search words and placed again with symbol.place. What was drawn stays as it is. One undo step for This Design; My Library is outside the design's undo. Result: library, id, version, name, group, words, size, base, replaced, left_out.",
            "properties": {
                "library": own,
                "name": {"type": "string", "description": "The symbol's name, unique in its library (any case)"},
                "group": {"type": "string", "description": "Its group; / makes a subgroup. Left out, a replaced symbol keeps its own"},
                "words": {"type": "string", "description": "Search words besides the name. Left out, a replaced symbol keeps its own"},
                "size": {"type": "string", "enum": ["true", "paper"], "description": "true (the default, or the replaced symbol's own): drawn at its real size; paper: the same size on paper at every scale"},
                "base": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "The base point, in the selection's coordinates; its middle when left out"},
                "replace": {"type": "boolean", "description": "Replaces the library's symbol of that name, refused else; symbols placed before do not change"},
                "sketch": sketch,
                "items": {"type": "array", "items": {"type": "string"}, "description": "The sketch's points, curves and texts (p3, c4, t5)"},
                "drawing": drawing,
                "sheet": sheet,
                "handles": {"type": "array", "items": handle, "description": "The drawing's entities"}
            },
            "required": ["name"],
            "examples": [{"cmd": "symbol.add", "drawing": "D1", "handles": ["2A", "2B"], "name": "Pump", "group": "Hydraulic", "size": "paper", "base": [0, 0]}]
        }),
        "symbol.place" => json!({
            "description": "Places a symbol of a library with its base point at a point of a sketch or of a drawing. In a drawing it is a block reference, with a view of a sheet beside it at that view's scale unless the symbol has its size on paper; in a sketch an instance of a sketch block, without the texts, hatches and attributes a sketch block cannot hold (left_out). One undo step. Result in a drawing: drawing, handle, block, view_scale, symbol; in a sketch: the sketch edit's with block, instance, left_out, symbol.",
            "properties": {
                "symbol": {"type": "string", "description": "library:name or library:id (mitcad:Lamp), or a name alone, looked up in This Design, My Library and MitCad in that order"},
                "at": point,
                "angle": {"type": "number", "description": "Radians, counter-clockwise"},
                "sketch": sketch,
                "drawing": drawing,
                "sheet": sheet,
                "values": {"type": "object", "additionalProperties": {"type": "string"}, "description": "Attribute values by tag, in a drawing; those left out take their defaults"}
            },
            "required": ["symbol", "at"],
            "examples": [{"cmd": "symbol.place", "symbol": "mitcad:Lamp", "drawing": "D1", "at": [50, 40], "values": {"TAG": "H1"}}]
        }),
        "symbol.update" => json!({
            "description": "Update from Library: brings a placed symbol up to the form its library has now, for every reference of its block in the drawing, or every instance in the design's sketches. Placed symbols never change without it. One undo step. Result: updated (false when it was up to date), symbol; in a sketch also lost (constraints and dimensions on geometry that is gone) and left_out.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handle": handle,
                "sketch": sketch,
                "instance": {"type": "string", "description": "The sketch's block instance (k3)"}
            },
            "examples": [{"cmd": "symbol.update", "drawing": "D1", "handle": "2C"}]
        }),
        "symbol.edit" => json!({
            "description": "Changes the name, group or search words of symbols in This Design or My Library; those left out stay. Result: symbols.",
            "properties": {
                "library": own,
                "ids": ids,
                "name": {"type": "string", "description": "A new name, of one symbol"},
                "group": {"type": "string", "description": "Their group; / makes a subgroup; empty for none"},
                "words": {"type": "string", "description": "Search words"}
            },
            "required": ["library", "ids"],
            "examples": [{"cmd": "symbol.edit", "library": "design", "ids": ["a1b2"], "group": "Hydraulic/Pumps"}]
        }),
        "symbol.delete" => json!({
            "description": "Deletes symbols of This Design or My Library; those placed stay. Result: deleted.",
            "properties": {"library": own, "ids": ids},
            "required": ["library", "ids"],
            "examples": [{"cmd": "symbol.delete", "library": "design", "ids": ["a1b2"]}]
        }),
        "symbol.copy" => json!({
            "description": "Copies symbols from a library into This Design or My Library. Result: added, replaced, skipped.",
            "properties": {"from": any, "ids": ids, "to": own, "clash": clash},
            "required": ["from", "ids", "to"],
            "examples": [{"cmd": "symbol.copy", "from": "design", "ids": ["a1b2"], "to": "my"}]
        }),
        _ => return None,
    };
    Some(spec)
}
