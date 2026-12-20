// SPDX-License-Identifier: MIT
//! Parameters' values in the design's number formats (mitcad#5434) on the
//! mock kernel: with the design's Decimals 3 and Thousands separator on,
//! `{param:total_length1}` (12345.6789 mm) reads `12,345.6789 mm` in a
//! title block field and a drawing's text (`12.345,6789 mm` with a decimal
//! comma) and, with the design's Decimals since mitcad#5675,
//! `12,345.679 mm` in a Text property and the bills of materials; an area
//! parameter takes the design's decimals in a drawing's text as in a title
//! block field, and a Length property written as `{param:total_length1}`
//! with its own 3 decimals reads `12,345.679 mm` in Property Sets, the
//! parts lists and through `{Key}` on a drawing. Values being edited and
//! the CSV texts stay ungrouped; a parameter whose unit does not fit the
//! property's type is refused in words; a design with the Thousands
//! separator off reads as before.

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

fn set_format(doc: &mut Document<MockKernel>, decimals: Value, grouped: bool) {
    command(
        doc,
        json!([
            {"cmd": "set_physical_decimals", "decimals": decimals},
            {"cmd": "set_thousands_separator", "on": grouped},
        ]),
    );
}

/// The reporter's design: one component, Plate (C1, a 40 × 30 × 5 mm
/// block); the parameters total_length1 (12345.6789 mm), face_area
/// (1234.56789 mm², as Make Parameter makes an area) and Maker (a text);
/// Plate's Label `{param:total_length1}` (a text) and Span, a length
/// written as `{param:total_length1}` with 3 decimals of its own; the
/// design's own Span the same; a drawing on the ISO template with a text
/// on the sheet `L={param:total_length1} A={param:face_area}` (1), a parts
/// list of the item, the name, Label and Span (2), and its TITLE field
/// `L={param:total_length1} A={param:face_area} S={Span}`.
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
            {"cmd": "add_parameter", "name": "total_length1", "expression": "12345.6789 mm"},
            {"cmd": "add_parameter", "name": "face_area", "expression": "1234.56789 mm^2",
             "unit": "mm^2"},
            {"cmd": "add_parameter", "name": "Maker", "expression": "'ACME'"},
        ]),
    );
    let span = command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Span",
               "type": "length", "value": "{param:total_length1}", "decimals": 3}),
    );
    // Stored as written; what it shows in the answer.
    assert_eq!(span["value"], "{param:total_length1}", "{span}");
    assert_eq!(span["text"], "12345.679 mm", "{span}");
    command(
        &mut doc,
        json!([
            {"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Label",
             "value": "{param:total_length1}"},
            {"cmd": "set_property", "owner": "C0", "set": "Sizes", "key": "Span",
             "type": "length", "value": "{param:total_length1}", "decimals": 3},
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
               "text": "L={param:total_length1} A={param:face_area}"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280],
               "table": {"columns": ["item", "name", "Label", "Span"]}}),
    );
    let mut layout = sheet(&doc)["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!("L={param:total_length1} A={param:face_area} S={Span}");
        }
    }
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
    doc
}

#[test]
fn a_parameter_is_grouped_wherever_a_property_value_is() {
    let mut doc = reported();
    // The design's formats off: every text as before (the length's own 3
    // decimals aside).
    assert_eq!(shown(&doc, "C1", "Label")["text"], "12345.6789 mm");
    assert_eq!(
        field(&doc, "TITLE"),
        "L=12345.6789 mm A=1234.56789 mm^2 S=12345.679 mm"
    );
    assert_eq!(note(&doc), "L=12345.6789 mm A=1234.56789 mm^2");

    // Decimals 3, Thousands separator off: the area takes the design's
    // decimals in the text on the sheet as in the field; the length keeps
    // its automatic text there, while the Text property on Automatic
    // takes the design's Decimals (mitcad#5675).
    set_format(&mut doc, json!(3), false);
    assert_eq!(note(&doc), "L=12345.6789 mm A=1234.568 mm^2");
    assert_eq!(
        field(&doc, "TITLE"),
        "L=12345.6789 mm A=1234.568 mm^2 S=12345.679 mm"
    );
    assert_eq!(shown(&doc, "C1", "Label")["text"], "12345.679 mm");

    // Thousands separator on: grouped in Property Sets, edited as written.
    set_format(&mut doc, json!(3), true);
    let label = shown(&doc, "C1", "Label");
    assert_eq!(label["text"], "12,345.679 mm", "{label}");
    assert_eq!(label["written"], "{param:total_length1}", "{label}");
    // The title block field and the text on the sheet.
    assert_eq!(
        field(&doc, "TITLE"),
        "L=12,345.6789 mm A=1,234.568 mm^2 S=12,345.679 mm"
    );
    assert_eq!(note(&doc), "L=12,345.6789 mm A=1,234.568 mm^2");
    // The Build tab's bill of materials, its CSV texts ungrouped.
    let row = bom_row(&doc, &["Label", "Span"]);
    assert_eq!(row["properties"]["Label"], "12,345.679 mm", "{row}");
    assert_eq!(row["properties"]["Span"], "12,345.679 mm", "{row}");
    assert_eq!(row["properties_plain"]["Label"], "12345.679 mm", "{row}");
    assert_eq!(row["properties_plain"]["Span"], "12345.679 mm", "{row}");
    // The drawing's parts list: Label and Span alike.
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "12,345.679 mm"), "{drawn:?}");
    assert!(!drawn.iter().any(|t| t == "12,345.6789 mm"), "{drawn:?}");

    // A drawing with a decimal comma: the point groups.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": "comma"}),
    );
    assert_eq!(
        field(&doc, "TITLE"),
        "L=12.345,6789 mm A=1.234,568 mm^2 S=12.345,679 mm"
    );
    assert_eq!(note(&doc), "L=12.345,6789 mm A=1.234,568 mm^2");
    let drawn = texts(&doc);
    assert!(drawn.iter().any(|t| t == "12.345,679 mm"), "{drawn:?}");

    // A text parameter as typed; the parameter itself unchanged.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Maker",
               "value": "{param:Maker}"}),
    );
    assert_eq!(shown(&doc, "C1", "Maker")["text"], "ACME");
    let parameters = doc.parameters();
    let length = parameters
        .get(parameters.find("total_length1").unwrap())
        .unwrap();
    assert!((length.value_in_unit() - 12345.6789).abs() < 1e-9);

    // Off again: as before.
    set_format(&mut doc, Value::Null, false);
    assert_eq!(shown(&doc, "C1", "Label")["text"], "12345.6789 mm");
}

#[test]
fn a_length_property_takes_a_parameter_with_its_own_decimals() {
    let mut doc = reported();
    set_format(&mut doc, json!(3), true);
    // Property Sets: the parameter's value with the property's own 3
    // decimals and grouped; edited as written.
    let span = shown(&doc, "C1", "Span");
    assert_eq!(span["text"], "12,345.679 mm", "{span}");
    assert_eq!(span["written"], "{param:total_length1}", "{span}");
    assert_eq!(span["value"], "{param:total_length1}", "{span}");
    assert_eq!(span["decimals"], 3, "{span}");
    assert!(span.get("warning").is_none(), "{span}");
    assert!(span.get("edit_text").is_none(), "{span}");
    // A `{Key}` reference to it, in a property and on the drawing.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Identity", "key": "Size",
               "value": "S={Span}"}),
    );
    assert_eq!(shown(&doc, "C1", "Size")["text"], "S=12,345.679 mm");
    assert!(field(&doc, "TITLE").ends_with("S=12,345.679 mm"));
    // Find in Design compares the parameter's value.
    let found = query(
        &doc,
        json!({"query": "property_search", "text": "Span > 12000 mm"}),
    )["matches"]
        .clone();
    assert!(
        found.as_array().unwrap().iter().any(|m| m["owner"] == "C1"),
        "{found}"
    );
    // It follows the parameter, and its rename.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "total_length1", "expression": "2 m"}),
    );
    assert_eq!(shown(&doc, "C1", "Span")["text"], "2,000.000 mm");
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "total_length1", "new_name": "overall"}),
    );
    let span = shown(&doc, "C1", "Span");
    assert_eq!(span["written"], "{param:overall}", "{span}");
    assert_eq!(span["text"], "2,000.000 mm", "{span}");

    // A plain number takes a parameter without a unit, with its label.
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "ratio", "expression": "1234.5", "unit": ""},
            {"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Load",
             "type": "number", "value": "{param:ratio}", "unit": "N", "decimals": 2},
        ]),
    );
    assert_eq!(shown(&doc, "C1", "Load")["text"], "1,234.50 N");

    // A parameter that names nothing: kept as written, with the warning.
    let missing = command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": "Depth",
               "type": "length", "value": "{param:Depth}"}),
    );
    assert_eq!(missing["text"], "{param:Depth}", "{missing}");
    assert_eq!(missing["missing"], json!(["param:Depth"]), "{missing}");
    let depth = shown(&doc, "C1", "Depth");
    assert_eq!(depth["text"], "{param:Depth}", "{depth}");
    assert!(
        depth["warning"]
            .as_str()
            .is_some_and(|w| w.contains("Refers to nothing")),
        "{depth}"
    );

    // Kept in the file and read back.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(shown(&loaded, "C1", "Span")["text"], "2,000.000 mm");
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn a_parameter_whose_unit_does_not_fit_is_refused_in_words() {
    let mut doc = reported();
    let set = |key: &str, ty: &str, value: &str| {
        json!({"cmd": "set_property", "owner": "C1", "set": "Sizes", "key": key,
               "type": ty, "value": value})
    };
    let error = refused(&mut doc, set("Face", "area", "{param:total_length1}"));
    assert!(
        error.contains("the parameter is a length, not an area"),
        "{error}"
    );
    let error = refused(&mut doc, set("Made", "length", "{param:Maker}"));
    assert!(
        error.contains("the parameter is a text, not a length"),
        "{error}"
    );
    let error = refused(&mut doc, set("Weight", "mass", "{param:total_length1}"));
    assert!(error.contains("not a mass"), "{error}");
    let error = refused(&mut doc, set("Count", "number", "{param:face_area}"));
    assert!(error.contains("not a plain number"), "{error}");
    // More than one reference, or words around it: no number.
    let error = refused(&mut doc, set("Twice", "length", "{param:total_length1} mm"));
    assert!(error.contains("not a value of type length"), "{error}");
    // A whole number takes none.
    let error = refused(&mut doc, set("Pieces", "integer", "{param:total_length1}"));
    assert!(error.contains("not a value of type integer"), "{error}");
    // An area takes the area parameter, with the design's decimals.
    set_format(&mut doc, json!(3), true);
    command(&mut doc, set("Face", "area", "{param:face_area}"));
    assert_eq!(shown(&doc, "C1", "Face")["text"], "1,234.568 mm^2");
}
