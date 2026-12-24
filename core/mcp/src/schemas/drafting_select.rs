// SPDX-License-Identifier: MIT
//! The JSON Schema of the drafting selection (mitcad#4739): the command of
//! `core/model-api/src/drafting_select.rs`, written from its fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_select"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let point = json!({"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2});
    let spec = match name {
        "drafting_select" => json!({
            "description": "Changes the selection of a drawing's model space or a sheet's paper space (mitcad#4739), which a drafting command started takes: a click (the entity nearest to at within tolerance; cycle goes through overlapping ones, nearest first), a window (wholly inside) or crossing (touching) by corners through the spatial index, all, previous (what the last command took), clear, or set, add and remove by handles; filter (Quick Select, mitcad#5216: the entities of a type meeting a condition on one property) and similar (Select Similar: every entity of the type of handles, or of the selection, alike in compare). rule mitcad (the default): a click replaces the selection, ctrl or shift toggles; classic: a click adds, shift removes. While a command asks for a selection there, clicks and windows add. Entities hidden, on a layer off or frozen, or on a locked layer are never selected. No undo step. Result: count, handles (the first 1000), previous, selecting; a click's picked and under, a window's kind and found, a filter's or similar's found.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the model space"},
                "how": {"type": "string", "enum": ["click", "window", "all", "previous", "clear", "set", "add", "remove"]},
                "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "A click's point, in the space's unit"},
                "tolerance": {"type": "number", "minimum": 0, "description": "How far from at an entity is taken, in the space's unit (the view: 5 pixels)"},
                "cycle": {"type": "integer", "minimum": 0, "description": "Which of the entities under the click, from 0, nearest first, around again past the last"},
                "replacing": {"type": "string", "description": "The handle a cycled click takes the place of"},
                "corners": {"type": "array", "items": point, "minItems": 2, "maxItems": 2, "description": "A window's corners: where the drag started and ended"},
                "kind": {"type": "string", "enum": ["window", "crossing"], "description": "Left out: a window when the drag goes right, a crossing when it goes left"},
                "ctrl": {"type": "boolean", "description": "Ctrl (Cmd on macOS) held"},
                "shift": {"type": "boolean", "description": "Shift held"},
                "rule": {"type": "string", "enum": ["mitcad", "classic"], "description": "The click rule; mitcad by default"},
                "handles": {"type": "array", "items": {"type": "string"}, "description": "For set, add and remove; how similar: the entities whose like are selected (left out, the selection)"},
                "filter": {
                    "type": "object",
                    "description": "how filter (Quick Select, mitcad#5216): the entities of a type that meet a condition on one property. Values are typed as the command line reads them, in the space's unit and the drawing's formats; names and texts in any case",
                    "properties": {
                        "scope": {"type": "string", "enum": ["space", "selection"], "description": "What it applies to: every entity of the space (the default) or the selection there is"},
                        "type": {"type": "string", "description": "The DXF type (CIRCLE, INSERT, TEXT); left out or multiple, every type"},
                        "property": {"type": "string", "description": "layer, color, linetype, lineweight, linetype_scale, transparency; name (a block reference's block, a hatch's pattern, an image's definition); style (a text's, a dimension's, a leader's); or one of the type's own values as the drafting_properties query gives them (radius, height, rotation); left out, every entity of the type"},
                        "operator": {"type": "string", "enum": ["equals", "not_equal", "greater_than", "less_than", "wildcard", "select_all"], "description": "greater_than and less_than compare numbers, line weights and transparencies; wildcard matches names and texts (* any characters, ? one, several patterns separated by commas); equals by default"},
                        "value": {"type": ["string", "number"], "description": "The value compared with: a color as ByLayer, ByBlock, a color's name, 1 to 255 or #rrggbb; a line weight in millimeters, ByLayer, ByBlock or Default; a transparency 0 to 90"},
                        "apply": {"type": "string", "enum": ["include", "exclude", "append"], "description": "include (the default): what meets it is the new selection; exclude: what of the type does not; append: what meets it is added to the selection"},
                        "append": {"type": "boolean", "description": "What include or exclude finds is added to the selection instead of replacing it (false by default)"}
                    },
                    "additionalProperties": false
                },
                "compare": {"type": "array", "items": {"type": "string", "enum": ["color", "layer", "linetype", "linetype_scale", "lineweight", "plot_style", "object_style", "name"]}, "description": "how similar (Select Similar): the properties compared besides the type; left out, layer and name"}
            },
            "required": ["drawing", "how"],
            "examples": [
                {"cmd": "drafting_select", "drawing": "D1", "how": "window", "corners": [[0, 0], [100, 50]]},
                {"cmd": "drafting_select", "drawing": "D1", "how": "click", "at": [10, 0], "tolerance": 0.5, "shift": true},
                {"cmd": "drafting_select", "drawing": "D1", "how": "filter", "filter": {"type": "CIRCLE", "property": "layer", "operator": "equals", "value": "Holes", "apply": "include"}},
                {"cmd": "drafting_select", "drawing": "D1", "how": "similar", "handles": ["2A"], "compare": ["layer", "name"]}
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
