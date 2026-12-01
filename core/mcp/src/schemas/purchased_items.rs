// SPDX-License-Identifier: MIT
//! The JSON Schemas of a design's purchased items (mitcad#2913): the
//! commands of `core/model-api/src/purchased_items.rs`, written from their
//! fields as [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "add_purchased_item",
    "edit_purchased_item",
    "remove_purchased_item",
];

/// An expression of the design's parameters, or a number.
fn expression(description: &str) -> Value {
    json!({
        "type": ["string", "number"],
        "description": format!("{description}: an expression of the design's parameters (\"Cells * 4\", \"if(Magnets; 8; 0)\", \"Width - 2 mm\") or a number")
    })
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "add_purchased_item" => json!({
            "description": "Adds a purchased item to the design: something bought or cut beside its bodies (magnets, a pin cut from filament, screws), listed by the bill of materials as a purchased row of the design, and of every component the design is inserted into with options, as many times as it is placed. Its quantity and length are expressions of the design's parameters, worked out when the items are listed, so they follow parameters, rows and options; a quantity of 0 leaves the row out. One undo step that recomputes nothing. Result: the item with value (quantity, length in mm) and error.",
            "properties": {
                "designation": text("What the bill of materials calls it; one item of the design each"),
                "quantity": expression("How many per placement of the design: a count, a number without a unit; a fraction is rounded up"),
                "length": expression("How long each is, when it is cut to a length: a length (a bare number is in the design's length unit)"),
                "supplier": text("Who sells it"),
                "part_number": text("The supplier's article number"),
                "supplier_url": text("Its product page")
            },
            "required": ["designation", "quantity"],
            "examples": [{"cmd": "add_purchased_item", "designation": "Magnet 6x2", "quantity": "4"},
                         {"cmd": "add_purchased_item", "designation": "Hinge pin", "quantity": 2, "length": "100 mm"}]
        }),
        "edit_purchased_item" => json!({
            "description": "Changes a purchased item of the design; what is left out stays. One undo step that recomputes nothing. Result: the item as add_purchased_item gives it.",
            "properties": {
                "designation": text("The item"),
                "new_designation": text("Its new designation"),
                "quantity": expression("Its new quantity"),
                "length": expression("Its new length; the empty text removes it"),
                "supplier": text("Who sells it"),
                "part_number": text("The supplier's article number"),
                "supplier_url": text("Its product page")
            },
            "required": ["designation"],
            "examples": [{"cmd": "edit_purchased_item", "designation": "Magnet 6x2", "quantity": "8"}]
        }),
        "remove_purchased_item" => json!({
            "description": "Removes a purchased item of the design. One undo step that recomputes nothing. Result: designation.",
            "properties": {"designation": text("The item")},
            "required": ["designation"],
            "examples": [{"cmd": "remove_purchased_item", "designation": "Magnet 6x2"}]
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
