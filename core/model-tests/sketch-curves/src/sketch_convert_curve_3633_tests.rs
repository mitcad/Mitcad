// SPDX-License-Identifier: MIT
//! Convert to Curve (mitcad#3633) through the JSON api: a path of joined
//! lines becomes one spline as one undo step, a closed loop a closed
//! spline that is still a profile, and a later feature that uses the path
//! keeps it unchanged with the reason.

use std::f64::consts::TAU;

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

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc.query(&query.to_string()).unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn entity(s: &Value, id: &str) -> Option<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
}

/// Joined lines through `points` (each line starts at the last one's end
/// point); `closed`: a last line back to the first point. The lines' ids.
fn polyline(d: &mut Document<MockKernel>, points: &[[f64; 2]], closed: bool) -> Vec<String> {
    let mut lines: Vec<String> = Vec::new();
    let mut first_point = Value::Null;
    let mut last_point = Value::Null;
    for (i, p) in points.iter().enumerate().skip(1) {
        let start = if i == 1 {
            json!(points[0])
        } else {
            last_point.clone()
        };
        let made = command(
            d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": p}),
        );
        let id = made["made"][0].as_str().unwrap().to_owned();
        let e = entity(&sketch(d), &id).unwrap();
        if i == 1 {
            first_point = e["start"].clone();
        }
        last_point = e["end"].clone();
        lines.push(id);
    }
    if closed {
        let made = command(
            d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": last_point,
                   "end": first_point}),
        );
        lines.push(made["made"][0].as_str().unwrap().to_owned());
    }
    lines
}

fn polygon(n: usize, r: f64) -> Vec<[f64; 2]> {
    (0..n)
        .map(|i| {
            let a = TAU * i as f64 / n as f64;
            [r * a.cos(), r * a.sin()]
        })
        .collect()
}

#[test]
fn two_joined_lines_become_one_spline_and_undo_and_redo_take_it_back_and_again() {
    let mut d = with_sketch();
    let lines = polyline(&mut d, &[[0.0, 0.0], [10.0, 1.0], [20.0, 0.0]], false);
    let before = sketch(&d);
    let first_start = entity(&before, &lines[0]).unwrap()["start"].clone();
    let last_end = entity(&before, &lines[1]).unwrap()["end"].clone();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [lines[1], lines[0]]}),
    );
    let spline = made["made"][0].as_str().unwrap().to_owned();
    assert_eq!(made["replaced"].as_array().unwrap().len(), 2, "{made}");
    assert_eq!(made["closed"], false);
    let deviation = made["deviation"].as_f64().unwrap();
    let tolerance = made["tolerance"].as_f64().unwrap();
    assert!(deviation <= tolerance, "{made}");
    let s = sketch(&d);
    let e = entity(&s, &spline).unwrap();
    assert_eq!(e["type"], "spline", "{e}");
    let control = e["control"].as_array().unwrap();
    let ends = [control[0].clone(), control[control.len() - 1].clone()];
    assert!(
        ends == [first_start.clone(), last_end.clone()]
            || ends == [last_end.clone(), first_start.clone()],
        "the same end points: {e}"
    );
    for l in &lines {
        assert!(entity(&s, l).is_none(), "{l} is gone");
    }
    let undone = command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], "Convert to Curve in Sketch1", "{undone}");
    assert_eq!(sketch(&d)["entities"], before["entities"]);
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(sketch(&d)["entities"], s["entities"]);
}

#[test]
fn a_closed_line_loop_becomes_a_closed_spline_that_is_still_a_profile() {
    let mut d = with_sketch();
    let lines = polyline(&mut d, &polygon(12, 20.0), true);
    assert_eq!(sketch(&d)["regions"].as_array().unwrap().len(), 1);
    let made = command(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": lines}),
    );
    assert_eq!(made["closed"], true, "{made}");
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let spline = made["made"][0].as_str().unwrap();
    let e = entity(&s, spline).unwrap();
    let control = e["control"].as_array().unwrap();
    assert_eq!(control.first(), control.last(), "closed at one point: {e}");
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{s}");
    let area = regions[0]["area"].as_f64().unwrap();
    let circle = std::f64::consts::PI * 20.0 * 20.0;
    assert!((area - circle).abs() < 0.05 * circle, "area {area}");
    let key = regions[0]["key"].as_str().unwrap().to_owned();
    let extrude = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": key}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert!(extrude["error"].is_null(), "{extrude}");
}

#[test]
fn a_profile_a_later_feature_uses_keeps_the_path_with_the_reason() {
    let mut d = with_sketch();
    let lines = polyline(&mut d, &polygon(12, 20.0), true);
    let key = sketch(&d)["regions"][0]["key"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": key}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    let before = sketch(&d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": lines}),
    );
    assert!(error.contains("profile the path bounds"), "{error}");
    assert_eq!(sketch(&d)["entities"], before["entities"]);
}

#[test]
fn an_attached_end_stays_and_a_tie_to_other_geometry_is_refused() {
    let mut d = with_sketch();
    let lines = polyline(
        &mut d,
        &[
            [0.0, 0.0],
            [10.0, 2.0],
            [20.0, 3.0],
            [30.0, 2.0],
            [40.0, 0.0],
        ],
        false,
    );
    let s = sketch(&d);
    let start = entity(&s, &lines[0]).unwrap()["start"].clone();
    // Another line from the path's start.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": [0, -20]}),
    );
    let other = made["made"][0].as_str().unwrap().to_owned();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": lines}),
    );
    let s = sketch(&d);
    let spline = entity(&s, made["made"][0].as_str().unwrap()).unwrap();
    assert!(
        spline["control"].as_array().unwrap().contains(&start),
        "{spline}"
    );
    assert_eq!(entity(&s, &other).unwrap()["start"], start);

    // A perpendicular to a line outside the path ties it there.
    let mut d = with_sketch();
    let lines = polyline(&mut d, &[[0.0, 0.0], [10.0, 1.0], [20.0, 0.0]], false);
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 20], "end": [1, 30]}),
    );
    let outside = made["made"][0].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "perpendicular", "a": lines[0], "b": outside}}),
    );
    let before = sketch(&d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": lines}),
    );
    assert!(error.contains("ties the path"), "{error}");
    assert_eq!(sketch(&d)["entities"], before["entities"]);
}
