// SPDX-License-Identifier: MIT
//! Move to User Parameters of any model parameter (mitcad#4788, GitHub
//! mitcad/Mitcad#1640): `move_to_user_parameters` makes a feature's own
//! parameter (an extrusion's distance) or a sketch dimension's a user
//! parameter with the same name, expression and value, which the feature or
//! the sketch then uses; one undo step for every parameter given, refused
//! in words for a parameter more than one value uses, a user parameter and
//! an unknown name, with nothing moved.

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

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn parameters(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .clone()
}

fn parameter(doc: &Document<MockKernel>, name: &str) -> Value {
    parameters(doc)
        .into_iter()
        .find(|p| p["name"] == name)
        .unwrap_or_else(|| panic!("no parameter {name}"))
}

fn assert_mm(p: &Value, mm: f64) {
    let value = p["value"].as_f64().unwrap();
    assert!((value - mm).abs() < 1e-6, "{value} mm, not {mm} mm: {p}");
}

/// The parameter extrusion `uid`'s distance uses.
fn distance(doc: &Document<MockKernel>, uid: &str) -> String {
    query(doc, json!({"query": "feature", "uid": uid}))["def"]["extent"]["distance"]
        .as_str()
        .unwrap_or_else(|| panic!("{uid} has no distance parameter"))
        .to_owned()
}

fn extrude(region: &Value, distance: &str) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
           "extent": {"type": "distance", "distance": distance}, "operation": "new_body"})
}

/// Sketch1 (F1) with a 60 x 40 rectangle whose 60 mm dimension's parameter
/// is named ring_od, and Extrude1 (F2) of it, its distance depth = 10 mm
/// (its own); returns the region.
fn design() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let region = command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    )["region"]
        .clone();
    let width = parameters(&doc)
        .into_iter()
        .find(|p| p["owner"] == "F1" && (p["value"].as_f64().unwrap_or(0.0) - 60.0).abs() < 1e-9)
        .expect("the rectangle's 60 mm dimension");
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": width["name"], "new_name": "ring_od"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": extrude(&region, "depth = 10 mm")}),
    );
    for (name, owner) in [("ring_od", "F1"), ("depth", "F2")] {
        let own = parameter(&doc, name);
        assert_eq!(own["kind"], "model", "{own}");
        assert_eq!(own["owner"], owner, "{own}");
    }
    assert_eq!(distance(&doc, "F2"), "depth");
    (doc, region)
}

fn undo_depth(doc: &Document<MockKernel>) -> usize {
    doc.undo_depth()
}

#[test]
fn a_feature_s_parameter_moves_to_the_user_parameters_in_one_undo_step() {
    let (mut doc, _) = design();
    let before = undo_depth(&doc);
    let result = command(
        &mut doc,
        json!({"cmd": "move_to_user_parameters", "names": ["depth"]}),
    );
    assert_eq!(
        result["user_parameters"],
        json!([{"name": "depth", "feature": "F2", "feature_name": "Extrude1",
                "slot": "extent.distance"}]),
        "{result}"
    );
    // The same name, expression and value, a user parameter now, which the
    // distance uses.
    let moved = parameter(&doc, "depth");
    assert_eq!(moved["kind"], "user", "{moved}");
    assert!(moved["owner"].is_null(), "{moved}");
    assert_eq!(moved["expression"], "10 mm", "{moved}");
    assert_mm(&moved, 10.0);
    assert_eq!(distance(&doc, "F2"), "depth");
    let feature = query(&doc, json!({"query": "feature", "uid": "F2"}));
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(undo_depth(&doc), before + 1);
    // Published now as any user parameter is (mitcad#2691).
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "depth", "published": true}),
    );
    // Undo takes the move back in one step (and the star before it).
    command(&mut doc, json!({"cmd": "undo"}));
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], "Move depth to User Parameters", "{undone}");
    let back = parameter(&doc, "depth");
    assert_eq!(back["kind"], "model", "{back}");
    assert_eq!(back["owner"], "F2", "{back}");
    assert_eq!(distance(&doc, "F2"), "depth");
}

#[test]
fn a_sketch_dimension_s_parameter_moves_too_and_several_move_in_one_step() {
    let (mut doc, _) = design();
    let before = undo_depth(&doc);
    let result = command(
        &mut doc,
        json!({"cmd": "move_to_user_parameters", "names": ["ring_od", "depth"]}),
    );
    let moved = result["user_parameters"].as_array().unwrap();
    assert_eq!(moved.len(), 2, "{result}");
    assert_eq!(moved[0]["name"], "ring_od", "{result}");
    assert_eq!(moved[0]["feature"], "F1", "{result}");
    assert_eq!(moved[0]["feature_name"], "Sketch1", "{result}");
    for name in ["ring_od", "depth"] {
        let p = parameter(&doc, name);
        assert_eq!(p["kind"], "user", "{p}");
        assert!(p["owner"].is_null(), "{p}");
    }
    assert_mm(&parameter(&doc, "ring_od"), 60.0);
    // The sketch still solves, its dimension using ring_od.
    let sketch = query(&doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(sketch["status"], "ok", "{sketch}");
    assert!(
        sketch["def"].to_string().contains("\"ring_od\""),
        "{sketch}"
    );
    assert_eq!(undo_depth(&doc), before + 1);
    let undone = command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        undone["label"], "Move 2 Parameters to User Parameters",
        "{undone}"
    );
    for (name, owner) in [("ring_od", "F1"), ("depth", "F2")] {
        let p = parameter(&doc, name);
        assert_eq!(p["kind"], "model", "{p}");
        assert_eq!(p["owner"], owner, "{p}");
    }
}

#[test]
fn a_parameter_another_feature_uses_as_well_is_refused_with_nothing_moved() {
    let (mut doc, region) = design();
    // Extrude2 (F3) of the same rectangle, its distance Extrude1's depth.
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": extrude(&region, "depth")}),
    );
    assert_eq!(distance(&doc, "F3"), "depth");
    let before = undo_depth(&doc);
    let error = refusal(
        &mut doc,
        json!({"cmd": "move_to_user_parameters", "names": ["ring_od", "depth"]}),
    );
    assert!(
        error.contains(
            "depth is used by more than one value (Extrude1; Extrude2): only a parameter that \
             one value uses moves to User Parameters"
        ),
        "{error}"
    );
    // Nothing moved, no undo step.
    for (name, owner) in [("ring_od", "F1"), ("depth", "F2")] {
        let p = parameter(&doc, name);
        assert_eq!(p["kind"], "model", "{p}");
        assert_eq!(p["owner"], owner, "{p}");
    }
    assert_eq!(undo_depth(&doc), before);
}

#[test]
fn a_user_parameter_and_an_unknown_name_are_refused() {
    let (mut doc, _) = design();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "gap", "unit": "mm", "expression": "2 mm"}),
    );
    let error = refusal(
        &mut doc,
        json!({"cmd": "move_to_user_parameters", "names": ["gap"]}),
    );
    assert!(error.contains("gap is a user parameter already"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "move_to_user_parameters", "names": ["no_such"]}),
    );
    assert!(error.contains("no_such"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "move_to_user_parameters", "names": []}),
    );
    assert!(error.contains("no parameter given"), "{error}");
}
