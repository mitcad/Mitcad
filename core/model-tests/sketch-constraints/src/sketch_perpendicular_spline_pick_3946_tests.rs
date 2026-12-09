// SPDX-License-Identifier: MIT
//! Perpendicular between a line and a spline picked at a place (mitcad#3946,
//! follow-up of mitcad#3902), with the mock kernel. Where the line and the
//! spline share no point, the place the spline was picked at (the
//! command's `near`) chooses the contact: the crossing nearest it when the
//! line crosses the spline more than once, the picked place itself when it
//! crosses it nowhere. The relation stores the place (its `at`, a parameter
//! on the spline) and keeps that crossing through a drag of a fit point,
//! save and open; a curve that an offset of a spline computes alike. A
//! place the line meets already (a point held by Coincident) still wins.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A fit point spline, a hump that a line along it crosses twice, at
/// about x 3 and x 21.
const HUMP: [[f64; 2]; 5] = [
    [0.0, 0.0],
    [6.0, 3.0],
    [12.0, 4.0],
    [18.0, 3.0],
    [24.0, 0.0],
];

/// Where the hump is split into its two sides.
const MIDDLE: f64 = 12.0;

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

/// A Perpendicular of `a` and `b`, the spline picked at `near`.
fn perpendicular_picked(a: &str, b: &str, near: [f64; 2]) -> Value {
    json!({"cmd": "sketch.add_constraint", "sketch": "F1",
           "constraint": {"type": "perpendicular", "a": a, "b": b},
           "near": near})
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

/// The places where the endless line through `line` crosses `curve`.
fn crossings(s: &Value, line: &str, curve_id: &str) -> Vec<(f64, [f64; 2])> {
    let (a, b) = ends(s, line);
    let c = curve(s, curve_id);
    let u = sub(b, a);
    let side = |t: f64| {
        let w = sub(c.point(t), a);
        (u[0] * w[1] - u[1] * w[0]) / u[0].hypot(u[1])
    };
    let (lo, hi) = c.domain();
    let n = 4000;
    let mut out = Vec::new();
    for i in 0..n {
        let (mut t0, mut t1) = (
            lo + (hi - lo) * i as f64 / n as f64,
            lo + (hi - lo) * (i + 1) as f64 / n as f64,
        );
        if side(t0) * side(t1) > 0.0 || (side(t1) == 0.0 && i + 1 < n) {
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
        out.push((t, c.point(t)));
    }
    out
}

/// The line crosses the spline at right angles on the side of the hump
/// that `left` says (x below or above [`MIDDLE`]); returns that crossing.
fn across_on_side(s: &Value, line: &str, spline: &str, left: bool) -> [f64; 2] {
    solves(s);
    let (a, b) = ends(s, line);
    let c = curve(s, spline);
    let at_right_angles: Vec<[f64; 2]> = crossings(s, line, spline)
        .into_iter()
        .filter(|&(t, _)| cosine(sub(b, a), c.eval(t)[1]).abs() < 1e-7)
        .map(|(_, p)| p)
        .collect();
    let on_side: Vec<[f64; 2]> = at_right_angles
        .iter()
        .copied()
        .filter(|p| (p[0] < MIDDLE) == left)
        .collect();
    assert_eq!(
        on_side.len(),
        1,
        "one right angle on the {} side, got {at_right_angles:?}: {s}",
        if left { "left" } else { "right" }
    );
    on_side[0]
}

/// Saved and opened again.
fn reopened(d: &Document<MockKernel>) -> Document<MockKernel> {
    let json = d.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

/// The picked places stored with the Perpendiculars in a saved design.
fn stored_places(v: &Value, out: &mut Vec<f64>) {
    match v {
        Value::Object(map) => {
            if map.get("type").and_then(Value::as_str) == Some("perpendicular")
                && let Some(t) = map.get("at").and_then(Value::as_f64)
            {
                out.push(t);
            }
            map.values().for_each(|x| stored_places(x, out));
        }
        Value::Array(list) => list.iter().for_each(|x| stored_places(x, out)),
        _ => {}
    }
}

/// The done-when case: a line crossing the spline twice, picked near
/// either crossing, holds its right angle at that crossing, also after a
/// fit point is dragged and after the design is saved and opened.
#[test]
fn the_pick_chooses_either_of_two_crossings_and_keeps_it() {
    for (left, near) in [(true, [3.0, 1.6]), (false, [21.0, 1.6])] {
        let mut d = with_sketch();
        let spline = fitted(&mut d, &HUMP);
        let l = line(&mut d, [-2.0, 1.5], [26.0, 1.8]);
        let entities = sketch(&d)["entities"].as_array().unwrap().len();
        command(&mut d, perpendicular_picked(&l, &spline, near));
        let s = sketch(&d);
        let first = across_on_side(&s, &l, &spline, left);
        // Near where it was picked, no helper geometry.
        assert!(dist(first, near) < 3.0, "{first:?} far from {near:?}: {s}");
        assert_eq!(s["entities"].as_array().unwrap().len(), entities, "{s}");
        // The place is stored with the relation.
        let mut places = Vec::new();
        stored_places(&serde_json::from_str(&d.to_json()).unwrap(), &mut places);
        assert_eq!(places.len(), 1, "{}", d.to_json());

        // A fit point dragged: the same crossing.
        let fit = text(&entity(&s, &spline)["points"][2]);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [12.0, 6.0]}),
        );
        across_on_side(&sketch(&d), &l, &spline, left);
        let fit = text(&entity(&s, &spline)["points"][if left { 1 } else { 3 }]);
        let to = if left { [6.0, 4.0] } else { [18.0, 4.0] };
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": to}),
        );
        across_on_side(&sketch(&d), &l, &spline, left);

        // Saved and opened, and recomputed: the same crossing.
        let loaded = reopened(&d);
        across_on_side(&sketch(&loaded), &l, &spline, left);
    }
}

/// The spline picked first and the line second: the same.
#[test]
fn the_pick_chooses_the_crossing_in_either_order() {
    let mut d = with_sketch();
    let spline = fitted(&mut d, &HUMP);
    let l = line(&mut d, [-2.0, 1.8], [26.0, 1.5]);
    command(&mut d, perpendicular_picked(&spline, &l, [21.5, 1.4]));
    across_on_side(&sketch(&d), &l, &spline, false);
}

/// A line that does not reach the spline (nor does its extension): the
/// contact is the spline's point nearest where it was picked.
#[test]
fn a_line_that_meets_the_spline_nowhere_goes_to_the_picked_place() {
    let mut d = with_sketch();
    let spline = fitted(&mut d, &HUMP);
    // The spline stays where it is: the line comes to it.
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [spline]}),
    );
    let l = line(&mut d, [2.0, 9.0], [22.0, 10.0]);
    let near = [18.0, 3.2];
    let picked = curve(&sketch(&d), &spline);
    let place = picked.point(picked.closest(near).0);
    command(&mut d, perpendicular_picked(&l, &spline, near));
    let s = sketch(&d);
    let contact = across_on_side(&s, &l, &spline, false);
    assert!(
        dist(contact, place) < 2.0,
        "{contact:?} far from {place:?}: {s}"
    );
    across_on_side(&sketch(&reopened(&d)), &l, &spline, false);
}

/// A point of the line held on the spline by Coincident is a place the
/// two meet already: the right angle stays there, wherever the pick was.
#[test]
fn a_held_point_wins_over_the_pick() {
    let mut d = with_sketch();
    let spline = fitted(&mut d, &HUMP);
    let l = line(&mut d, [4.0, 2.4], [5.0, -4.0]);
    let start = text(&entity(&sketch(&d), &l)["start"]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": start, "entity": spline}}),
    );
    command(&mut d, perpendicular_picked(&l, &spline, [21.0, 1.6]));
    let s = sketch(&d);
    solves(&s);
    let (a, b) = ends(&s, &l);
    let c = curve(&s, &spline);
    let (t, gap) = c.closest(a);
    assert!(gap < 1e-7, "{s}");
    assert!(a[0] < MIDDLE, "{a:?}: {s}");
    let cos = cosine(sub(b, a), c.eval(t)[1]);
    assert!(cos.abs() < 1e-7, "cos {cos}: {s}");
}

/// A curve that an offset of the spline computes, crossed twice by a line:
/// the pick chooses the crossing, where the line runs along the source's
/// normal, also after the source changes and after save and open.
#[test]
fn the_pick_chooses_the_crossing_with_a_spline_offset() {
    // A line well inside the hump, so that it crosses the offset twice on
    // whichever side the offset lies.
    for (left, near) in [(true, [4.0, 2.0]), (false, [20.0, 2.0])] {
        let mut d = with_sketch();
        let spline = fitted(&mut d, &HUMP);
        command(
            &mut d,
            json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [spline], "distance": 1}),
        );
        let s = sketch(&d);
        assert_eq!(s["offsets"][0]["derived"], true, "{s}");
        let result = text(&s["offsets"][0]["results"][0]);
        let l = line(&mut d, [-4.0, 1.9], [28.0, 2.2]);
        command(&mut d, perpendicular_picked(&l, &result, near));
        let check = |d: &Document<MockKernel>| {
            let s = sketch(d);
            solves(&s);
            let (a, b) = ends(&s, &l);
            let source = curve(&s, &spline);
            let found: Vec<[f64; 2]> = crossings(&s, &l, &result)
                .into_iter()
                .map(|(_, p)| p)
                .filter(|p| {
                    let (t, gap) = source.closest(*p);
                    (gap - 1.0).abs() < 1e-3 && cosine(sub(b, a), source.eval(t)[1]).abs() < 1e-5
                })
                .collect();
            assert!(
                found.iter().any(|p| (p[0] < MIDDLE) == left),
                "no right angle on the picked side: {found:?}: {s}"
            );
        };
        check(&d);
        let fit = text(&entity(&sketch(&d), &spline)["points"][2]);
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [12.0, 5.5]}),
        );
        check(&d);
        check(&reopened(&d));
    }
}
