// SPDX-License-Identifier: MIT
//! Offsets of the curves an offset of an ellipse or a spline computes
//! (mitcad#6368, GitHub mitcad/Mitcad#1895): Offset takes such a curve as
//! its source, alone or in a chain, and the new offset follows the first
//! one through its distance, its source, saving and opening again, and
//! curves that vanish and come back; its first source moves with a drag of
//! it, points, circles and lines are held on it, and what cannot be made is
//! refused in words that say what to do.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// How far the second offset may be from the exact one: the first offset's
/// curve is within 1e-4 mm of its own, and so is the second's of it.
const NEAR: f64 = 1e-3;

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

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("{v} is no id"))
        .to_owned()
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in {}", s["entities"]))
        .clone()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let p = entity(s, id)["at"].clone();
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The solved curve of an entity of the `sketch` query.
fn curve(s: &Value, id: &str) -> Curve2 {
    let e = entity(s, id);
    let g = &e["geometry"];
    let p = |v: &Value| [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()];
    let f = |v: &Value| v.as_f64().unwrap();
    match e["type"].as_str().unwrap() {
        "line" => Curve2::Line {
            a: p(&g["start"]),
            b: p(&g["end"]),
        },
        "arc" => Curve2::Arc {
            center: p(&g["center"]),
            radius: f(&g["radius"]),
            start: f(&g["start_angle"]),
            end: f(&g["end_angle"]),
        },
        "ellipse" => Curve2::Ellipse {
            center: p(&g["center"]),
            major: f(&g["major_radius"]),
            minor: f(&g["minor_radius"]),
            rotation: f(&g["rotation"]),
        },
        "elliptical_arc" => Curve2::EllipticalArc {
            center: p(&g["center"]),
            major: f(&g["major_radius"]),
            minor: f(&g["minor_radius"]),
            rotation: f(&g["rotation"]),
            start: f(&g["start_angle"]),
            end: f(&g["end_angle"]),
        },
        _ => Curve2::Nurbs(Nurbs {
            degree: g["degree"].as_u64().unwrap() as usize,
            control: g["control"].as_array().unwrap().iter().map(p).collect(),
            weights: g["weights"].as_array().unwrap().iter().map(f).collect(),
            knots: g["knots"].as_array().unwrap().iter().map(f).collect(),
        }),
    }
}

/// How far a point is from the nearest of some curves.
fn off(s: &Value, curves: &[String], p: [f64; 2]) -> f64 {
    curves
        .iter()
        .map(|c| curve(s, c).closest(p).1)
        .fold(f64::INFINITY, f64::min)
}

/// The start (`last` false) or end point of a curve of the `sketch` query.
fn end_of(s: &Value, id: &str, last: bool) -> String {
    let e = entity(s, id);
    let list = match e["type"].as_str().unwrap() {
        "spline" => e["control"].clone(),
        "fitted_spline" => e["points"].clone(),
        _ => json!([e["start"], e["end"]]),
    };
    let list = list.as_array().unwrap();
    text(if last { list.last().unwrap() } else { &list[0] })
}

fn made(v: &Value) -> Vec<String> {
    v["made"].as_array().unwrap().iter().map(text).collect()
}

/// The record of an offset by its id.
fn record(s: &Value, id: &str) -> Value {
    s["offsets"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in {}", s["offsets"]))
        .clone()
}

/// The curves an offset has now: its results, then its round corners.
fn curves_of(s: &Value, id: &str) -> Vec<String> {
    let o = record(s, id);
    let list = |v: &Value| v.as_array().cloned().unwrap_or_default();
    list(&o["results"])
        .iter()
        .map(text)
        .chain(list(&o["corners"]).iter().map(|c| text(&c["arc"])))
        .collect()
}

/// The curves of an offset of a closed chain, each result with its round
/// corner after it: a chain runs from its first curve to the second, and
/// that direction gives its offset's side.
fn outline_of(s: &Value, id: &str) -> Vec<String> {
    let o = record(s, id);
    let corners = o["corners"].as_array().cloned().unwrap_or_default();
    let mut out = Vec::new();
    for (k, r) in o["results"].as_array().unwrap().iter().enumerate() {
        out.push(text(r));
        let after = corners.iter().find(|c| c["join"] == json!(k));
        out.extend(after.map(|c| text(&c["arc"])));
    }
    out
}

/// An offset by `distance`: its id.
fn offset(d: &mut Document<MockKernel>, curves: &[String], distance: f64) -> String {
    let answer = command(
        d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": curves, "distance": distance}),
    );
    text(&answer["constraints"][0])
}

fn set_distance(d: &mut Document<MockKernel>, id: &str, distance: f64) -> Value {
    command(
        d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id, "distance": distance}),
    )
}

/// Every curve of offset `id` lies `distance` from the source chain, and the
/// sketch solves.
fn check(d: &Document<MockKernel>, id: &str, source: &[String], distance: f64) {
    let s = sketch(d);
    assert_eq!(s["error"], Value::Null, "{}", s["error"]);
    assert_eq!(record(&s, id)["derived"], true);
    for c in curves_of(&s, id) {
        let shown = curve(&s, &c);
        let (lo, hi) = shown.domain();
        for k in 0..=60 {
            let p = shown.point(lo + (hi - lo) * f64::from(k) / 60.0);
            let gap = off(&s, source, p);
            assert!(
                (gap - distance).abs() < NEAR,
                "{c} at {p:?}: {gap} from the source, not {distance}"
            );
        }
    }
}

/// The reported ellipse's size, Ø57.5 by Ø50.5, about (3, 2).
fn ellipse(d: &mut Document<MockKernel>) -> String {
    made(&command(
        d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [3, 2],
               "major": [31.75, 2], "minor_radius": 25.25}),
    ))[0]
        .clone()
}

fn add_line(d: &mut Document<MockKernel>, start: Value, end: Value) -> String {
    made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    ))[0]
        .clone()
}

/// A closed convex outline, counter-clockwise: three lines and a spline
/// arching over the top.
fn outline(d: &mut Document<MockKernel>) -> Vec<String> {
    let bottom = add_line(d, json!([0, 0]), json!([40, 0]));
    let s = sketch(d);
    let (b0, b1) = (end_of(&s, &bottom, false), end_of(&s, &bottom, true));
    let right = add_line(d, json!(b1), json!([40, 20]));
    let r1 = end_of(&sketch(d), &right, true);
    let top = made(&command(
        d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": [r1, [20, 28], [0, 20]]}),
    ))[0]
        .clone();
    let t1 = end_of(&sketch(d), &top, true);
    let left = add_line(d, json!(t1), json!(b0));
    vec![bottom, right, top, left]
}

#[test]
fn an_offset_of_an_ellipses_offset_follows_it() {
    let mut d = with_sketch();
    let source = vec![ellipse(&mut d)];
    let first = offset(&mut d, &source, 10.0);
    let first_curves = curves_of(&sketch(&d), &first);
    // The reported step: 5 mm from the offset ellipse.
    let second = offset(&mut d, &first_curves, 5.0);
    let s = sketch(&d);
    assert_eq!(record(&s, &second)["curves"], json!(first_curves));
    let second_curves = curves_of(&s, &second);
    check(&d, &second, &source, 15.0);
    // The first offset's distance.
    set_distance(&mut d, &first, 8.0);
    check(&d, &first, &source, 8.0);
    check(&d, &second, &source, 13.0);
    // The second one's own.
    set_distance(&mut d, &second, 4.0);
    check(&d, &second, &source, 12.0);
    // The ellipse.
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "minor_radius", "ellipse": source[0]}, "value": 20}),
    );
    check(&d, &first, &source, 8.0);
    check(&d, &second, &source, 12.0);
    // A third one, back toward the ellipse, on an offset of an offset.
    let third = offset(&mut d, &second_curves, -7.0);
    check(&d, &third, &source, 5.0);
    // Saved and opened again, where the first distance changes again.
    let mut opened = reopened(&d);
    check(&opened, &second, &source, 12.0);
    set_distance(&mut opened, &first, 9.0);
    check(&opened, &second, &source, 13.0);
    check(&opened, &third, &source, 6.0);
    assert_eq!(curves_of(&sketch(&opened), &second), second_curves);
    // The other side of the first offset: the second goes with it.
    command(
        &mut opened,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": first, "flip": true,
               "distance": 6}),
    );
    check(&opened, &first, &source, 6.0);
    check(&opened, &second, &source, 2.0);
}

#[test]
fn an_offset_of_a_splines_offset_follows_it() {
    let mut d = with_sketch();
    let source = made(&command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 0], [10, 6], [20, 4], [30, 10]]}),
    ));
    let first = offset(&mut d, &source, 3.0);
    let first_curves = curves_of(&sketch(&d), &first);
    let second = offset(&mut d, &first_curves, 1.0);
    check(&d, &second, &source, 4.0);
    set_distance(&mut d, &first, 2.0);
    check(&d, &second, &source, 3.0);
    let fit = text(&entity(&sketch(&d), &source[0])["points"][2]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [20, 3]}),
    );
    check(&d, &second, &source, 3.0);
    let mut opened = reopened(&d);
    check(&opened, &second, &source, 3.0);
    set_distance(&mut opened, &first, 2.5);
    check(&opened, &second, &source, 3.5);
}

#[test]
fn an_offset_of_a_mixed_chains_offset_follows_it() {
    let mut d = with_sketch();
    // A line up, the upper half of an ellipse and a line down.
    let arc = made(&command(
        &mut d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
               "major": [20, 0], "minor_radius": 12, "start": [20, 0], "end": [-20, 0]}),
    ))[0]
        .clone();
    let s = sketch(&d);
    let right = add_line(&mut d, json!([20, -15]), json!(end_of(&s, &arc, false)));
    let left = add_line(&mut d, json!(end_of(&s, &arc, true)), json!([-20, -15]));
    let source = vec![right.clone(), arc, left];
    let first = offset(&mut d, &source, 2.0);
    let first_curves = curves_of(&sketch(&d), &first);
    assert_eq!(first_curves.len(), 3);
    let second = offset(&mut d, &first_curves, 3.0);
    assert_eq!(curves_of(&sketch(&d), &second).len(), 3);
    check(&d, &second, &source, 5.0);
    // A line the first offset computes, alone: the solver does not know it,
    // so its offset is computed too.
    let line = offset(&mut d, &first_curves[..1], 1.0);
    check(&d, &line, &source[..1], 3.0);
    set_distance(&mut d, &first, 4.0);
    check(&d, &second, &source, 7.0);
    check(&d, &line, &source[..1], 5.0);
    // The source: the right line's free end moves.
    let end = end_of(&sketch(&d), &right, false);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [20, -22]}),
    );
    check(&d, &second, &source, 7.0);
    let mut opened = reopened(&d);
    set_distance(&mut opened, &first, 2.5);
    check(&opened, &second, &source, 5.5);
}

#[test]
fn curves_that_vanish_and_come_back_go_through_to_the_second_offset() {
    let mut d = with_sketch();
    let mut source = outline(&mut d);
    // A 2 mm arc between the bottom line and the right one.
    command(
        &mut d,
        json!({"cmd": "sketch.fillet", "sketch": "F1", "a": source[0], "b": source[1],
               "radius": 2}),
    );
    let arc = sketch(&d)["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "arc")
        .map(|e| text(&e["id"]))
        .unwrap();
    source.insert(1, arc);
    let first = offset(&mut d, &source, -1.0);
    let first_curves = curves_of(&sketch(&d), &first);
    assert_eq!(first_curves.len(), 5);
    let second = offset(&mut d, &first_curves, -0.5);
    let kept = curves_of(&sketch(&d), &second);
    assert_eq!(kept.len(), 5);
    check(&d, &second, &source, 1.5);
    // Past the arc's radius: it vanishes from the first offset, and the
    // second is made again of what that one has left.
    set_distance(&mut d, &first, 3.0);
    let now = curves_of(&sketch(&d), &second);
    assert_eq!(now.len(), 4);
    assert!(now.iter().all(|c| kept.contains(c)), "{now:?} {kept:?}");
    check(&d, &second, &source, 3.5);
    // And it comes back.
    set_distance(&mut d, &first, 1.0);
    assert_eq!(curves_of(&sketch(&d), &second).len(), 5);
    check(&d, &second, &source, 1.5);
}

#[test]
fn round_corners_of_the_first_offset_are_offset_too() {
    let mut d = with_sketch();
    let source = outline(&mut d);
    let first = offset(&mut d, &source, 2.0);
    let s = sketch(&d);
    let first_curves = outline_of(&s, &first);
    assert_eq!(first_curves.len(), 8, "four results and four round corners");
    let second = offset(&mut d, &first_curves, 3.0);
    assert_eq!(curves_of(&sketch(&d), &second).len(), 8);
    check(&d, &second, &source, 5.0);
    // A point on the second offset's copy of the round corner about (40, 0).
    let s = sketch(&d);
    let corner = curves_of(&s, &second)
        .into_iter()
        .find(|c| match curve(&s, c) {
            Curve2::Arc { center, .. } => dist(center, [40.0, 0.0]) < 1e-6,
            _ => false,
        })
        .unwrap();
    let p = point_on(&mut d, [43.0, -3.0], &corner);
    set_distance(&mut d, &first, 4.0);
    check(&d, &second, &source, 7.0);
    let s = sketch(&d);
    assert!((dist(at(&s, &p), [40.0, 0.0]) - 7.0).abs() < 1e-6);
    // Flipped, the first offset is trimmed at its corners; the second goes
    // round those.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": first, "flip": true}),
    );
    let s = sketch(&d);
    assert_eq!(s["error"], Value::Null, "{}", s["error"]);
    assert_eq!(record(&s, &second)["corners"].as_array().unwrap().len(), 4);
}

/// A new point put on a curve with a Coincident: its id.
fn point_on(d: &mut Document<MockKernel>, near: [f64; 2], curve: &str) -> String {
    let p = text(
        &command(
            d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": near}),
        )["entities"][0],
    );
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": p, "entity": curve}}),
    );
    p
}

#[test]
fn an_ellipse_folded_to_a_lens_is_offset_on_inward_and_refused_outward() {
    let mut d = with_sketch();
    // Its ends curve at 3.33 mm: 5 mm inward it is a lens with two corners.
    let source = made(&command(
        &mut d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
               "major": [30, 0], "minor_radius": 10}),
    ));
    let first = offset(&mut d, &source, -2.0);
    let first_curves = curves_of(&sketch(&d), &first);
    let second = offset(&mut d, &first_curves, -1.0);
    check(&d, &second, &source, 3.0);
    // The first offset becomes the lens, the second a smaller one.
    set_distance(&mut d, &first, 5.0);
    check(&d, &first, &source, 5.0);
    check(&d, &second, &source, 6.0);
    check(&reopened(&d), &second, &source, 6.0);
    // Outward the offset would have to go round the lens's corners.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": first_curves, "distance": 1}),
    );
    assert!(
        error.contains("offset the curve it was made from"),
        "{error}"
    );
    assert!(
        !error.contains("change its source or the offset"),
        "{error}"
    );
    set_distance(&mut d, &first, 2.0);
    check(&d, &second, &source, 3.0);
}

#[test]
fn the_second_offset_stays_when_the_first_is_removed() {
    let mut d = with_sketch();
    let source = vec![ellipse(&mut d)];
    let first = offset(&mut d, &source, 10.0);
    let first_curves = curves_of(&sketch(&d), &first);
    let second = offset(&mut d, &first_curves, 5.0);
    command(
        &mut d,
        json!({"cmd": "sketch.remove", "sketch": "F1", "items": [first]}),
    );
    let s = sketch(&d);
    assert_eq!(s["offsets"].as_array().unwrap().len(), 1);
    assert_eq!(record(&s, &second)["curves"], json!(first_curves));
    check(&d, &second, &first_curves, 5.0);
    set_distance(&mut d, &second, 3.0);
    check(&d, &second, &first_curves, 3.0);
    check(&d, &second, &source, 13.0);
}

#[test]
fn constrain_to_source_off_makes_plain_curves_of_an_offset_ellipse() {
    let mut d = with_sketch();
    let source = vec![ellipse(&mut d)];
    let first = offset(&mut d, &source, 10.0);
    let first_curves = curves_of(&sketch(&d), &first);
    let plain = made(&command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": first_curves, "distance": 5,
               "constrained": false}),
    ));
    let s = sketch(&d);
    assert_eq!(s["offsets"].as_array().unwrap().len(), 1);
    assert_ne!(entity(&s, &plain[0])["derived"], true);
    let p = curve(&s, &plain[0]).point(0.3);
    assert!((off(&s, &source, p) - 15.0).abs() < NEAR);
    // It does not follow the first offset.
    set_distance(&mut d, &first, 8.0);
    let s = sketch(&d);
    let q = curve(&s, &plain[0]).point(0.3);
    assert!(dist(p, q) < 1e-6, "{p:?} {q:?}");
}

#[test]
fn a_drag_of_the_second_offset_moves_the_first_source() {
    let mut d = with_sketch();
    let source = vec![ellipse(&mut d)];
    let first = offset(&mut d, &source, 10.0);
    let first_curves = curves_of(&sketch(&d), &first);
    let second = offset(&mut d, &first_curves, 5.0);
    let second_curves = curves_of(&sketch(&d), &second);
    let center = text(&entity(&sketch(&d), &source[0])["center"]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": second_curves[0], "by": [5, -3]}),
    );
    let s = sketch(&d);
    let now = at(&s, &center);
    assert!(dist(now, [8.0, -1.0]) < 1e-6, "{now:?}");
    check(&d, &second, &source, 15.0);
}

#[test]
fn points_circles_and_lines_hold_to_the_second_offset() {
    let mut d = with_sketch();
    let source = made(&command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 0], [10, 6], [20, 4], [30, 10]]}),
    ));
    let first = offset(&mut d, &source, 2.0);
    let first_curves = curves_of(&sketch(&d), &first);
    let second = offset(&mut d, &first_curves, 1.0);
    let second_curves = curves_of(&sketch(&d), &second);
    let s = sketch(&d);
    let place = |share: f64| curve(&s, &second_curves[0]).point(share);
    // A point on the second offset, one on the first beside it, and lines
    // between the ends of the spline and of the second offset.
    let on_second = point_on(&mut d, place(0.5), &second_curves[0]);
    let on_first = point_on(&mut d, place(0.4), &first_curves[0]);
    let mut tips = Vec::new();
    for last in [false, true] {
        let s = sketch(&d);
        let line = add_line(
            &mut d,
            json!(end_of(&s, &source[0], last)),
            json!(end_of(&s, &second_curves[0], last)),
        );
        tips.push((line, last));
    }
    // A circle tangent to it, on its far side.
    let far = place(0.6);
    let circle = made(&command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [far[0], far[1] - 1.2], "radius": 1, "construction": true}),
    ))[0]
        .clone();
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": circle, "b": second_curves[0]}}),
    );
    let center = text(&entity(&sketch(&d), &circle)["center"]);
    let held = |d: &Document<MockKernel>, one: f64, both: f64| {
        let s = sketch(d);
        assert_eq!(s["error"], Value::Null, "{}", s["error"]);
        let gap = |p: &str| off(&s, &source, at(&s, p));
        assert!((gap(&on_first) - one).abs() < 1e-6, "{}", gap(&on_first));
        assert!((gap(&on_second) - both).abs() < 1e-6, "{}", gap(&on_second));
        assert!(off(&s, &second_curves, at(&s, &on_second)) < NEAR);
        for (line, last) in &tips {
            let tip = at(&s, &end_of(&s, line, true));
            let end = at(&s, &end_of(&s, &second_curves[0], *last));
            assert!(dist(tip, end) < 1e-7, "{tip:?} {end:?}");
        }
        let radius = entity(&s, &circle)["geometry"]["radius"].as_f64().unwrap();
        let touch = off(&s, &second_curves, at(&s, &center));
        assert!((touch - radius).abs() < NEAR, "{touch} {radius}");
    };
    held(&d, 2.0, 3.0);
    set_distance(&mut d, &first, 2.5);
    held(&d, 2.5, 3.5);
    set_distance(&mut d, &second, 0.5);
    held(&d, 2.5, 3.0);
    let fit = text(&entity(&sketch(&d), &source[0])["points"][3]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [31, 12]}),
    );
    held(&d, 2.5, 3.0);
    held(&reopened(&d), 2.5, 3.0);
}

#[test]
fn a_point_at_a_corner_of_the_second_offset() {
    let mut d = with_sketch();
    let source = outline(&mut d);
    let first = offset(&mut d, &source, -2.0);
    let first_curves = curves_of(&sketch(&d), &first);
    // Inward again: trimmed where the second offsets of both lines cross.
    let second = offset(&mut d, &first_curves, -1.0);
    let s = sketch(&d);
    let trimmed = end_of(&s, &curves_of(&s, &second)[0], true);
    let p = point_on(&mut d, [50.0, 50.0], &trimmed);
    let held = at(&sketch(&d), &p);
    assert!(dist(held, [37.0, 3.0]) < 1e-6, "{held:?}");
    set_distance(&mut d, &first, 3.0);
    let held = at(&sketch(&d), &p);
    assert!(dist(held, [36.0, 4.0]) < 1e-6, "{held:?}");
    // Outward from the trimmed corner: a round corner about a point the
    // solve does not know, refused in words.
    let round = offset(&mut d, &first_curves, 1.0);
    let s = sketch(&d);
    let arc = text(&record(&s, &round)["corners"][0]["arc"]);
    let free = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [50, 40]}),
        )["entities"][0],
    );
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": free, "entity": arc}}),
    );
    assert!(error.contains("put the point elsewhere"), "{error}");
}
