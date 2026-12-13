// SPDX-License-Identifier: MIT
//! Coincident of a point and a circle, an arc or an ellipse puts the point
//! at the place on the curve nearest where it stood (mitcad#4497, GitHub
//! mitcad/Mitcad#1458), with the mock kernel. A line held vertical, its
//! bottom end fixed, crosses the curve twice above its top end: the
//! Coincident of the top end with the curve puts it at the near crossing,
//! and the curve (and a circle it is offset from) keeps its centre and
//! size. The same when the curve was picked at its far side (the
//! Coincident tool's click) and from the selection, for a circle that is
//! the offset of another, for an ellipse, and for the top end of an
//! offset's line that was dragged down from its source's end: the solve
//! started that end back on its source's end, halfway between the two
//! crossings, and it ended at the far one.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Where a point of the sketch is.
fn at(s: &Value, point: &str) -> [f64; 2] {
    xy(&entity(s, point)["at"])
}

/// A curve's solved geometry.
fn geometry(s: &Value, curve: &str) -> Value {
    entity(s, curve)["geometry"].clone()
}

/// A circle's centre and radius.
fn circle(s: &Value, id: &str) -> ([f64; 2], f64) {
    let g = geometry(s, id);
    (xy(&g["center"]), g["radius"].as_f64().unwrap())
}

/// A line's start and end points.
fn line_points(s: &Value, line: &str) -> (String, String) {
    let e = entity(s, line);
    (text(&e["start"]), text(&e["end"]))
}

/// The sketch solves without a conflict.
fn solves(s: &Value) {
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["solved"], true, "{s}");
}

/// A line from `bottom` up to `top`, held vertical, its bottom end fixed:
/// its top end can move only up and down. The top end's id.
fn vertical_line(d: &mut Document<MockKernel>, bottom: [f64; 2], top: [f64; 2]) -> String {
    let line = made(&command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": bottom, "end": top}),
    ));
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "vertical", "line": line}}),
    );
    let (start, end) = line_points(&sketch(d), &line);
    command(
        d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [start]}),
    );
    end
}

/// A circle about `center` with the diameter dimensioned, its centre free.
/// `sketch.add_circle` names the new circle in `curves`.
fn add_circle(d: &mut Document<MockKernel>, center: [f64; 2], diameter: f64) -> String {
    text(
        &command(
            d,
            json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": center,
                   "diameter": diameter}),
        )["curves"][0],
    )
}

/// The Coincident of `point` and `curve`, with the place the curve was
/// picked at when it is given.
fn coincident(d: &mut Document<MockKernel>, point: &str, curve: &str, near: Option<[f64; 2]>) {
    let mut cmd = json!({"cmd": "sketch.add_constraint", "sketch": "F1",
                         "constraint": {"type": "coincident", "point": point, "entity": curve}});
    if let Some(near) = near {
        cmd["near"] = json!(near);
    }
    command(d, cmd);
}

/// A vertical line at x 8 whose top end (8, -25) is below a free circle of
/// radius 20 about the origin, which it crosses at y -18.33 and 18.33: the
/// Coincident (picked at `near`, if given) puts the end at the near
/// crossing, the circle as it was.
fn line_end_on_circle(near: Option<[f64; 2]>) {
    let mut d = with_sketch();
    let c = add_circle(&mut d, [0.0, 0.0], 40.0);
    let end = vertical_line(&mut d, [8.0, -40.0], [8.0, -25.0]);
    let s = sketch(&d);
    solves(&s);
    let (center, r) = circle(&s, &c);
    assert!(dist(center, [0.0, 0.0]) < TOL, "{s}");
    assert!((r - 20.0).abs() < TOL, "{s}");
    assert!(dist(at(&s, &end), [8.0, -25.0]) < TOL, "{s}");
    coincident(&mut d, &end, &c, near);
    let s = sketch(&d);
    solves(&s);
    let near_crossing = [8.0, -(r * r - 64.0).sqrt()];
    assert!(
        dist(at(&s, &end), near_crossing) < TOL,
        "the end is at the near crossing {near_crossing:?}: {s}"
    );
    let (center2, r2) = circle(&s, &c);
    assert!(dist(center2, center) < TOL, "the circle stays: {s}");
    assert!((r2 - r).abs() < TOL, "the circle keeps its size: {s}");
    // Recomputed (the design opened again): the same.
    command(&mut d, json!({"cmd": "recompute"}));
    let s = sketch(&d);
    solves(&s);
    assert!(dist(at(&s, &end), near_crossing) < TOL, "{s}");
    assert!(dist(circle(&s, &c).0, center) < TOL, "{s}");
}

/// From the selection: the command names the point and the circle only.
#[test]
fn a_line_end_goes_to_the_near_crossing_of_a_circle_that_stays() {
    line_end_on_circle(None);
}

/// The Coincident tool's click on the circle's far side: the place is
/// measured from the point, not from the click.
#[test]
fn the_near_crossing_also_when_the_circle_was_picked_at_its_far_side() {
    line_end_on_circle(Some([8.0, 18.33]));
}

/// The circle is the offset of another, both free to move: the end goes to
/// the offset circle's near crossing, and neither circle moves or resizes.
#[test]
fn a_line_end_goes_to_the_near_crossing_of_an_offset_circle() {
    let mut d = with_sketch();
    let base = add_circle(&mut d, [0.0, 0.0], 30.0);
    let result = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [base], "distance": 5}),
    );
    let offset = made(&result);
    let end = vertical_line(&mut d, [6.0, -40.0], [6.0, -25.0]);
    let s = sketch(&d);
    solves(&s);
    let (base_center, base_r) = circle(&s, &base);
    let (center, r) = circle(&s, &offset);
    assert!(dist(center, base_center) < TOL, "{s}");
    assert!(((r - base_r).abs() - 5.0).abs() < TOL, "{s}");
    assert!(r > 6.0, "the line crosses the offset circle: {s}");
    coincident(&mut d, &end, &offset, None);
    let s = sketch(&d);
    solves(&s);
    let near_crossing = [6.0, center[1] - (r * r - (6.0 - center[0]).powi(2)).sqrt()];
    assert!(
        dist(at(&s, &end), near_crossing) < TOL,
        "the end is at the near crossing {near_crossing:?}: {s}"
    );
    for (id, (c, radius)) in [(&base, (base_center, base_r)), (&offset, (center, r))] {
        let (c2, r2) = circle(&s, id);
        assert!(dist(c2, c) < TOL, "{id} stays: {s}");
        assert!((r2 - radius).abs() < TOL, "{id} keeps its size: {s}");
    }
}

/// An ellipse (radii 20 and 10 about the origin, free): the end goes to its
/// near crossing with x 10, y -8.66, and the ellipse keeps its place, size
/// and turn.
#[test]
fn a_line_end_goes_to_the_near_crossing_of_an_ellipse_that_stays() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0], "major": [20, 0],
               "minor_radius": 10}),
    );
    let s = sketch(&d);
    let ellipse = text(
        &s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["geometry"].get("major_radius").is_some())
            .unwrap_or_else(|| panic!("no ellipse in {s}"))["id"],
    );
    let end = vertical_line(&mut d, [10.0, -30.0], [10.0, -20.0]);
    let s = sketch(&d);
    solves(&s);
    let before = geometry(&s, &ellipse);
    coincident(&mut d, &end, &ellipse, None);
    let s = sketch(&d);
    solves(&s);
    let near_crossing = [10.0, -10.0 * 0.75f64.sqrt()];
    assert!(
        dist(at(&s, &end), near_crossing) < TOL,
        "the end is at the near crossing {near_crossing:?}: {s}"
    );
    let after = geometry(&s, &ellipse);
    assert!(
        dist(xy(&after["center"]), xy(&before["center"])) < TOL,
        "{s}"
    );
    for key in ["major_radius", "minor_radius", "rotation"] {
        let (a, b) = (after[key].as_f64().unwrap(), before[key].as_f64().unwrap());
        assert!((a - b).abs() < TOL, "{key} stays: {s}");
    }
}

/// The reporter's case: the top end of an offset's line, dragged down from
/// its source's end, held by Coincident on a fixed circle about the
/// source's end, which the line crosses at y -19.77 and 19.77. The end goes
/// to the near crossing and stays there when the sketch is recomputed.
#[test]
fn a_dragged_end_of_an_offsets_line_goes_to_the_near_crossing() {
    let mut d = with_sketch();
    let source = made(&command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0.0, -60.0], "end": [0.0, 0.0]}),
    ));
    let (a, b) = line_points(&sketch(&d), &source);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [a, b]}),
    );
    let result = command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [source], "distance": 3}),
    );
    let copy = made(&result);
    let s = sketch(&d);
    solves(&s);
    // The copy's end beside the source's top end (0, 0).
    let (start, end) = line_points(&s, &copy);
    let top = if at(&s, &start)[1] > at(&s, &end)[1] {
        start
    } else {
        end
    };
    let x = at(&s, &top)[0];
    assert!((x.abs() - 3.0).abs() < TOL, "{s}");
    assert!(at(&s, &top)[1].abs() < TOL, "{s}");
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": top, "to": [x, -30.0]}),
    );
    let s = sketch(&d);
    solves(&s);
    assert!(
        dist(at(&s, &top), [x, -30.0]) < TOL,
        "the end is dragged: {s}"
    );
    // A circle of radius 20 about the source's end, fixed.
    let c = add_circle(&mut d, [0.0, 0.0], 40.0);
    let center = text(&entity(&sketch(&d), &c)["center"]);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [center]}),
    );
    coincident(&mut d, &top, &c, None);
    let near_crossing = [x, -(400.0 - 9.0f64).sqrt()];
    let s = sketch(&d);
    solves(&s);
    assert!(
        dist(at(&s, &top), near_crossing) < TOL,
        "the end is at the near crossing {near_crossing:?}: {s}"
    );
    command(&mut d, json!({"cmd": "recompute"}));
    let s = sketch(&d);
    solves(&s);
    assert!(dist(at(&s, &top), near_crossing) < TOL, "{s}");
}
