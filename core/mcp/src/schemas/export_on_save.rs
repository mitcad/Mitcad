// SPDX-License-Identifier: MIT
//! The JSON Schema of Export on Save (mitcad#7241): the setting's command of
//! `core/model-api/src/export_on_save.rs`, written from its fields as
//! [`super`] writes the others. The command that writes the files is not
//! for MCP: `document_save` takes `export_on_save` for them. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["set_export_on_save"];

/// The options one format keeps: those of `export` that it takes.
fn options(description: &str, properties: Value) -> Value {
    json!({
        "type": ["object", "null"],
        "description": description,
        "properties": properties,
        "additionalProperties": false
    })
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let coordinates = json!({
        "description": "Where the bodies are written: design (where the design shows them, the default), component (each in its component's coordinates), or {\"frame\": \"F5\"} in a coordinate system"
    });
    let refinement = json!({
        "description": "The mesh: low, medium (the default) or high, or {\"deviation\": mm, \"angle\": radians}"
    });
    let spec = match name {
        "set_export_on_save" => json!({
            "description": "Export on Save: which files each save the user makes writes besides the design, of the bodies it shows, with export's options, and where. Off in a new design. Nothing is written by this command, and a save by document_save writes the files only with export_on_save true. One undo step unless nothing changes. Result: changed, on, written, formats, folder.",
            "properties": {
                "formats": {
                    "type": ["object", "null"],
                    "description": "Every format written, each with its options ({} or null for export's own); an empty object turns Export on Save off; left out keeps them",
                    "properties": {
                        "step": options("A STEP file's options", json!({
                            "schema": {"type": "string", "enum": ["ap214", "ap242"]},
                            "unit": {"type": "string", "enum": ["mm", "cm", "m", "in", "ft"]},
                            "coordinates": coordinates
                        })),
                        "stl": options("An STL file's options", json!({
                            "refinement": refinement,
                            "ascii": {"type": "boolean", "description": "Text instead of binary"},
                            "coordinates": coordinates
                        })),
                        "3mf": options("A 3MF file's options", json!({
                            "refinement": refinement,
                            "coordinates": coordinates,
                            "dialect": {"type": "string", "enum": ["bambu_studio", "orcaslicer", "qidi_studio", "prusaslicer", "cura"], "description": "The slicer whose print settings go with the bodies"},
                            "on_bed": {"type": "boolean", "description": "Each piece on its print bed face"},
                            "center": {"type": "boolean", "description": "With on_bed or dialect: the pieces centered on the plate"},
                            "drop": {"type": "boolean", "description": "With on_bed: the lowest point on the bed"},
                            "plates": {"type": "string", "enum": ["one_file"], "description": "Every print plate of the design in the one file, instead of the shown bodies"},
                            "plate": {"type": "string", "description": "One print plate, by id or name, instead of the shown bodies"}
                        }))
                    },
                    "additionalProperties": false
                },
                "folder": {
                    "type": ["object", "null"],
                    "description": "Where the files go: beside the design (the default, also null), a folder inside the design's own folder (design) or its project (project) by its path, or a folder the user chooses on each computer (computer), which only the user can choose; left out keeps it",
                    "properties": {
                        "in": {"type": "string", "enum": ["beside", "design", "project", "computer"]},
                        "path": {"type": "string", "description": "For design and project: the folder, relative, with / between names; it cannot lead outside"}
                    },
                    "required": ["in"],
                    "additionalProperties": false
                }
            },
            "required": [],
            "examples": [{"cmd": "set_export_on_save", "formats": {"step": {"schema": "ap242"}, "3mf": {}}},
                         {"cmd": "set_export_on_save", "folder": {"in": "design", "path": "to print"}},
                         {"cmd": "set_export_on_save", "formats": {}}]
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
