// SPDX-License-Identifier: MIT
//! The component a drawing's sheet shows in its title block (mitcad#8131)
//! on the mock kernel: `{part_name}` and `{sheet_part_number}` on one
//! drawing of an assembly with a sheet for the whole, for each part and for
//! a part's Flat Pattern, on the sheet and in the PDF, while `{name}` and
//! `{part_number}` stay the drawing's; and a template or a component that
//! had properties of those names before keeps them.

use serde_json::{Value, json};

use mitcad_model::Document;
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

fn sheet(doc: &Document<MockKernel>, index: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": index}),
    )["sheets"][index]
        .clone()
}

/// A title block field's text on a sheet, by its label.
fn field(doc: &Document<MockKernel>, index: usize, label: &str) -> String {
    let sheet = sheet(doc, index);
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

/// Gives the first sheet's block a field SHOWN of the two names and one
/// DESIGN of the drawing's own; sheets added after it take its template.
fn with_fields(doc: &mut Document<MockKernel>) {
    let mut layout = sheet(doc, 0)["title_block_layout"].clone();
    layout["fields"].as_array_mut().unwrap().extend([
        json!({"label": "SHOWN", "text": "{part_name}|{sheet_part_number}", "at": [0, 30],
               "size": [90, 6]}),
        json!({"label": "DESIGN", "text": "{name}/{part_number}", "at": [90, 30],
               "size": [90, 6]}),
    ]);
    command(
        doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
}

fn box_of(length: f64) -> Value {
    json!({"cmd": "add_feature", "def": {
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": length, "width": 10, "height": 10,
        "operation": "new_body"
    }})
}

/// The SHOWN field of each sheet, as drawn and as the PDF writes it: the
/// same.
fn shown(doc: &mut Document<MockKernel>, folder: &str) -> Vec<String> {
    let count = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"]
        .as_array()
        .unwrap()
        .len();
    let drawn: Vec<String> = (0..count).map(|i| field(doc, i, "SHOWN")).collect();
    let dir = std::env::temp_dir().join(format!("mitcad-8131-{folder}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let path = dir.join("sheets.pdf");
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
    );
    let pdf = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    std::fs::remove_dir_all(&dir).ok();
    let written: Vec<String> = pdf
        .split('(')
        .filter_map(|s| s.split_once(") Tj"))
        .map(|(text, _)| text.to_owned())
        .filter(|text| text.contains('|'))
        .collect();
    assert_eq!(written, drawn, "the PDF's pages");
    drawn
}

#[test]
fn each_sheet_names_the_component_its_views_show() {
    let mut doc = Document::new(MockKernel::default());
    doc.rename_component(ComponentUid::ROOT, "Gearbox").unwrap();
    // Part A (F1) placed twice, Part B (F2), and Plate, a sheet Face (F5).
    let mut occurrences: Vec<Value> = Vec::new();
    let mut components: Vec<Value> = Vec::new();
    for name in ["Part A", "Part B", "Plate"] {
        let made = command(&mut doc, json!({"cmd": "create_component", "name": name}));
        let features = match name {
            "Part A" => box_of(40.0),
            "Part B" => box_of(60.0),
            _ => json!([
                {"cmd": "add_feature", "def": {"type": "sheet_rules", "thickness": 1,
                  "bend_radius": 2, "allowance": {"type": "k_factor", "k": 0.4},
                  "reference_side": "front",
                  "bend_relief": {"type": "round", "width": 1, "depth": 3},
                  "corner_relief": {"type": "rectangular", "width": 1, "depth": 3}}},
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": "F4", "corner": [0, 0], "width": 40,
                 "height": 20},
                {"cmd": "add_feature", "def": {"type": "sheet_face", "rules": "F3",
                  "profiles": [{"sketch": "F4",
                    "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}]}},
            ]),
        };
        command(&mut doc, features);
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C0"}),
        );
        occurrences.push(made["occurrence"].clone());
        components.push(made["component"].clone());
    }
    let second_a = command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": occurrences[0],
               "transform": {"translation": [0, 100, 0]}}),
    )["occurrence"]
        .clone();
    let number = |doc: &mut Document<MockKernel>, owner: &Value, value: &str| {
        command(
            doc,
            json!({"cmd": "set_property", "owner": owner, "set": "Identity",
                   "key": "Part number", "value": value}),
        );
    };
    number(&mut doc, &json!("C0"), "G-100");
    number(&mut doc, &components[0], "A-1");
    number(&mut doc, &components[2], "P-3");

    command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": "iso", "size": "A3"}),
    );
    with_fields(&mut doc);
    for _ in 1..6 {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_sheet", "drawing": "D1"}),
        );
    }
    let base = |doc: &mut Document<MockKernel>, on: usize, x: f64, subject: Option<Value>| {
        let mut add = json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": on,
            "type": "base", "direction": "front", "at": [x, 150], "scale": "1:2"});
        if let Some(subject) = subject {
            add["subject"] = subject;
        }
        command(doc, add)["view"].clone()
    };
    let of = |o: &Value| Some(json!({"type": "occurrence", "occurrence": o}));
    // The overview; Part A in a view, one projected from it and one of its
    // other occurrence; Part B; Plate's Flat Pattern; no view; Part A beside
    // Part B.
    base(&mut doc, 0, 150.0, None);
    let front = base(&mut doc, 1, 100.0, of(&occurrences[0]));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "projected",
               "parent": front, "at": [100, 220]}),
    );
    base(&mut doc, 1, 300.0, of(&second_a));
    let of_b = base(&mut doc, 2, 150.0, of(&occurrences[1]));
    let flat = json!({"type": "flat_pattern", "body": "F5.b0", "occurrence": occurrences[2]});
    base(&mut doc, 3, 150.0, Some(flat));
    base(&mut doc, 5, 100.0, of(&occurrences[0]));
    let beside = base(&mut doc, 5, 300.0, of(&occurrences[1]));

    assert_eq!(
        shown(&mut doc, "placed"),
        [
            "Gearbox|G-100",
            "Part A|A-1",
            "Part B|",
            "Plate|P-3",
            "|",
            "|"
        ]
    );
    for index in 0..6 {
        assert_eq!(field(&doc, index, "DESIGN"), "Gearbox/G-100");
    }

    // The parts' properties and a name changed, a view of Part B switched to
    // Part A, and Part B's hidden beside Part A.
    number(&mut doc, &components[0], "A-2");
    number(&mut doc, &components[1], "B-2");
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": components[2], "name": "Cover"}),
    );
    assert_eq!(field(&doc, 2, "SHOWN"), "Part B|B-2");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": of_b,
               "subject": of(&second_a)}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": beside, "hidden": true}),
    );
    let changed = [
        "Gearbox|G-100",
        "Part A|A-2",
        "Part A|A-2",
        "Cover|P-3",
        "|",
        "Part A|A-2",
    ];
    assert_eq!(shown(&mut doc, "changed"), changed);

    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(shown(&mut opened, "opened"), changed);
}

#[test]
fn a_property_named_so_before_is_kept() {
    let mut doc = Document::new(MockKernel::default());
    doc.rename_component(ComponentUid::ROOT, "Gearbox").unwrap();
    command(&mut doc, box_of(40.0));
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": "iso", "size": "A3"}),
    );
    with_fields(&mut doc);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    assert_eq!(field(&doc, 0, "SHOWN"), "Gearbox|");
    // A component's own property of the name.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": "C0", "set": "Identity",
               "key": "sheet_part_number", "value": "Own number"}),
    );
    assert_eq!(field(&doc, 0, "SHOWN"), "Gearbox|Own number");

    // A template's: none is added now, one of a template made before the
    // name is taken, filled in per sheet and edited.
    let layout = sheet(&doc, 0)["title_block_layout"].clone();
    let own = json!([{"name": "Part_Name", "default": "Own"}]);
    let edit = json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout,
                      "properties": own});
    let error = doc.command(&edit.to_string()).unwrap_err().to_string();
    assert!(error.contains("filled in by itself"), "{error}");
    let listed = query(&doc, json!({"query": "drawing_templates"}));
    let mut old = listed["templates"][0].clone();
    old.as_object_mut().unwrap().remove("choice");
    old["title_block"] = layout;
    old["properties"] = own;
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "template": old}),
    );
    assert_eq!(field(&doc, 0, "SHOWN"), "Own|Own number");
    command(&mut doc, edit);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1",
               "title_block": {"properties": {"Part_Name": "Mine"}}}),
    );
    assert_eq!(field(&doc, 0, "SHOWN"), "Mine|Own number");
}
