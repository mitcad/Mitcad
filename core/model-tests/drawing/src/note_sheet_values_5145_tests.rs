// SPDX-License-Identifier: MIT
//! A drawing's notes and texts fill in the sheet's and the drawing's
//! values a title block field takes (mitcad#5145) on the mock kernel: a
//! template's own property (`{Checked By}`, its default, then the sheet's
//! value), the drawing's own names (`{drawing}`, `{sheet}`, `{scale}`,
//! `{revision}`, `{projection}`, `{title}`) and a property stored with an
//! empty value show in a text note on the sheet what the title block's
//! field shows; a text on a view of one occurrence shows the sheet's
//! values too, with that component's properties (mitcad#5049) first. A
//! name that names nothing stays as written, the parameters' references
//! and their warnings are as before, and the entries keep their texts as
//! written.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 10 × 10 × `length` block of the active component.
fn block(doc: &mut Document<MockKernel>, length: f64) {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [0, 0], "length": length, "width": 10, "height": 10,
            "operation": "new_body"
        }}),
    );
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]
        .clone()
}

/// A sheet's annotation entry of this id.
fn entry(sheet: &Value, id: u64) -> Value {
    sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}: {sheet}"))
}

/// What an entry shows.
fn label(sheet: &Value, id: u64) -> String {
    entry(sheet, id)["label"].as_str().unwrap().to_owned()
}

/// A title block field's value, by its label.
fn field(sheet: &Value, label: &str) -> String {
    sheet["title_fields"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == label)
        .unwrap_or_else(|| panic!("no field {label}: {}", sheet["title_fields"]))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The texts drawn on a sheet.
fn texts(sheet: &Value) -> Vec<String> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

/// Adds a text: on the sheet without a `view`, else in it.
fn text(doc: &mut Document<MockKernel>, view: Option<u64>, at: [f64; 2], text: &str) {
    let mut add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text",
                         "at": at, "text": text});
    if let Some(view) = view {
        add["view"] = json!(view);
    }
    command(doc, add);
}

/// Every name the title block fills in by itself that does not change
/// from one moment to the next, with the template's own property.
const SHEET_NAMES: &str = "{title} | {name} | {drawing} | {sheet} | {sheets} | {scale} | {size} | {units} | \
     {projection} | {revision} | {Checked By}";

#[test]
fn notes_and_texts_show_the_sheets_values_as_the_title_block_does() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    block(&mut doc, 30.0);
    // A component Plate with a block of its own, the root active again.
    let made = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    );
    block(&mut doc, 60.0);
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let plate = made["component"].as_str().unwrap().to_owned();
    let plate_occurrence = made["occurrence"].as_str().unwrap().to_owned();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "120 mm"}),
    );
    // Stored with an empty value: the root's Remark, Plate's Finish.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Remark",
               "value": ""}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": plate, "set": "Identity", "key": "Finish",
               "value": ""}),
    );
    // A drawing of the design: a view of the whole design (1), one of
    // Plate's occurrence (2).
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [120, 150], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [300, 150], "scale": "1:2",
               "subject": {"type": "occurrence", "occurrence": plate_occurrence}}),
    );
    // The template declares Checked By (default QA) and Customer (no
    // default); its fields show them, the root's empty Remark, and the
    // drawing's own names in TITLE.
    let mut layout = sheet(&doc)["title_block_layout"].clone();
    let fields = layout["fields"].as_array_mut().unwrap();
    for f in fields.iter_mut() {
        if f["label"] == "TITLE" {
            f["text"] = json!(SHEET_NAMES);
        }
    }
    fields.extend([
        json!({"label": "CHECKED BY", "text": "{Checked By}", "at": [0, 30], "size": [50, 6]}),
        json!({"label": "CUSTOMER", "text": "{Customer}", "at": [50, 30], "size": [50, 6]}),
        json!({"label": "REMARK", "text": "{Identity/Remark}", "at": [100, 30], "size": [50, 6]}),
    ]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout,
               "properties": [{"name": "Checked By", "default": "QA"}, {"name": "Customer"}]}),
    );
    // On the sheet: Checked By (1), the empty ones and a name that names
    // nothing (2), the drawing's own names (3), a parameter and a missing
    // one (4). In Plate's view: the sheet's value with Plate's properties
    // (5).
    text(&mut doc, None, [30.0, 60.0], "Checked: {Checked By}");
    text(
        &mut doc,
        None,
        [30.0, 70.0],
        "C=[{Customer}] R=[{Identity/Remark}] {No such name} {}",
    );
    text(&mut doc, None, [30.0, 80.0], SHEET_NAMES);
    text(
        &mut doc,
        None,
        [30.0, 90.0],
        "L={param:Length} W={param:Width}",
    );
    text(
        &mut doc,
        Some(2),
        [300.0, 100.0],
        "By {Checked By}, {Mass}, F=[{Identity/Finish}] {Nothing}",
    );

    let s = sheet(&doc);
    // `{Checked By}`: the template's default, as its field shows it.
    assert_eq!(field(&s, "CHECKED BY"), "QA");
    assert_eq!(label(&s, 1), "Checked: QA");
    assert_eq!(entry(&s, 1)["text"], "Checked: {Checked By}");
    // Empty values show empty, as their fields do; a name that names
    // nothing stays as written.
    assert_eq!(field(&s, "CUSTOMER"), "");
    assert_eq!(field(&s, "REMARK"), "");
    assert_eq!(label(&s, 2), "C=[] R=[] {No such name} {}");
    // The drawing's own names: the same text as the TITLE field.
    let title = field(&s, "TITLE");
    assert!(!title.contains('{'), "{title}");
    assert!(title.contains("1/1") && title.contains("QA"), "{title}");
    assert_eq!(label(&s, 3), title);
    // The parameters as before: the one the design lacks as written,
    // with its warning.
    let parameters = entry(&s, 4);
    assert_eq!(parameters["label"], "L=120 mm W={param:Width}");
    assert_eq!(parameters["missing_parameters"], json!(["Width"]));
    for id in [1, 2, 3, 5] {
        let e = entry(&s, id);
        assert!(e.get("missing_parameters").is_none(), "{e}");
        assert!(e.get("warning").is_none(), "{e}");
    }
    // Plate's view: the sheet's value, Plate's own mass (not the root's),
    // Plate's empty Finish empty, an unknown name as written.
    let plate_uid: ComponentUid = plate.parse().unwrap();
    let plate_mass = doc
        .component_property_for_title(plate_uid, "Mass", DecimalSeparator::Point)
        .expect("Plate's mass");
    let root_mass = doc
        .component_property_for_title(ComponentUid::ROOT, "Mass", DecimalSeparator::Point)
        .expect("the root's mass");
    assert_ne!(plate_mass, root_mass);
    assert_eq!(
        label(&s, 5),
        format!("By QA, {plate_mass}, F=[] {{Nothing}}")
    );
    let drawn = texts(&s);
    assert!(drawn.contains(&"Checked: QA".to_owned()), "{drawn:?}");

    // The sheet's value (Sheet…) over the default: the field and the
    // notes follow.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1",
               "title_block": {"properties": {"Checked By": "JD", "Customer": "Initech"}}}),
    );
    let s = sheet(&doc);
    assert_eq!(field(&s, "CHECKED BY"), "JD");
    assert_eq!(label(&s, 1), "Checked: JD");
    assert_eq!(label(&s, 2), "C=[Initech] R=[] {No such name} {}");
    assert_eq!(label(&s, 3), field(&s, "TITLE"));
    assert!(label(&s, 5).starts_with("By JD, "), "{}", label(&s, 5));
    // A value given to the empty property: shown.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity", "key": "Remark",
               "value": "Deburr"}),
    );
    let s = sheet(&doc);
    assert_eq!(field(&s, "REMARK"), "Deburr");
    assert_eq!(label(&s, 2), "C=[Initech] R=[Deburr] {No such name} {}");
}
