// SPDX-License-Identifier: MIT
//! Property Sets and Property Forms after mitcad#5675 on the mock kernel,
//! the reporter's case (a parameter `total_length1` of 359.629258 mm):
//!
//! 1. A form's field offers every type Add Property does: a Length field
//!    applied to a component without that property makes a length from
//!    `{param:total_length1}` and from `359.6 mm`, an Area field refuses
//!    the length parameter with the reason, a Number field on an existing
//!    length still writes the length; whole numbers, dates and own types
//!    too; a forms file is version 2 only with the new editors.
//! 2. A stored length, number or angle on Automatic takes the design's
//!    Decimals: with Decimals 3 a Length `{param:total_length1}` shows
//!    `359.629 mm` in Property Sets, the Build tab's bill of materials, a
//!    drawing's parts list, a title block field and through `{Key}`; its
//!    own Decimals 1 win (`359.6 mm`); the design's Automatic shows it as
//!    before. A drawing's own text keeps the parameter's automatic text.
//! 3. A Text property's decimals are those of its parameter references:
//!    `Length: {param:total_length1}` with 2 reads `Length: 359.63 mm`,
//!    with the Thousands separator and a 12345.6789 mm parameter
//!    `Length: 12,345.68 mm` (the CSV text ungrouped); on Automatic it
//!    follows the design's Decimals.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A property of a component as Property Sets shows it.
fn shown(doc: &Document<MockKernel>, component: &str, key: &str) -> Value {
    let levels = query(
        doc,
        json!({"query": "property_sets", "component": component}),
    );
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .find(|p| p["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {levels}"))
}

/// Plate's row of the Build tab's bill of materials with these columns.
fn bom_row(doc: &Document<MockKernel>, keys: &[&str]) -> Value {
    let rows = query(doc, json!({"query": "parts_list", "properties": keys}))["rows"].clone();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Plate")
        .unwrap_or_else(|| panic!("no Plate: {rows}"))
        .clone()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]
        .clone()
}

/// The texts drawn on the first sheet (its parts list's cells among them).
fn texts(doc: &Document<MockKernel>) -> Vec<String> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// A title block field's text, by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let s = sheet(doc);
    s["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {}", s["title_fields"]))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// What the first sheet's text on the sheet (annotation 1) shows.
fn note(doc: &Document<MockKernel>) -> String {
    let s = sheet(doc);
    s["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == 1)
        .unwrap_or_else(|| panic!("no text: {s}"))["label"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn set_decimals(doc: &mut Document<MockKernel>, decimals: Value) {
    command(
        doc,
        json!({"cmd": "set_physical_decimals", "decimals": decimals}),
    );
}

/// The reporter's design: one component, Plate (C1, a 40 × 30 × 5 mm
/// block); the parameters total_length1 (359.629258 mm), big
/// (12345.6789 mm) and ratio (2.718281, no unit); a drawing on the ISO
/// template with a text on the sheet `L={param:total_length1}` (1), a
/// parts list of the item, the name, Size, Ref and Note (2), and its TITLE
/// field `S={Size}` (the root's Size).
fn reported() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "total_length1", "expression": "359.629258 mm"},
            {"cmd": "add_parameter", "name": "big", "expression": "12345.6789 mm"},
            {"cmd": "add_parameter", "name": "ratio", "expression": "2.718281", "unit": ""},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "at": [30, 60],
               "text": "L={param:total_length1}"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280],
               "table": {"columns": ["item", "name", "Size", "Ref", "Note"]}}),
    );
    let mut layout = sheet(&doc)["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!("S={Size}");
        }
    }
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
    doc
}

#[test]
fn a_length_field_makes_a_length_from_a_parameter_or_a_value() {
    let mut doc = reported();
    command(
        &mut doc,
        json!({"cmd": "save_property_form", "name": "Sizes", "fields": [
            {"set": "Sizes", "key": "Run", "editor": "length"},
            {"set": "Sizes", "key": "Rise", "editor": "length"}
        ]}),
    );
    let applied = command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Sizes", "owner": "C1",
               "values": ["{param:total_length1}", "359.6 mm"]}),
    );
    assert_eq!(applied["changed"], 2, "{applied}");
    // Lengths, as Add Property makes them: the parameter kept as written.
    let run = shown(&doc, "C1", "Run");
    assert_eq!(run["type"], "length", "{run}");
    assert_eq!(run["value"], "{param:total_length1}", "{run}");
    assert_eq!(run["text"], "359.629258 mm", "{run}");
    let rise = shown(&doc, "C1", "Rise");
    assert_eq!(rise["type"], "length", "{rise}");
    assert_eq!(rise["value"], 359.6, "{rise}");
    assert_eq!(rise["text"], "359.6 mm", "{rise}");
    // The form shows them as they are edited, and applying it unchanged
    // changes nothing, also with the design's Decimals rounding them.
    set_decimals(&mut doc, json!(1));
    let filled = query(
        &doc,
        json!({"query": "property_form", "name": "Sizes", "owner": "C1"}),
    );
    assert_eq!(filled["fields"][0]["value"], "{param:total_length1}");
    assert_eq!(filled["fields"][0]["type"], "length");
    assert_eq!(filled["fields"][1]["value"], "359.6 mm");
    let values = vec![
        filled["fields"][0]["value"].clone(),
        filled["fields"][1]["value"].clone(),
    ];
    let again = command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Sizes", "owner": "C1", "values": values}),
    );
    assert_eq!(again["changed"], 0, "{again}");

    // An Area field refuses the length parameter with the reason.
    command(
        &mut doc,
        json!({"cmd": "save_property_form", "name": "Faces", "fields": [
            {"set": "Sizes", "key": "Face", "editor": "area"}
        ]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Faces", "owner": "C1",
               "values": ["{param:total_length1}"]}),
    );
    assert!(
        error.contains("Face: the parameter is a length, not an area"),
        "{error}"
    );
    let checked = query(
        &doc,
        json!({"query": "property_form", "name": "Faces", "owner": "C1",
               "values": ["{param:total_length1}"]}),
    );
    assert_eq!(
        checked["problems"][0]["message"], "Face: the parameter is a length, not an area",
        "{checked}"
    );
    // A value that is no area, in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Faces", "owner": "C1",
               "values": ["wide"]}),
    );
    assert!(error.contains("Face needs an area"), "{error}");

    // A Number field on the existing length still writes the length.
    command(
        &mut doc,
        json!({"cmd": "save_property_form", "name": "Plain", "fields": [
            {"set": "Sizes", "key": "Rise", "editor": "number"}
        ]}),
    );
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "Plain", "owner": "C1", "values": ["400"]}),
    );
    let rise = shown(&doc, "C1", "Rise");
    assert_eq!(rise["type"], "length", "{rise}");
    assert_eq!(rise["value"], 400.0, "{rise}");
}

#[test]
fn a_form_offers_every_type_add_property_does() {
    let mut doc = reported();
    command(
        &mut doc,
        json!({"cmd": "define_property_type", "name": "Grade", "base": "text",
               "values": ["S235", "S355"]}),
    );
    command(
        &mut doc,
        json!({"cmd": "save_property_form", "name": "More", "fields": [
            {"set": "Sizes", "key": "Count", "editor": "integer", "default": 2},
            {"set": "Sizes", "key": "Made", "editor": "date"},
            {"set": "Sizes", "key": "Grade", "editor": "own_type", "own_type": "grade"},
            {"set": "Sizes", "key": "Weight", "editor": "mass", "default": "2.5 kg"},
            {"set": "Sizes", "key": "Tilt", "editor": "angle"},
            {"set": "Sizes", "key": "Load", "editor": "number"}
        ]}),
    );
    let filled = query(
        &doc,
        json!({"query": "property_form", "name": "More", "owner": "C1"}),
    );
    let fields = filled["fields"].as_array().unwrap();
    assert_eq!(fields[0]["value"], "2", "{filled}");
    assert_eq!(fields[0]["from"], "default", "{filled}");
    assert_eq!(fields[2]["own_type"], "grade", "{filled}");
    assert_eq!(fields[2]["base"], "text", "{filled}");
    assert_eq!(fields[2]["values"], json!(["S235", "S355"]), "{filled}");
    assert_eq!(fields[3]["value"], "2.5 kg", "{filled}");
    command(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "More", "owner": "C1",
               "values": ["3", "2026-12-01", "S355", "2.5 kg", "15 deg", "{param:ratio}"]}),
    );
    let types: Vec<(String, Value)> = ["Count", "Made", "Grade", "Weight", "Tilt", "Load"]
        .iter()
        .map(|key| {
            let p = shown(&doc, "C1", key);
            (p["type"].as_str().unwrap().to_owned(), p["value"].clone())
        })
        .collect();
    assert_eq!(types[0], ("integer".to_owned(), json!(3)));
    assert_eq!(types[1], ("date".to_owned(), json!("2026-12-01")));
    assert_eq!(types[2], ("Grade".to_owned(), json!("S355")));
    assert_eq!(types[3].0, "mass");
    assert_eq!(types[4].0, "angle");
    // A plain number takes a parameter without a unit, as before.
    assert_eq!(types[5], ("number".to_owned(), json!("{param:ratio}")));
    // Refused in words: a whole number, a date, an own type's value.
    let error = refused(
        &mut doc,
        json!({"cmd": "apply_property_form", "name": "More", "owner": "C1",
               "values": ["2.5", "tomorrow", "S999", "", "", ""]}),
    );
    assert!(error.contains("Count needs a whole number"), "{error}");
    assert!(error.contains("Made needs a date (YYYY-MM-DD)"), "{error}");
    assert!(error.contains("Grade: Grade allows S235, S355"), "{error}");
    // Refused definitions: an own type's field without its type, a type
    // on another field, a default its editor does not take.
    let field = |extra: Value| {
        let mut field = json!({"set": "Sizes", "key": "X"});
        for (k, v) in extra.as_object().unwrap() {
            field[k] = v.clone();
        }
        json!({"cmd": "save_property_form", "name": "Broken", "fields": [field]})
    };
    for (extra, message) in [
        (
            json!({"editor": "own_type"}),
            "needs the property type it writes",
        ),
        (
            json!({"editor": "length", "own_type": "Grade"}),
            "only a field of an own type names a type",
        ),
        (
            json!({"editor": "integer", "default": 2.5}),
            "not a whole number",
        ),
        (json!({"editor": "date", "default": "soon"}), "not a date"),
    ] {
        let error = refused(&mut doc, field(extra));
        assert!(error.contains(message), "{message}: {error}");
    }
}

#[test]
fn a_forms_file_is_version_two_only_with_the_new_editors() {
    let mut doc = reported();
    command(
        &mut doc,
        json!([
            {"cmd": "save_property_form", "name": "Old", "fields": [
                {"set": "Purchasing", "key": "Supplier", "editor": "choice",
                 "choices": ["Acme Steel", "Nordic Metals"]},
                {"set": "Purchasing", "key": "Weight", "editor": "number"},
                {"set": "Purchasing", "key": "Stocked", "editor": "yes_no"},
                {"set": "Purchasing", "key": "Number", "editor": "text"}
            ]},
            {"cmd": "save_property_form", "name": "New", "fields": [
                {"set": "Sizes", "key": "Run", "editor": "length"}
            ]},
        ]),
    );
    let file = |doc: &Document<MockKernel>, names: Value| -> Value {
        let text = query(doc, json!({"query": "property_forms", "names": names}))["file"]
            .as_str()
            .unwrap()
            .to_owned();
        serde_json::from_str(&text).unwrap()
    };
    let old = file(&doc, json!(["Old"]));
    assert_eq!(old["version"], 1, "{old}");
    let both = file(&doc, json!(["Old", "New"]));
    assert_eq!(both["version"], 2, "{both}");
    assert_eq!(both["forms"][1]["fields"][0]["editor"], "length");
    // Both read into another design; the old form unchanged.
    let mut other = Document::new(MockKernel::default());
    let names = command(
        &mut other,
        json!({"cmd": "import_property_forms", "text": both.to_string()}),
    );
    assert_eq!(names["names"], json!(["Old", "New"]));
    assert_eq!(
        query(&other, json!({"query": "property_forms", "names": ["Old"]}))["forms"][0],
        old["forms"][0]
    );
    // A file of a newer version is refused.
    let mut newer = both.clone();
    newer["version"] = json!(3);
    let error = refused(
        &mut other,
        json!({"cmd": "import_property_forms", "text": newer.to_string()}),
    );
    assert!(error.contains("newer version"), "{error}");
    // Kept in the design file.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn a_length_on_automatic_follows_the_designs_decimals() {
    let mut doc = reported();
    command(
        &mut doc,
        json!([
            {"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Size",
             "type": "length", "value": "{param:total_length1}"},
            {"cmd": "set_property", "owner": "C0", "set": "Sizes", "key": "Size",
             "type": "length", "value": "{param:total_length1}"},
            {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Ref",
             "value": "{Size}"},
            {"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Width",
             "type": "length", "value": "12.46"},
            {"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Ratio",
             "type": "number", "value": "{param:ratio}"},
            {"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Count",
             "type": "integer", "value": 12},
            {"cmd": "set_property", "owner": "C1", "set": "Physical", "key": "Mass",
             "type": "mass", "value": 1234.5},
        ]),
    );
    // The design's Automatic: as before.
    assert_eq!(shown(&doc, "C1", "Size")["text"], "359.629258 mm");
    assert_eq!(shown(&doc, "C1", "Width")["text"], "12.46 mm");
    assert_eq!(field(&doc, "TITLE"), "S=359.629258 mm");

    // The design's Decimals 3: every stored length, number and mass on
    // Automatic takes them, wherever it is shown.
    set_decimals(&mut doc, json!(3));
    let size = shown(&doc, "C1", "Size");
    assert_eq!(size["text"], "359.629 mm", "{size}");
    assert!(size.get("decimals").is_none(), "Automatic: {size}");
    assert_eq!(size["written"], "{param:total_length1}", "{size}");
    let width = shown(&doc, "C1", "Width");
    assert_eq!(width["text"], "12.460 mm", "{width}");
    assert_eq!(
        width["edit_text"], "12.46 mm",
        "edited as its value: {width}"
    );
    assert_eq!(shown(&doc, "C1", "Ratio")["text"], "2.718");
    assert_eq!(shown(&doc, "C1", "Mass")["text"], "1234.500 kg");
    // A whole number never has decimals.
    assert_eq!(shown(&doc, "C1", "Count")["text"], "12");
    // Through `{Key}`, the Build tab's bill of materials, a drawing's
    // parts list and a title block field.
    assert_eq!(shown(&doc, "C1", "Ref")["text"], "359.629 mm");
    let row = bom_row(&doc, &["Size", "Ref"]);
    assert_eq!(row["properties"]["Size"], "359.629 mm", "{row}");
    assert_eq!(row["properties"]["Ref"], "359.629 mm", "{row}");
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "359.629 mm"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t == "359.629258 mm"), "{drawn:?}");
    assert_eq!(field(&doc, "TITLE"), "S=359.629 mm");
    // A drawing's own text keeps the parameter's automatic text.
    assert_eq!(note(&doc), "L=359.629258 mm");

    // Its own Decimals 1 win over the design's.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Size",
               "decimals": 1}),
    );
    assert_eq!(shown(&doc, "C1", "Size")["text"], "359.6 mm");
    assert_eq!(shown(&doc, "C1", "Ref")["text"], "359.6 mm");
    let row = bom_row(&doc, &["Size"]);
    assert_eq!(row["properties"]["Size"], "359.6 mm", "{row}");
    assert!(texts(&doc).iter().any(|t| t == "359.6 mm"));

    // The design's Automatic again: the length on Automatic as before,
    // the one with its own decimals keeps them.
    set_decimals(&mut doc, Value::Null);
    assert_eq!(shown(&doc, "C1", "Width")["text"], "12.46 mm");
    assert_eq!(shown(&doc, "C1", "Ratio")["text"], "2.718281");
    assert_eq!(shown(&doc, "C1", "Size")["text"], "359.6 mm");
    assert_eq!(field(&doc, "TITLE"), "S=359.629258 mm");
    assert_eq!(note(&doc), "L=359.629258 mm");
}

#[test]
fn a_text_takes_decimals_for_its_parameters() {
    let mut doc = reported();
    let note_answer = command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Note",
               "value": "Length: {param:total_length1}", "decimals": 2}),
    );
    assert_eq!(note_answer["text"], "Length: 359.63 mm", "{note_answer}");
    let shown_note = shown(&doc, "C1", "Note");
    assert_eq!(shown_note["text"], "Length: 359.63 mm", "{shown_note}");
    assert_eq!(shown_note["decimals"], 2, "{shown_note}");
    assert_eq!(
        shown_note["written"], "Length: {param:total_length1}",
        "{shown_note}"
    );
    // Wherever it is shown: `{Key}`, the bills of materials.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Ref",
               "value": "{Note}"}),
    );
    assert_eq!(shown(&doc, "C1", "Ref")["text"], "Length: 359.63 mm");
    let row = bom_row(&doc, &["Note", "Ref"]);
    assert_eq!(row["properties"]["Note"], "Length: 359.63 mm", "{row}");
    assert_eq!(row["properties"]["Ref"], "Length: 359.63 mm", "{row}");
    assert!(
        texts(&doc).iter().any(|t| t == "Length: 359.63 mm"),
        "{:?}",
        texts(&doc)
    );

    // The Thousands separator: grouped, the CSV text plain.
    command(
        &mut doc,
        json!([
            {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Note",
             "value": "Length: {param:big}"},
            {"cmd": "set_thousands_separator", "on": true},
        ]),
    );
    assert_eq!(shown(&doc, "C1", "Note")["text"], "Length: 12,345.68 mm");
    let row = bom_row(&doc, &["Note"]);
    assert_eq!(row["properties"]["Note"], "Length: 12,345.68 mm", "{row}");
    assert_eq!(
        row["properties_plain"]["Note"], "Length: 12345.68 mm",
        "{row}"
    );

    // Automatic: as before while the design has none, else the design's.
    command(
        &mut doc,
        json!([
            {"cmd": "set_thousands_separator", "on": false},
            {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Note",
             "value": "Length: {param:total_length1}", "decimals": null},
        ]),
    );
    assert_eq!(shown(&doc, "C1", "Note")["text"], "Length: 359.629258 mm");
    set_decimals(&mut doc, json!(3));
    assert_eq!(shown(&doc, "C1", "Note")["text"], "Length: 359.629 mm");
    assert_eq!(shown(&doc, "C1", "Ref")["text"], "Length: 359.629 mm");

    // Kept in the file and read back.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Note",
               "decimals": 2}),
    );
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(shown(&loaded, "C1", "Note")["text"], "Length: 359.63 mm");
    assert_eq!(loaded.to_json(), saved);
    // A date still has none.
    let error = refused(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Made",
               "type": "date", "value": "2026-12-01", "decimals": 2}),
    );
    assert!(
        error.contains("only numbers, quantities and texts have decimals of their own"),
        "{error}"
    );
}
