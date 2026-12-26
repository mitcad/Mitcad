// SPDX-License-Identifier: MIT
//! Explode steps whose distance and angle are expressions of the design's
//! parameters (mitcad#6678), with the mock kernel: a rename of a parameter
//! is followed in the rename's undo step, a delete of one that only a step
//! uses is refused naming the explode view, and a feature's own parameter a
//! step uses outlives the feature.
//!
//! The design: one 10 x 10 x 5 block in a component Lid, placed at z = 30;
//! user parameters `gap` (20 mm), `gap_wide` (7 mm) and `turn` (45 deg).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

/// A 10 x 10 x 5 block in the active component: its Extrude.
fn block_in(doc: &mut Document<MockKernel>) -> FeatureUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid
}

fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Lid"), Transform::translation([0.0, 0.0, 30.0]), true)
        .unwrap();
    block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    for (name, value) in [("gap", "20 mm"), ("gap_wide", "7 mm"), ("turn", "45 deg")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value,
                   "unit": if name == "turn" { "deg" } else { "mm" }}),
        );
    }
    doc
}

/// Explode1: the lid up by `2 * gap`, then turned by `2 * turn`.
fn exploded(doc: &mut Document<MockKernel>) {
    command(
        doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Lid:1"], "distance": "2 * gap", "direction": "z"},
            {"occurrences": ["Lid:1"], "angle": "2 * turn", "axis": "z"},
        ]}),
    );
}

/// The distance and the angle Explode1's steps keep.
fn kept(doc: &Document<MockKernel>) -> (Value, Value) {
    let views = query(doc, json!({"query": "explode_views"}));
    let steps = &views[0]["steps"];
    (steps[0]["distance"].clone(), steps[1]["angle"].clone())
}

/// How far step 1 moves (mm) and step 2 turns (degrees), nothing said to be
/// unreadable.
fn motion(doc: &Document<MockKernel>) -> (f64, f64) {
    let state = query(doc, json!({"query": "explode_view", "name": "Explode1"}));
    assert_eq!(state["warnings"], json!([]), "{state}");
    (
        state["steps"][0]["distance"].as_f64().unwrap(),
        state["steps"][1]["angle_degrees"].as_f64().unwrap(),
    )
}

fn assert_moves(doc: &Document<MockKernel>, distance: f64, degrees: f64) {
    let (d, a) = motion(doc);
    assert!(
        (d - distance).abs() < 1e-9 && (a - degrees).abs() < 1e-9,
        "moves {d} mm, turns {a} degrees"
    );
}

#[test]
fn a_renamed_parameter_is_renamed_in_the_steps() {
    let mut doc = design();
    exploded(&mut doc);
    assert_moves(&doc, 40.0, 90.0);

    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "gap", "new_name": "clearance"}),
    );
    assert_eq!(kept(&doc), (json!("2 * clearance"), json!("2 * turn")));
    assert_moves(&doc, 40.0, 90.0);
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "turn", "new_name": "swing"}),
    );
    assert_eq!(kept(&doc), (json!("2 * clearance"), json!("2 * swing")));
    assert_moves(&doc, 40.0, 90.0);

    // The steps still follow the parameter, and an edit of the view that
    // has nothing to do with them is done.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "clearance", "expression": "15 mm"}),
    );
    assert_moves(&doc, 30.0, 90.0);
    command(
        &mut doc,
        json!({"cmd": "edit_explode_view", "name": "Explode1", "trails": false}),
    );

    // Each rename is one undo step with its steps.
    for _ in 0..3 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(kept(&doc), (json!("2 * clearance"), json!("2 * turn")));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kept(&doc), (json!("2 * gap"), json!("2 * turn")));
    assert_moves(&doc, 40.0, 90.0);
}

#[test]
fn a_parameter_only_a_step_uses_is_not_deleted() {
    let mut doc = design();
    exploded(&mut doc);
    for name in ["gap", "turn"] {
        let message = refused(&mut doc, json!({"cmd": "delete_parameter", "name": name}));
        assert!(
            message.contains(&format!(
                "parameter {name} is used by the explode view Explode1"
            )),
            "{message}"
        );
    }
    assert_moves(&doc, 40.0, 90.0);
    // Where Used lists the view too.
    let uses = query(&doc, json!({"query": "parameter_uses", "name": "gap"}));
    let texts: Vec<&Value> = uses["uses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|u| &u["text"])
        .collect();
    assert_eq!(texts, [&json!("the explode view Explode1")], "{uses}");

    // A parameter whose name only starts like it is deleted, and so is
    // `gap` once no step uses it.
    command(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "gap_wide"}),
    );
    command(
        &mut doc,
        json!({"cmd": "edit_explode_view", "name": "Explode1", "step": 0,
               "set": {"distance": "40 mm"}}),
    );
    command(&mut doc, json!({"cmd": "delete_parameter", "name": "gap"}));
    assert_moves(&doc, 40.0, 90.0);
}

#[test]
fn a_feature_s_parameter_a_step_uses_outlives_the_feature() {
    let mut doc = design();
    let extrude = block_in(&mut doc);
    let height = {
        let params = doc.parameters();
        let own = params.owned_by(extrude);
        let id = own
            .iter()
            .find(|id| params.get(**id).is_some_and(|p| p.value() == 5.0))
            .expect("the Extrude's distance");
        params.name(*id)
    };
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Lid:1"], "distance": format!("4 * {height}"), "direction": "z"},
            {"occurrences": ["Lid:1"], "angle": 30, "axis": "z"},
        ]}),
    );
    assert_moves(&doc, 20.0, 30.0);
    command(
        &mut doc,
        json!({"cmd": "delete_feature", "uid": extrude.to_string()}),
    );
    assert_moves(&doc, 20.0, 30.0);
}
