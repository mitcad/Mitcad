// SPDX-License-Identifier: MIT
//! The JSON Schemas of property forms (mitcad#3247): the commands of
//! `core/model-api/src/property_forms.rs`, written from their fields as
//! [`super`] writes the others. The drift test
//! `core/model-tests/api/src/mcp_schema_tests.rs` checks them against the
//! API.

use serde_json::{Value, json};

use super::text;

/// The commands with a schema here, in the reference's order.
pub(super) const COMMANDS: &[&str] = &[
    "save_property_form",
    "remove_property_form",
    "apply_property_form",
    "import_property_forms",
];

/// A form's name.
fn form_name(description: &str) -> Value {
    json!({"type": "string", "minLength": 1, "description": description})
}

/// A field of a form.
fn field() -> Value {
    json!({
        "type": "object",
        "description": "A field: the property it writes and how it is edited",
        "properties": {
            "set": text("The property set (Purchasing)"),
            "key": text("The property key (Supplier)"),
            "label": text("What the form shows beside the field; the key when left out"),
            "editor": {"type": "string", "enum": ["text", "number", "yes_no", "choice", "integer", "length", "area", "volume", "mass", "angle", "date", "own_type"], "description": "text (kept as typed, leading zeros too), number (in the property's unit when it is a quantity), yes_no, choice (one of choices), or the type it writes when the owner has none: integer, length, area, volume, mass, angle (a number in the type's unit, a value with its unit, or {param:Name}), date, own_type (the type in own_type)"},
            "own_type": text("An own_type field's type: one of the design's own property types"),
            "choices": {"type": "array", "items": {"type": "string"}, "description": "A choice field's values, in order"},
            "default": {"type": ["string", "number", "boolean"], "description": "The value shown when the owner has none: text, a number, true or false, or one of the choices"},
            "required": {"type": "boolean", "default": false, "description": "The form cannot be applied while the field is blank"}
        },
        "required": ["set", "key", "editor"],
        "additionalProperties": false
    })
}

/// The schema of a command of this family, None for another.
pub(super) fn spec(name: &str) -> Option<Value> {
    let spec = match name {
        "save_property_form" => json!({
            "description": "Saves a property form: a new one, or the form of that name replaced in its place. Its fields are shown in order; each writes one typed property. One undo step that recomputes nothing, none when nothing changes. Result: name, fields (how many).",
            "properties": {
                "name": form_name("The form's name; case does not matter"),
                "fields": {"type": "array", "minItems": 1, "items": field(), "description": "The fields, in the order the form shows them"}
            },
            "required": ["name", "fields"],
            "examples": [{"cmd": "save_property_form", "name": "Purchasing", "fields": [
                {"set": "Purchasing", "key": "Material number", "editor": "text", "required": true},
                {"set": "Purchasing", "key": "Supplier", "editor": "choice", "choices": ["Acme Steel", "Nordic Metals"], "default": "Acme Steel"},
                {"set": "Purchasing", "key": "Weight", "editor": "number"},
                {"set": "Purchasing", "key": "Stocked", "editor": "yes_no", "default": false}
            ]}]
        }),
        "remove_property_form" => json!({
            "description": "Removes a property form; the properties it filled in stay. One undo step.",
            "properties": {"name": form_name("The form")},
            "required": ["name"],
            "examples": [{"cmd": "remove_property_form", "name": "Purchasing"}]
        }),
        "apply_property_form" => json!({
            "description": "Applies a property form to a component, occurrence or body: every field is checked first, and a blank required field or a value that does not fit its editor refuses the whole form, naming the fields. Then each value that differs from the one shown is set as an ordinary typed property, and a blank field removes the owner's own value; all as one undo step, none when nothing changes. Result: owner, changed (how many properties changed).",
            "properties": {
                "name": form_name("The form"),
                "owner": {"type": "string", "minLength": 1, "description": "The owner by id or name: a component (C2, C0 the root), an occurrence (O3, Wall:2, O1/O4) or a body (F7.b0)"},
                "values": {"type": "array", "items": {"type": ["string", "number", "boolean", "null"]}, "description": "One value per field, in the form's order; null or empty text for an empty field"}
            },
            "required": ["name", "owner", "values"],
            "examples": [{"cmd": "apply_property_form", "name": "Purchasing", "owner": "C1", "values": ["000123", "Acme Steel", "2.5", true]}]
        }),
        "import_property_forms" => json!({
            "description": "Reads the forms of a forms file (the property_forms query's file) into the design: each one new, or replacing the form of its name. A form that cannot be kept refuses the file. One undo step, none when nothing changes. Result: names.",
            "properties": {
                "text": text("The forms file's text")
            },
            "required": ["text"],
            "examples": [{"cmd": "import_property_forms", "text": "{\"format\": \"mitcad-property-forms\", \"version\": 1, \"forms\": [{\"name\": \"Finish\", \"fields\": [{\"set\": \"Manufacturing\", \"key\": \"Finish\", \"editor\": \"choice\", \"choices\": [\"Painted\", \"Raw\"]}]}]}"}]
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
