// SPDX-License-Identifier: MIT
//! Constraints and dimensions on the control polygon segments of control
//! point splines (mitcad#4706, GitHub mitcad/Mitcad#1584) through the
//! command interface: a cubic of four control points, its ends fixed, is
//! fully constrained by a level segment, its length, a segment parallel to
//! a line and one as long as another; a changed length moves the control
//! points and so the curve, and a driven segment length follows; undo,
//! redo and a saved and reopened design keep it. Insert Point between a
//! segment's points removes its constraints and dimensions in the same
//! undo step and keeps the others; Remove Point takes those on the point.
//! Segments a spline does not have are refused in words. A 3D sketch's
//! segments take Align, Parallel, Length and Angle the same way.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const TOL: f64 = 1e-6;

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
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let xy = entity(s, id)["at"].as_array().unwrap();
    [xy[0].as_f64().unwrap(), xy[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2], what: &str) {
    assert!(
        (a[0] - b[0]).abs() <= TOL && (a[1] - b[1]).abs() <= TOL,
        "{what}: {a:?} vs {b:?}"
    );
}

/// The measured value of the dimension `id`.
fn measured(s: &Value, id: &str) -> f64 {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))["measured"]
        .as_f64()
        .unwrap()
}

fn types(s: &Value, list: &str) -> Vec<String> {
    s[list]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["type"].as_str().unwrap().to_owned())
        .collect()
}

fn add(doc: &mut Document<MockKernel>, kind: Value) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": kind}),
    )
}

fn dimension(doc: &mut Document<MockKernel>, kind: Value, value: Value) -> String {
    let mut cmd = json!({"cmd": "sketch.add_dimension", "sketch": "F1", "dimension": kind});
    if value.is_null() {
        cmd["driven"] = json!(true);
    } else {
        cmd["value"] = value;
    }
    command(doc, cmd)["dimensions"][0]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The curve a drawing command made (its `made` or `entities`).
fn curve_made(result: &Value) -> String {
    ["made", "entities"]
        .iter()
        .filter_map(|list| result[*list].as_array())
        .flatten()
        .filter_map(Value::as_str)
        .find(|id| id.starts_with('c'))
        .unwrap_or_else(|| panic!("no curve in {result}"))
        .to_owned()
}

/// A sketch with a cubic of four control points (0, 0), (10, 10), (20, 10)
/// and (30, 0), its ends fixed, and a fixed diagonal line. Returns the
/// document, the spline, its control points and the line.
fn spline() -> (Document<MockKernel>, String, Vec<String>, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let curve = curve_made(&command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "degree": 3,
               "points": [[0, 0], [10, 10], [20, 10], [30, 0]]}),
    ));
    let s = sketch(&d);
    let control: Vec<String> = entity(&s, &curve)["control"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(control.len(), 4);
    let line = curve_made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -20], "end": [10, -10]}),
    ));
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1",
               "entities": [control[0], control[3], line]}),
    );
    (d, curve, control, line)
}

/// The segment from control point `a` to `b` of `curve`.
fn seg(curve: &str, a: &str, b: &str) -> String {
    format!("{curve}:{a}-{b}")
}

/// Level, 10 mm long, parallel to the line and as long as the other end
/// segment: fully constrained where the spline is drawn. Returns the
/// length's id and a driven length of the last segment.
fn constrain(d: &mut Document<MockKernel>, c: &str, p: &[String], line: &str) -> (String, String) {
    let middle = seg(c, &p[1], &p[2]);
    let first = seg(c, &p[0], &p[1]);
    let last = seg(c, &p[2], &p[3]);
    add(d, json!({"type": "segment_horizontal", "segment": middle}));
    let length = dimension(
        d,
        json!({"type": "segment_length", "segment": middle}),
        json!(10),
    );
    add(
        d,
        json!({"type": "segment_parallel", "segment": first, "to": line}),
    );
    add(
        d,
        json!({"type": "segment_equal", "segment": last, "to": first}),
    );
    let driven = dimension(
        d,
        json!({"type": "segment_length", "segment": last}),
        Value::Null,
    );
    (length, driven)
}

/// The control points where a middle segment of `length` puts them: the
/// first segment along the diagonal, as long as the last.
fn assert_shape(s: &Value, p: &[String], length: f64, driven: &str) {
    assert_eq!(s["dof"], 0, "fully constrained: {s}");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
    // (20 - t)^2... with the last segment from (t + length, t) to (30, 0)
    // as long as the first, sqrt(2) t: t = (30 - length) / 2.
    let t = (30.0 - length) / 2.0;
    near(at(s, &p[1]), [t, t], "first inner control point");
    near(at(s, &p[2]), [t + length, t], "second inner control point");
    assert!(
        (measured(s, driven) - t * 2f64.sqrt()).abs() <= TOL,
        "the driven length follows: {s}"
    );
}

#[test]
fn a_spline_is_shaped_by_its_control_polygon_through_undo_redo_and_reopening() {
    let (mut d, c, p, line) = spline();
    let (length, driven) = constrain(&mut d, &c, &p, &line);
    assert_shape(&sketch(&d), &p, 10.0, &driven);

    // A driving change moves the control points, and so the curve.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": length,
               "value": 16}),
    );
    let s = sketch(&d);
    assert_shape(&s, &p, 16.0, &driven);

    command(&mut d, json!({"cmd": "undo"}));
    assert_shape(&sketch(&d), &p, 10.0, &driven);
    command(&mut d, json!({"cmd": "redo"}));
    assert_shape(&sketch(&d), &p, 16.0, &driven);

    // Saved and opened again: the same relations on the same segments.
    let json = d.to_json();
    let file: Value = serde_json::from_str(&json).unwrap();
    let written = &file["features"][0];
    let middle = seg(&c, &p[1], &p[2]);
    assert!(
        written["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["type"] == "segment_horizontal" && w["segment"] == middle.as_str()),
        "{written}"
    );
    assert!(
        written["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["type"] == "segment_length" && w["segment"] == middle.as_str()),
        "{written}"
    );
    let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), json, "saving again");
    assert_shape(&sketch(&opened), &p, 16.0, &driven);
}

#[test]
fn an_angle_to_a_line_drives_a_segment_and_a_driven_one_follows() {
    let (mut d, c, p, line) = spline();
    let first = seg(&c, &p[0], &p[1]);
    let angle = dimension(
        &mut d,
        json!({"type": "segment_angle", "segment": first, "to": line}),
        json!("30 deg"),
    );
    let s = sketch(&d);
    assert!(
        (measured(&s, &angle) - 30f64.to_radians()).abs() <= 1e-9,
        "{s}"
    );
    // A driven angle to another segment tracks a driving change.
    let last = seg(&c, &p[2], &p[3]);
    let between = dimension(
        &mut d,
        json!({"type": "segment_angle", "segment": first, "to": last}),
        Value::Null,
    );
    let before = measured(&sketch(&d), &between);
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": angle,
               "value": "20 deg"}),
    );
    let s = sketch(&d);
    assert!(
        (measured(&s, &angle) - 20f64.to_radians()).abs() <= 1e-9,
        "{s}"
    );
    let after = measured(&s, &between);
    assert!((after - before).abs() > 1e-3, "{before} {after}");
}

#[test]
fn insert_point_between_a_segments_points_removes_its_relations_in_one_step() {
    let (mut d, c, p, line) = spline();
    let (length, driven) = constrain(&mut d, &c, &p, &line);
    let before = sketch(&d);
    // In the middle of the curve: the new control point comes between the
    // two inner ones.
    let inserted = command(
        &mut d,
        json!({"cmd": "sketch.insert_spline_point", "sketch": "F1", "curve": c,
               "at": [15, 7.5]}),
    );
    let made = inserted["made"]
        .as_str()
        .or_else(|| inserted["made"][0].as_str())
        .unwrap_or_else(|| panic!("no point in {inserted}"))
        .to_owned();
    let s = sketch(&d);
    let control: Vec<&str> = entity(&s, &c)["control"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap())
        .collect();
    assert_eq!(control, [&p[0], &p[1], &made, &p[2], &p[3]], "{s}");
    // The level and the length of the middle segment went; the segments
    // that are still there keep theirs.
    assert_eq!(
        types(&s, "constraints"),
        ["segment_parallel", "segment_equal"],
        "{s}"
    );
    let dimensions: Vec<&str> = s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .map(|d| d["id"].as_str().unwrap())
        .collect();
    assert!(!dimensions.contains(&length.as_str()), "{s}");
    assert!(dimensions.contains(&driven.as_str()), "{s}");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
    // One undo step brings the point out and the relations back.
    command(&mut d, json!({"cmd": "undo"}));
    let back = sketch(&d);
    assert_eq!(back["constraints"], before["constraints"]);
    assert_eq!(back["dimensions"], before["dimensions"]);
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(
        types(&sketch(&d), "constraints"),
        ["segment_parallel", "segment_equal"]
    );
    // Remove Point takes the relations of the segments on the point.
    command(
        &mut d,
        json!({"cmd": "sketch.remove_spline_point", "sketch": "F1", "curve": c,
               "point": p[1]}),
    );
    let s = sketch(&d);
    assert!(types(&s, "constraints").is_empty(), "{s}");
}

#[test]
fn segments_a_spline_does_not_have_are_refused_in_words() {
    let (mut d, c, p, line) = spline();
    let add =
        |kind: Value| json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": kind});
    let e = rejected(
        &mut d,
        add(json!({"type": "segment_horizontal", "segment": seg(&c, &p[0], &p[2])})),
    );
    assert!(e.contains("not consecutive control points"), "{e}");
    let e = rejected(
        &mut d,
        add(json!({"type": "segment_vertical", "segment": seg(&c, &p[1], &p[0])})),
    );
    assert!(e.contains("against the control points' order"), "{e}");
    let e = rejected(
        &mut d,
        add(json!({"type": "segment_parallel", "segment": seg(&c, &p[0], &p[1]), "to": c})),
    );
    assert!(e.contains("is not a line"), "{e}");
    let e = rejected(
        &mut d,
        add(json!({"type": "segment_horizontal", "segment": seg(&line, &p[0], &p[1])})),
    );
    assert!(e.contains("is not a spline by control points"), "{e}");
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "segment_length", "segment": seg(&c, &p[0], &p[1])},
               "value": -5}),
    );
    assert!(e.contains("must be greater than zero"), "{e}");
    // Nothing was added.
    let s = sketch(&d);
    assert!(s["constraints"].as_array().unwrap().is_empty(), "{s}");
    assert!(s["dimensions"].as_array().unwrap().is_empty(), "{s}");
}

fn sketch3d(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch3d", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn at3(s: &Value, id: &str) -> [f64; 3] {
    let point = s["points"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["id"] == id)
        .unwrap_or_else(|| panic!("{id} in {s}"));
    let a = point["at"].as_array().unwrap();
    [0, 1, 2].map(|k| a[k].as_f64().unwrap())
}

#[test]
fn a_3d_sketchs_control_polygon_segments_take_relations_and_dimensions() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch3d.create"}));
    let made = command(
        &mut d,
        json!({"cmd": "sketch3d.add_spline", "sketch": "F1", "degree": 3,
               "points": [[0, 0, 0], [10, 10, 0], [20, 10, 5], [30, 0, 0]]}),
    );
    let c = made["made"][0].as_str().unwrap().to_owned();
    let p: Vec<String> = made["spline_points"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(p.len(), 4, "{made}");
    command(
        &mut d,
        json!({"cmd": "sketch3d.fix", "sketch": "F1", "points": [p[0], p[3]]}),
    );
    let middle = seg(&c, &p[1], &p[2]);
    command(
        &mut d,
        json!({"cmd": "sketch3d.add_constraint", "sketch": "F1", "constraint":
               {"type": "segment_align", "segment": middle, "axis": "x", "sense": "positive"}}),
    );
    let length = command(
        &mut d,
        json!({"cmd": "sketch3d.add_dimension", "sketch": "F1",
               "dimension": {"type": "segment_length", "segment": middle}, "value": 12}),
    )["made"][0]
        .clone();
    let along = |s: &Value| {
        let (a, b) = (at3(s, &p[1]), at3(s, &p[2]));
        [b[0] - a[0], b[1] - a[1], b[2] - a[2]]
    };
    let s = sketch3d(&d);
    let v = along(&s);
    assert!(
        (v[0] - 12.0).abs() <= TOL && v[1].abs() <= TOL && v[2].abs() <= TOL,
        "{v:?} {s}"
    );
    // A driving change moves the control points.
    command(
        &mut d,
        json!({"cmd": "sketch3d.set_dimension", "sketch": "F1", "dimension": length,
               "value": 15}),
    );
    let v = along(&sketch3d(&d));
    assert!((v[0] - 15.0).abs() <= TOL, "{v:?}");
    // Parallel to a fixed line, and a driven angle between two segments.
    let line = command(
        &mut d,
        json!({"cmd": "sketch3d.add_line", "sketch": "F1", "start": [40, 0, 0],
               "end": [50, -10, 0]}),
    )["made"][0]
        .clone();
    let ends: Vec<Value> = sketch3d(&d)["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == line)
        .map(|k| vec![k["start"].clone(), k["end"].clone()])
        .unwrap();
    command(
        &mut d,
        json!({"cmd": "sketch3d.fix", "sketch": "F1", "points": ends}),
    );
    let last = seg(&c, &p[2], &p[3]);
    command(
        &mut d,
        json!({"cmd": "sketch3d.add_constraint", "sketch": "F1", "constraint":
               {"type": "segment_parallel", "segment": last, "to": line}}),
    );
    let angle = command(
        &mut d,
        json!({"cmd": "sketch3d.add_dimension", "sketch": "F1", "driven": true,
               "dimension": {"type": "segment_angle", "segment": middle, "to": last}}),
    )["made"][0]
        .clone();
    let s = sketch3d(&d);
    let (a, b) = (at3(&s, &p[2]), at3(&s, &p[3]));
    let l = [b[0] - a[0], b[1] - a[1], b[2] - a[2]];
    // Across the line's direction (1, -1, 0): l x (1, -1, 0).
    let across = [l[2], l[2], -l[0] - l[1]];
    assert!(across.iter().all(|v| v.abs() <= 1e-6), "{l:?} {s}");
    let measured = s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|k| k["id"] == angle)
        .unwrap()["measured"]
        .as_f64()
        .unwrap();
    assert!((measured - 45f64.to_radians()).abs() <= 1e-6, "{s}");
    // Saved and read again.
    let file = d.to_json();
    let mut back = Document::from_json(&file, MockKernel::default()).unwrap();
    back.recompute();
    assert_eq!(sketch3d(&back)["constraints"], s["constraints"]);
    // A segment against the control points' order is refused.
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch3d.add_constraint", "sketch": "F1", "constraint":
               {"type": "segment_align", "segment": seg(&c, &p[2], &p[1]), "axis": "y"}}),
    );
    assert!(e.contains("against the control points' order"), "{e}");
}
