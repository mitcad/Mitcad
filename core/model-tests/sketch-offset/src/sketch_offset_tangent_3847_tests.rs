// SPDX-License-Identifier: MIT
//! Circles tangent to derived offsets of splines (mitcad#3847, GitHub
//! mitcad/Mitcad#1339): Tangent between a drawn circle and the curve Sketch
//! Offset computes from a spline holds the circle on the exact offset of the
//! spline by the distance and its radius, as the spline and the distance
//! change, through undo and redo and in the saved design; a round corner
//! and a line are refused in words, and a contact that can no longer be
//! reached refuses the change and moves nothing.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::sketch::geometry::{Curve2, Nurbs};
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

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("{id} not in {}", s["entities"]))
        .clone()
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("{v} is no id"))
        .to_owned()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let p = entity(s, id)["at"].clone();
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The solved curve of a line, an arc or a spline of the `sketch` query.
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
        _ => Curve2::Nurbs(Nurbs {
            degree: g["degree"].as_u64().unwrap() as usize,
            control: g["control"].as_array().unwrap().iter().map(p).collect(),
            weights: g["weights"].as_array().unwrap().iter().map(f).collect(),
            knots: g["knots"].as_array().unwrap().iter().map(f).collect(),
        }),
    }
}

/// How far a point is from a curve.
fn off(s: &Value, id: &str, p: [f64; 2]) -> f64 {
    curve(s, id).closest(p).1
}

fn tangent(d: &mut Document<MockKernel>, a: &str, b: &str) -> Value {
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": a, "b": b}}),
    )
}

fn circle(d: &mut Document<MockKernel>, center: [f64; 2], radius: f64) -> (String, String) {
    let c = text(
        &command(
            d,
            json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
                   "center": center, "radius": radius}),
        )["made"][0],
    );
    let centre = text(&entity(&sketch(d), &c)["center"]);
    (c, centre)
}

/// An open fitted spline and its offset by 3 to its right (below it): the
/// spline's id, the offset's and its result's.
fn spline_and_offset(d: &mut Document<MockKernel>) -> (String, String, String) {
    command(
        d,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 0], [10, 6], [20, 4], [30, 10]]}),
    );
    let s = sketch(d);
    let spline = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "fitted_spline")
        .map(|e| text(&e["id"]))
        .unwrap();
    let made = command(
        d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [spline], "distance": 3}),
    );
    let offset = text(&made["constraints"][0]);
    let s = sketch(d);
    assert_eq!(s["offsets"][0]["derived"], true);
    let result = text(&s["offsets"][0]["results"][0]);
    (spline, offset, result)
}

/// Where a circle drawn `beyond` the offset's curve starts: `beyond` past
/// the offset at its middle, away from the spline.
fn past_the_offset(s: &Value, spline: &str, result: &str, beyond: f64) -> [f64; 2] {
    let near = curve(s, result).point(0.5);
    let source = curve(s, spline);
    let foot = source.point(source.closest(near).0);
    let gap = dist(near, foot);
    [
        near[0] + (near[0] - foot[0]) * beyond / gap,
        near[1] + (near[1] - foot[1]) * beyond / gap,
    ]
}

/// The circle touches the offset by `distance` from beyond it: its centre
/// at the distance plus its radius from the spline exactly, at its radius
/// from the offset's curve. Each step's values are printed, so a failing
/// run shows the steps before it too.
#[track_caller]
fn assert_touches(
    d: &Document<MockKernel>,
    spline: &str,
    result: &str,
    c: &str,
    centre: &str,
    distance: f64,
) -> [f64; 2] {
    let s = sketch(d);
    let p = at(&s, centre);
    let r = entity(&s, c)["geometry"]["radius"].as_f64().unwrap();
    let from_spline = off(&s, spline, p);
    eprintln!(
        "{}: distance {distance}, centre {p:?}, radius {r}: {from_spline} from the spline, \
         {} from the offset",
        std::panic::Location::caller(),
        off(&s, result, p)
    );
    assert!(
        (from_spline - (distance + r)).abs() < 1e-6,
        "{p:?} radius {r}: {from_spline} from the spline"
    );
    let from_offset = off(&s, result, p);
    assert!(
        (from_offset - r).abs() < 2e-4,
        "{p:?} radius {r}: {from_offset} from the offset"
    );
    p
}

#[test]
fn a_circle_stays_tangent_to_a_spline_offset() {
    let mut d = with_sketch();
    let (spline, offset, result) = spline_and_offset(&mut d);
    let start = past_the_offset(&sketch(&d), &spline, &result, 2.0);
    let (c, centre) = circle(&mut d, start, 1.2);
    let added = tangent(&mut d, &c, &result);
    assert!(
        added["constraints"]
            .as_array()
            .is_some_and(|k| !k.is_empty()),
        "{added}"
    );
    let first = assert_touches(&d, &spline, &result, &c, &centre, 3.0);
    assert!(dist(first, start) < 2.0, "{first:?} from {start:?}");
    // The spline changes its shape.
    let s = sketch(&d);
    let fit = text(&entity(&s, &spline)["points"][2]);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [20, 1]}),
    );
    assert_touches(&d, &spline, &result, &c, &centre, 3.0);
    // The distance changes, back with undo and again with redo.
    command(
        &mut d,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": offset, "distance": 2}),
    );
    assert_touches(&d, &spline, &result, &c, &centre, 2.0);
    command(&mut d, json!({"cmd": "undo"}));
    assert_touches(&d, &spline, &result, &c, &centre, 3.0);
    command(&mut d, json!({"cmd": "redo"}));
    assert_touches(&d, &spline, &result, &c, &centre, 2.0);
    // Saved and opened again, still linked to the offset.
    let mut opened = reopened(&d);
    assert_touches(&opened, &spline, &result, &c, &centre, 2.0);
    command(
        &mut opened,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": offset, "distance": 4}),
    );
    assert_touches(&opened, &spline, &result, &c, &centre, 4.0);
    // A radius set: the circle keeps touching.
    command(
        &mut opened,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "radius", "curve": c}, "value": 2}),
    );
    assert_touches(&opened, &spline, &result, &c, &centre, 4.0);
    let s = sketch(&opened);
    let r = entity(&s, &c)["geometry"]["radius"].as_f64().unwrap();
    assert!((r - 2.0).abs() < 1e-9, "{r}");
}

#[test]
fn a_contact_out_of_reach_refuses_the_change_and_moves_nothing() {
    let mut d = with_sketch();
    // A horizontal line from (0, 0) to (10, 0), its end fixed and its
    // length dimensioned, and a spline on from its end; their offset by 2
    // to the right (below the line).
    let line = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [10, 0]}),
        )["made"][0],
    );
    let end = text(&entity(&sketch(&d), &line)["end"]);
    let spline = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.spline", "sketch": "F1", "points": [end, [20, 5], [30, 0]]}),
        )["made"][0],
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "horizontal", "line": line}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [end]}),
    );
    let length = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": line}, "value": 10}),
    )["dimensions"][0]
        .clone();
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": [line, spline], "distance": 2}),
    );
    let s = sketch(&d);
    assert_eq!(s["offsets"][0]["derived"], true);
    let piece = text(&s["offsets"][0]["results"][0]);
    // A circle about a fixed centre below the middle of the line's offset,
    // its radius free: it touches at x = 5.
    let (c, centre) = circle(&mut d, [5.0, -6.0], 1.0);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [centre]}),
    );
    tangent(&mut d, &c, &piece);
    let s = sketch(&d);
    let r = entity(&s, &c)["geometry"]["radius"].as_f64().unwrap();
    assert!((r - 4.0).abs() < 1e-6, "{r}");
    // An unrelated point.
    let free = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [-20, 30]}),
        )["entities"][0],
    );
    // The line shortened to run from x = 2: the circle still touches its
    // offset at x = 5.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": length,
               "value": 8}),
    );
    let before = sketch(&d);
    let start = text(&entity(&before, &line)["start"]);
    assert!(dist(at(&before, &start), [2.0, 0.0]) < 1e-6, "{before}");
    let r = entity(&before, &c)["geometry"]["radius"].as_f64().unwrap();
    assert!((r - 4.0).abs() < 1e-6, "{r}");
    // To run from x = 7: the part of the offset the circle touched is gone,
    // and the circle cannot follow.
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": length,
               "value": 3}),
    );
    assert!(
        error.contains("the dimensions do not fit the geometry"),
        "{error}"
    );
    let after = sketch(&d);
    assert_eq!(after["entities"], before["entities"]);
    assert_eq!(at(&after, &free), [-20.0, 30.0]);
    let r = entity(&after, &c)["geometry"]["radius"].as_f64().unwrap();
    assert!((r - 4.0).abs() < 1e-6, "{r}");
}

/// A convex outline, counter-clockwise: three lines and a spline arching
/// over the top; the chain of its curves.
fn outline(d: &mut Document<MockKernel>) -> Value {
    let add = |d: &mut Document<MockKernel>, start: Value, end: Value| {
        text(
            &command(
                d,
                json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
            )["made"][0],
        )
    };
    let ends = |d: &Document<MockKernel>, id: &str| {
        let e = entity(&sketch(d), id);
        match e["type"].as_str().unwrap() {
            "fitted_spline" => {
                let list = e["points"].as_array().unwrap().clone();
                (text(&list[0]), text(list.last().unwrap()))
            }
            _ => (text(&e["start"]), text(&e["end"])),
        }
    };
    let bottom = add(d, json!([0, 0]), json!([40, 0]));
    let (b0, b1) = ends(d, &bottom);
    let right = add(d, json!(b1), json!([40, 20]));
    let (_, r1) = ends(d, &right);
    let top = text(
        &command(
            d,
            json!({"cmd": "sketch.spline", "sketch": "F1", "points": [r1, [20, 28], [0, 20]]}),
        )["made"][0],
    );
    let (_, t1) = ends(d, &top);
    let left = add(d, json!(t1), json!(b0));
    json!([bottom, right, top, left])
}

#[test]
fn a_round_corner_and_a_line_are_refused_in_words() {
    let mut d = with_sketch();
    let chain = outline(&mut d);
    // Outward: round corners about the source's corners.
    command(
        &mut d,
        json!({"cmd": "sketch.offset", "sketch": "F1", "curves": chain, "distance": 2}),
    );
    let s = sketch(&d);
    assert_eq!(s["offsets"][0]["derived"], true);
    let corner = text(&s["offsets"][0]["corners"][0]["arc"]);
    let first = text(&s["offsets"][0]["results"][0]);
    let (c, _) = circle(&mut d, [50.0, -10.0], 1.0);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": c, "b": corner}}),
    );
    assert!(error.contains("round corner"), "{error}");
    let line = text(
        &command(
            &mut d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -10], "end": [40, -12]}),
        )["made"][0],
    );
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": line, "b": first}}),
    );
    assert!(error.contains("only a circle or an arc"), "{error}");
    // The circle takes the offset's own curve.
    tangent(&mut d, &c, &first);
}
