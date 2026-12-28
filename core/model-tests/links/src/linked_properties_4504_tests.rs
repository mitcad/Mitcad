// SPDX-License-Identifier: MIT
//! Property Sets through linked designs (mitcad#4504) on the mock kernel:
//! a part design with a Part number, a Description, an own property, a
//! value of its parameter and one of its mass, linked into an assembly.
//! The linked component shows them (source linked), the assembly's Bill of
//! Materials and a drawing's parts list list them; a change saved in the
//! part shows after Update Link, a value changed on the linked component
//! stays with the part's as its source value, one the part no longer has
//! goes; a copy keeps what it was copied with.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The part: a 40 × 30 × `height` steel block in its root, with its
/// properties.
fn part(number: &str, description: &str, own: Option<(&str, &str)>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "height", "value": "5 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": "height"}, "operation": "new_body"}},
            {"cmd": "set_component_material", "component": "C0", "material": "steel"},
        ]),
    );
    let mut set = |set: &str, key: &str, value: &str| {
        command(
            &mut doc,
            json!({"cmd": "set_property", "owner": "C0", "set": set, "key": key, "value": value}),
        );
    };
    set("Identity", "Part number", number);
    set("Identity", "Description", description);
    set("Identity", "Height", "{param:height}");
    set("Identity", "Weight", "{Mass}");
    if let Some((key, value)) = own {
        set("Shop", key, value);
    }
    doc
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The linked component's properties: (set, key) with each property.
fn properties(doc: &Document<MockKernel>, component: ComponentUid) -> Vec<(String, Value)> {
    let levels = query(
        doc,
        json!({"query": "property_sets", "component": component.to_string()}),
    );
    levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| {
            let set = s["name"].as_str().unwrap().to_owned();
            s["properties"]
                .as_array()
                .unwrap()
                .iter()
                .map(move |p| (set.clone(), p.clone()))
                .collect::<Vec<_>>()
        })
        .collect()
}

fn property(doc: &Document<MockKernel>, component: ComponentUid, key: &str) -> Option<Value> {
    properties(doc, component)
        .into_iter()
        .find(|(_, p)| p["key"] == key)
        .map(|(_, p)| p)
}

/// The Build tab's Bill of Materials row of `name`.
fn bom_row(doc: &Document<MockKernel>, name: &str) -> Value {
    let rows = query(
        doc,
        json!({"query": "parts_list", "properties": ["Description", "Finish", "Height"]}),
    )["rows"]
        .clone();
    rows.as_array()
        .unwrap()
        .iter()
        .find(|r| r["name"] == name)
        .unwrap_or_else(|| panic!("no {name}: {rows}"))
        .clone()
}

/// The texts drawn on the assembly drawing's first sheet.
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
fn a_linked_parts_properties_reach_the_assembly_and_follow_update_link() {
    let dir = mitcad_model::testing::unique_temp_dir("4504-linked-properties");
    std::fs::write(
        dir.join("bracket.mitcad"),
        part("BR-100", "Bracket", Some(("Finish", "Zinc"))).to_json(),
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bracket.mitcad", "base": base(&dir),
               "name": "Bracket", "link": true}),
    );
    let linked: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();

    // The linked component shows the part's properties, source linked;
    // the value of the part's parameter filled in, the mass's filled in
    // here from the linked bodies.
    let number = property(&doc, linked, "Part number").expect("a part number");
    assert_eq!(number["text"], "BR-100");
    assert_eq!(number["source"], "linked");
    assert_eq!(number["edited"], false);
    assert_eq!(
        property(&doc, linked, "Description").unwrap()["text"],
        "Bracket"
    );
    let finish = property(&doc, linked, "Finish").unwrap();
    assert_eq!(finish["text"], "Zinc");
    assert_eq!(finish["source"], "linked");
    assert_eq!(property(&doc, linked, "Height").unwrap()["value"], "5 mm");
    let weight = property(&doc, linked, "Weight").unwrap();
    assert_eq!(weight["written"], "{Mass}");
    // Steel (7.85 g/cm³); the mock kernel gives every linked body the size
    // of a 10 mm cube.
    assert_eq!(weight["text"], "0.00785 kg", "{weight}");
    // No standing rows over them.
    let all = properties(&doc, linked);
    assert_eq!(
        all.iter()
            .filter(|(_, p)| p["key"] == "Part number")
            .count(),
        1,
        "{all:?}"
    );

    // The Bill of Materials lists them.
    let row = bom_row(&doc, "Bracket");
    assert_eq!(row["part_number"], "BR-100", "{row}");
    assert_eq!(row["properties"]["Description"], "Bracket");
    assert_eq!(row["properties"]["Finish"], "Zinc");
    assert_eq!(row["properties"]["Height"], "5 mm");
    // And the assembly drawing's parts list.
    command(&mut doc, json!({"cmd": "add_drawing", "template": "iso"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280],
               "table": {"columns": ["item", "part_number", "description", "Finish", "quantity"]}}),
    );
    let texts = sheet_texts(&doc);
    for expected in ["BR-100", "Bracket", "Zinc"] {
        assert!(texts.iter().any(|t| t == expected), "{expected}: {texts:?}");
    }

    // The user changes the Description on the linked component.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": linked.to_string(), "set": "Identity",
               "key": "Description", "value": "Bracket, left"}),
    );
    let description = property(&doc, linked, "Description").unwrap();
    assert_eq!(description["edited"], true);
    assert_eq!(description["source_value"], "Bracket");

    // The part changes: a new number and description, Finish gone, a new
    // Grade. Update Link takes them; the user's Description stays, the
    // part's as its source value.
    std::fs::write(
        dir.join("bracket.mitcad"),
        part("BR-200", "Angle bracket", Some(("Grade", "S235"))).to_json(),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base(&dir)}),
    );
    assert_eq!(
        property(&doc, linked, "Part number").unwrap()["text"],
        "BR-200"
    );
    let description = property(&doc, linked, "Description").unwrap();
    assert_eq!(description["text"], "Bracket, left");
    assert_eq!(description["source_value"], "Angle bracket");
    assert_eq!(description["source"], "linked");
    assert!(property(&doc, linked, "Finish").is_none());
    assert_eq!(property(&doc, linked, "Grade").unwrap()["text"], "S235");
    let row = bom_row(&doc, "Bracket");
    assert_eq!(row["part_number"], "BR-200", "{row}");
    assert_eq!(row["properties"]["Description"], "Bracket, left");
    let texts = sheet_texts(&doc);
    assert!(texts.iter().any(|t| t == "BR-200"), "{texts:?}");

    // Saved and opened again: the same values, nothing read again.
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(
        property(&reopened, linked, "Part number").unwrap()["text"],
        "BR-200"
    );
    assert_eq!(
        property(&reopened, linked, "Description").unwrap()["source_value"],
        "Angle bracket"
    );

    // A copy keeps the part's values as it copied them, as before.
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "bracket.mitcad", "base": base(&dir),
               "name": "Copy", "link": false}),
    );
    let copy: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    let number = property(&doc, copy, "Part number").unwrap();
    assert_eq!(number["text"], "BR-200");
    assert_eq!(number["source"], "user");
    assert_eq!(
        property(&doc, copy, "Height").unwrap()["written"],
        "{param:height}"
    );
    mitcad_model::testing::remove_temp(&dir);
}
