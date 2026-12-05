// SPDX-License-Identifier: MIT
//! Symmetry about a centre point (mitcad#3394, GitHub mitcad/Mitcad#1137),
//! through the JSON api with the mock kernel: `symmetric` with a point as
//! its `axis` keeps two points, or two lines, circles or arcs, a half turn
//! apart about that point (the sketch's origin, a standalone point), with
//! no helper geometry. The pairs stay so when the geometry is dragged, the
//! constraint is undone and redone as one step, a saved design opens with
//! it, and a repeated or contradicting constraint is refused with the
//! sketch left as it was. A line as `axis` mirrors as before.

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

fn drag(doc: &mut Document<MockKernel>, point: &str, to: [f64; 2]) {
    command(
        doc,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": point, "to": to}),
    );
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

/// Whether `b` is a half turn from `a` about `centre`: the centre is their
/// middle.
fn assert_opposite(s: &Value, a: &str, b: &str, centre: [f64; 2]) {
    let (pa, pb) = (at(s, a), at(s, b));
    assert!(
        near([(pa[0] + pb[0]) / 2.0, (pa[1] + pb[1]) / 2.0], centre),
        "{a} at {pa:?} and {b} at {pb:?} are not opposite about {centre:?}: {s}"
    );
}

/// The sketch's origin point, made when it has none.
fn origin(doc: &mut Document<MockKernel>) -> String {
    command(
        doc,
        json!({"cmd": "sketch.axis", "sketch": "F1", "axis": "origin"}),
    )["entity"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A sketch on XY: the line c3 from p1 (10, 5) to p2 (30, 20) and the line
/// c6 from p4 (-11, -4) to p5 (-29, -21), about opposite it; the circles c8
/// about p7 (-40, 10), radius 5, and c10 about p9 (41, -11), radius 4; the
/// arcs c14 about p11 (20, -30) from p12 (30, -30) to p13 (20, -20) and c18
/// about p15 (-21, 29) from p16 (-31, 29) to p17 (-21, 19), about its half
/// turn; the free point p19 (5, 5) and the fixed point p20 (50, 50).
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
            "entities": [
                {"id": "p1", "type": "point", "at": [10, 5]},
                {"id": "p2", "type": "point", "at": [30, 20]},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                {"id": "p4", "type": "point", "at": [-11, -4]},
                {"id": "p5", "type": "point", "at": [-29, -21]},
                {"id": "c6", "type": "line", "start": "p4", "end": "p5"},
                {"id": "p7", "type": "point", "at": [-40, 10]},
                {"id": "c8", "type": "circle", "center": "p7", "radius": 5},
                {"id": "p9", "type": "point", "at": [41, -11]},
                {"id": "c10", "type": "circle", "center": "p9", "radius": 4},
                {"id": "p11", "type": "point", "at": [20, -30]},
                {"id": "p12", "type": "point", "at": [30, -30]},
                {"id": "p13", "type": "point", "at": [20, -20]},
                {"id": "c14", "type": "arc", "center": "p11", "start": "p12", "end": "p13"},
                {"id": "p15", "type": "point", "at": [-21, 29]},
                {"id": "p16", "type": "point", "at": [-31, 29]},
                {"id": "p17", "type": "point", "at": [-21, 19]},
                {"id": "c18", "type": "arc", "center": "p15", "start": "p16", "end": "p17"},
                {"id": "p19", "type": "point", "at": [5, 5]},
                {"id": "p20", "type": "point", "at": [50, 50], "fixed": true}]}}),
    );
    let s = sketch(&doc);
    assert_eq!(s["solved"], true, "{s}");
    doc
}

#[test]
fn lines_circles_and_arcs_about_the_origin_stay_symmetric_after_an_edit() {
    let mut d = design();
    let o = origin(&mut d);
    let dof = sketch(&d)["dof"].as_i64().unwrap();
    for (a, b) in [("c3", "c6"), ("c8", "c10"), ("c14", "c18")] {
        constrain(
            &mut d,
            json!({"type": "symmetric", "a": a, "b": b, "axis": o}),
        );
    }
    let s = sketch(&d);
    // A line's 4, a circle's 3 and an arc's 5 degrees of freedom.
    assert_eq!(s["dof"].as_i64().unwrap(), dof - 12, "{s}");
    assert_eq!(s["redundant"], json!([]), "{s}");
    let pairs = [
        ("p1", "p4"),
        ("p2", "p5"),
        ("p7", "p9"),
        ("p11", "p15"),
        ("p12", "p16"),
        ("p13", "p17"),
    ];
    for (a, b) in pairs {
        assert_opposite(&s, a, b, [0.0, 0.0]);
    }
    let radius = |s: &Value, c: &str| entity(s, c)["radius"].as_f64().unwrap();
    assert!((radius(&s, "c8") - radius(&s, "c10")).abs() < 1e-6, "{s}");
    // Edited: a line's end, a circle and an arc dragged; the pairs follow.
    drag(&mut d, "p2", [35.0, 28.0]);
    drag(&mut d, "p7", [-50.0, 0.0]);
    drag(&mut d, "p13", [24.0, -18.0]);
    let s = sketch(&d);
    assert_eq!(s["solved"], true, "{s}");
    for (a, b) in pairs {
        assert_opposite(&s, a, b, [0.0, 0.0]);
    }
    assert!(near(at(&s, "p5"), [-35.0, -28.0]), "{s}");
    assert!((radius(&s, "c8") - radius(&s, "c10")).abs() < 1e-6, "{s}");
}

#[test]
fn both_end_pairs_of_two_lines_stay_opposite_about_the_origin() {
    let mut d = design();
    let o = origin(&mut d);
    let dof = sketch(&d)["dof"].as_i64().unwrap();
    // The reported case: each end of one line opposite an end of the
    // other, without construction lines.
    let first = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p1", "b": "p4", "axis": o}),
    );
    let second = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p2", "b": "p5", "axis": o}),
    );
    let s = sketch(&d);
    assert_eq!(s["dof"].as_i64().unwrap(), dof - 4, "{s}");
    let row = constraint(&s, &first).unwrap();
    assert_eq!(
        [&row["type"], &row["a"], &row["b"], &row["axis"]],
        [&json!("symmetric"), &json!("p1"), &json!("p4"), &json!(o)],
        "{s}"
    );
    for (a, b) in [("p1", "p4"), ("p2", "p5")] {
        assert_opposite(&s, a, b, [0.0, 0.0]);
    }
    // Both ends dragged: the other line follows, as long and opposite.
    drag(&mut d, "p1", [2.0, 12.0]);
    drag(&mut d, "p5", [-40.0, 3.0]);
    let s = sketch(&d);
    for (a, b) in [("p1", "p4"), ("p2", "p5")] {
        assert_opposite(&s, a, b, [0.0, 0.0]);
    }
    assert!(near(at(&s, "p4"), [-2.0, -12.0]), "{s}");
    assert!(near(at(&s, "p2"), [40.0, -3.0]), "{s}");
    assert!(constraint(&s, &second).is_some());

    // Repeated: the lines' Symmetry about the origin, or a pair's again,
    // follows from the two; refused, nothing changed.
    let before = sketch(&d);
    for again in [
        json!({"type": "symmetric", "a": "c3", "b": "c6", "axis": o}),
        json!({"type": "symmetric", "a": "p4", "b": "p1", "axis": o}),
    ] {
        let error = rejected(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": again}),
        );
        assert!(
            error.contains("would over-constrain the sketch"),
            "{again}: {error}"
        );
        assert_eq!(sketch(&d)["constraints"], before["constraints"]);
    }
    // Contradicting: the same pair about the fixed point p20 as well would
    // need p20 at the origin.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "symmetric", "a": "p1", "b": "p4", "axis": "p20"}}),
    );
    assert!(error.contains("can't hold"), "{error}");
    let s = sketch(&d);
    assert_eq!(s["constraints"], before["constraints"], "{s}");
    assert_eq!(s["solved"], true, "{s}");
}

#[test]
fn a_movable_centre_carries_the_pair_undoes_and_survives_reopening() {
    let mut d = design();
    let dof = sketch(&d)["dof"].as_i64().unwrap();
    let k = constrain(
        &mut d,
        json!({"type": "symmetric", "a": "c3", "b": "c6", "axis": "p19"}),
    );
    let s = sketch(&d);
    assert_eq!(s["dof"].as_i64().unwrap(), dof - 4, "{s}");
    let centre = at(&s, "p19");
    for (a, b) in [("p1", "p4"), ("p2", "p5")] {
        assert_opposite(&s, a, b, centre);
    }
    assert_eq!(constraint(&s, &k).unwrap()["axis"], "p19", "{s}");
    let added = (at(&s, "p4"), at(&s, "p5"));

    // The centre dragged: the pair keeps it at their middle.
    drag(&mut d, "p19", [-6.0, 14.0]);
    let s = sketch(&d);
    assert!(near(at(&s, "p19"), [-6.0, 14.0]), "{s}");
    for (a, b) in [("p1", "p4"), ("p2", "p5")] {
        assert_opposite(&s, a, b, [-6.0, 14.0]);
    }
    let dragged: Vec<[f64; 2]> = ["p1", "p2", "p4", "p5", "p19"]
        .iter()
        .map(|p| at(&s, p))
        .collect();

    // Saved and opened again: the same constraint, the same places, and it
    // still holds when dragged.
    let mut loaded = Document::from_json(&d.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    let s = sketch(&loaded);
    assert_eq!(constraint(&s, &k).unwrap()["axis"], "p19", "{s}");
    for (p, was) in ["p1", "p2", "p4", "p5", "p19"].iter().zip(&dragged) {
        assert!(near(at(&s, p), *was), "{p}: {s}");
    }
    drag(&mut loaded, "p19", [3.0, -7.0]);
    let s = sketch(&loaded);
    for (a, b) in [("p1", "p4"), ("p2", "p5")] {
        assert_opposite(&s, a, b, [3.0, -7.0]);
    }

    // Undo: the drag, then the constraint, one step each; redo brings the
    // constraint back.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert!(
        near(at(&s, "p4"), added.0) && near(at(&s, "p5"), added.1),
        "{s}"
    );
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert!(constraint(&s, &k).is_none(), "{s}");
    assert_eq!(s["dof"].as_i64().unwrap(), dof, "{s}");
    assert!(near(at(&s, "p4"), [-11.0, -4.0]), "{s}");
    command(&mut d, json!({"cmd": "redo"}));
    let s = sketch(&d);
    assert!(constraint(&s, &k).is_some(), "{s}");
    for (a, b) in [("p1", "p4"), ("p2", "p5")] {
        assert_opposite(&s, a, b, at(&s, "p19"));
    }
}

#[test]
fn a_centre_is_a_point_and_a_line_still_mirrors() {
    let mut d = design();
    // Not about a circle, nor about one of the two points themselves.
    for refused in [
        json!({"type": "symmetric", "a": "p1", "b": "p4", "axis": "c8"}),
        json!({"type": "symmetric", "a": "p1", "b": "p4", "axis": "p4"}),
        json!({"type": "symmetric", "a": "c3", "b": "c8", "axis": "p19"}),
    ] {
        rejected(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": refused}),
        );
    }
    // A line as before: mirrored about the sketch's y axis.
    let y = command(
        &mut d,
        json!({"cmd": "sketch.axis", "sketch": "F1", "axis": "y"}),
    )["entity"]
        .as_str()
        .unwrap()
        .to_owned();
    constrain(
        &mut d,
        json!({"type": "symmetric", "a": "p1", "b": "p19", "axis": y}),
    );
    let s = sketch(&d);
    let (a, b) = (at(&s, "p1"), at(&s, "p19"));
    assert!(
        (a[0] + b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6,
        "{s}"
    );
}
