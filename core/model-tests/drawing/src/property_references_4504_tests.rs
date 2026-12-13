// SPDX-License-Identifier: MIT
//! Property values that refer to other values (mitcad#4504) on the mock
//! kernel: a component's `Weight` of `{Mass}` shows the computed mass with
//! the design's decimals in Property Sets, in the Build tab's and a
//! drawing's bill of materials and in a title block field `{Weight}`, and
//! follows a change of the material; `{param:Name}` follows its parameter
//! and its rename; a name that names nothing stays as written with a
//! warning; a value that would refer back to itself is refused; Find in
//! Design compares the value shown; plain values stay as they were.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::ids::ComponentUid;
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

/// A property of `owner` as Property Sets shows it (computed values too).
fn shown(doc: &Document<MockKernel>, owner: &str, key: &str) -> Value {
    let levels = query(
        doc,
        json!({"query": "property_sets", "component": owner, "computed": true}),
    );
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .find(|p| p["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {levels}"))
}

fn set(doc: &mut Document<MockKernel>, owner: &str, key: &str, value: &str) -> Value {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": "Identity", "key": key,
               "value": value}),
    )
}

/// A 40 × 30 × 20 mm steel block in the root, which the mock kernel
/// measures, with a drawing on the ISO template.
fn templated() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "height", "value": "20 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}},
            {"cmd": "set_component_material", "component": "C0", "material": "steel"},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:2"}),
    );
    doc
}

/// The computed mass's number in kg, as the automatic text gives it.
fn computed_kg(doc: &Document<MockKernel>) -> f64 {
    let text = doc
        .component_property_of(ComponentUid::ROOT, None, "Mass")
        .expect("a computed mass");
    let (number, unit) = text.split_once(' ').unwrap();
    assert_eq!(unit, "kg");
    number.parse().unwrap()
}

/// A title block field's text on the first sheet, by its label.
fn field(doc: &Document<MockKernel>, label: &str) -> String {
    let answer = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0, "title": "Bracket"}),
    );
    answer["sheets"][0]["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {answer}"))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The first sheet's TITLE field given `text`, as the title block editor
/// sends it.
fn title_text(doc: &mut Document<MockKernel>, text: &str) {
    let sheet = query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]
        .clone();
    let mut layout = sheet["title_block_layout"].clone();
    for f in layout["fields"].as_array_mut().unwrap() {
        if f["label"] == "TITLE" {
            f["text"] = json!(text);
        }
    }
    command(
        doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
}

#[test]
fn a_weight_of_the_mass_shows_it_with_the_designs_decimals_everywhere() {
    let mut doc = templated();
    command(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": 2}),
    );
    let answer = set(&mut doc, "C0", "Weight", "{Mass}");
    let kg = computed_kg(&doc);
    let expected = format!("{kg:.2} kg");
    // The command's answer says what it shows; the value is stored as
    // written.
    assert_eq!(answer["value"], "{Mass}");
    assert_eq!(answer["text"], expected.as_str());
    assert!(answer.get("warning").is_none(), "{answer}");
    let weight = shown(&doc, "C0", "Weight");
    assert_eq!(weight["text"], expected.as_str(), "{weight}");
    assert_eq!(weight["written"], "{Mass}");
    assert_eq!(weight["value"], "{Mass}");
    assert!(weight.get("missing").is_none(), "{weight}");
    // A title block field `{Weight}`, with a drawing's decimal comma too.
    title_text(&mut doc, "W={Weight}");
    assert_eq!(field(&doc, "TITLE"), format!("W={expected}"));
    assert_eq!(
        doc.component_property_for_title(ComponentUid::ROOT, "Weight", DecimalSeparator::Comma)
            .unwrap(),
        expected.replace('.', ",")
    );
    // The file keeps it as written.
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let stored: Vec<Value> = file["properties"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|o| o["sets"].as_array().unwrap().clone())
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .filter(|p| p["key"] == "Weight")
        .collect();
    assert_eq!(stored.len(), 1);
    assert_eq!(stored[0]["value"], "{Mass}");

    // Another material: the weight follows the mass.
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "aluminum"}),
    );
    let lighter = computed_kg(&doc);
    assert!(lighter < kg, "{lighter} {kg}");
    assert_eq!(
        shown(&doc, "C0", "Weight")["text"],
        format!("{lighter:.2} kg").as_str()
    );
    assert_eq!(field(&doc, "TITLE"), format!("W={lighter:.2} kg"));
    // Automatic decimals: the mass's own text.
    command(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": null}),
    );
    assert_eq!(
        shown(&doc, "C0", "Weight")["text"],
        doc.component_property_of(ComponentUid::ROOT, None, "Mass")
            .unwrap()
            .as_str()
    );
}

/// A design with one component, Plate (a 40 × 30 × 5 mm steel block the
/// mock kernel measures), and a drawing of it with a parts list of the
/// item, the name, the quantity and the column `Weight`.
fn listed() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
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
            {"cmd": "set_component_material", "component": "C1", "material": "steel"},
            {"cmd": "activate_component", "component": "C0"},
            {"cmd": "add_drawing", "template": "iso"},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280], "table": {"columns": ["item", "name", "quantity", "Weight"]}}),
    );
    doc
}

/// The texts drawn on a drawing's first sheet.
fn sheet_texts(doc: &Document<MockKernel>) -> Vec<String> {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

#[test]
fn a_bill_of_materials_column_shows_the_value_filled_in() {
    let mut doc = listed();
    command(
        &mut doc,
        json!({"cmd": "set_physical_decimals", "decimals": 3}),
    );
    set(&mut doc, "Plate", "Weight", "{Mass}");
    let plate: ComponentUid = doc
        .assembly()
        .components
        .iter()
        .find(|c| c.name == "Plate")
        .unwrap()
        .uid;
    let mass = doc.component_property_of(plate, None, "Mass").unwrap();
    let kg: f64 = mass.split_once(' ').unwrap().0.parse().unwrap();
    let expected = format!("{kg:.3} kg");
    // The Build tab's Bill of Materials.
    let rows = query(
        &doc,
        json!({"query": "parts_list", "properties": ["Weight"]}),
    )["rows"]
        .clone();
    let row = rows
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == "Plate")
        .unwrap_or_else(|| panic!("no Plate: {rows}"))
        .clone();
    assert_eq!(row["properties"]["Weight"], expected.as_str(), "{row}");
    // A drawing's parts list.
    let texts = sheet_texts(&doc);
    assert!(texts.contains(&expected), "{texts:?}");
    assert!(!texts.iter().any(|t| t == "{Mass}"), "{texts:?}");
}

#[test]
fn parameters_are_filled_in_and_renamed_with_their_references() {
    let mut doc = templated();
    set(&mut doc, "C0", "Height", "H = {param:height}");
    assert_eq!(shown(&doc, "C0", "Height")["text"], "H = 20 mm");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "height", "expression": "25 mm"}),
    );
    assert_eq!(shown(&doc, "C0", "Height")["text"], "H = 25 mm");
    // Renamed: the stored reference follows, and so does what it shows.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "height", "new_name": "Tall"}),
    );
    let height = shown(&doc, "C0", "Height");
    assert_eq!(height["written"], "H = {param:Tall}");
    assert_eq!(height["text"], "H = 25 mm");
    // One undo step: the old name back in the value too.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(shown(&doc, "C0", "Height")["written"], "H = {param:height}");
}

#[test]
fn a_name_that_names_nothing_stays_as_written_with_a_warning() {
    let mut doc = templated();
    let answer = set(&mut doc, "C0", "Finish", "{param:Finish}, {Coating}");
    assert_eq!(answer["text"], "{param:Finish}, {Coating}");
    assert_eq!(answer["missing"], json!(["param:Finish", "Coating"]));
    let warning = answer["warning"].as_str().unwrap();
    assert!(warning.contains("Refers to nothing"), "{warning}");
    let finish = shown(&doc, "C0", "Finish");
    assert_eq!(finish["text"], "{param:Finish}, {Coating}");
    assert_eq!(finish["missing"], json!(["param:Finish", "Coating"]));
    assert!(finish["warning"].as_str().is_some(), "{finish}");
    // Once there, it is filled in.
    set(&mut doc, "C0", "Coating", "Zinc");
    let finish = shown(&doc, "C0", "Finish");
    assert_eq!(finish["text"], "{param:Finish}, Zinc");
    assert_eq!(finish["missing"], json!(["param:Finish"]));
    // A set named: `{Set/Key}`.
    set(&mut doc, "C0", "Both", "{Identity/Coating}");
    assert_eq!(shown(&doc, "C0", "Both")["text"], "Zinc");
}

#[test]
fn a_value_that_refers_back_to_itself_is_refused() {
    let mut doc = templated();
    let error = refused(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "A",
               "value": "x{A}"}),
    );
    assert!(error.contains("A refers to itself"), "{error}");
    set(&mut doc, "C0", "A", "{B}");
    set(&mut doc, "C0", "C", "{A}");
    let error = refused(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "B",
               "value": "{C}"}),
    );
    assert!(error.contains("B refers to itself through"), "{error}");
    assert!(error.contains("cannot refer back to itself"), "{error}");
    // Nothing stored: A still names B, which names nothing.
    assert_eq!(shown(&doc, "C0", "A")["text"], "{B}");
    assert_eq!(shown(&doc, "C0", "C")["text"], "{B}");
    // A plain B: every one shows it.
    set(&mut doc, "C0", "B", "Bee");
    assert_eq!(shown(&doc, "C0", "C")["text"], "Bee");
}

#[test]
fn find_in_design_compares_the_value_shown_and_plain_values_stay() {
    let mut doc = templated();
    set(&mut doc, "C0", "Height", "{param:height}");
    set(&mut doc, "C0", "Plain", "20 mm");
    let found = |doc: &Document<MockKernel>, text: &str| {
        query(doc, json!({"query": "property_search", "text": text}))["matches"]
            .as_array()
            .unwrap()
            .len()
    };
    assert_eq!(found(&doc, "Height = 20 mm"), 1);
    assert_eq!(found(&doc, "Height ~ param"), 0);
    // A plain value is as it was: no text as written, no warning.
    let plain = shown(&doc, "C0", "Plain");
    assert_eq!(plain["text"], "20 mm");
    assert!(plain.get("written").is_none(), "{plain}");
    assert!(plain.get("warning").is_none(), "{plain}");
    assert_eq!(found(&doc, "Plain = 20 mm"), 1);
}
