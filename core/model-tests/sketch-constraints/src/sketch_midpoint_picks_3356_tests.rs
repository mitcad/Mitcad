// SPDX-License-Identifier: MIT
//! A line's or an arc's midpoint as a constraint's point, through the JSON
//! api (mitcad#3356, GitHub mitcad/Mitcad#1049), with the mock kernel: on a
//! sketch with a line c3 and an arc c7 that have no point at their middles,
//! `sketch.add_constraint` takes `c3:mid` and `c7:mid` where Coincident,
//! Horizontal and Vertical of two points and Symmetry take a point. The
//! constrained points follow the curves when they are dragged, undo takes
//! the constraints back, a saved design opens with them, and a removed line
//! takes its midpoint's constraints with it. No point entity is made. A
//! midpoint of a circle, or of a line on itself, is refused; Midpoint and
//! Equal Spacing are as before, and the equal spacing takes no `:mid`.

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
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn constrain(doc: &mut Document<MockKernel>, constraint: Value) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint}),
    );
    made["constraints"][0]
        .as_str()
        .unwrap_or_else(|| panic!("no constraint in {made}"))
        .to_owned()
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = entity(s, id);
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

fn constraint(s: &Value, id: &str) -> Option<Value> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .cloned()
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) <= 1e-6
}

/// The midpoint of line c3 (p1 to p2).
fn line_mid(s: &Value) -> [f64; 2] {
    let (a, b) = (at(s, "p1"), at(s, "p2"));
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

/// The midpoint of arc c7 (centre p4, counter-clockwise from p5 to p6).
fn arc_mid(s: &Value) -> [f64; 2] {
    let (c, a, b) = (at(s, "p4"), at(s, "p5"), at(s, "p6"));
    let from = (a[1] - c[1]).atan2(a[0] - c[0]);
    let mut to = (b[1] - c[1]).atan2(b[0] - c[0]);
    while to <= from {
        to += std::f64::consts::TAU;
    }
    let half = (from + to) / 2.0;
    let r = (a[0] - c[0]).hypot(a[1] - c[1]);
    [c[0] + r * half.cos(), c[1] + r * half.sin()]
}

/// A sketch on XY: the line c3 from p1 (-20, 10) to p2 (20, 10), the arc c7
/// about the fixed centre p4 (0, -30) from p5 (10, -30) to p6 (-10, -30)
/// (its midpoint at (0, -20)), the circle c9 about p8, and the free points
/// p10 (3, 30) and p11 (40, -5). No point at either curve's middle.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [-20, 10]},
                {"id": "p2", "type": "point", "at": [20, 10]},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                {"id": "p4", "type": "point", "at": [0, -30], "fixed": true},
                {"id": "p5", "type": "point", "at": [10, -30]},
                {"id": "p6", "type": "point", "at": [-10, -30]},
                {"id": "c7", "type": "arc", "center": "p4", "start": "p5", "end": "p6"},
                {"id": "p8", "type": "point", "at": [50, 50]},
                {"id": "c9", "type": "circle", "center": "p8", "radius": 5},
                {"id": "p10", "type": "point", "at": [3, 30]},
                {"id": "p11", "type": "point", "at": [40, -5]}]}}),
    );
    let s = sketch(&doc);
    assert_eq!(s["solved"], true, "{s}");
    doc
}

#[test]
fn line_and_arc_midpoints_take_point_constraints_that_follow_undo_and_reopen() {
    let mut d = design();
    let dof = sketch(&d)["dof"].as_i64().unwrap();
    let entities = sketch(&d)["entities"].as_array().unwrap().len();

    // A point at the line's midpoint: two degrees of freedom fewer.
    let on_line = constrain(
        &mut d,
        json!({"type": "coincident", "point": "p10", "entity": "c3:mid"}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, "p10"), line_mid(&s)), "{s}");
    assert_eq!(s["dof"].as_i64().unwrap(), dof - 2, "{s}");
    let row = constraint(&s, &on_line).unwrap();
    assert_eq!(
        [&row["type"], &row["point"], &row["entity"]],
        [&json!("coincident"), &json!("p10"), &json!("c3:mid")],
        "{s}"
    );

    // A point level with the arc's midpoint.
    let level = constrain(
        &mut d,
        json!({"type": "horizontal_points", "a": "c7:mid", "b": "p11"}),
    );
    let s = sketch(&d);
    assert!((at(&s, "p11")[1] - arc_mid(&s)[1]).abs() < 1e-6, "{s}");
    assert_eq!(s["dof"].as_i64().unwrap(), dof - 3, "{s}");
    assert_eq!(
        s["entities"].as_array().unwrap().len(),
        entities,
        "no point is made: {s}"
    );
    let held = (at(&s, "p10"), at(&s, "p11"));

    // The curves dragged: the points follow their midpoints.
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p2", "to": [30, 40]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p6", "to": [0, -20]}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, "p10"), line_mid(&s)), "{s}");
    assert!(!near(at(&s, "p10"), held.0), "the line moved: {s}");
    assert!((at(&s, "p11")[1] - arc_mid(&s)[1]).abs() < 1e-6, "{s}");
    let dragged = (at(&s, "p10"), at(&s, "p11"));

    // Saved and opened again: the same constraints, the same places.
    let mut loaded = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let s = sketch(&loaded);
    assert_eq!(constraint(&s, &on_line).unwrap()["entity"], "c3:mid", "{s}");
    assert_eq!(constraint(&s, &level).unwrap()["a"], "c7:mid", "{s}");
    assert!(
        near(at(&s, "p10"), dragged.0) && near(at(&s, "p11"), dragged.1),
        "{s}"
    );

    // Undo: the drags, then the constraints, one step each.
    for _ in 0..2 {
        command(&mut d, json!({"cmd": "undo"}));
    }
    let s = sketch(&d);
    assert!(
        near(at(&s, "p10"), held.0) && near(at(&s, "p11"), held.1),
        "{s}"
    );
    command(&mut d, json!({"cmd": "undo"}));
    assert!(constraint(&sketch(&d), &level).is_none());
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert!(constraint(&s, &on_line).is_none(), "{s}");
    assert_eq!(s["dof"].as_i64().unwrap(), dof, "{s}");
    command(&mut d, json!({"cmd": "redo"}));
    assert!(constraint(&sketch(&d), &on_line).is_some());
}

#[test]
fn a_midpoint_lies_on_a_curve_at_another_midpoint_and_mirrors_a_point() {
    let mut d = design();
    // The line's midpoint on a vertical line through the arc's centre.
    let axis = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": "p4", "end": [0, 60]}),
    );
    let axis = axis["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    constrain(&mut d, json!({"type": "vertical", "line": axis}));
    constrain(
        &mut d,
        json!({"type": "coincident", "point": "c3:mid", "entity": axis}),
    );
    let s = sketch(&d);
    assert!(line_mid(&s)[0].abs() < 1e-6, "{s}");
    // The arc's midpoint at the line's: the line comes down to it.
    constrain(
        &mut d,
        json!({"type": "coincident", "point": "c7:mid", "entity": "c3:mid"}),
    );
    let s = sketch(&d);
    assert!(near(line_mid(&s), arc_mid(&s)), "{s}");
    // A point mirrored to the line's midpoint about the vertical line.
    constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p11", "b": "c3:mid", "axis": axis}),
    );
    let s = sketch(&d);
    let (p, m) = (at(&s, "p11"), line_mid(&s));
    assert!(
        (p[0] + m[0]).abs() < 1e-6 && (p[1] - m[1]).abs() < 1e-6,
        "{s}"
    );
    assert_eq!(s["solved"], true, "{s}");
}

#[test]
fn removing_the_line_takes_its_midpoint_constraints_and_the_rest_stays() {
    let mut d = design();
    let on_line = constrain(
        &mut d,
        json!({"type": "vertical_points", "a": "p10", "b": "c3:mid"}),
    );
    let level = constrain(
        &mut d,
        json!({"type": "horizontal_points", "a": "c7:mid", "b": "p11"}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": ["c3"]}),
    );
    let s = sketch(&d);
    assert!(constraint(&s, &on_line).is_none(), "{s}");
    assert!(constraint(&s, &level).is_some(), "{s}");
    assert_eq!(s["solved"], true, "{s}");
    entity(&s, "p10");
    // Undo brings the line and its constraint back.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert!(constraint(&s, &on_line).is_some(), "{s}");
}

#[test]
fn midpoints_of_other_curves_and_of_their_own_curve_are_refused() {
    let mut d = design();
    let add = |constraint: Value| json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint});
    let error = rejected(
        &mut d,
        add(json!({"type": "coincident", "point": "p10", "entity": "c9:mid"})),
    );
    assert!(error.contains("is not a line or an arc"), "{error}");
    let error = rejected(
        &mut d,
        add(json!({"type": "coincident", "point": "c3:mid", "entity": "c3"})),
    );
    assert!(error.contains("constrained to itself"), "{error}");
    // Midpoint and Equal Spacing take points and curves as before.
    let error = rejected(
        &mut d,
        add(json!({"type": "midpoint", "point": "c7:mid", "curve": "c3"})),
    );
    assert!(error.contains("c7:mid"), "{error}");
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_equal_spacing", "sketch": "F1",
               "anchors": ["p10", "c3:mid", "p11"], "mode": "horizontal"}),
    );
    assert!(error.contains("c3:mid"), "{error}");
    constrain(
        &mut d,
        json!({"type": "midpoint", "point": "p10", "curve": "c3"}),
    );
    let s = sketch(&d);
    assert!(near(at(&s, "p10"), line_mid(&s)), "{s}");
    // Asked with `check`: nothing changes.
    let asked = command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "check": true,
               "constraint": {"type": "vertical_points", "a": "p11", "b": "c7:mid"}}),
    );
    assert_eq!(asked["check"], true, "{asked}");
    assert_eq!(sketch(&d)["constraints"].as_array().unwrap().len(), 1);
}
