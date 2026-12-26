// SPDX-License-Identifier: MIT
//! A Fit Point Spline handle's tip as a point and handles with other
//! geometry (mitcad#6707, GitHub mitcad/Mitcad#1931) through the command
//! interface: each relation solves, undoes and redoes, and stays in a saved
//! and reopened design; a spline constrained only through its fit points
//! and these relations has no freedom left; the geometry a handle is
//! related to stays where it is; a held tip refuses a drag and wrong picks
//! are refused in words.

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

fn xy(v: &Value) -> [f64; 2] {
    [0, 1].map(|k| v[k].as_f64().unwrap_or_else(|| panic!("no place: {v}")))
}

/// Where the handle after the fit point `point` of c5 starts and ends.
fn handle(s: &Value, point: &str) -> ([f64; 2], [f64; 2]) {
    let handles = entity(s, "c5")["handles"].as_array().unwrap();
    let h = handles.iter().find(|h| h["point"] == point).unwrap();
    (xy(&h["at"]), xy(&h["after"]))
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn length(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

/// A sketch with the fit point spline c5 through p1 (0, 0), p2 (10, 10), p3
/// (20, 0) and p4 (30, 10), and what its handles are related to: the point
/// p6 (2, 5), the line c9 from p7 (0, -20) to p8 (3, -16), the line c12
/// from p10 (-5, 13) to p11 (40, 13), the line c15 from p13 (-8, -6) to p14
/// (-4, -3), whose extension passes p1, and the circle c17 of radius 6
/// about p16 (20, 14). All of it is fixed.
fn design() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    let point =
        |id: &str, at: [f64; 2]| json!({"id": id, "type": "point", "at": at, "fixed": true});
    let line = |id: &str, a: &str, b: &str| json!({"id": id, "type": "line", "start": a, "end": b});
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            point("p1", [0.0, 0.0]),
            point("p2", [10.0, 10.0]),
            point("p3", [20.0, 0.0]),
            point("p4", [30.0, 10.0]),
            {"id": "c5", "type": "fitted_spline", "points": ["p1", "p2", "p3", "p4"]},
            point("p6", [2.0, 5.0]),
            point("p7", [0.0, -20.0]),
            point("p8", [3.0, -16.0]),
            line("c9", "p7", "p8"),
            point("p10", [-5.0, 13.0]),
            point("p11", [40.0, 13.0]),
            line("c12", "p10", "p11"),
            point("p13", [-8.0, -6.0]),
            point("p14", [-4.0, -3.0]),
            line("c15", "p13", "p14"),
            point("p16", [20.0, 14.0]),
            {"id": "c17", "type": "circle", "center": "p16", "radius": 6.0, "fixed": true},
        ]}}),
    );
    assert_eq!(sketch(&d)["dof"], 0, "all of it is held");
    d
}

fn constrain(d: &mut Document<MockKernel>, kind: Value) {
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": kind}),
    );
}

fn dimension(d: &mut Document<MockKernel>, kind: Value, value: f64) {
    command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "dimension": kind, "value": value}),
    );
}

/// Whether what `check` asserts of the sketch holds now, after undo and
/// redo of the last step, and in the design saved and opened again. The
/// sketch has `dof` freedoms, nothing redundant and nothing in conflict.
fn kept(d: &mut Document<MockKernel>, dof: u64, check: impl Fn(&Value)) {
    let whole = |s: &Value| {
        assert_eq!(s["dof"], dof, "{s}");
        assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
        check(s);
    };
    let now = sketch(d);
    whole(&now);
    command(d, json!({"cmd": "undo"}));
    let undone = sketch(d);
    assert!(
        undone["constraints"] != now["constraints"] || undone["dimensions"] != now["dimensions"],
        "{undone}"
    );
    command(d, json!({"cmd": "redo"}));
    whole(&sketch(d));
    let file = d.to_json();
    let mut opened = Document::from_json(&file, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), file, "saving again");
    whole(&sketch(&opened));
}

#[test]
fn a_tip_on_a_point_and_on_a_curve_is_kept_through_undo_redo_and_reopening() {
    let mut d = design();
    constrain(
        &mut d,
        json!({"type": "coincident", "point": "c5:p1:after", "entity": "p6"}),
    );
    kept(&mut d, 0, |s| {
        assert!(
            length(sub(handle(s, "p1").1, [2.0, 5.0])) <= TOL,
            "on it: {s}"
        );
    });
    // On the line, then where the line meets the circle.
    constrain(
        &mut d,
        json!({"type": "coincident", "point": "c5:p2:after", "entity": "c12"}),
    );
    kept(&mut d, 1, |s| {
        assert!((handle(s, "p2").1[1] - 13.0).abs() <= TOL, "{s}");
    });
    constrain(
        &mut d,
        json!({"type": "coincident", "point": "c5:p2:after", "entity": "c17"}),
    );
    kept(&mut d, 0, |s| {
        let tip = handle(s, "p2").1;
        assert!((tip[1] - 13.0).abs() <= TOL, "{s}");
        assert!(
            (length(sub(tip, [20.0, 14.0])) - 6.0).abs() <= TOL,
            "on the circle: {s}"
        );
    });

    // The held tip does not move, and the message says why.
    let before = sketch(&d);
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch.set_spline_tangent", "sketch": "F1", "curve": "c5",
               "point": "p1", "side": "after", "to": [6.0, 1.0]}),
    );
    assert!(e.contains("tip is held on a point"), "{e}");
    assert_eq!(sketch(&d), before);
}

#[test]
fn a_tip_is_aligned_and_measured_like_a_point() {
    let mut d = design();
    constrain(
        &mut d,
        json!({"type": "horizontal_points", "a": "p6", "b": "c5:p1:after"}),
    );
    kept(&mut d, 1, |s| {
        assert!((handle(s, "p1").1[1] - 5.0).abs() <= TOL, "{s}");
    });
    dimension(
        &mut d,
        json!({"type": "distance", "a": "p6", "b": "c5:p1:after"}),
        3.0,
    );
    kept(&mut d, 0, |s| {
        assert!(
            (length(sub(handle(s, "p1").1, [2.0, 5.0])) - 3.0).abs() <= TOL,
            "{s}"
        );
    });
    constrain(
        &mut d,
        json!({"type": "vertical_points", "a": "c5:p3:after", "b": "p11"}),
    );
    kept(&mut d, 1, |s| {
        assert!((handle(s, "p3").1[0] - 40.0).abs() <= TOL, "{s}");
    });
    dimension(
        &mut d,
        json!({"type": "point_line_distance", "point": "c5:p3:after", "line": "c12"}),
        9.0,
    );
    kept(&mut d, 0, |s| {
        let tip = handle(s, "p3").1;
        assert!((tip[0] - 40.0).abs() <= TOL, "{s}");
        assert!((13.0 - tip[1] - 9.0).abs() <= TOL, "{s}");
    });
}

#[test]
fn a_handle_is_related_to_lines_and_a_circle() {
    let mut d = design();
    constrain(
        &mut d,
        json!({"type": "handle_equal", "a": "c5:p1:after", "b": "c9"}),
    );
    kept(&mut d, 1, |s| {
        let (at, tip) = handle(s, "p1");
        assert!((length(sub(tip, at)) - 5.0).abs() <= TOL, "{s}");
    });
    constrain(
        &mut d,
        json!({"type": "handle_collinear", "handle": "c5:p1:after", "to": "c15"}),
    );
    kept(&mut d, 0, |s| {
        let (at, tip) = handle(s, "p1");
        assert!(
            cross(sub(tip, at), [4.0, 3.0]).abs() <= 10.0 * TOL,
            "along the line: {s}"
        );
        assert!((length(sub(tip, at)) - 5.0).abs() <= TOL, "{s}");
    });
    constrain(
        &mut d,
        json!({"type": "handle_tangent", "handle": "c5:p3:after", "curve": "c17"}),
    );
    kept(&mut d, 1, |s| {
        let (at, tip) = handle(s, "p3");
        let v = sub(tip, at);
        let off = cross(v, sub([20.0, 14.0], at)).abs() / length(v);
        assert!((off - 6.0).abs() <= TOL, "touches the circle: {s}");
    });
}

#[test]
fn a_first_handle_relation_implied_in_part_is_taken() {
    // The line passes the fixed fit point already: only the handle's
    // direction is new, one of the two freedoms its tangent has.
    let mut d = design();
    constrain(
        &mut d,
        json!({"type": "handle_collinear", "handle": "c5:p1:after", "to": "c15"}),
    );
    kept(&mut d, 1, |s| {
        let (at, tip) = handle(s, "p1");
        assert!(
            cross(sub(tip, at), [4.0, 3.0]).abs() <= 10.0 * TOL,
            "along the line: {s}"
        );
    });
    // Said again by Parallel it takes nothing: refused.
    rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint":
               {"type": "handle_parallel", "handle": "c5:p1:after", "to": "c15"}}),
    );
}

#[test]
fn what_a_tip_or_a_handle_cannot_be_held_to_is_refused_in_words() {
    let mut d = design();
    let before = sketch(&d);
    let mut refused = |kind: Value| {
        rejected(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": kind}),
        )
    };
    for (kind, words) in [
        (
            json!({"type": "coincident", "point": "c5:p2:after", "entity": "p2"}),
            "own fit point",
        ),
        (
            json!({"type": "coincident", "point": "c5:p2:after", "entity": "c5"}),
            "own spline",
        ),
        (
            json!({"type": "coincident", "point": "c5:p2:after", "entity": "c5:p2:before"}),
            "share one tangent",
        ),
        (
            json!({"type": "coincident", "point": "c5:p1:before", "entity": "p6"}),
            "no handle before its start",
        ),
        (
            json!({"type": "handle_tangent", "handle": "c5:p2:after", "curve": "c9"}),
            "is not a circle or an arc",
        ),
        (
            json!({"type": "handle_collinear", "handle": "c5:p2:after", "to": "c17"}),
            "is not a line",
        ),
    ] {
        let e = refused(kind);
        assert!(e.contains(words), "{e}");
    }
    assert_eq!(sketch(&d), before, "nothing was added");
}
