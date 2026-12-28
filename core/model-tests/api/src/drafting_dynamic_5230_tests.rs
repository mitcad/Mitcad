// SPDX-License-Identifier: MIT
//! A dynamic block reference's own grips of 2D drafting (mitcad#5230)
//! through the JSON commands, on the synthetic door of
//! `tools/ui-scripts/drafting-dynamic-door.dxf` (its reference at 100,100
//! has the handle 28): `drafting_selection` gives the selected reference's
//! grips of kind `dynamic` with their shapes, parameters and directions;
//! Grip Edit on the command line drags the width grip, takes a lookup
//! grip's row and flips at the flip grip, one undo step each;
//! `drafting_dynamic_blocks` gives the flip's label point; a constraint
//! parameter whose block has no constraint group MitCad reads is still
//! refused in words.

use std::path::PathBuf;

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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A design with the door's file read as the drawing D1.
fn door() -> Document<MockKernel> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tools/ui-scripts/drafting-dynamic-door.dxf");
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "name": "Door"}),
    );
    doc
}

/// The reference's value of a parameter.
fn value(doc: &Document<MockKernel>, parameter: &str) -> Value {
    let r = query(
        doc,
        json!({"query": "drafting_dynamic_blocks", "drawing": "D1", "references": ["28"]}),
    );
    r["references"][0]["values"]
        .as_array()
        .unwrap_or_else(|| panic!("{r}"))
        .iter()
        .find(|v| v["parameter"] == parameter)
        .unwrap_or_else(|| panic!("{parameter}: {r}"))["value"]
        .clone()
}

/// The selected reference's dynamic grips.
fn dynamic_grips(doc: &Document<MockKernel>) -> Vec<Value> {
    let s = query(doc, json!({"query": "drafting_selection", "drawing": "D1"}));
    s["grips"]
        .as_array()
        .unwrap_or_else(|| panic!("{s}"))
        .iter()
        .filter(|g| g["kind"] == "dynamic")
        .cloned()
        .collect()
}

fn grip<'a>(grips: &'a [Value], parameter: &str) -> &'a Value {
    grips
        .iter()
        .find(|g| g["parameter"] == parameter)
        .unwrap_or_else(|| panic!("{parameter}: {grips:?}"))
}

fn line(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    line(doc, json!({"input": "text", "text": text}))
}

fn point(doc: &mut Document<MockKernel>, at: [f64; 2]) -> Value {
    line(doc, json!({"input": "point", "at": at}))
}

fn select_door(doc: &mut Document<MockKernel>) {
    let r = command(
        doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "click", "at": [110, 100],
               "tolerance": 0.5}),
    );
    assert_eq!(r["picked"], "28", "{r}");
}

#[test]
fn the_selected_reference_gives_its_dynamic_grips() {
    let mut doc = door();
    select_door(&mut doc);
    let grips = dynamic_grips(&doc);
    let listed: Vec<(&str, &str)> = grips
        .iter()
        .map(|g| {
            (
                g["parameter"].as_str().unwrap(),
                g["shape"].as_str().unwrap(),
            )
        })
        .collect();
    assert_eq!(
        listed,
        [
            ("Width", "arrow_pair"),
            ("Hinge", "arrow"),
            ("Visibility State", "triangle"),
            ("Size", "arrow_pair"),
            ("Sizes", "triangle"),
        ]
    );
    let width = grip(&grips, "Width");
    assert_eq!(width["at"], json!([130.0, 100.0]));
    assert_eq!(width["label"], "Door Size");
    assert_eq!(width["direction"], json!([1.0, 0.0]));
    assert_eq!(grip(&grips, "Hinge")["at"], json!([115.0, 112.0]));
    assert!(grip(&grips, "Sizes")["direction"].is_null());
    // The insertion point's grip is still there.
    let s = query(
        &doc,
        json!({"query": "drafting_selection", "drawing": "D1"}),
    );
    assert!(
        s["grips"]
            .as_array()
            .unwrap()
            .iter()
            .any(|g| g["kind"] == "insertion"),
        "{s}"
    );
    // The flip's label point, where its grip is.
    let r = query(
        &doc,
        json!({"query": "drafting_dynamic_blocks", "drawing": "D1"}),
    );
    let hinge = r["blocks"][0]["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Hinge")
        .unwrap()
        .clone();
    assert_eq!(hinge["label_at"], json!([15.0, 12.0]), "{r}");
}

#[test]
fn grip_edit_drags_chooses_and_flips_one_undo_step_each() {
    let mut doc = door();
    select_door(&mut doc);

    // The width grip dragged to 135.2: the nearest of its list, 36.
    let r = typed(&mut doc, "grip_edit");
    assert_eq!(r["prompt"]["prompt"], "Hot grip", "{r}");
    let r = point(&mut doc, [130.0, 100.0]);
    assert_eq!(r["prompt"]["prompt"], "Stretch to point", "{r}");
    let r = point(&mut doc, [135.2, 100.0]);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Grip Edit in the model space of Door", "{r}");
    assert_eq!(value(&doc, "Width"), json!(36.0));
    assert_eq!(
        grip(&dynamic_grips(&doc), "Width")["at"],
        json!([136.0, 100.0])
    );

    // The lookup grip: its rows as options, the reference's the default.
    let at = grip(&dynamic_grips(&doc), "Sizes")["at"].clone();
    typed(&mut doc, "grip_edit");
    let r = line(&mut doc, json!({"input": "point", "at": at}));
    assert_eq!(r["prompt"]["prompt"], "Door Sizes", "{r}");
    assert_eq!(r["prompt"]["default"], "Wide", "{r}");
    let options: Vec<&str> = r["prompt"]["options"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["name"].as_str().unwrap())
        .collect();
    assert_eq!(options, ["Narrow", "Wide"], "{r}");
    let r = typed(&mut doc, "narrow");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(value(&doc, "Width"), json!(24.0));
    assert_eq!(value(&doc, "Sizes"), "Narrow");

    // The flip grip, moved with the hinge's line by half the change.
    let hinge = grip(&dynamic_grips(&doc), "Hinge").clone();
    assert_eq!(hinge["at"], json!([112.0, 112.0]));
    typed(&mut doc, "grip_edit");
    let r = line(&mut doc, json!({"input": "point", "at": hinge["at"]}));
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(value(&doc, "Hinge"), "Right");
    assert_eq!(value(&doc, "Width"), json!(24.0));

    // Undone one step at a time.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(value(&doc, "Hinge"), "Left");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(value(&doc, "Width"), json!(36.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(value(&doc, "Width"), json!(30.0));
}

#[test]
fn a_constraint_parameter_without_a_group_read_is_refused_in_words() {
    let mut doc = door();
    let error = doc
        .command(
            &json!({"cmd": "drafting_set_dynamic_value", "drawing": "D1", "reference": "28",
                    "parameter": "H", "value": 6})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("constraints drive “H”"), "{error}");
    assert_eq!(value(&doc, "H"), json!(5.0));
}
