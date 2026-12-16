// SPDX-License-Identifier: MIT
//! A drawing's notes and texts fill in the properties a title block field
//! takes (mitcad#5049) on the mock kernel: on an assembly of two
//! components, a text note on the sheet `Mass: {Mass}` shows the root's
//! total (mitcad#4789) as the title block's `{Mass}` field does; a leader
//! note and a text on a view of one occurrence show that component's
//! `{Mass}`, `{Area}`, `{Volume}` and `{Set/Key}`; a text on the view of
//! the whole design shows the root's. A name that names nothing stays as
//! written without a warning, the parameters' references are filled in
//! as before, and the entries keep their texts as written.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::drawing::DecimalSeparator;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::kernel::Kernel;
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

/// A new component `name` with a block of `length` in the root: its
/// component and its occurrence; the root active again.
fn component(doc: &mut Document<MockKernel>, name: &str, length: f64) -> (String, String) {
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    block(doc, length);
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    (
        made["component"].as_str().unwrap().to_owned(),
        made["occurrence"].as_str().unwrap().to_owned(),
    )
}

/// The first named edge of `body`.
fn edge_of(doc: &Document<MockKernel>, body: &str) -> String {
    let body: BodyUid = body.parse().unwrap();
    doc.kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .expect("an edge of the block")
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

/// The sheet's TITLE field given `text`, as the title block editor sends
/// it.
fn title_text(doc: &mut Document<MockKernel>, text: &str) {
    let mut layout = sheet(doc)["title_block_layout"].clone();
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
fn notes_and_texts_show_the_properties_of_what_they_are_about() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.kernel().physical.set(true);
    command(
        &mut doc,
        json!({"cmd": "set_component_material", "component": "C0", "material": "steel"}),
    );
    component(&mut doc, "Bracket", 40.0);
    let (plate, plate_occurrence) = component(&mut doc, "Plate", 60.0);
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": plate, "set": "Identity", "key": "Customer",
               "value": "Initech"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Length", "expression": "120 mm"}),
    );
    // Plate's block (F2) has an edge along its top's long side, for the
    // leader note to point at.
    doc.kernel().lists_geometry.set(true);
    let plate_edge = edge_of(&doc, "F2.b0");
    doc.kernel().edge_curves.borrow_mut().insert(
        plate_edge.clone(),
        CurveGeometry::Line {
            start: [0.0, 0.0, 10.0],
            end: [60.0, 0.0, 10.0],
        },
    );
    // A drawing of the assembly: a view of the whole design (1) and one of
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
    // A text note on the sheet (1), a leader note (2) and a text (3) on
    // Plate's view, a text on the design's view (4); the TITLE field
    // `{Mass}`.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "at": [30, 60],
               "text": "Mass: {Mass}"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "note",
               "picks": [{"body": "F2.b0", "occurrence": plate_occurrence, "edge": plate_edge}],
               "text": "Mass: {Mass}\nArea: {Area}\n{Identity/Customer} L={param:Length}"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": "text",
               "at": [300, 100], "text": "V {Volume} {No such property} {}"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "text",
               "at": [120, 100], "text": "Total {Mass}"}),
    );
    title_text(&mut doc, "{Mass}");

    let of = |component: ComponentUid, key: &str| {
        doc.component_property_for_title(component, key, DecimalSeparator::Point)
            .unwrap_or_else(|| panic!("no {key} of {component:?}"))
    };
    let plate_uid: ComponentUid = plate.parse().unwrap();
    let root_mass = of(ComponentUid::ROOT, "Mass");
    let plate_mass = of(plate_uid, "Mass");
    assert_ne!(root_mass, plate_mass, "the root's mass is the total");
    let s = sheet(&doc);

    // The note on the sheet: the root's total, as the title block's field
    // shows it, with the same unit.
    assert_eq!(field(&s, "TITLE"), root_mass);
    let note = entry(&s, 1);
    assert_eq!(note["label"], format!("Mass: {root_mass}"), "{note}");
    assert_eq!(note["text"], "Mass: {Mass}", "kept as written: {note}");
    // The leader note on Plate's view: Plate's values, its property set's
    // value and the parameter as before.
    let leader = entry(&s, 2);
    assert_eq!(leader["broken"], false, "{leader}");
    assert_eq!(
        leader["label"],
        format!(
            "Mass: {plate_mass} / Area: {} / Initech L=120 mm",
            of(plate_uid, "Area")
        ),
        "{leader}"
    );
    assert_eq!(
        leader["text"],
        "Mass: {Mass}\nArea: {Area}\n{Identity/Customer} L={param:Length}"
    );
    // A text on it: a name that names nothing stays as written.
    let in_view = entry(&s, 3);
    assert_eq!(
        in_view["label"],
        format!("V {} {{No such property}} {{}}", of(plate_uid, "Volume")),
        "{in_view}"
    );
    // A text on the view of the whole design: the root's.
    assert_eq!(entry(&s, 4)["label"], format!("Total {root_mass}"));
    for id in 1..=4 {
        let e = entry(&s, id);
        assert!(e.get("missing_parameters").is_none(), "{e}");
        assert!(e.get("warning").is_none(), "{e}");
    }
    let drawn = texts(&s);
    for expected in [format!("Mass: {root_mass}"), format!("Mass: {plate_mass}")] {
        assert!(drawn.contains(&expected), "{expected}: {drawn:?}");
    }

    // A value changed: the sheet follows.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": plate, "set": "Identity", "key": "Customer",
               "value": "Globex"}),
    );
    let leader = entry(&sheet(&doc), 2);
    assert!(
        leader["label"]
            .as_str()
            .unwrap()
            .ends_with("Globex L=120 mm"),
        "{leader}"
    );
}
