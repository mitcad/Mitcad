// SPDX-License-Identifier: MIT
//! The JSON Schemas of Purge, Audit and Overkill of 2D drafting
//! (mitcad#4757): `drafting_purge`, `drafting_audit` and
//! `drafting_overkill` of `core/model-api/src/drafting_purge.rs`, written
//! from their fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["drafting_purge", "drafting_audit", "drafting_overkill"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "drafting_purge" => json!({
            "description": "Removes what nothing in a drawing uses, round after round (a block only an unused block held, then its layers and styles), as one undo step: layers, line types, text, dimension, multiline, multileader and table styles, blocks, empty groups; zero-length geometry and empty texts of the spaces only when asked. Never layer 0, Defpoints, Continuous, the Standard styles, current entries, external references, layers sheets' model space views freeze. Result: drawing, count, removed (by kind, each entry's handle and name).",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "kinds": {
                    "type": "array",
                    "items": {"enum": ["layers", "linetypes", "text_styles", "dim_styles", "blocks", "mline_styles", "mleader_styles", "table_styles", "groups", "zero_length", "empty_texts"]},
                    "description": "What to purge; left out, every named kind (not zero_length or empty_texts)"
                },
                "names": {"type": "array", "items": {"type": "string"}, "description": "The names to purge, * and ? wildcards in any case; left out, every name"}
            },
            "required": ["drawing"],
            "examples": [
                {"cmd": "drafting_purge", "drawing": "D1"},
                {"cmd": "drafting_purge", "drawing": "D1", "kinds": ["layers"], "names": ["Old*"]}
            ]
        }),
        "drafting_audit" => json!({
            "description": "Finds what is wrong in a drawing (entities on missing layers or with missing line types, styles or blocks, invalid geometry, blocks holding themselves, references to missing entities, constraints on them, missing layer 0 or current entries, a next handle in use) and fixes it as one undo step; fix false only reports. Result: drawing, count, fixed, found (per defect its count, name in words, handles, left unfixed), message.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "fix": {"type": "boolean", "description": "Whether to fix what is found; left out, true; false changes nothing"}
            },
            "required": ["drawing"],
            "examples": [
                {"cmd": "drafting_audit", "drawing": "D1", "fix": false},
                {"cmd": "drafting_audit", "drawing": "D1"}
            ]
        }),
        "drafting_overkill" => json!({
            "description": "Removes duplicates among entities of a drawing's model space, or with sheet a sheet's paper space, as one undo step: entities agreeing within tolerance and in their properties (those ignored aside), the first in draw order staying; collinear lines and arcs of one circle within another erased, overlapping ones combined (overlaps), meeting ones too (end_to_end). Bound entities stay. Result: drawing, duplicates, combined, changed, message.",
            "properties": {
                "drawing": {"type": "string", "description": "The drawing, by id (D1) or name"},
                "sheet": {"type": "integer", "minimum": 0, "description": "A sheet (from 0): its paper space; left out, the model space"},
                "handles": {"type": "array", "items": {"type": "string"}, "description": "The entities to compare; left out, every entity of the space"},
                "tolerance": {"type": "number", "minimum": 0, "description": "How far numbers may be apart and agree, in the space's unit; left out, 0.000001"},
                "ignore": {
                    "type": "array",
                    "items": {"enum": ["color", "layer", "linetype", "linetype_scale", "lineweight", "transparency", "plot_style"]},
                    "description": "Properties left out of the comparison"
                },
                "overlaps": {"type": "boolean", "description": "Whether partly overlapping lines and arcs are combined; left out, true"},
                "end_to_end": {"type": "boolean", "description": "Whether lines and arcs meeting end to end are combined; left out, false"}
            },
            "required": ["drawing"],
            "examples": [
                {"cmd": "drafting_overkill", "drawing": "D1"},
                {"cmd": "drafting_overkill", "drawing": "D1", "sheet": 0, "handles": ["2A", "2B"], "tolerance": 0.01, "ignore": ["layer"], "end_to_end": true}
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
