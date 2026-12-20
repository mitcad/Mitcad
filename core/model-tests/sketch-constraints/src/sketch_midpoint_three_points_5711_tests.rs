// SPDX-License-Identifier: MIT
//! Midpoint on three points (mitcad#5711, GitHub mitcad/Mitcad#1775),
//! through the JSON api with the mock kernel: the sketch's Midpoint tool
//! adds two points and a third as the `symmetric` constraint of the two
//! about the third (a Symmetry about a center point, mitcad#3394), so the
//! third stays at their middle. Three bare points with no line between
//! them, a point already on a line through the other two, and two lines
//! joined at the middle point and held collinear: the third point goes to
//! the middle, stays there when any of the three is dragged, and undo takes
//! the constraint back in one step.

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

fn at(s: &Value, id: &str) -> [f64; 2] {
    let e = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"));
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

fn drag(doc: &mut Document<MockKernel>, entity: &str, to: [f64; 2]) {
    command(
        doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": entity, "to": to}),
    );
}

/// Whether `middle` is halfway between `a` and `b`.
fn halfway(s: &Value, a: &str, b: &str, middle: &str) -> bool {
    let (a, b, m) = (at(s, a), at(s, b), at(s, middle));
    ((a[0] + b[0]) / 2.0 - m[0]).hypot((a[1] + b[1]) / 2.0 - m[1]) <= 1e-6
}

/// Whether `a`, `b` and `c` lie on one line.
fn in_line(s: &Value, a: &str, b: &str, c: &str) -> bool {
    let (a, b, c) = (at(s, a), at(s, b), at(s, c));
    let cross = (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    cross.abs() / (b[0] - a[0]).hypot(b[1] - a[1]) <= 1e-6
}

/// A sketch on XY: the bare free points p1 (-20, 0), p2 (20, 0) and p3
/// (3, 12), no line between them; the free line c6 from p4 (-20, 30) to p5
/// (20, 30) with the free point p7 (5, 30); the free lines c10 from p8
/// (-20, -30) to p9 (4, -30) and c11 from p9 to p12 (20, -30), joined at p9.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [-20, 0]},
                {"id": "p2", "type": "point", "at": [20, 0]},
                {"id": "p3", "type": "point", "at": [3, 12]},
                {"id": "p4", "type": "point", "at": [-20, 30]},
                {"id": "p5", "type": "point", "at": [20, 30]},
                {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
                {"id": "p7", "type": "point", "at": [5, 30]},
                {"id": "p8", "type": "point", "at": [-20, -30]},
                {"id": "p9", "type": "point", "at": [4, -30]},
                {"id": "c10", "type": "line", "start": "p8", "end": "p9"},
                {"id": "c11", "type": "line", "start": "p9", "end": "p12"},
                {"id": "p12", "type": "point", "at": [20, -30]}]}}),
    );
    let s = sketch(&doc);
    assert_eq!(s["solved"], true, "{s}");
    doc
}

#[test]
fn three_bare_points_hold_the_third_at_the_middle_through_drags_and_undo() {
    let mut d = design();
    let dof = sketch(&d)["dof"].as_i64().unwrap();
    let held = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p1", "b": "p2", "axis": "p3"}),
    );
    let s = sketch(&d);
    assert_eq!(s["solved"], true, "{s}");
    assert!(halfway(&s, "p1", "p2", "p3"), "{s}");
    // Two degrees of freedom fewer: the middle follows the two.
    assert_eq!(s["dof"].as_i64().unwrap(), dof - 2, "{s}");
    let row = constraint(&s, &held).unwrap();
    assert_eq!(
        [&row["type"], &row["a"], &row["b"], &row["axis"]],
        [
            &json!("symmetric"),
            &json!("p1"),
            &json!("p2"),
            &json!("p3")
        ],
        "{s}"
    );

    // Any of the three dragged: the third stays halfway.
    drag(&mut d, "p1", [-30.0, 10.0]);
    let s = sketch(&d);
    assert!(halfway(&s, "p1", "p2", "p3"), "{s}");
    drag(&mut d, "p2", [25.0, -8.0]);
    let s = sketch(&d);
    assert!(halfway(&s, "p1", "p2", "p3"), "{s}");
    drag(&mut d, "p3", [0.0, 20.0]);
    let s = sketch(&d);
    assert!(halfway(&s, "p1", "p2", "p3"), "{s}");

    // Undo: the drags, then the constraint in one step.
    for _ in 0..3 {
        command(&mut d, json!({"cmd": "undo"}));
    }
    let s = sketch(&d);
    assert!(halfway(&s, "p1", "p2", "p3"), "{s}");
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert!(constraint(&s, &held).is_none(), "{s}");
    assert_eq!(s["dof"].as_i64().unwrap(), dof, "{s}");
    assert!(!halfway(&s, "p1", "p2", "p3"), "back where it was: {s}");
}

#[test]
fn a_point_already_on_the_line_goes_to_its_middle_and_stays_there() {
    let mut d = design();
    constrain(
        &mut d,
        json!({"type": "coincident", "point": "p7", "entity": "c6"}),
    );
    let s = sketch(&d);
    assert!(in_line(&s, "p4", "p5", "p7"), "{s}");
    assert!(!halfway(&s, "p4", "p5", "p7"), "{s}");
    let held = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p4", "b": "p5", "axis": "p7"}),
    );
    let s = sketch(&d);
    assert_eq!(s["solved"], true, "{s}");
    assert!(constraint(&s, &held).is_some(), "{s}");
    assert!(halfway(&s, "p4", "p5", "p7"), "{s}");
    drag(&mut d, "p5", [30.0, 40.0]);
    let s = sketch(&d);
    assert!(halfway(&s, "p4", "p5", "p7"), "{s}");
    assert!(in_line(&s, "p4", "p5", "p7"), "{s}");
    drag(&mut d, "p7", [0.0, 45.0]);
    let s = sketch(&d);
    assert!(halfway(&s, "p4", "p5", "p7"), "{s}");
}

#[test]
fn two_collinear_lines_joined_at_the_middle_point_keep_it_halfway() {
    let mut d = design();
    constrain(&mut d, json!({"type": "collinear", "a": "c10", "b": "c11"}));
    let s = sketch(&d);
    assert!(in_line(&s, "p8", "p12", "p9"), "{s}");
    assert!(!halfway(&s, "p8", "p12", "p9"), "{s}");
    let held = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p8", "b": "p12", "axis": "p9"}),
    );
    let s = sketch(&d);
    assert_eq!(s["solved"], true, "{s}");
    assert!(constraint(&s, &held).is_some(), "{s}");
    assert!(halfway(&s, "p8", "p12", "p9"), "{s}");
    drag(&mut d, "p12", [30.0, -20.0]);
    let s = sketch(&d);
    assert!(halfway(&s, "p8", "p12", "p9"), "{s}");
    assert!(in_line(&s, "p8", "p12", "p9"), "{s}");
}
