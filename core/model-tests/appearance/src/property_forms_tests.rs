// SPDX-License-Identifier: MIT
//! Property forms (mitcad#3247) with the mock kernel: two named forms
//! saved, switched between and kept by the design file; one form applied
//! to two components and read into another design; a blank required field
//! or a value off its editor refusing the whole form by its field; one
//! undo step for all values; a populated form reopened with its stored
//! values (a material number's leading zeros, a yes/no); the keys in
//! Property Sets and as parts-list columns.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::properties::{PropertyOwner, PropertyValue};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().0
}

/// A component with a block body, placed in the root.
fn component_with_body(
    doc: &mut Document<MockKernel>,
    name: &str,
) -> (ComponentUid, OccurrenceUid) {
    let (component, occurrence) = doc
        .create_component(Some(name), Transform::IDENTITY, true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (component, occurrence)
}

/// A design with two components in an assembly, `Bracket` and `Plate`.
fn assembly() -> (Document<MockKernel>, ComponentUid, ComponentUid) {
    let kernel = MockKernel::default();
    kernel.measures.set(true);
    let mut doc = Document::new(kernel);
    let (bracket, _) = component_with_body(&mut doc, "Bracket");
    let (plate, _) = component_with_body(&mut doc, "Plate");
    (doc, bracket, plate)
}

/// The purchasing form: a required text material number, a supplier of
/// fixed choices with a default, a numeric weight and a yes/no.
fn purchasing() -> Value {
    json!({"cmd": "save_property_form", "name": "Purchasing", "fields": [
        {"set": "Purchasing", "key": "Material number", "editor": "text", "required": true},
        {"set": "Purchasing", "key": "Supplier", "editor": "choice",
         "choices": ["Acme Steel", "Nordic Metals"], "default": "Acme Steel", "required": true},
        {"set": "Purchasing", "key": "Weight", "label": "Weight per piece", "editor": "number"},
        {"set": "Purchasing", "key": "Stocked", "editor": "yes_no", "default": false}
    ]})
}

/// The manufacturing form, in another order of editors.
fn manufacturing() -> Value {
    json!({"cmd": "save_property_form", "name": "Manufacturing", "fields": [
        {"set": "Manufacturing", "key": "Finish", "editor": "choice",
         "choices": ["Painted", "Galvanized", "Raw"]},
        {"set": "Manufacturing", "key": "Drawing number", "editor": "text"},
        {"set": "Manufacturing", "key": "Batch size", "editor": "number", "default": 25}
    ]})
}

fn stored(doc: &Document<MockKernel>, owner: PropertyOwner, key: &str) -> Option<PropertyValue> {
    doc.property_store()
        .get(owner, "Purchasing", key)
        .map(|p| p.value.clone())
}

fn text(value: &str) -> PropertyValue {
    PropertyValue::Text(value.to_owned())
}

#[test]
fn two_forms_saved_switched_between_and_kept_by_the_file() {
    let (mut doc, bracket, _) = assembly();
    let depth = doc.undo_depth();
    let reply = command(&mut doc, purchasing());
    assert_eq!(reply["name"], "Purchasing");
    assert_eq!(reply["fields"], 4);
    command(&mut doc, manufacturing());
    // One undo step each, nothing recomputed.
    assert_eq!(doc.undo_depth(), depth + 2);
    assert_eq!(reply["recomputed"], 0);

    let forms = query(&doc, json!({"query": "property_forms"}));
    let names: Vec<&str> = forms["forms"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Purchasing", "Manufacturing"]);

    // Switching: each form gives its own fields, in their order.
    let c = bracket.to_string();
    let first = query(
        &doc,
        json!({"query": "property_form", "name": "Purchasing", "owner": c}),
    );
    let keys: Vec<&str> = first["fields"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["Material number", "Supplier", "Weight", "Stocked"]);
    assert_eq!(first["fields"][2]["label"], "Weight per piece");
    assert_eq!(first["fields"][0]["required"], true);
    assert_eq!(first["fields"][3]["required"], false);
    let second = query(
        &doc,
        json!({"query": "property_form", "name": "manufacturing", "owner": c}),
    );
    assert_eq!(second["name"], "Manufacturing");
    assert_eq!(second["fields"][0]["editor"], "choice");
    assert_eq!(
        second["fields"][0]["choices"],
        json!(["Painted", "Galvanized", "Raw"])
    );
    assert_eq!(second["fields"][2]["editor"], "number");

    // Saving the same form again changes nothing; a changed one replaces
    // it in its place, as one undo step.
    let depth = doc.undo_depth();
    command(&mut doc, purchasing());
    assert_eq!(doc.undo_depth(), depth);
    command(
        &mut doc,
        json!({"cmd": "save_property_form", "name": "Purchasing", "fields": [
            {"set": "Purchasing", "key": "Material number", "editor": "text"}
        ]}),
    );
    assert_eq!(doc.undo_depth(), depth + 1);
    let kept: Vec<(&str, usize)> = doc
        .property_forms()
        .iter()
        .map(|f| (f.name.as_str(), f.fields.len()))
        .collect();
    assert_eq!(kept, [("Purchasing", 1), ("Manufacturing", 3)]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.property_forms()[0].fields.len(), 4);

    // The file keeps order, editors, choices, defaults and required flags.
    let json = doc.to_json();
    let file: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(file["property_forms"].as_array().unwrap().len(), 2);
    assert_eq!(
        file["property_forms"][0]["fields"][1]["default"],
        "Acme Steel"
    );
    assert_eq!(file["property_forms"][0]["fields"][3]["default"], false);
    assert_eq!(file["property_forms"][1]["fields"][2]["default"], 25.0);
    let loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(loaded.property_forms(), doc.property_forms());
    assert_eq!(loaded.to_json(), json);
    assert_eq!(
        query(&loaded, json!({"query": "property_forms"}))["forms"],
        forms["forms"]
    );

    // A damaged form in the file is said so.
    let mut bad = file.clone();
    bad["property_forms"][0]["fields"][1]["default"] = json!("Nobody");
    let Err(error) = Document::from_json(&bad.to_string(), MockKernel::default()) else {
        panic!("a default off its choices was read");
    };
    assert!(
        error.to_string().contains("property forms are damaged"),
        "{error}"
    );

    // Removed: the other stays, undo brings it back.
    command(
        &mut doc,
        json!({"cmd": "remove_property_form", "name": "Purchasing"}),
    );
    assert_eq!(doc.property_forms().len(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.property_forms().len(), 2);
    assert_eq!(doc.property_forms()[0].name, "Purchasing");
}

#[test]
fn a_form_is_reused_for_two_components_and_in_another_design() {
    let (mut doc, bracket, plate) = assembly();
    command(&mut doc, purchasing());
    for (owner, number) in [(bracket, "000123"), (plate, "000456")] {
        let reply = command(
            &mut doc,
            json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": owner.to_string(),
                   "values": [number, "Nordic Metals", "2.5", true]}),
        );
        assert_eq!(reply["changed"], 4);
        let owner = PropertyOwner::Component(owner);
        assert_eq!(stored(&doc, owner, "Material number"), Some(text(number)));
        assert_eq!(stored(&doc, owner, "Supplier"), Some(text("Nordic Metals")));
        assert_eq!(
            stored(&doc, owner, "Weight"),
            Some(PropertyValue::Number(2.5))
        );
        assert_eq!(
            stored(&doc, owner, "Stocked"),
            Some(PropertyValue::Boolean(true))
        );
    }
    // Ordinary typed values: text, number, yes/no.
    let types: Vec<String> = ["Material number", "Supplier", "Weight", "Stocked"]
        .iter()
        .map(|key| {
            doc.property_store()
                .get(PropertyOwner::Component(bracket), "Purchasing", key)
                .unwrap()
                .ty
                .clone()
        })
        .collect();
    assert_eq!(types, ["text", "text", "number", "boolean"]);

    // The forms file takes the form to another design as it was.
    let file = query(
        &doc,
        json!({"query": "property_forms", "names": ["Purchasing"]}),
    )["file"]
        .as_str()
        .unwrap()
        .to_owned();
    let file_json: Value = serde_json::from_str(&file).unwrap();
    assert_eq!(file_json["format"], "mitcad-property-forms");
    let (mut other, part, _) = assembly();
    let depth = other.undo_depth();
    let reply = command(
        &mut other,
        json!({"cmd": "import_property_forms", "text": file}),
    );
    assert_eq!(reply["names"], json!(["Purchasing"]));
    assert_eq!(other.undo_depth(), depth + 1);
    assert_eq!(other.property_forms(), doc.property_forms());
    // Read again: nothing changes.
    command(
        &mut other,
        json!({"cmd": "import_property_forms", "text": file}),
    );
    assert_eq!(other.undo_depth(), depth + 1);
    // Defaults fill the empty fields of a new component.
    let filled = query(
        &other,
        json!({"query": "property_form", "name": "Purchasing", "owner": part.to_string()}),
    );
    assert_eq!(filled["fields"][0]["value"], Value::Null);
    assert_eq!(filled["fields"][0]["from"], "empty");
    assert_eq!(filled["fields"][1]["value"], "Acme Steel");
    assert_eq!(filled["fields"][1]["from"], "default");
    assert_eq!(filled["fields"][3]["value"], false);
    command(
        &mut other,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": part.to_string(),
               "values": ["0042", "Acme Steel", "", false]}),
    );
    let owner = PropertyOwner::Component(part);
    assert_eq!(stored(&other, owner, "Material number"), Some(text("0042")));
    assert_eq!(stored(&other, owner, "Supplier"), Some(text("Acme Steel")));
    assert_eq!(
        stored(&other, owner, "Weight"),
        None,
        "an empty field stores nothing"
    );
    assert_eq!(
        stored(&other, owner, "Stocked"),
        Some(PropertyValue::Boolean(false))
    );

    // Not a forms file, or a form that cannot be kept: refused whole.
    assert!(
        refused(
            &mut other,
            json!({"cmd": "import_property_forms", "text": "{}"})
        )
        .contains("not a property forms file")
    );
    let mut broken = file_json.clone();
    broken["forms"][0]["fields"][1]["choices"] = json!([]);
    let error = refused(
        &mut other,
        json!({"cmd": "import_property_forms", "text": broken.to_string()}),
    );
    assert!(error.contains("needs its choices"), "{error}");
}

#[test]
fn a_blank_required_field_or_a_value_off_its_editor_refuses_the_whole_form() {
    let (mut doc, bracket, _) = assembly();
    command(&mut doc, purchasing());
    let c = bracket.to_string();
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": c, "set": "Purchasing", "key": "Weight",
               "type": "number", "value": 1.0}),
    );
    let depth = doc.undo_depth();
    let store = doc.property_store().clone();
    let cases = [
        (
            json!(["  ", "Acme Steel", "3", true]),
            0,
            "Material number needs a value",
        ),
        (
            json!(["000123", "Acme Steel", "12x", true]),
            2,
            "Weight per piece needs a number",
        ),
        (
            json!(["000123", "Nobody", "3", true]),
            1,
            "Supplier is one of Acme Steel, Nordic Metals",
        ),
        (
            json!(["000123", "Acme Steel", "3", "maybe"]),
            3,
            "Stocked is yes or no",
        ),
    ];
    for (values, field, message) in cases {
        let error = refused(
            &mut doc,
            json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": c,
                   "values": values}),
        );
        assert!(error.contains(message), "{error}");
        // Nothing of the form was set: no undo step, the values as they were.
        assert_eq!(doc.undo_depth(), depth);
        assert_eq!(doc.property_store(), &store);
        // The check names the field.
        let checked = query(
            &doc,
            json!({"query": "property_form", "name": "Purchasing", "owner": c, "values": values}),
        );
        let problems = checked["problems"].as_array().unwrap();
        assert_eq!(problems.len(), 1, "{problems:?}");
        assert_eq!(problems[0]["field"], field);
        assert!(problems[0]["message"].as_str().unwrap().contains(message));
    }
    // Every problem at once.
    let checked = query(
        &doc,
        json!({"query": "property_form", "name": "Purchasing", "owner": c,
               "values": [null, "", "x", "maybe"]}),
    );
    let fields: Vec<u64> = checked["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["field"].as_u64().unwrap())
        .collect();
    assert_eq!(fields, [0, 1, 2, 3]);
    // Good values have no problems.
    let checked = query(
        &doc,
        json!({"query": "property_form", "name": "Purchasing", "owner": c,
               "values": ["000123", "nordic metals", "3,5", "yes"]}),
    );
    assert_eq!(checked["problems"], json!([]));
    // Required is the form's rule only: set_property takes an empty text.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": c, "set": "Purchasing",
               "key": "Material number", "value": ""}),
    );
}

#[test]
fn saving_applies_all_values_together_and_one_undo_restores_them() {
    let (mut doc, bracket, _) = assembly();
    command(&mut doc, purchasing());
    let c = bracket.to_string();
    let owner = PropertyOwner::Component(bracket);
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": c,
               "values": ["000123", "Acme Steel", "2", false]}),
    );
    let before = doc.property_store().clone();
    let depth = doc.undo_depth();
    let reply = command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": c,
               "values": ["000124", "Nordic Metals", "", true]}),
    );
    // Three set, the emptied weight removed: one step named after the form.
    assert_eq!(reply["changed"], 4);
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Apply Purchasing"));
    assert_eq!(stored(&doc, owner, "Material number"), Some(text("000124")));
    assert_eq!(stored(&doc, owner, "Weight"), None);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.property_store(), &before);
    assert_eq!(stored(&doc, owner, "Material number"), Some(text("000123")));
    assert_eq!(
        stored(&doc, owner, "Weight"),
        Some(PropertyValue::Number(2.0))
    );
    assert_eq!(
        stored(&doc, owner, "Stocked"),
        Some(PropertyValue::Boolean(false))
    );

    // Unchanged values are not written again: no step at all.
    let depth = doc.undo_depth();
    let reply = command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": c,
               "values": ["000123", "Acme Steel", "2", false]}),
    );
    assert_eq!(reply["changed"], 0);
    assert_eq!(doc.undo_depth(), depth);
}

#[test]
fn a_populated_form_reopens_with_the_stored_values() {
    let (mut doc, bracket, _) = assembly();
    command(&mut doc, purchasing());
    let c = bracket.to_string();
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": c,
               "values": ["000123", "Nordic Metals", "2.5", true]}),
    );
    // The design reopened.
    let json = doc.to_json();
    let mut doc = Document::from_json(&json, MockKernel::default()).unwrap();
    let filled = query(
        &doc,
        json!({"query": "property_form", "name": "Purchasing", "owner": c}),
    );
    let fields = filled["fields"].as_array().unwrap();
    assert_eq!(fields[0]["value"], "000123", "the leading zeros stay");
    assert_eq!(fields[0]["from"], "value");
    assert_eq!(fields[1]["value"], "Nordic Metals");
    assert_eq!(fields[2]["value"], "2.5");
    assert_eq!(
        fields[3]["value"], true,
        "the stored yes/no, not the default"
    );
    assert_eq!(fields[3]["from"], "value");

    // Edited and saved: only the changed value is written.
    let reply = command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": c,
               "values": ["000123", "Acme Steel", "2.5", true]}),
    );
    assert_eq!(reply["changed"], 1);
    assert_eq!(
        stored(&doc, PropertyOwner::Component(bracket), "Material number"),
        Some(text("000123"))
    );

    // The keys are ordinary properties: Property Sets lists them, and a
    // parts list takes them as columns.
    let level = &query(&doc, json!({"query": "property_sets", "component": c}))["levels"][0];
    let set = level["sets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Purchasing")
        .unwrap();
    let keys: Vec<&str> = set["properties"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["key"].as_str().unwrap())
        .collect();
    assert_eq!(keys, ["Material number", "Supplier", "Weight", "Stocked"]);
    let list = query(
        &doc,
        json!({"query": "parts_list",
               "properties": ["Purchasing/Material number", "Supplier", "Stocked"]}),
    );
    let row = list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Bracket")
        .unwrap();
    assert_eq!(row["properties"]["Purchasing/Material number"], "000123");
    assert_eq!(row["properties"]["Supplier"], "Acme Steel");
    assert_eq!(row["properties"]["Stocked"], "yes");
    let other = list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Plate")
        .unwrap();
    assert_eq!(
        other["properties"]["Purchasing/Material number"],
        Value::Null
    );
}

#[test]
fn an_occurrence_keeps_its_component_values_until_one_changes() {
    let kernel = MockKernel::default();
    let mut doc = Document::new(kernel);
    let (component, first) = component_with_body(&mut doc, "Bracket");
    command(&mut doc, purchasing());
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing",
               "owner": component.to_string(), "values": ["000123", "Acme Steel", "", false]}),
    );
    let o = first.to_string();
    let filled = query(
        &doc,
        json!({"query": "property_form", "name": "Purchasing", "owner": o}),
    );
    assert_eq!(filled["fields"][0]["value"], "000123");
    assert_eq!(filled["fields"][0]["from"], "inherited");
    // The component's values unchanged: the occurrence stores none.
    let reply = command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": o,
               "values": ["000123", "Acme Steel", "", false]}),
    );
    assert_eq!(reply["changed"], 0);
    assert!(
        doc.property_store()
            .sets(PropertyOwner::Occurrence(first))
            .is_empty()
    );
    // One changed: the occurrence's own value over its component's.
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": o,
               "values": ["000123", "Nordic Metals", "", false]}),
    );
    let own = doc.property_store().sets(PropertyOwner::Occurrence(first));
    assert_eq!(own.len(), 1);
    assert_eq!(own[0].properties.len(), 1);
    assert_eq!(own[0].properties[0].key, "Supplier");
}

#[test]
fn a_number_field_keeps_a_quantity_and_an_own_type_checks_its_values() {
    let (mut doc, bracket, _) = assembly();
    let c = bracket.to_string();
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": c, "set": "Size", "key": "Length",
               "type": "length", "value": "120 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "define_property_type", "name": "Grade", "base": "text",
               "values": ["S235", "S355"]}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": c, "set": "Size", "key": "Grade",
               "type": "Grade", "value": "S235"}),
    );
    command(
        &mut doc,
        json!({"cmd": "save_property_form", "name": "Size", "fields": [
            {"set": "Size", "key": "Length", "editor": "number"},
            {"set": "Size", "key": "Grade", "editor": "text"}
        ]}),
    );
    let filled = query(
        &doc,
        json!({"query": "property_form", "name": "Size", "owner": c}),
    );
    assert_eq!(filled["fields"][0]["value"], "120 mm");
    assert_eq!(filled["fields"][0]["type"], "length");
    let error = refused(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Size", "owner": c,
               "values": ["150", "S999"]}),
    );
    assert!(error.contains("Grade: Grade allows S235, S355"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Size", "owner": c,
               "values": ["150", "S355"]}),
    );
    let length = doc
        .property_store()
        .get(PropertyOwner::Component(bracket), "Size", "Length")
        .unwrap();
    assert_eq!(length.ty, "length");
    assert_eq!(length.value, PropertyValue::Number(150.0));
    let grade = doc
        .property_store()
        .get(PropertyOwner::Component(bracket), "Size", "Grade")
        .unwrap();
    assert_eq!(grade.ty, "Grade");
}

#[test]
fn a_form_that_cannot_be_kept_is_refused_in_words() {
    let (mut doc, _, _) = assembly();
    let field = |extra: Value| {
        let mut field = json!({"set": "Purchasing", "key": "Supplier", "editor": "text"});
        for (k, v) in extra.as_object().unwrap() {
            field[k] = v.clone();
        }
        field
    };
    let cases = [
        (
            json!({"cmd": "save_property_form", "name": " ", "fields": [field(json!({}))]}),
            "needs a name",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F", "fields": []}),
            "has no fields",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({"editor": "choice"}))]}),
            "needs its choices",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({"choices": ["A"]}))]}),
            "only a choice field",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({"editor": "choice", "choices": ["A", "a"]}))]}),
            "twice",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({"editor": "choice", "choices": ["A"], "default": "B"}))]}),
            "not one of its choices",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({"editor": "number", "default": "many"}))]}),
            "not a number",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({})), field(json!({"editor": "number"}))]}),
            "in the form twice",
        ),
        (
            json!({"cmd": "save_property_form", "name": "F",
                "fields": [field(json!({"set": "Computed"}))]}),
            "computed values",
        ),
    ];
    for (command, message) in cases {
        let error = refused(&mut doc, command);
        assert!(error.contains(message), "{message}: {error}");
    }
    assert!(doc.property_forms().is_empty());
    let error = refused(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Missing", "owner": "C0", "values": []}),
    );
    assert!(
        error.contains("there is no property form Missing"),
        "{error}"
    );
    command(&mut doc, purchasing());
    let error = refused(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Purchasing", "owner": "C0",
               "values": ["000123"]}),
    );
    assert!(error.contains("has 4 fields, not 1"), "{error}");
}
