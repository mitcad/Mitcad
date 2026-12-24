// SPDX-License-Identifier: MIT
//! The JSON Schema of Insert Sheet Parts' model command (mitcad#5795):
//! `sheet.parts_from_sketch` of `core/model-api/src/sheet_parts/parts.rs`,
//! written from its fields as [`super`] writes the others. The source
//! sketch's command (`sheet.insert_source`) reads a file, which MCP does
//! not permit. The drift test `core/model-tests/api/src/mcp_schema_tests.rs`
//! checks it against the API.

use serde_json::{Value, json};

use super::{feature_uid, flag, number, text, value_input};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["sheet.parts_from_sketch"];

fn process() -> Value {
    json!({"type": "string", "enum": ["metal", "board", "laser_sheet"], "description": "The sheet process of the parts' rules; left out, the material decides (wood and plastics are Laser Sheet, which does not fold)"})
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "sheet.parts_from_sketch" => json!({
            "description": "Insert Sheet Parts: each chosen closed profile of a source sketch (an outline with its holes; a Face's profiles) becomes a sheet part in a component of its own, placed where the drawing has it: in it a sketch of its loops, Sheet Rules whose thickness is the layer's shared parameter Thickness_<layer> (group Sheet Parts), the material on the component and a Face; bend lines inside a part are construction lines of its sketch, each folded with a Fold (refused on a Laser Sheet part). Parts of one shape (turned, moved or mirrored within 0.01 mm) and settings, without bend lines, are occurrences of one component unless same_shapes is false. keep_layout adds a cut sheet with each part where the drawing has it (a folded part's blank) and a CAM nest of the flat parts of each thickness with the same places. The source sketch is hidden. One undo step (with with_source_step one with the source sketch's own). Result: components (component, name, layer, sketch, rules, face, body, folds, thickness, parameter, occurrences), parts, parameters, layout (cut_sheet, width, height, margin, parts, nests), source, warnings.",
            "properties": {
                "sketch": feature_uid("The source sketch (sheet.insert_source's)"),
                "profiles": {"type": "array", "minItems": 1, "description": "The chosen profiles", "items": {
                    "type": "object",
                    "properties": {
                        "sketch": feature_uid("The source sketch; the command's when left out"),
                        "region": text("The profile's region key (r{...})"),
                        "layer": text("Its layer: the settings of that layer in layers apply"),
                        "name": text("Its component's name; the text inside it, else its layer and a number"),
                        "thickness": value_input("Its own thickness in place of its layer's"),
                        "material": text("Its own material in place of its layer's")
                    },
                    "required": ["region"],
                    "additionalProperties": false
                }},
                "layers": {"type": "array", "description": "Settings by layer", "items": {
                    "type": "object",
                    "properties": {
                        "name": text("The layer's name"),
                        "thickness": value_input("The thickness of its parts"),
                        "material": text("The material of its parts' components (an id of the material library)"),
                        "process": process(),
                        "bend_radius": value_input("The inside bend radius; the thickness when left out")
                    },
                    "required": ["name"],
                    "additionalProperties": false
                }},
                "thickness": value_input("The thickness of parts whose layer gives none"),
                "material": text("The material of parts whose layer gives none"),
                "process": process(),
                "bend_radius": value_input("The inside bend radius of parts whose layer gives none; the thickness when left out"),
                "bend_lines": {"type": "array", "description": "Straight lines of the source sketch inside parts, each folded", "items": {
                    "type": "object",
                    "properties": {
                        "curve": text("The line (c<n>)"),
                        "stationary_side": {"type": "string", "enum": ["left", "right"], "description": "The side of the directed line that stays; left when left out"},
                        "angle": value_input("The signed angle; 90 degrees when left out")
                    },
                    "required": ["curve"],
                    "additionalProperties": false
                }},
                "texts": {"type": "array", "description": "The drawing's texts as sheet.insert_source answers them ({text, at, layer}): a part is named by the text inside it", "items": {
                    "type": "object",
                    "properties": {
                        "text": text("What it says"),
                        "at": {"type": "array", "items": {"type": "number"}, "minItems": 2, "maxItems": 2, "description": "Where it stands in the source sketch"},
                        "layer": text("Its layer")
                    },
                    "required": ["text", "at"],
                    "additionalProperties": false
                }},
                "keep_layout": flag(false, "A cut sheet and nests with the parts where the drawing has them"),
                "layout_margin": number("The room round the parts on the layout's sheet, mm; 10 when left out"),
                "same_shapes": flag(true, "Parts of one shape as occurrences of one component"),
                "with_source_step": flag(false, "One undo step with the source sketch's (when that is the last step)")
            },
            "required": ["sketch", "profiles"],
            "examples": [
                {"cmd": "sheet.parts_from_sketch", "sketch": "F1",
                 "profiles": [{"region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}", "layer": "PLY10"}],
                 "layers": [{"name": "PLY10", "thickness": "10 mm", "material": "plywood_birch"}],
                 "keep_layout": true}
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
