// SPDX-License-Identifier: MIT
//! The JSON Schemas of 2D drafting's layers, line types, line weights,
//! colors and Properties palette (mitcad#4743): the commands of
//! `core/model-api/src/drafting_layers.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "drafting_add_layer",
    "drafting_edit_layer",
    "drafting_current_layer",
    "drafting_isolate_layers",
    "drafting_unisolate_layers",
    "drafting_layer_previous",
    "drafting_match_layer",
    "drafting_load_linetype",
    "drafting_line_display",
    "drafting_viewport_layers",
    "drafting_set_properties",
    "drafting_match_properties",
    "drafting_delete_layers",
    "drafting_merge_layers",
    "drafting_layer_state",
    "drafting_all_layers",
    "drafting_set_variables",
];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let drawing = json!({"type": "string", "description": "The drawing, by id (D1) or name"});
    let sheet = json!({"type": "integer", "minimum": 0, "description": "A sheet (from 0): the entities of its paper space; left out, of the drawing's model space"});
    let layer = json!({"type": "string", "description": "A layer, by name (any case) or handle"});
    let handles = json!({"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "Entities' handles (hexadecimal digits)"});
    let entity =
        json!({"type": "string", "description": "An entity's handle (hexadecimal digits)"});
    let color = json!({"description": "A color: 1 to 255 (the standard index colors), \"#rrggbb\" (a true color); for an entity also 256 (by layer) or 0 (by block)", "oneOf": [{"type": "integer", "minimum": 0, "maximum": 256}, {"type": "string", "pattern": "^#[0-9a-fA-F]{6}$"}]});
    let lineweight = json!({"type": "integer", "description": "A line weight in hundredths of a millimetre, one of 0, 5, 9, 13, 15, 18, 20, 25, 30, 35, 40, 50, 53, 60, 70, 80, 90, 100, 106, 120, 140, 158, 200, 211; -3 the default; for an entity also -1 (by layer) or -2 (by block)"});
    let names =
        |what: &str| json!({"type": "array", "items": {"type": "string"}, "description": what});
    let spec = match name {
        "drafting_add_layer" => json!({
            "description": "Adds a layer to a drawing's 2D drafting (mitcad#4743), white, continuous, the default line weight, on, thawed, unlocked, plotted, in one undo step. A name is refused when empty, longer than 255 letters, with one of < > / \\ \" : ; ? * | , = ` or another layer's (without case). Result: drawing, layer (its handle), name.",
            "properties": {
                "drawing": drawing,
                "name": {"type": "string", "description": "Its name; left out, the next free LayerN"},
                "current": {"type": "boolean", "description": "Make it the current layer"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls", "current": true}]
        }),
        "drafting_edit_layer" => json!({
            "description": "Changes a layer of a drawing's 2D drafting (mitcad#4743) in one undo step: the fields given, checked all first. Layer 0 keeps its name; the current layer is not frozen and a frozen layer is not made current. A change of its state (not of its name or description) can be taken back with drafting_layer_previous. Result: drawing, layer.",
            "properties": {
                "drawing": drawing,
                "layer": layer,
                "name": {"type": "string", "description": "A new name"},
                "color": color,
                "linetype": {"type": "string", "description": "A line type the drawing has loaded, by name or handle"},
                "lineweight": lineweight,
                "transparency": {"type": "integer", "minimum": 0, "maximum": 90, "description": "Its transparency in percent (mitcad#5224)"},
                "on": {"type": "boolean", "description": "Its entities drawn"},
                "frozen": {"type": "boolean", "description": "Its entities neither drawn nor regenerated"},
                "locked": {"type": "boolean", "description": "Its entities drawn faded, snapped to, not edited"},
                "plot": {"type": "boolean", "description": "Its entities plotted"},
                "description": {"type": "string"},
                "current": {"type": "boolean", "description": "Make it the current layer"},
                "plot_style": {"type": "string", "description": "Its named plot style, by name, in a drawing of named plot styles (mitcad#5225; a name the drawing lacks is added); empty for none"}
            },
            "required": ["drawing", "layer"],
            "examples": [{"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls", "color": 1, "linetype": "DASHED", "lineweight": 35}]
        }),
        "drafting_current_layer" => json!({
            "description": "Makes a layer of a drawing's 2D drafting current (mitcad#4743), the layer new entities are drawn on, in one undo step: a layer by name or handle, or the layer of an entity (of sheet's paper space, else the model space). A frozen layer is refused. Result: drawing, layer.",
            "properties": {
                "drawing": drawing,
                "layer": layer,
                "entity": entity,
                "sheet": sheet
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_current_layer", "drawing": "D1", "layer": "Walls"}]
        }),
        "drafting_isolate_layers" => json!({
            "description": "Isolates layers of a drawing's 2D drafting (mitcad#4743) in one undo step: the layers given and those of the entities given on and thawed, every other layer off; the current layer becomes the first of them unless it is one. The states before the first isolation are kept for drafting_unisolate_layers. Result: drawing, layers (their handles).",
            "properties": {
                "drawing": drawing,
                "layers": names("Layers to keep on, by name or handle"),
                "handles": {"type": "array", "items": {"type": "string"}, "description": "And the layers of these entities"},
                "sheet": sheet
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_isolate_layers", "drawing": "D1", "layers": ["Walls"]}]
        }),
        "drafting_unisolate_layers" => json!({
            "description": "Gives a drawing's layers back the states they had before drafting_isolate_layers (mitcad#4743), in one undo step; refused when no layers are isolated. Result: drawing.",
            "properties": {"drawing": drawing},
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_unisolate_layers", "drawing": "D1"}]
        }),
        "drafting_layer_previous" => json!({
            "description": "Layer Previous (mitcad#4743): gives a drawing's layers back the states (on, frozen, locked, plot, color, line type, line weight) and the current layer they had before the last change of their states in this session, in one undo step; names and new layers stay. Result: drawing, previous (how many more steps back there are).",
            "properties": {"drawing": drawing},
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_layer_previous", "drawing": "D1"}]
        }),
        "drafting_match_layer" => json!({
            "description": "Layer Match (mitcad#4743): moves entities of a drawing's model space, or with sheet of that sheet's paper space, onto a layer given by name or handle, or onto another entity's layer, in one undo step. Entities on a locked layer are refused. Result: drawing, layer, handles.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handles": handles,
                "layer": layer,
                "entity": entity
            },
            "required": ["drawing", "handles"],
            "examples": [{"cmd": "drafting_match_layer", "drawing": "D1", "handles": ["2A"], "layer": "Walls"}]
        }),
        "drafting_load_linetype" => json!({
            "description": "Loads line types from the drawing's line type library (mitcad#4743; the ISO set for a metric drawing, the imperial one for inches and feet) by name, in one undo step; one the drawing has already stays. Result: drawing, linetypes (their handles).",
            "properties": {
                "drawing": drawing,
                "names": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "Line type names of the library (drafting_layers lists them)"}
            },
            "required": ["drawing", "names"],
            "examples": [{"cmd": "drafting_load_linetype", "drawing": "D1", "names": ["HIDDEN"]}]
        }),
        "drafting_line_display" => json!({
            "description": "Sets a drawing's line type scales and whether line weights are shown (mitcad#4743), in one undo step. Result: drawing, ltscale, celtscale, lineweights_shown.",
            "properties": {
                "drawing": drawing,
                "ltscale": {"type": "number", "exclusiveMinimum": 0, "description": "The global line type scale: every line type's dashes"},
                "celtscale": {"type": "number", "exclusiveMinimum": 0, "description": "The line type scale new entities take"},
                "lineweights_shown": {"type": "boolean", "description": "Line weights shown on the screen (they always plot)"}
            },
            "required": ["drawing"],
            "examples": [{"cmd": "drafting_line_display", "drawing": "D1", "ltscale": 2, "lineweights_shown": true}]
        }),
        "drafting_viewport_layers" => json!({
            "description": "Freezes or thaws layers in one model space viewport only (mitcad#4743), in one undo step: its view's frozen_layers. Result: drawing, view, frozen_layers.",
            "properties": {
                "drawing": drawing,
                "view": {"type": "integer", "minimum": 1, "description": "The model space viewport's view id"},
                "freeze": names("Layers to freeze in it, by name or handle"),
                "thaw": names("Layers to thaw in it, by name or handle")
            },
            "required": ["drawing", "view"],
            "examples": [{"cmd": "drafting_viewport_layers", "drawing": "D1", "view": 1, "freeze": ["Walls"]}]
        }),
        "drafting_set_properties" => json!({
            "description": "Sets properties of entities of a drawing's model space, or with sheet of that sheet's paper space (mitcad#4743, the Properties palette), in one undo step: their layer, color, line type, line weight, line type scale, transparency and, in a drawing of named plot styles, plot style (mitcad#5217), and with entities of one kind their own rows (as drafting_properties lists them, typed in the drawing's units). The entities are handles, or with selected the space's selection. Entities on a locked layer are refused. Result: handles (at most 1000), count.",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "handles": handles,
                "selected": {"type": "boolean", "description": "the space's selection instead of handles"},
                "layer": layer,
                "color": color,
                "linetype": {"type": "string", "description": "ByLayer, ByBlock, or a line type the drawing has loaded, by name or handle"},
                "lineweight": lineweight,
                "linetype_scale": {"type": "number", "exclusiveMinimum": 0},
                "transparency": {"description": "by_layer, by_block or {alpha: 0 to 255}", "oneOf": [{"type": "string", "enum": ["by_layer", "by_block"]}, {"type": "object", "properties": {"alpha": {"type": "integer", "minimum": 0, "maximum": 255}}, "required": ["alpha"]}]},
                "plot_style": {"type": "string", "description": "ByLayer, ByBlock or a named plot style of the drawing's table, in a drawing of named plot styles"},
                "geometry": {"type": "object", "additionalProperties": {"type": "string"}, "description": "The rows of entities of one kind by key (start, end, length, center, radius, diameter, start_angle, end_angle, at, height, rotation, text, width, ...), each as typed: lengths in the drawing's unit, points x,y"}
            },
            "required": ["drawing"],
            "examples": [
                {"cmd": "drafting_set_properties", "drawing": "D1", "handles": ["2A", "2B"], "layer": "Walls", "linetype": "DASHED"},
                {"cmd": "drafting_set_properties", "drawing": "D1", "handles": ["2C"], "geometry": {"radius": "12.5"}}
            ]
        }),
        "drafting_match_properties" => json!({
            "description": "Match Properties (mitcad#4743, mitcad#5324): copies a source entity's properties onto entities of the same space, in one undo step: the general ones (layer, color, linetype, lineweight, linetype_scale, transparency, plot_style), or those named, the special ones too, each only between entities of the kinds that have it: text (a text's or multiline text's style and height; a text's width factor and oblique angle from a text), dimension (its style and overrides, laid out again), hatch (pattern, angle, scale and spacing, or the fill; its boundary stays), polyline (its width), viewport (its scale and frozen layers), table (its style), multileader (its style, leader type, arrow, landing, dogleg and gap). Entities on a locked layer are refused. Result: drawing, handles, and not_copied: the named special properties no entity took (the source or every entity of another kind).",
            "properties": {
                "drawing": drawing,
                "sheet": sheet,
                "source": entity,
                "handles": handles,
                "properties": {"type": "array", "items": {"type": "string", "enum": ["layer", "color", "linetype", "lineweight", "linetype_scale", "transparency", "plot_style", "text", "dimension", "hatch", "polyline", "viewport", "table", "multileader"]}, "description": "Which properties; left out, the general ones (layer to plot_style)"}
            },
            "required": ["drawing", "source", "handles"],
            "examples": [{"cmd": "drafting_match_properties", "drawing": "D1", "source": "2A", "handles": ["2B"], "properties": ["layer", "color"]}]
        }),
        // Layer delete and merge, layer states and the all-layers tools
        // (mitcad#5224).
        "drafting_delete_layers" => json!({
            "description": "Deletes layers of a drawing's 2D drafting (mitcad#5224) in one undo step. Layers without entities go at once; layers with entities (in any space or block) only with entities: move (to the layer to, layer 0 when left out) or erase, else refused saying how many entities they have. Layer 0, Defpoints, the current layer and a layer an external reference brings are refused. Saved layer states, viewports, Unisolate and Layer Previous forget a deleted layer. Result: drawing, layers (the names deleted), entities (how many moved or erased), message.",
            "properties": {
                "drawing": drawing,
                "layers": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The layers, by name or handle"},
                "entities": {"type": "string", "enum": ["move", "erase"], "description": "What becomes of their entities: moved to the layer to, or erased with the layers"},
                "to": {"type": "string", "description": "With entities move: the layer they move to, by name or handle; left out, layer 0"}
            },
            "required": ["drawing", "layers"],
            "examples": [{"cmd": "drafting_delete_layers", "drawing": "D1", "layers": ["Old"], "entities": "move", "to": "Walls"}]
        }),
        "drafting_merge_layers" => json!({
            "description": "Merges layers of a drawing's 2D drafting into another (mitcad#5224) in one undo step: their entities of every space and block move to into and the layers are deleted; a merged current layer makes into current. Layer 0, Defpoints, a layer an external reference brings and into itself are refused. Result: drawing, layers (the names merged), into, entities, current (into became current), message.",
            "properties": {
                "drawing": drawing,
                "layers": {"type": "array", "minItems": 1, "items": {"type": "string"}, "description": "The layers merged away, by name or handle"},
                "into": {"type": "string", "description": "The layer their entities move to, by name or handle"}
            },
            "required": ["drawing", "layers", "into"],
            "examples": [{"cmd": "drafting_merge_layers", "drawing": "D1", "layers": ["Walls-old", "Walls-new"], "into": "Walls"}]
        }),
        "drafting_layer_state" => json!({
            "description": "Saved layer states of a drawing's 2D drafting (mitcad#5224), one undo step each, kept in DXF's own form (the layer table's ACAD_LAYERSTATES dictionary). save: every layer's on, frozen, locked, plot, color, line type, line weight, transparency and plot style, the current layer, and with view that viewport's frozen layers as VP Freeze, under a new name with a description. restore: the properties the state was saved with, or those of properties, on each of its layers the drawing has, its current layer when there, with turn_off_others the layers not in it turned off, with view its VP Freeze given to that viewport (one change drafting_layer_previous gives back). rename (new_name), describe (description), delete. import (path, base, names) reads another drawing file and is refused through MCP. Names are matched without case. drafting_layers lists the states. Result: drawing and, by operation, state, layers, turned_off, message.",
            "properties": {
                "drawing": drawing,
                "operation": {"type": "string", "enum": ["save", "restore", "rename", "delete", "describe", "import"]},
                "name": {"type": "string", "description": "The state, by name (any case)"},
                "new_name": {"type": "string", "description": "rename: the new name"},
                "description": {"type": "string", "description": "save and describe: the state's description"},
                "properties": {"type": "array", "items": {"type": "string", "enum": ["on", "frozen", "locked", "plot", "vp_freeze", "color", "linetype", "lineweight", "transparency", "plot_style"]}, "description": "restore: the properties set; left out, those the state was saved with"},
                "turn_off_others": {"type": "boolean", "description": "restore: turn off the layers the state does not have"},
                "view": {"type": "integer", "minimum": 1, "description": "A model space viewport's view id: save keeps its frozen layers as VP Freeze, restore gives them to it"},
                "path": {"type": "string", "description": "import: a .dxf or .dwg drawing file (refused through MCP)"},
                "base": {"type": "string", "description": "import: the design's folder a relative path is against"},
                "names": {"type": "array", "items": {"type": "string"}, "description": "import: the file's states, by name; left out, all"}
            },
            "required": ["drawing", "operation"],
            "examples": [
                {"cmd": "drafting_layer_state", "drawing": "D1", "operation": "save", "name": "Plan", "description": "Walls and doors only"},
                {"cmd": "drafting_layer_state", "drawing": "D1", "operation": "restore", "name": "Plan", "properties": ["on", "frozen", "color"]}
            ]
        }),
        "drafting_all_layers" => json!({
            "description": "Thaws, turns on or unlocks every layer of a drawing's 2D drafting (mitcad#5224: Thaw All Layers, Turn All Layers On, Unlock All Layers) in one undo step, one change drafting_layer_previous gives back. Result: drawing, layers (the handles changed).",
            "properties": {
                "drawing": drawing,
                "operation": {"type": "string", "enum": ["thaw", "on", "unlock"]}
            },
            "required": ["drawing", "operation"],
            "examples": [{"cmd": "drafting_all_layers", "drawing": "D1", "operation": "thaw"}]
        }),
        "drafting_set_variables" => json!({
            "description": "Sets variables of a drawing's 2D drafting by name (mitcad#5543), each value typed and checked as the command line's Variable (setvar) takes it, in one undo step; one refused sets none. What new entities take: CLAYER, CECOLOR, CELTYPE, CELTSCALE, CELWEIGHT, CETRANSPARENCY, TEXTSTYLE, TEXTSIZE, DIMSTYLE, CPLOTSTYLE; drafting_layers' variables gives them. Result: drawing, variables (each set, its value as shown).",
            "properties": {
                "drawing": drawing,
                "variables": {"type": "object", "minProperties": 1, "additionalProperties": {"type": "string"}, "description": "Each variable by its name without $ (any case), with its value as typed: CECOLOR ByLayer, ByBlock, a color's name, Color 30 or #rrggbb; CELWEIGHT ByLayer, ByBlock, Default or 0.35 mm; CETRANSPARENCY ByLayer, ByBlock or a percent 0 to 90; CPLOTSTYLE a named plot style in a drawing of named plot styles"}
            },
            "required": ["drawing", "variables"],
            "examples": [{"cmd": "drafting_set_variables", "drawing": "D1", "variables": {"CECOLOR": "Red", "CELWEIGHT": "0.35 mm"}}]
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
