// SPDX-License-Identifier: MIT
//! Tangent arcs from partway along a curve (mitcad#6025, cloud report
//! #2324): `sketch.arc` with `"mode": "tangent"` took only a point that ends
//! a curve. With `curve` it now starts anywhere along a line, an arc, a
//! circle or an ellipse: a position there becomes a new point held on the
//! curve by a coincident, the arc is tangent to the curve at that point and
//! leaves along it toward its end, and the curve is not split. Dragging the
//! arc's end or the curve keeps the start on the curve and the arc tangent
//! there.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// Positions are solved to the solver's tolerance.
const TOL: f64 = 1e-6;

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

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
    let v = &entity(s, id)["at"];
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn point_of(s: &Value, e: &Value, key: &str) -> [f64; 2] {
    at(s, e[key].as_str().unwrap())
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= TOL && (a[1] - b[1]).abs() <= TOL
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn cross(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn len(a: [f64; 2]) -> f64 {
    dot(a, a).sqrt()
}

/// A drag to a place 2.9 mm or more away took the point `id` along.
fn assert_dragged(before: &Value, after: &Value, id: &str) {
    let by = len(sub(at(after, id), at(before, id)));
    assert!(by > 1.0, "{id} moved by {by}: {after}");
}

fn made(answer: &Value) -> String {
    answer["made"][0]
        .as_str()
        .unwrap_or_else(|| panic!("nothing made: {answer}"))
        .to_owned()
}

/// The point the arc `arc` starts at on its curve: `inputs.from`.
fn start_of(answer: &Value) -> String {
    answer["inputs"]["from"]
        .as_str()
        .unwrap_or_else(|| panic!("no inputs.from: {answer}"))
        .to_owned()
}

/// The arc's other end.
fn other_end(s: &Value, arc: &str, start: &str) -> String {
    let e = entity(s, arc);
    let (a, b) = (e["start"].as_str().unwrap(), e["end"].as_str().unwrap());
    assert!(
        a == start || b == start,
        "{arc} does not end at {start}: {e}"
    );
    let other = if a == start { b } else { a };
    other.to_owned()
}

/// The unit direction the arc runs into itself from its end `from`.
fn into_arc(s: &Value, arc: &str, from: &str) -> [f64; 2] {
    let e = entity(s, arc);
    let c = point_of(s, &e, "center");
    let p = at(s, from);
    let r = len(sub(p, c));
    let t = [-(p[1] - c[1]) / r, (p[0] - c[0]) / r];
    if e["start"] == from {
        t
    } else {
        [-t[0], -t[1]]
    }
}

fn constraints<'a>(s: &'a Value, kind: &'a str) -> impl Iterator<Item = &'a Value> + 'a {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(move |c| c["type"] == kind)
}

/// The start is held on the curve once and the arc is tangent to the curve
/// at the start.
fn assert_held(s: &Value, arc: &str, start: &str, curve: &str) {
    let on = constraints(s, "coincident")
        .filter(|c| c["point"] == start && c["entity"] == curve)
        .count();
    assert_eq!(on, 1, "{start} on {curve}: {}", s["constraints"]);
    let tangent = constraints(s, "tangent")
        .filter(|c| {
            ((c["a"] == arc && c["b"] == curve) || (c["a"] == curve && c["b"] == arc))
                && c["at"] == start
        })
        .count();
    assert_eq!(
        tangent, 1,
        "{arc} tangent to {curve} at {start}: {}",
        s["constraints"]
    );
}

/// The sketch's lines, not its axes.
fn lines(s: &Value) -> Vec<String> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line" && e["axis"].is_null())
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

/// The arc's centre: on the normal of the line `line` at `start`, which
/// lies on the line.
fn assert_tangent_to_line(s: &Value, arc: &str, start: &str, line: &str) {
    let l = entity(s, line);
    let (a, b) = (point_of(s, &l, "start"), point_of(s, &l, "end"));
    let p = at(s, start);
    let d = sub(b, a);
    assert!(
        (cross(d, sub(p, a)) / len(d)).abs() <= TOL,
        "{start} off {line}: {s}"
    );
    let c = point_of(s, &entity(s, arc), "center");
    assert!(
        (dot(d, sub(c, p)) / len(d)).abs() <= TOL,
        "{arc} not tangent to {line} at {start}: {s}"
    );
}

/// The start on the circle of centre `center` and radius `radius`, and
/// the arc's centre on the line through `center` and the start (the two
/// circles touch there).
fn assert_tangent_to_round(s: &Value, arc: &str, start: &str, center: [f64; 2], radius: f64) {
    let p = at(s, start);
    assert!(
        (len(sub(p, center)) - radius).abs() <= TOL,
        "{start} off the circle: {s}"
    );
    let c = point_of(s, &entity(s, arc), "center");
    let (u, v) = (sub(p, center), sub(c, p));
    assert!(
        (cross(u, v) / (len(u) * len(v))).abs() <= TOL,
        "{arc} not tangent at {start}: {s}"
    );
}

#[test]
fn a_tangent_arc_from_the_middle_of_a_line_stays_on_it_and_tangent() {
    let mut d = with_sketch();
    let line = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    ));
    let before = entity(&sketch(&d), &line);
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [8, 0],
               "curve": line, "end": [14, 4]}),
    );
    let arc = made(&answer);
    let start = start_of(&answer);
    let s = sketch(&d);
    assert!(near(at(&s, &start), [8.0, 0.0]), "{s}");
    // Along +x toward the end: centre (8, 6.5).
    assert!(near(into_arc(&s, &arc, &start), [1.0, 0.0]), "{s}");
    assert!(
        near(point_of(&s, &entity(&s, &arc), "center"), [8.0, 6.5]),
        "{s}"
    );
    assert_held(&s, &arc, &start, &line);
    // The line is not split: one line, its ends as before.
    assert_eq!(lines(&s), vec![line.clone()], "{s}");
    let after = entity(&s, &line);
    assert_eq!(
        (&after["start"], &after["end"]),
        (&before["start"], &before["end"]),
        "{s}"
    );
    assert!(near(point_of(&s, &after, "end"), [20.0, 0.0]), "{s}");

    // The arc's end dragged, then the line turned by its end: the start
    // stays on the line and the arc tangent there.
    let end = other_end(&s, &arc, &start);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [17, 7]}),
    );
    let dragged = sketch(&d);
    assert_dragged(&s, &dragged, &end);
    assert_tangent_to_line(&dragged, &arc, &start, &line);
    let far = entity(&dragged, &line)["end"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": far, "to": [20, 6]}),
    );
    let s = sketch(&d);
    assert_dragged(&dragged, &s, &far);
    assert_tangent_to_line(&s, &arc, &start, &line);
    assert_eq!(lines(&s), vec![line.clone()], "{s}");

    // One undo step takes back the arc and its start.
    let mut d = with_sketch();
    let line = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    ));
    let plain = sketch(&d);
    command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [8, 0],
               "curve": line, "end": [2, -4]}),
    );
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(s["entities"], plain["entities"], "{s}");
    assert_eq!(s["constraints"], plain["constraints"], "{s}");
}

#[test]
fn the_arc_leaves_along_the_line_toward_its_end() {
    // Ended behind (-x) and below: the shorter arc, leaving along -x.
    let mut d = with_sketch();
    let line = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    ));
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [8, 0],
               "curve": line, "end": [2, -4]}),
    );
    let (arc, start) = (made(&answer), start_of(&answer));
    let s = sketch(&d);
    assert!(near(into_arc(&s, &arc, &start), [-1.0, 0.0]), "{s}");
    assert!(
        near(point_of(&s, &entity(&s, &arc), "center"), [8.0, -6.5]),
        "{s}"
    );
    assert_held(&s, &arc, &start, &line);

    // A second arc from the same point, held on the line already: the
    // point is used, no second coincident, tangent to the line there.
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": start,
               "curve": line, "end": [14, 4]}),
    );
    let second = made(&answer);
    let s = sketch(&d);
    assert!(near(into_arc(&s, &second, &start), [1.0, 0.0]), "{s}");
    assert_held(&s, &second, &start, &line);
    assert_tangent_to_line(&s, &second, &start, &line);
}

#[test]
fn a_tangent_arc_from_the_middle_of_an_arc_stays_on_it_and_tangent() {
    // The upper half circle of radius 10 about the origin.
    let mut d = with_sketch();
    let round = made(&command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": [10, 0], "through": [0, 10], "end": [-10, 0]}),
    ));
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [0, 10],
               "curve": round, "end": [6, 14]}),
    );
    let (arc, start) = (made(&answer), start_of(&answer));
    let s = sketch(&d);
    // At its top the arc runs toward -x; the end is to the right: +x,
    // centre (0, 16.5), touching from outside.
    assert!(near(into_arc(&s, &arc, &start), [1.0, 0.0]), "{s}");
    assert!(
        near(point_of(&s, &entity(&s, &arc), "center"), [0.0, 16.5]),
        "{s}"
    );
    assert_held(&s, &arc, &start, &round);
    let arcs = |s: &Value| {
        s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "arc")
            .count()
    };
    assert_eq!(arcs(&s), 2, "{s}");

    // The arc's end dragged, then the half circle's end: still on it and
    // tangent, the half circle still one curve.
    let end = other_end(&s, &arc, &start);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [9, 16]}),
    );
    let dragged = sketch(&d);
    assert_dragged(&s, &dragged, &end);
    let r = entity(&dragged, &round);
    let (c, p) = (
        point_of(&dragged, &r, "center"),
        point_of(&dragged, &r, "start"),
    );
    assert_tangent_to_round(&dragged, &arc, &start, c, len(sub(p, c)));
    let far = r["start"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": far, "to": [13, -2]}),
    );
    let s = sketch(&d);
    assert_dragged(&dragged, &s, &far);
    let r = entity(&s, &round);
    let (c, p) = (point_of(&s, &r, "center"), point_of(&s, &r, "start"));
    assert_tangent_to_round(&s, &arc, &start, c, len(sub(p, c)));
    assert_eq!(arcs(&s), 2, "{s}");
}

#[test]
fn a_tangent_arc_from_a_circle_stays_on_it_and_tangent() {
    let mut d = with_sketch();
    let circle = made(&command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center", "center": [0, 0],
               "radius": 10}),
    ));
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [10, 0],
               "curve": circle, "end": [12, -6]}),
    );
    let (arc, start) = (made(&answer), start_of(&answer));
    let s = sketch(&d);
    // At (10, 0) the circle runs toward +y; the end is below: -y, centre
    // (20, 0).
    assert!(near(into_arc(&s, &arc, &start), [0.0, -1.0]), "{s}");
    assert!(
        near(point_of(&s, &entity(&s, &arc), "center"), [20.0, 0.0]),
        "{s}"
    );
    assert_held(&s, &arc, &start, &circle);

    // The arc's end dragged, then the circle's centre: still on it and
    // tangent; the circle is still one whole circle.
    let end = other_end(&s, &arc, &start);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [14, -9]}),
    );
    let check = |s: &Value| {
        let c = entity(s, &circle);
        assert_eq!(c["type"], "circle", "{s}");
        let radius = c["radius"].as_f64().unwrap();
        assert_tangent_to_round(s, &arc, &start, point_of(s, &c, "center"), radius);
    };
    let dragged = sketch(&d);
    assert_dragged(&s, &dragged, &end);
    check(&dragged);
    let center = entity(&dragged, &circle)["center"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": center, "to": [-2, 3]}),
    );
    let s = sketch(&d);
    assert_dragged(&dragged, &s, &center);
    check(&s);
}

#[test]
fn a_tangent_arc_from_an_ellipse_stays_on_it_and_tangent() {
    let mut d = with_sketch();
    let ellipse = made(&command(
        &mut d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0], "major": [20, 0],
               "minor_radius": 10}),
    ));
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [0, 10],
               "curve": ellipse, "end": [8, 16]}),
    );
    let (arc, start) = (made(&answer), start_of(&answer));
    let s = sketch(&d);
    assert!(near(at(&s, &start), [0.0, 10.0]), "{s}");
    assert!(near(into_arc(&s, &arc, &start), [1.0, 0.0]), "{s}");
    assert_held(&s, &arc, &start, &ellipse);

    // The arc's end dragged: still on the ellipse, its centre on the
    // ellipse's normal at the start.
    let end = other_end(&s, &arc, &start);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [12, 18]}),
    );
    let before = s;
    let s = sketch(&d);
    assert_dragged(&before, &s, &end);
    let e = entity(&s, &ellipse);
    assert_eq!(e["type"], "ellipse", "{s}");
    let (c, m) = (point_of(&s, &e, "center"), point_of(&s, &e, "major"));
    let a = len(sub(m, c));
    let b = e["minor_radius"].as_f64().unwrap();
    let u = [(m[0] - c[0]) / a, (m[1] - c[1]) / a];
    let v = [-u[1], u[0]];
    let q = sub(at(&s, &start), c);
    let (x, y) = (dot(q, u), dot(q, v));
    assert!(
        ((x / a).powi(2) + (y / b).powi(2) - 1.0).abs() <= 1e-6,
        "{start} off the ellipse: {s}"
    );
    // The ellipse's normal there, in the sketch.
    let n = [
        u[0] * x / (a * a) + v[0] * y / (b * b),
        u[1] * x / (a * a) + v[1] * y / (b * b),
    ];
    let radius = sub(point_of(&s, &entity(&s, &arc), "center"), at(&s, &start));
    assert!(
        (cross(n, radius) / (len(n) * len(radius))).abs() <= 1e-6,
        "{arc} not tangent to the ellipse at {start}: {s}"
    );
}

#[test]
fn a_position_at_a_line_end_continues_the_line() {
    // At the end the arc continues the line from its end point, as a
    // `from` point id would: no new point, no coincident.
    let mut d = with_sketch();
    let line = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    ));
    let end_point = entity(&sketch(&d), &line)["end"]
        .as_str()
        .unwrap()
        .to_owned();
    let answer = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [20, 0],
               "curve": line, "end": [25, 5]}),
    );
    let arc = made(&answer);
    let s = sketch(&d);
    let e = entity(&s, &arc);
    assert!(e["start"] == end_point || e["end"] == end_point, "{e}");
    assert_eq!(
        constraints(&s, "coincident")
            .filter(|c| c["entity"] == line)
            .count(),
        0,
        "{s}"
    );
    assert!(near(into_arc(&s, &arc, &end_point), [1.0, 0.0]), "{s}");
}

#[test]
fn what_a_tangent_arc_cannot_start_from_is_refused_in_words() {
    let mut d = with_sketch();
    let line = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
    ));
    // A position without the curve.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [8, 0],
               "end": [14, 4]}),
    );
    assert!(error.contains("needs the curve"), "{error}");
    // A position off the curve.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [8, 1],
               "curve": line, "end": [14, 4]}),
    );
    assert!(error.contains("not on the curve"), "{error}");
    // Partway along a spline.
    let spline = made(&command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": [[0, 20], [20, 40], [40, 20]]}),
    ));
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [20, 40],
               "curve": spline, "end": [30, 50]}),
    );
    assert!(error.contains("one of the curve's ends"), "{error}");
    // A construction line for an arc that is not construction geometry.
    let guide = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -10], "end": [20, -10],
               "construction": true}),
    ));
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": [8, -10],
               "curve": guide, "end": [14, -6]}),
    );
    assert!(error.contains("construction"), "{error}");
    // Nothing was left behind.
    assert_eq!(
        sketch(&d)["entities"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|e| e["type"] == "arc")
            .count(),
        0
    );
}

/// An existing point partway along the curve is the arc's start, as the
/// Tangent Arc tool sends one it is clicked on (mitcad#6119): no second
/// point is made, and the coincident that held it on the line stays the
/// only one; a point that only lies on the line is held on it.
#[test]
fn an_existing_point_on_a_line_is_the_arcs_start() {
    for held in [true, false] {
        let mut d = with_sketch();
        let line = made(&command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
        ));
        let answer = command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [8, 0]}),
        );
        let point = answer["entities"][0].as_str().unwrap().to_owned();
        if held {
            command(
                &mut d,
                json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                       "constraint": {"type": "coincident", "point": point, "entity": line}}),
            );
        }
        let points = |s: &Value| {
            s["entities"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|e| e["type"] == "point")
                .count()
        };
        let before = points(&sketch(&d));
        let answer = command(
            &mut d,
            json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": point,
                   "curve": line, "end": [2, 4]}),
        );
        let arc = made(&answer);
        let s = sketch(&d);
        // The arc's centre and its end are new, its start is not.
        assert_eq!(points(&s), before + 2, "{s}");
        assert!(near(at(&s, &point), [8.0, 0.0]), "{s}");
        assert!(near(into_arc(&s, &arc, &point), [-1.0, 0.0]), "{s}");
        assert_held(&s, &arc, &point, &line);
        assert_tangent_to_line(&s, &arc, &point, &line);
        assert_eq!(lines(&s), [line], "the line is not split: {s}");
    }
}

/// The arc is tangent to the curve at `start`, no Coincident of the two was
/// added, and nothing in the sketch is redundant (mitcad#6135).
fn assert_held_without_a_coincident(s: &Value, arc: &str, start: &str, curve: &str) {
    assert!(
        constraints(s, "coincident").all(|c| c["entity"] != curve),
        "{start} on {curve}: {}",
        s["constraints"]
    );
    assert!(
        constraints(s, "tangent").any(|c| c["a"] == curve && c["b"] == arc && c["at"] == start),
        "{arc} tangent to {curve} at {start}: {}",
        s["constraints"]
    );
    assert_nothing_redundant(s);
}

fn assert_nothing_redundant(s: &Value) {
    assert_eq!(s["redundant"], json!([]), "{s}");
    assert_eq!(s["conflicts"], json!([]), "{s}");
}

/// A point held at a line's or an arc's middle is on it already, by a
/// Midpoint or by a Coincident with the curve's midpoint (mitcad#6135): the
/// arc from it adds no Coincident, and stays tangent there.
#[test]
fn a_point_held_at_the_middle_of_a_curve_needs_no_coincident() {
    for (round, by_midpoint) in [(false, true), (false, false), (true, true)] {
        let mut d = with_sketch();
        let (curve, middle) = if round {
            let arc = made(&command(
                &mut d,
                json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
                       "start": [10, 0], "through": [0, 10], "end": [-10, 0]}),
            ));
            (arc, [0.0, 10.0])
        } else {
            let line = made(&command(
                &mut d,
                json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [20, 0]}),
            ));
            (line, [10.0, 0.0])
        };
        let answer = command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": middle}),
        );
        let point = answer["entities"][0].as_str().unwrap().to_owned();
        let constraint = if by_midpoint {
            json!({"type": "midpoint", "point": point, "curve": curve})
        } else {
            json!({"type": "coincident", "point": point, "entity": format!("{curve}:mid")})
        };
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint}),
        );
        assert_nothing_redundant(&sketch(&d));

        let answer = command(
            &mut d,
            json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": point,
                   "curve": curve, "end": [middle[0] + 6.0, middle[1] + 4.0]}),
        );
        let arc = made(&answer);
        let s = sketch(&d);
        assert!(near(at(&s, &point), middle), "{s}");
        assert!(near(into_arc(&s, &arc, &point), [1.0, 0.0]), "{s}");
        assert_held_without_a_coincident(&s, &arc, &point, &curve);

        // The arc's end dragged: still tangent at the point.
        let end = other_end(&s, &arc, &point);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end,
                   "to": [middle[0] + 9.0, middle[1] + 7.0]}),
        );
        let before = s;
        let s = sketch(&d);
        assert_dragged(&before, &s, &end);
        if round {
            let r = entity(&s, &curve);
            let (c, p) = (point_of(&s, &r, "center"), point_of(&s, &r, "start"));
            assert_tangent_to_round(&s, &arc, &point, c, len(sub(p, c)));
        } else {
            assert_tangent_to_line(&s, &arc, &point, &curve);
        }
    }
}

/// The end of an ellipse's own major axis is on the ellipse, and on an
/// elliptical arc that runs through it (mitcad#6135): the arc from it adds
/// no Coincident, and stays tangent there.
#[test]
fn an_ellipses_major_axis_end_needs_no_coincident() {
    for whole in [true, false] {
        let mut d = with_sketch();
        let mut ellipse = json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
                                 "major": [20, 0], "minor_radius": 10});
        if !whole {
            ellipse["start"] = json!([0, -10]);
            ellipse["end"] = json!([0, 10]);
        }
        let ellipse = made(&command(&mut d, ellipse));
        let s = sketch(&d);
        assert_nothing_redundant(&s);
        let major = entity(&s, &ellipse)["major"].as_str().unwrap().to_owned();

        let answer = command(
            &mut d,
            json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": major,
                   "curve": ellipse, "end": [24, 8]}),
        );
        let arc = made(&answer);
        let s = sketch(&d);
        // Up along the ellipse at (20, 0), centre (30, 0).
        assert!(near(at(&s, &major), [20.0, 0.0]), "{s}");
        assert!(near(into_arc(&s, &arc, &major), [0.0, 1.0]), "{s}");
        assert!(
            near(point_of(&s, &entity(&s, &arc), "center"), [30.0, 0.0]),
            "{s}"
        );
        assert_held_without_a_coincident(&s, &arc, &major, &ellipse);

        // The arc's end dragged: its centre stays on the major axis, the
        // ellipse's normal at the axis's end.
        let end = other_end(&s, &arc, &major);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [27, 11]}),
        );
        let before = s;
        let s = sketch(&d);
        assert_dragged(&before, &s, &end);
        let e = entity(&s, &ellipse);
        let (c, m) = (point_of(&s, &e, "center"), point_of(&s, &e, "major"));
        let (axis, radius) = (sub(m, c), sub(point_of(&s, &entity(&s, &arc), "center"), m));
        assert!(
            (cross(axis, radius) / (len(axis) * len(radius))).abs() <= TOL,
            "{arc} not tangent to {ellipse} at {major}: {s}"
        );
        assert_nothing_redundant(&s);
    }
}
