// SPDX-License-Identifier: MIT
//! Convert to Curve's options through the JSON api (mitcad#4133, GitHub
//! #1368 and #1369): a line, an arc and a line as one spline; a Tangent
//! tie at an end moved to the spline, or refused with Position there;
//! Keep Originals with a driving dimension and a line on an inner point,
//! kept after save and reopen; Maximum Control Points and the other new
//! values refused out of range with nothing changed; Keep Sharp Corners on
//! six lines and a post; a slot that stays a profile; a later feature that
//! uses the profile still refused with Keep Originals. Undo and Redo of
//! each conversion.

use std::f64::consts::PI;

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "sketch", "uid": "F1"}).to_string())
        .unwrap();
    serde_json::from_str(&answer).unwrap()
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

fn entity(s: &Value, id: &str) -> Option<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .cloned()
}

fn constraint(s: &Value, id: &str) -> Option<Value> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == id)
        .cloned()
}

fn made(answer: &Value) -> String {
    answer["made"][0].as_str().unwrap().to_owned()
}

/// The reporter's base fixture: line A (0, 0)–(40, 0); an arc of radius
/// 20 about (40, 20) from A's end point to (60, 20), Tangent to A; line C
/// from the arc's end point to (60, 60), Tangent to the arc.
struct Base {
    a: String,
    arc: String,
    c: String,
    origin: String,
    join: String,
    arc_end: String,
    top: String,
    /// C's Tangent to the arc.
    arc_c: String,
}

fn base(d: &mut Document<MockKernel>) -> Base {
    let a = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]}),
    ));
    let s = sketch(d);
    let origin = entity(&s, &a).unwrap()["start"]
        .as_str()
        .unwrap()
        .to_owned();
    let join = entity(&s, &a).unwrap()["end"].as_str().unwrap().to_owned();
    let arc = made(&command(
        d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [40, 20],
               "start": join, "end": [60, 20]}),
    ));
    let s = sketch(d);
    assert_eq!(entity(&s, &arc).unwrap()["start"], join.as_str(), "{s}");
    let arc_end = entity(&s, &arc).unwrap()["end"]
        .as_str()
        .unwrap()
        .to_owned();
    let c = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": arc_end, "end": [60, 60]}),
    ));
    let top = entity(&sketch(d), &c).unwrap()["end"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": a, "b": arc, "at": join}}),
    );
    let added = command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": arc, "b": c, "at": arc_end}}),
    );
    let arc_c = added["constraints"][0].as_str().unwrap().to_owned();
    Base {
        a,
        arc,
        c,
        origin,
        join,
        arc_end,
        top,
        arc_c,
    }
}

fn convert(d: &mut Document<MockKernel>, curves: &[&String], options: Value) -> Value {
    let mut cmd = json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": curves});
    for (k, v) in options.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    command(d, cmd)
}

/// Undo takes the conversion back to `before`, Redo makes it again.
fn undo_and_redo(d: &mut Document<MockKernel>, before: &Value) {
    let after = sketch(d);
    let undone = command(d, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], "Convert to Curve in Sketch1", "{undone}");
    assert_eq!(sketch(d)["entities"], before["entities"]);
    assert_eq!(sketch(d)["constraints"], before["constraints"]);
    command(d, json!({"cmd": "redo"}));
    assert_eq!(sketch(d)["entities"], after["entities"]);
    assert_eq!(sketch(d)["constraints"], after["constraints"]);
}

#[test]
fn a_line_an_arc_and_a_line_become_one_spline_and_undo_and_redo() {
    let mut d = with_sketch();
    let b = base(&mut d);
    let before = sketch(&d);
    let answer = convert(&mut d, &[&b.c, &b.a, &b.arc], json!({}));
    assert_eq!(answer["replaced"].as_array().unwrap().len(), 3, "{answer}");
    assert_eq!(answer["closed"], false, "{answer}");
    assert!((answer["tolerance"].as_f64().unwrap() - 2.0).abs() < 1e-12);
    assert!(answer["deviation"].as_f64().unwrap() <= 2.0, "{answer}");
    assert_eq!(answer["end_conditions"], json!(["position", "position"]));
    assert_eq!(answer["stretches"].as_array().unwrap().len(), 1, "{answer}");
    let spline = made(&answer);
    let e = entity(&sketch(&d), &spline).unwrap();
    assert_eq!(e["type"], "spline", "{e}");
    let control = e["control"].as_array().unwrap();
    let ends = [control[0].clone(), control[control.len() - 1].clone()];
    assert!(
        ends == [json!(b.origin), json!(b.top)] || ends == [json!(b.top), json!(b.origin)],
        "{e}"
    );
    assert!(entity(&sketch(&d), &b.join).is_none());
    undo_and_redo(&mut d, &before);
}

#[test]
fn a_tangent_tie_moves_to_the_spline_and_position_there_is_refused() {
    let mut d = with_sketch();
    let b = base(&mut d);
    let before = sketch(&d);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [b.a, b.arc],
               "endpoint_conditions": [{"point": b.arc_end, "condition": "position"}]}),
    );
    assert!(
        error.contains("a Tangent constraint at an end of the path ties it"),
        "{error}"
    );
    assert_eq!(sketch(&d)["entities"], before["entities"]);

    let answer = convert(&mut d, &[&b.a, &b.arc], json!({}));
    let tolerance = answer["tolerance"].as_f64().unwrap();
    // The arc's length is measured along its samples, a little short of the
    // exact 10π.
    assert!(
        (tolerance - 0.05 * 0.5 * (40.0 + 10.0 * PI)).abs() < 1e-3,
        "{answer}"
    );
    assert!(
        answer["deviation"].as_f64().unwrap() <= tolerance,
        "{answer}"
    );
    assert_eq!(answer["moved"], json!([b.arc_c]), "{answer}");
    assert_eq!(answer["end_conditions"], json!(["position", "tangent"]));
    let spline = made(&answer);
    let s = sketch(&d);
    let k = constraint(&s, &b.arc_c).unwrap();
    let pair = [k["a"].clone(), k["b"].clone()];
    assert!(
        pair == [json!(spline), json!(b.c)] || pair == [json!(b.c), json!(spline)],
        "{k}"
    );
    assert!(s["error"].is_null(), "{s}");
    undo_and_redo(&mut d, &before);
}

#[test]
fn keep_originals_keeps_dimensions_and_attachments_after_reopen() {
    let setup = |d: &mut Document<MockKernel>| -> (Base, String, String) {
        let b = base(d);
        let added = command(
            d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "length", "line": b.a}, "value": 40}),
        );
        let length = added["dimensions"][0].as_str().unwrap().to_owned();
        let line_d = made(&command(
            d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": b.join, "end": [40, -10]}),
        ));
        (b, length, line_d)
    };
    let mut d = with_sketch();
    let (b, _, _) = setup(&mut d);
    let before = sketch(&d);
    rejected(
        &mut d,
        json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": [b.a, b.arc, b.c]}),
    );
    assert_eq!(sketch(&d)["entities"], before["entities"]);

    let mut d = with_sketch();
    let (b, length, line_d) = setup(&mut d);
    let before = sketch(&d);
    let answer = convert(
        &mut d,
        &[&b.a, &b.arc, &b.c],
        json!({"keep_originals": true}),
    );
    assert_eq!(answer["kept_originals"], true, "{answer}");
    // Without `linked` there is no record of the conversion.
    assert!(answer["fit"].is_null(), "{answer}");
    assert!(sketch(&d)["curve_fits"].is_null());
    let spline = made(&answer);
    undo_and_redo(&mut d, &before);
    let d = reopened(&d);
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    for c in [&b.a, &b.arc, &b.c] {
        assert_eq!(entity(&s, c).unwrap()["construction"], true, "{c}: {s}");
    }
    assert_ne!(entity(&s, &spline).unwrap()["construction"], true);
    assert!(
        s["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|x| x["id"] == length.as_str()),
        "{s}"
    );
    assert_eq!(entity(&s, &line_d).unwrap()["start"], b.join.as_str());
}

#[test]
fn new_values_out_of_range_are_refused_with_nothing_changed() {
    let mut d = with_sketch();
    let b = base(&mut d);
    let before = sketch(&d);
    let curves = json!([b.a, b.arc, b.c]);
    for (key, value, words) in [
        ("max_control_points", json!(3), "from 4 to 60"),
        ("max_control_points", json!(61), "from 4 to 60"),
        ("max_control_points", json!(4.5), "from 4 to 60"),
        ("corner_angle", json!(200), "0 to 180 degrees"),
        (
            "endpoint_conditions",
            json!([{"point": b.origin, "condition": "curvature"}]),
            "Position or Tangent",
        ),
    ] {
        let mut cmd = json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": curves});
        cmd[key] = value;
        let error = rejected(&mut d, cmd);
        assert!(error.contains(words), "{key}: {error}");
        assert_eq!(sketch(&d)["entities"], before["entities"]);
    }
}

#[test]
fn keep_sharp_corners_converts_six_lines_and_leaves_the_post() {
    let mut d = with_sketch();
    let mut points: Vec<Value> = (0..=6)
        .map(|i| {
            let a = (15.0 * i as f64).to_radians();
            json!([50.0 * a.cos(), 50.0 * a.sin()])
        })
        .collect();
    points.push(json!([0, 80]));
    let mut lines: Vec<String> = Vec::new();
    let mut start = points[0].clone();
    for p in &points[1..] {
        let line = made(&command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": p}),
        ));
        start = entity(&sketch(&d), &line).unwrap()["end"].clone();
        lines.push(line);
    }
    let before = sketch(&d);
    let curves: Vec<&String> = lines.iter().collect();
    let answer = convert(&mut d, &curves, json!({"keep_corners": true}));
    let stretches = answer["stretches"].as_array().unwrap();
    assert_eq!(stretches.len(), 2, "{answer}");
    assert_eq!(answer["made"].as_array().unwrap().len(), 1, "{answer}");
    let post = &lines[6];
    assert!(
        stretches
            .iter()
            .any(|s| s["unchanged"] == true && s["pieces"] == json!([post])),
        "{answer}"
    );
    assert!(entity(&sketch(&d), post).is_some());
    undo_and_redo(&mut d, &before);
}

/// The slot: lines (0, −10)–(40, −10) and (40, 10)–(0, 10) and half
/// circles of radius 10 about (40, 0) and (0, 0), joined by Tangent
/// relations. Its curves.
fn slot(d: &mut Document<MockKernel>) -> Vec<String> {
    let bottom = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -10], "end": [40, -10]}),
    ));
    let s = sketch(d);
    let first = entity(&s, &bottom).unwrap()["start"].clone();
    let corner = entity(&s, &bottom).unwrap()["end"].clone();
    let right = made(&command(
        d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [40, 0],
               "start": corner, "end": [40, 10]}),
    ));
    let corner = entity(&sketch(d), &right).unwrap()["end"].clone();
    let top = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": corner, "end": [0, 10]}),
    ));
    let corner = entity(&sketch(d), &top).unwrap()["end"].clone();
    let left = made(&command(
        d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": corner, "through": [-10, 0], "end": first}),
    ));
    let curves = vec![bottom, right, top, left];
    for (a, b) in curves.iter().zip(curves.iter().cycle().skip(1)) {
        command(
            d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                   "constraint": {"type": "tangent", "a": a, "b": b}}),
        );
    }
    curves
}

#[test]
fn a_slot_becomes_a_closed_spline_that_extrudes() {
    let mut d = with_sketch();
    let curves = slot(&mut d);
    assert_eq!(sketch(&d)["regions"].as_array().unwrap().len(), 1);
    let before = sketch(&d);
    let picked: Vec<&String> = curves.iter().collect();
    let answer = convert(&mut d, &picked, json!({}));
    assert_eq!(answer["closed"], true, "{answer}");
    let tolerance = answer["tolerance"].as_f64().unwrap();
    // The arcs' lengths are measured along their samples, a little short of
    // the exact 10π.
    assert!((tolerance - 1.785398).abs() < 1e-3, "{answer}");
    assert!(answer["deviation"].as_f64().unwrap() <= tolerance);
    let s = sketch(&d);
    let e = entity(&s, &made(&answer)).unwrap();
    let control = e["control"].as_array().unwrap();
    assert_eq!(control.first(), control.last(), "closed at one point: {e}");
    let regions = s["regions"].as_array().unwrap();
    assert_eq!(regions.len(), 1, "{s}");
    let area = regions[0]["area"].as_f64().unwrap();
    let exact = 40.0 * 20.0 + 100.0 * PI;
    assert!((area - exact).abs() < 0.05 * exact, "area {area}");
    let key = regions[0]["key"].as_str().unwrap().to_owned();
    undo_and_redo(&mut d, &before);
    let extrude = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": key}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    assert!(extrude["error"].is_null(), "{extrude}");
}

#[test]
fn a_profile_a_later_feature_uses_is_refused_also_with_keep_originals() {
    let mut d = with_sketch();
    let curves = slot(&mut d);
    let key = sketch(&d)["regions"][0]["key"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": key}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    let before = sketch(&d);
    for keep in [false, true] {
        let error = rejected(
            &mut d,
            json!({"cmd": "sketch.convert_to_curve", "sketch": "F1", "curves": curves,
                   "keep_originals": keep}),
        );
        assert!(error.contains("profile the path bounds"), "{keep}: {error}");
        assert_eq!(sketch(&d)["entities"], before["entities"], "{keep}");
    }
}
