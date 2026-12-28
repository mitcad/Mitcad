// SPDX-License-Identifier: MIT
//! The JSON Schema of `add_assembly_instructions` (mitcad#7285): the
//! command of `core/model-api/src/assembly_instructions.rs`, written from
//! its fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks it against the
//! API.

use serde_json::{Value, json};

use super::drawings::size;
use super::{choice, flag, text};

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &["add_assembly_instructions"];

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "add_assembly_instructions" => json!({
            "description": "Makes a drawing of assembly instructions of an explode view in one undo step: a cover (the design assembled and its name), parts pages (each different component once with picture, name, Bill of Materials number and count, library fasteners at 1:1) and a page for each step or for 2, 4 or 6 of them. The design is put together in the opposite order to the explode view, so step 1 is the view's last step. A step's picture shows what is in place before it light and what the step adds in its color, with trail lines ending in an arrowhead. The pages are ordinary sheets without a title block; they follow the design and the explode view, and keep what is added or moved on them. A step's note (edit_explode_view) is on its page. Result: drawing, name, component, sheets [{sheet, name, page: cover | parts | steps}], steps [{step, id, name, note, sheet, view, components [{component, name, number, count}]}], warnings (a step whose parts are hidden behind what is in place). model_reference {\"section\": \"Assembly instructions\"}.",
            "properties": {
                "explode": text("The explode view, by name; it needs a step"),
                "name": text("The drawing's name; the component's name with Instructions after it when left out, made free"),
                "size": size(),
                "orientation": choice(&["landscape", "portrait"], "The pages' orientation; portrait when left out"),
                "steps_per_page": {"type": "integer", "enum": [1, 2, 4, 6], "default": 1, "description": "How many steps a page shows"},
                "parts_page": flag(true, "The pages of the parts needed"),
                "cover": flag(true, "The cover"),
                "words": {
                    "type": "object",
                    "description": "The pages' texts in another language than English; {n} stands for the number, the count or the scale",
                    "properties": {
                        "step": text("Over a step: Step {n}"),
                        "parts": text("Over a parts page: Parts needed"),
                        "page": text("At a page's foot: Page {n}"),
                        "count": text("How many of a part: {n} x"),
                        "number": text("A part's number in the Bill of Materials: No. {n}"),
                        "actual_size": text("On a parts page with fasteners: they are drawn at 1:1"),
                        "scale": text("Under a fastener too large for the page at 1:1: Scale {n}"),
                        "cover": text("The cover's sheet name: Cover")
                    },
                    "additionalProperties": false
                }
            },
            "required": ["explode"],
            "examples": [
                {"cmd": "add_assembly_instructions", "explode": "Explode1"},
                {"cmd": "add_assembly_instructions", "explode": "Explode1", "name": "Cabinet Instructions", "steps_per_page": 4, "cover": false}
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
