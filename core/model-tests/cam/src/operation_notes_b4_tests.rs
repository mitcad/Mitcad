// SPDX-License-Identifier: MIT
//! B4: an operation's notes, kept with it, written as comment lines after
//! its name; editing them leaves the toolpath up to date.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// An 80 x 30 x 10 plate (F1.b0) and a clamp across it 4 mm wide and 25
/// high at X `clamp` (F2.b0), not yet a fixture; a 5 mm drill 30 mm out
/// of a BT40-ER16-70, holes along Y15 at the X of `holes`, the stock the
/// plate's box.
fn plate(clamp: f64, holes: &[f64]) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    let inputs: Vec<Value> = holes
        .iter()
        .map(|x| json!({"kind": "point", "at": {"point": [x, 15, 10]}}))
        .collect();
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 80, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [clamp - 2.0, -10],
             "length": 4, "width": 50, "height": 25, "operation": "new_body"}},
            {"cmd": "cam_machine_put", "machine": {"id": "mill", "machine": {
                "name": "Mill", "controller": "linuxcnc",
                "travel": {"min": [-800, -500, -400], "max": [0, 0, 0]},
                "spindle": {"min_rpm": 100, "max_rpm": 12000, "nose_diameter": 60, "nose_length": 80},
                "max_feed": 5000, "rapid_feed": 10000},
                "tools": {"tools": [{"number": 2, "shape": {"kind": "drill", "point_angle": 118},
                    "diameter": 5, "flute_length": 15, "length": 30, "holder": "BT40-ER16-70",
                    "cutting": {"spindle_rpm": 3000, "feed": 300, "plunge_feed": 150}}]}}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"],
                "stock": {"kind": "around_bodies"}}},
            {"cmd": "cam_operation_add", "setup": 1,
             "operation": {"kind": {"type": "drill"}, "tool": 2, "inputs": inputs,
                           "depths": {"bottom": -5}}},
        ]),
    );
    doc
}

fn op(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_setups"}))["setups"][0]["operations"][0].clone()
}

fn post_text(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "cam_post", "setup": 1}))["text"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn edit(doc: &mut Document<MockKernel>, changes: Value) {
    let id = op(doc)["id"].clone();
    command(
        doc,
        json!({"cmd": "cam_operation_edit", "operation": id, "changes": changes}),
    );
}

#[test]
fn notes_are_comment_lines_after_the_name_and_keep_the_toolpath() {
    let mut doc = plate(40.0, &[10.0, 30.0]);
    command(&mut doc, json!({"cmd": "cam_generate", "setup": 1}));
    assert_eq!(op(&doc)["state"], json!("up_to_date"));
    let before = post_text(&doc);
    edit(
        &mut doc,
        json!({"notes": "Check the clamp first\n\n  Deburr by hand (after)  \n"}),
    );
    assert_eq!(op(&doc)["state"], json!("up_to_date"));
    let text = post_text(&doc);
    let name = text
        .lines()
        .position(|l| l.starts_with("(Drill"))
        .unwrap_or_else(|| panic!("{text}"));
    let lines: Vec<&str> = text.lines().collect();
    assert_eq!(lines[name + 1], "(Check the clamp first)", "{text}");
    assert!(lines[name + 2].starts_with("(Deburr by hand"), "{text}");
    // Cleared: the program as before.
    edit(&mut doc, json!({"notes": ""}));
    assert_eq!(post_text(&doc), before);
    // A rename reaches the program too, the toolpath kept.
    edit(&mut doc, json!({"name": "Holes for the lid"}));
    assert_eq!(op(&doc)["state"], json!("up_to_date"));
    assert!(post_text(&doc).contains("\n(Holes for the lid)\n"));
}
