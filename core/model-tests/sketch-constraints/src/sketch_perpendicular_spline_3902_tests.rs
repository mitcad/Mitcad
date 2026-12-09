// SPDX-License-Identifier: MIT
//! Perpendicular between a line and a spline (mitcad#3902, GitHub
//! mitcad/Mitcad#1344), with the mock kernel: the line holds a right angle
//! to the spline's tangent where they meet, solved as one relation at the
//! contact with no helper geometry. The contact is the place the line
//! meets already when there is one (a point of the line held on the spline
//! by Coincident, between fit points; a fit point or an end the line meets)
//! and else a contact of the relation's own, where the line crosses the
//! spline. It follows a drag of the spline, saves and opens, removes
//! without touching the Coincident, and undoes and redoes in one step. A
//! line at right angles to a curve that an offset of a spline computes is
//! held along the source's normal where it meets the exact offset, also
//! after the offset's distance and its source change. A spline goes only
//! with a line; other kinds are refused in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::notice::FeatureError;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A fit point spline's points, between which a line meets it.
const FIT: [[f64; 2]; 5] = [
    [0.0, 0.0],
    [6.0, 3.0],
    [12.0, 4.0],
    [18.0, 3.0],
    [24.0, 0.0],
];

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

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("no text: {v}"))
        .to_owned()
}

fn made(result: &Value) -> String {
    text(&result["made"][0])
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

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    xy(&entity(s, id)["at"])
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The cosine of the angle between two directions.
fn cosine(u: [f64; 2], v: [f64; 2]) -> f64 {
    (u[0] * v[0] + u[1] * v[1]) / (u[0].hypot(u[1]) * v[0].hypot(v[1]))
}

/// A curve of the sketch query as geometry.
fn curve(s: &Value, id: &str) -> Curve2 {
    let e = entity(s, id);
    let g = &e["geometry"];
    let f = |v: &Value| v.as_f64().unwrap();
    match e["type"].as_str().unwrap() {
        "line" => Curve2::Line {
            a: xy(&g["start"]),
            b: xy(&g["end"]),
        },
        _ => Curve2::Nurbs(Nurbs {
            degree: g["degree"].as_u64().unwrap() as usize,
            control: g["control"].as_array().unwrap().iter().map(xy).collect(),
            weights: g["weights"].as_array().unwrap().iter().map(f).collect(),
            knots: g["knots"].as_array().unwrap().iter().map(f).collect(),
        }),
    }
}

/// A line's solved ends.
fn ends(s: &Value, line: &str) -> ([f64; 2], [f64; 2]) {
    let g = &entity(s, line)["geometry"];
    (xy(&g["start"]), xy(&g["end"]))
}

fn line(d: &mut Document<MockKernel>, start: [f64; 2], end: [f64; 2]) -> String {
    made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    ))
}

fn fitted(d: &mut Document<MockKernel>, points: &[[f64; 2]]) -> String {
    made(&command(
        d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": points}),
    ))
}

fn coincident(d: &mut Document<MockKernel>, point: &str, entity: &str) {
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": point, "entity": entity}}),
    );
}

fn perpendicular(a: &str, b: &str) -> Value {
    json!({"cmd": "sketch.add_constraint", "sketch": "F1",
           "constraint": {"type": "perpendicular", "a": a, "b": b}})
}

/// The ids of the sketch's constraints of a type.
fn constraints(s: &Value, kind: &str) -> Vec<String> {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| c["type"] == kind)
        .map(|c| text(&c["id"]))
        .collect()
}

/// The sketch solves without a conflict.
fn solves(s: &Value) {
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["solved"], true, "{s}");
    assert!(
        s["conflicts"].as_array().is_none_or(|c| c.is_empty()),
        "{s}"
    );
}

/// The line's start is on the spline and the line is at right angles to
/// the spline's tangent there.
fn across_at_start(s: &Value, line: &str, spline: &str) {
    solves(s);
    let (a, b) = ends(s, line);
    let c = curve(s, spline);
    let (t, gap) = c.closest(a);
    assert!(gap < 1e-7, "the line's start is {gap} off the spline: {s}");
    let tangent = c.eval(t)[1];
    let cos = cosine(sub(b, a), tangent);
    assert!(cos.abs() < 1e-7, "cos {cos} at {a:?}: {s}");
}

/// Where the line crosses the spline (the crossing nearest to `near`), the
/// line is at right angles to the spline's tangent.
fn across_where_crossing(s: &Value, line: &str, spline: &str, near: [f64; 2]) {
    solves(s);
    let (a, b) = ends(s, line);
    let c = curve(s, spline);
    let u = sub(b, a);
    let side = |t: f64| {
        let p = c.point(t);
        let w = sub(p, a);
        (u[0] * w[1] - u[1] * w[0]) / u[0].hypot(u[1])
    };
    let (lo, hi) = c.domain();
    let n = 4000;
    let mut best: Option<(f64, f64)> = None;
    for i in 0..n {
        let (mut t0, mut t1) = (
            lo + (hi - lo) * i as f64 / n as f64,
            lo + (hi - lo) * (i + 1) as f64 / n as f64,
        );
        if side(t0) * side(t1) > 0.0 {
            continue;
        }
        for _ in 0..80 {
            let m = 0.5 * (t0 + t1);
            if side(t0) * side(m) <= 0.0 {
                t1 = m;
            } else {
                t0 = m;
            }
        }
        let t = 0.5 * (t0 + t1);
        let d = dist(c.point(t), near);
        if best.is_none_or(|(_, bd)| d < bd) {
            best = Some((t, d));
        }
    }
    let (t, _) = best.unwrap_or_else(|| panic!("the line does not cross the spline: {s}"));
    let cos = cosine(u, c.eval(t)[1]);
    assert!(cos.abs() < 1e-7, "cos {cos} at {:?}: {s}", c.point(t));
}

/// Saved and opened again.
fn reopened(d: &Document<MockKernel>) -> Document<MockKernel> {
    let json = d.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

/// The reporter's case: a line whose start a Coincident holds on a fit
/// point spline between its fit points.
#[test]
fn a_line_held_between_fit_points_stays_perpendicular_to_the_spline() {
    let mut d = with_sketch();
    let spline = fitted(&mut d, &FIT);
    let l = line(&mut d, [9.0, 3.7], [10.0, -3.0]);
    let start = text(&entity(&sketch(&d), &l)["start"]);
    coincident(&mut d, &start, &spline);
    let before = sketch(&d);
    let held = constraints(&before, "coincident");
    assert_eq!(held.len(), 1, "{before}");
    let entities = before["entities"].as_array().unwrap().len();

    command(&mut d, perpendicular(&l, &spline));
    let s = sketch(&d);
    across_at_start(&s, &l, &spline);
    let made = constraints(&s, "perpendicular");
    assert_eq!(made.len(), 1, "{s}");
    // One relation, no helper geometry.
    assert_eq!(s["entities"].as_array().unwrap().len(), entities, "{s}");

    // The spline changes: the line follows its tangent there.
    let fit = text(&entity(&s, &spline)["points"][2]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [12.0, 7.0]}),
    );
    across_at_start(&sketch(&d), &l, &spline);

    // Saved and opened: the relation is there and holds.
    let loaded = reopened(&d);
    let again = sketch(&loaded);
    assert_eq!(constraints(&again, "perpendicular"), made, "{again}");
    across_at_start(&again, &l, &spline);

    // Removed: the Coincident stays, nothing else goes or comes.
    let depth = d.undo_depth();
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [made[0]]}),
    );
    assert_eq!(d.undo_depth(), depth + 1, "one undo step");
    let removed = sketch(&d);
    solves(&removed);
    assert!(
        constraints(&removed, "perpendicular").is_empty(),
        "{removed}"
    );
    assert_eq!(constraints(&removed, "coincident"), held, "{removed}");
    assert_eq!(
        removed["entities"].as_array().unwrap().len(),
        entities,
        "{removed}"
    );
    let (a, _) = ends(&removed, &l);
    assert!(curve(&removed, &spline).closest(a).1 < 1e-7, "{removed}");

    // Undo brings it back whole, redo removes it again.
    command(&mut d, json!({"cmd": "undo"}));
    let undone = sketch(&d);
    assert_eq!(constraints(&undone, "perpendicular"), made, "{undone}");
    across_at_start(&undone, &l, &spline);
    command(&mut d, json!({"cmd": "redo"}));
    let redone = sketch(&d);
    assert!(constraints(&redone, "perpendicular").is_empty(), "{redone}");
    assert_eq!(constraints(&redone, "coincident"), held, "{redone}");
}

/// A line that ends at a fit point is perpendicular there; picked spline
/// first, line second.
#[test]
fn a_line_at_a_fit_point_is_perpendicular_there() {
    let mut d = with_sketch();
    let spline = fitted(&mut d, &FIT);
    let l = line(&mut d, [12.5, 4.5], [13.0, 10.0]);
    let s = sketch(&d);
    let start = text(&entity(&s, &l)["start"]);
    let fit = text(&entity(&s, &spline)["points"][2]);
    coincident(&mut d, &start, &fit);
    command(&mut d, perpendicular(&spline, &l));
    let s = sketch(&d);
    across_at_start(&s, &l, &spline);
    assert!(dist(ends(&s, &l).0, at(&s, &fit)) < 1e-9, "{s}");
    let other = text(&entity(&s, &spline)["points"][3]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": other, "to": [19.0, 6.0]}),
    );
    across_at_start(&sketch(&d), &l, &spline);
}

/// A line that only crosses a spline (no point of either on the other) is
/// at right angles where it crosses; a control point spline too.
#[test]
fn a_line_crossing_a_spline_is_perpendicular_where_it_crosses() {
    let mut d = with_sketch();
    let spline = made(&command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "degree": 3,
               "points": [[0, 0], [5, 8], [15, 8], [20, 0]]}),
    ));
    let l = line(&mut d, [9.0, -2.0], [11.5, 10.0]);
    command(&mut d, perpendicular(&l, &spline));
    let s = sketch(&d);
    across_where_crossing(&s, &l, &spline, [10.0, 6.0]);
    let entities = s["entities"].as_array().unwrap().len();
    let control = text(&entity(&s, &spline)["control"][1]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": control, "to": [3.0, 10.0]}),
    );
    let s = sketch(&d);
    across_where_crossing(&s, &l, &spline, [10.0, 6.0]);
    assert_eq!(s["entities"].as_array().unwrap().len(), entities);
    across_where_crossing(&sketch(&reopened(&d)), &l, &spline, [10.0, 6.0]);
}

/// A line held on a curve that an offset of a fit point spline computes:
/// the line runs along the source's normal at the place the offset point
/// comes from, so it is at right angles to the offset there, through a
/// change of the distance and of the source.
#[test]
fn a_line_held_on_a_spline_offset_is_perpendicular_to_it() {
    let mut d = with_sketch();
    let spline = fitted(
        &mut d,
        &[[0.0, 0.0], [10.0, 6.0], [20.0, 4.0], [30.0, 10.0]],
    );
    let offset = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [spline], "distance": 3}),
        )["constraints"][0],
    );
    let s = sketch(&d);
    assert_eq!(s["offsets"][0]["derived"], true, "{s}");
    let result = text(&s["offsets"][0]["results"][0]);
    let p = curve(&s, &result).point(0.5);
    let l = line(&mut d, [p[0] + 0.3, p[1] + 0.2], [p[0] + 2.0, p[1] - 6.0]);
    let start = text(&entity(&sketch(&d), &l)["start"]);
    coincident(&mut d, &start, &result);
    command(&mut d, perpendicular(&l, &result));
    let check = |d: &Document<MockKernel>, distance: f64| {
        let s = sketch(d);
        solves(&s);
        let (a, b) = ends(&s, &l);
        // On the offset as drawn, and exactly at the distance from the
        // source, along its normal.
        assert!(curve(&s, &result).closest(a).1 < 2e-4, "{s}");
        let source = curve(&s, &spline);
        let (t, gap) = source.closest(a);
        assert!((gap - distance).abs() < 1e-6, "{gap}: {s}");
        let cos = cosine(sub(b, a), source.eval(t)[1]);
        assert!(cos.abs() < 1e-7, "cos {cos}: {s}");
    };
    check(&d, 3.0);
    let made = constraints(&sketch(&d), "perpendicular");
    assert_eq!(made.len(), 1);
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": offset, "distance": 4}),
    );
    check(&d, 4.0);
    let fit = text(&entity(&sketch(&d), &spline)["points"][1]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [10.0, 9.0]}),
    );
    check(&d, 4.0);
    check(&reopened(&d), 4.0);
    // Removed: the point stays held on the offset.
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [made[0]]}),
    );
    let s = sketch(&d);
    solves(&s);
    assert_eq!(constraints(&s, "coincident").len(), 1, "{s}");
    let (a, _) = ends(&s, &l);
    assert!((curve(&s, &spline).closest(a).1 - 4.0).abs() < 1e-6, "{s}");
}

/// A spline goes only with a line; an ellipse is refused as before.
#[test]
fn a_spline_with_anything_but_a_line_is_refused_in_words() {
    let mut d = with_sketch();
    let spline = fitted(&mut d, &FIT);
    let other = fitted(&mut d, &[[0.0, 20.0], [10.0, 24.0], [20.0, 20.0]]);
    let circle = made(&command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [12, -10], "radius": 3}),
    ));
    for o in [&other, &circle] {
        let error = rejected(&mut d, perpendicular(&spline, o));
        let message = FeatureError::from_text(&error).message;
        assert!(
            message.ends_with("Perpendicular takes a spline only with a line"),
            "{error}"
        );
    }
    assert!(constraints(&sketch(&d), "perpendicular").is_empty());
}
