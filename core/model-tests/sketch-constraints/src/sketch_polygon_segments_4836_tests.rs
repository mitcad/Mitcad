// SPDX-License-Identifier: MIT
//! Driving angles of 0 and 180 degrees on control polygon segments
//! (mitcad#4836, the edge cases mitcad#4706 left unchecked), through the
//! command interface: a cubic of four control points, its ends fixed,
//! whose first segment runs along a fixed line. An angle of 0 to that line
//! and one of 180 to a line drawn the other way hold the segment where it
//! is, one degree of freedom fewer, with no conflict and nothing
//! redundant; a changed value turns the segment and the value set back
//! straightens it again; 180 to the line it runs along turns it round. Two
//! consecutive segments in line take an angle of 0 between them.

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

fn dof(s: &Value) -> i64 {
    s["dof"].as_i64().unwrap_or_else(|| panic!("no dof in {s}"))
}

/// Solved, with no conflict and nothing redundant.
fn clean(s: &Value) {
    assert_eq!(s["solved"], true, "{s}");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
    assert!(s["redundant"].as_array().unwrap().is_empty(), "{s}");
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

fn line(d: &mut Document<MockKernel>, start: [f64; 2], end: [f64; 2]) -> String {
    curve_made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    ))
}

/// A sketch with a cubic of four control points `points`, its ends fixed,
/// and the fixed lines between the pairs in `lines`. Returns the document,
/// the spline, its control points and the lines.
fn spline(
    points: [[f64; 2]; 4],
    lines: &[([f64; 2], [f64; 2])],
) -> (Document<MockKernel>, String, Vec<String>, Vec<String>) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let curve = curve_made(&command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "degree": 3, "points": points}),
    ));
    let control: Vec<String> = entity(&sketch(&d), &curve)["control"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(control.len(), 4);
    let made: Vec<String> = lines
        .iter()
        .map(|(start, end)| line(&mut d, *start, *end))
        .collect();
    let mut fixed = vec![control[0].clone(), control[3].clone()];
    fixed.extend(made.iter().cloned());
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": fixed}),
    );
    (d, curve, control, made)
}

fn seg(curve: &str, a: &str, b: &str) -> String {
    format!("{curve}:{a}-{b}")
}

fn angle(d: &mut Document<MockKernel>, segment: &str, to: &str, value: &str) -> String {
    command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "segment_angle", "segment": segment, "to": to},
               "value": value}),
    )["dimensions"][0]
        .as_str()
        .unwrap()
        .to_owned()
}

fn set(d: &mut Document<MockKernel>, dimension: &str, value: &str) {
    command(
        d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension,
               "value": value}),
    );
}

/// The first segment, from (0, 0) to (10, 10), runs along the line from
/// (0, -20) to (10, -10) and against the line from (10, -30) to (0, -40).
fn along_and_against() -> (Document<MockKernel>, String, Vec<String>, Vec<String>) {
    spline(
        [[0.0, 0.0], [10.0, 10.0], [20.0, 10.0], [30.0, 0.0]],
        &[([0.0, -20.0], [10.0, -10.0]), ([10.0, -30.0], [0.0, -40.0])],
    )
}

#[test]
fn an_angle_of_0_to_a_line_the_segment_runs_along_holds_it() {
    let (mut d, c, p, lines) = along_and_against();
    let before = dof(&sketch(&d));
    let first = seg(&c, &p[0], &p[1]);
    let zero = angle(&mut d, &first, &lines[0], "0 deg");
    let s = sketch(&d);
    clean(&s);
    assert_eq!(dof(&s), before - 1, "{s}");
    assert!(measured(&s, &zero).abs() <= 1e-9, "{s}");
    let q = at(&s, &p[1]);
    assert!(
        (q[0] - 10.0).abs() <= TOL && (q[1] - 10.0).abs() <= TOL,
        "the segment stays where it is: {q:?}"
    );

    // Another value turns the segment; 0 again lays it along the line.
    set(&mut d, &zero, "30 deg");
    let s = sketch(&d);
    clean(&s);
    assert!(
        (measured(&s, &zero) - 30f64.to_radians()).abs() <= 1e-9,
        "{s}"
    );
    set(&mut d, &zero, "0 deg");
    let s = sketch(&d);
    clean(&s);
    assert!(measured(&s, &zero).abs() <= 1e-9, "{s}");
    let q = at(&s, &p[1]);
    assert!(
        (q[0] - q[1]).abs() <= TOL && q[0] > 0.0,
        "along the line again, the same way: {q:?}"
    );
}

#[test]
fn an_angle_of_180_to_a_line_the_segment_runs_against_holds_it() {
    let (mut d, c, p, lines) = along_and_against();
    let before = dof(&sketch(&d));
    let first = seg(&c, &p[0], &p[1]);
    let straight = angle(&mut d, &first, &lines[1], "180 deg");
    let s = sketch(&d);
    clean(&s);
    assert_eq!(dof(&s), before - 1, "{s}");
    assert!(
        (measured(&s, &straight) - std::f64::consts::PI).abs() <= 1e-9,
        "{s}"
    );
    let q = at(&s, &p[1]);
    assert!(
        (q[0] - 10.0).abs() <= TOL && (q[1] - 10.0).abs() <= TOL,
        "the segment stays where it is: {q:?}"
    );
    // Undo and redo keep it.
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(dof(&sketch(&d)), before);
    command(&mut d, json!({"cmd": "redo"}));
    let s = sketch(&d);
    clean(&s);
    assert!(
        (measured(&s, &straight) - std::f64::consts::PI).abs() <= 1e-9,
        "{s}"
    );
}

#[test]
fn an_angle_of_180_to_the_line_the_segment_runs_along_turns_it_round() {
    let (mut d, c, p, lines) = along_and_against();
    let first = seg(&c, &p[0], &p[1]);
    let round = angle(&mut d, &first, &lines[0], "180 deg");
    let s = sketch(&d);
    clean(&s);
    assert!(
        (measured(&s, &round) - std::f64::consts::PI).abs() <= 1e-9,
        "{s}"
    );
    let q = at(&s, &p[1]);
    assert!(
        (q[0] - q[1]).abs() <= TOL && q[0] < 0.0,
        "from the fixed end down along the line, the other way: {q:?}"
    );
}

#[test]
fn two_segments_in_line_take_an_angle_of_0() {
    // The first two segments in line along X.
    let (mut d, c, p, _) = spline([[0.0, 0.0], [10.0, 0.0], [20.0, 0.0], [30.0, 10.0]], &[]);
    let before = dof(&sketch(&d));
    let first = seg(&c, &p[0], &p[1]);
    let middle = seg(&c, &p[1], &p[2]);
    let zero = angle(&mut d, &first, &middle, "0 deg");
    let s = sketch(&d);
    clean(&s);
    assert_eq!(dof(&s), before - 1, "{s}");
    assert!(measured(&s, &zero).abs() <= 1e-9, "{s}");
    for (point, x) in [(&p[1], 10.0), (&p[2], 20.0)] {
        let q = at(&s, point);
        assert!(
            (q[0] - x).abs() <= TOL && q[1].abs() <= TOL,
            "{point} stays: {q:?}"
        );
    }
}
