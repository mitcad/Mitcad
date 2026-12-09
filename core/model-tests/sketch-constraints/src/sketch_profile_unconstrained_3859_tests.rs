// SPDX-License-Identifier: MIT
//! What Show Unconstrained Profile Curves reads (mitcad#3859): the sketch
//! query's `fully_constrained` flags of the profile curves (the curves that
//! are not construction geometry, `SketchDef::profile_curves`), from the
//! one solve of the whole sketch. A free construction line leaves the
//! sketch's degrees of freedom above zero while every profile curve is
//! fully constrained; a profile curve that moves with a free construction
//! line, through a shared point or a constraint, is still reported free.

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

fn sketch(doc: &Document<MockKernel>, uid: &str) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn strings(v: &Value) -> Vec<String> {
    v.as_array()
        .map(|a| {
            a.iter()
                .filter_map(|s| s.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

fn is_profile_curve(e: &Value) -> bool {
    e["type"] != json!("point") && e["construction"] != json!(true) && e["axis"].is_null()
}

/// The profile curves, as the app's SketchController::profileCurves takes
/// them: curves that are not construction geometry and not the axes.
fn profile_curves(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = entities(s)
        .iter()
        .filter(|e| is_profile_curve(e))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// The profile curves whose `fully_constrained` flag is false: what Show
/// Unconstrained Profile Curves selects.
fn free_profile_curves(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = entities(s)
        .iter()
        .filter(|e| is_profile_curve(e) && e["fully_constrained"] != json!(true))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// All entities (axes left out) whose `fully_constrained` flag is false:
/// what Show Unconstrained selects.
fn all_free(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = entities(s)
        .iter()
        .filter(|e| e["axis"].is_null() && e["fully_constrained"] != json!(true))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

fn points_of(ids: &[String]) -> Vec<String> {
    ids.iter()
        .filter(|id| id.starts_with('p'))
        .cloned()
        .collect()
}

fn curve_of(ids: &[String]) -> String {
    ids.iter().find(|id| id.starts_with('c')).unwrap().clone()
}

/// A new document with Sketch1 (F1): a 40 x 20 rectangle whose four
/// corners are fixed, so that its four lines are fully constrained.
fn fixed_rectangle() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point",
               "a": [0, 0], "b": [40, 20]}),
    );
    let s = sketch(&d, "F1");
    let corners: Vec<String> = entities(&s)
        .iter()
        .filter(|e| e["type"] == json!("point") && e["axis"].is_null())
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(corners.len(), 4, "{s}");
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": corners}),
    );
    d
}

fn add_guide(d: &mut Document<MockKernel>, start: Value, end: Value) -> Vec<String> {
    strings(
        &command(
            d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end,
                   "construction": true}),
        )["entities"],
    )
}

#[test]
fn a_free_guide_beside_a_fixed_rectangle_leaves_only_the_sketch_free() {
    let mut d = fixed_rectangle();
    let s = sketch(&d, "F1");
    assert_eq!(s["dof"], 0, "{s}");
    assert_eq!(profile_curves(&s).len(), 4, "{s}");
    let guide = add_guide(&mut d, json!([0, 30]), json!([20, 30]));
    let s = sketch(&d, "F1");
    // The sketch-wide status is unchanged: the guide's two points, two
    // degrees of freedom each, and Show Unconstrained takes the guide and
    // its points.
    assert_eq!(s["dof"], 4, "{s}");
    let mut guide_sorted = guide.clone();
    guide_sorted.sort();
    assert_eq!(all_free(&s), guide_sorted, "{s}");
    // The profile curves: the rectangle's four lines, all fully
    // constrained; the guide is not one of them.
    assert_eq!(profile_curves(&s).len(), 4, "{s}");
    assert!(!profile_curves(&s).contains(&curve_of(&guide)), "{s}");
    assert!(free_profile_curves(&s).is_empty(), "{s}");
    assert!(s["error"].is_null(), "{s}");
    assert!(strings(&s["conflicts"]).is_empty(), "{s}");
}

#[test]
fn a_profile_line_on_a_free_guide_end_is_still_free() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let guide = add_guide(&mut d, json!([0, 0]), json!([20, 0]));
    let guide_points = points_of(&guide);
    // The guide's start fixed; the profile line from the guide's end (one
    // shared point) to a fixed point.
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [guide_points[0]]}),
    );
    let line = strings(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": guide_points[1],
                   "end": [20, 15]}),
        )["entities"],
    );
    let line_curve = curve_of(&line);
    let far = points_of(&line)
        .into_iter()
        .find(|p| *p != guide_points[1])
        .expect("the line's own end");
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [far]}),
    );
    let s = sketch(&d, "F1");
    assert_eq!(profile_curves(&s), vec![line_curve.clone()], "{s}");
    // The shared point moves with the guide's free end: the profile line
    // is free although its other end is fixed.
    assert_eq!(free_profile_curves(&s), vec![line_curve.clone()], "{s}");
    // The shared point fixed: nothing of the profile line can move.
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [guide_points[1]]}),
    );
    let s = sketch(&d, "F1");
    assert!(free_profile_curves(&s).is_empty(), "{s}");
    assert_eq!(s["dof"], 0, "{s}");
}

#[test]
fn a_profile_line_equal_to_a_free_guide_is_free_until_the_guide_is_measured() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    // A profile line, horizontal, its start fixed: only its length is free.
    let line = strings(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
        )["entities"],
    );
    let line_curve = curve_of(&line);
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "horizontal", "line": line_curve}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [points_of(&line)[0]]}),
    );
    // A free guide elsewhere, as long as the line: the line's length now
    // comes from the guide, which is free.
    let guide = add_guide(&mut d, json!([0, 10]), json!([20, 10]));
    let guide_curve = curve_of(&guide);
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "equal", "a": line_curve, "b": guide_curve}}),
    );
    let s = sketch(&d, "F1");
    assert_eq!(profile_curves(&s), vec![line_curve.clone()], "{s}");
    assert_eq!(free_profile_curves(&s), vec![line_curve.clone()], "{s}");
    // The guide's length given: the line is fully constrained, the guide
    // still moves and turns (the sketch is not fully constrained).
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": guide_curve}, "value": 25}),
    );
    let s = sketch(&d, "F1");
    assert!(free_profile_curves(&s).is_empty(), "{s}");
    assert!(s["dof"].as_i64().unwrap() > 0, "{s}");
    assert!(all_free(&s).contains(&guide_curve), "{s}");
}

#[test]
fn a_sketch_of_guides_and_points_has_no_profile_curves() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    add_guide(&mut d, json!([0, 0]), json!([20, 0]));
    command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [5, 5]}),
    );
    let s = sketch(&d, "F1");
    assert!(profile_curves(&s).is_empty(), "{s}");
    assert!(s["dof"].as_i64().unwrap() > 0, "{s}");
}
