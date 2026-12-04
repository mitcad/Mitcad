// SPDX-License-Identifier: MIT
//! Tangent between an ellipse and a circular arc (mitcad#3235, GitHub
//! mitcad/Mitcad#915), with the mock kernel: a tilted ellipse and a 3-Point
//! Arc whose start is held on the ellipse by a coincident take a Tangent in
//! either selection order, and the arc then leaves the ellipse tangentially
//! at its start, also after its radius changes. Before, the sketch refused
//! any tangent with an ellipse.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn constrain(d: &mut Document<MockKernel>, constraint: Value) -> Value {
    command(
        d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint}),
    )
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

fn id(v: &Value) -> String {
    v.as_str().unwrap().to_owned()
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    let p = &entity(s, id)["at"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn sub(a: [f64; 2], b: [f64; 2]) -> [f64; 2] {
    [a[0] - b[0], a[1] - b[1]]
}

fn length(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

/// The ellipse of the report, tilted: centre at the origin, major radius
/// 20 at 30 degrees, minor radius 10. Its id and its point at the
/// parameter 1.
fn tilted_ellipse(d: &mut Document<MockKernel>) -> (String, [f64; 2]) {
    let (sin, cos) = (std::f64::consts::PI / 6.0).sin_cos();
    let made = command(
        d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
               "major": [20.0 * cos, 20.0 * sin], "minor_radius": 10}),
    );
    let ellipse = id(&made["made"][0]);
    let (major, minor) = ([20.0 * cos, 20.0 * sin], [-10.0 * sin, 10.0 * cos]);
    let (s1, c1) = 1f64.sin_cos();
    let p = [major[0] * c1 + minor[0] * s1, major[1] * c1 + minor[1] * s1];
    (ellipse, p)
}

/// A 3-Point Arc from `from` through `from` + (4, 5) to `from` + (9, 7),
/// its end at `from` held on `ellipse` by a coincident: the arc's id and
/// that end (the arc keeps its ends counter-clockwise, so that may be its
/// end).
fn arc_on(d: &mut Document<MockKernel>, ellipse: &str, from: [f64; 2]) -> (String, String) {
    let made = command(
        d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": from, "through": [from[0] + 4.0, from[1] + 5.0],
               "end": [from[0] + 9.0, from[1] + 7.0]}),
    );
    let arc = id(&made["made"][0]);
    let s = sketch(d);
    let e = entity(&s, &arc);
    let start = [id(&e["start"]), id(&e["end"])]
        .into_iter()
        .min_by(|a, b| {
            let (da, db) = (length(sub(at(&s, a), from)), length(sub(at(&s, b), from)));
            da.total_cmp(&db)
        })
        .unwrap();
    constrain(
        d,
        json!({"type": "coincident", "point": start, "entity": ellipse}),
    );
    (arc, start)
}

/// The sketch solves with nothing redundant, `start` lies on the ellipse
/// and the arc's radius there is square to the ellipse's tangent: the arc
/// leaves the ellipse tangentially at its start.
fn assert_tangent_at_start(d: &Document<MockKernel>, ellipse: &str, arc: &str, start: &str) {
    let s = sketch(d);
    assert!(s["error"].is_null(), "{s}");
    assert_eq!(s["redundant"], json!([]), "{s}");
    let e = entity(&s, ellipse);
    let c = at(&s, &id(&e["center"]));
    let axis = sub(at(&s, &id(&e["major"])), c);
    let (big, minor) = (length(axis), e["minor_radius"].as_f64().unwrap());
    let u = [axis[0] / big, axis[1] / big];
    let v = [-u[1], u[0]];
    // The start in the ellipse's own axes, and its parameter there.
    let d = sub(at(&s, start), c);
    let (x, y) = (
        (d[0] * u[0] + d[1] * u[1]) / big,
        (d[0] * v[0] + d[1] * v[1]) / minor,
    );
    assert!(
        (x * x + y * y - 1.0).abs() <= 1e-6,
        "the start is off the ellipse: {s}"
    );
    let t = y.atan2(x);
    let tangent = [
        -big * t.sin() * u[0] + minor * t.cos() * v[0],
        -big * t.sin() * u[1] + minor * t.cos() * v[1],
    ];
    let centre = at(&s, &id(&entity(&s, arc)["center"]));
    let radius = sub(at(&s, start), centre);
    let cos =
        (radius[0] * tangent[0] + radius[1] * tangent[1]) / (length(radius) * length(tangent));
    assert!(
        cos.abs() <= 1e-6,
        "the radius {radius:?} at the start is not square to the ellipse: {s}"
    );
}

#[test]
fn an_arc_starting_on_a_tilted_ellipse_takes_a_tangent_in_either_order() {
    for arc_first in [true, false] {
        let mut d = with_sketch();
        let (ellipse, p) = tilted_ellipse(&mut d);
        let (arc, start) = arc_on(&mut d, &ellipse, p);
        let (a, b) = if arc_first {
            (&arc, &ellipse)
        } else {
            (&ellipse, &arc)
        };
        let added = constrain(&mut d, json!({"type": "tangent", "a": a, "b": b}));
        assert!(
            added["constraints"]
                .as_array()
                .is_some_and(|k| !k.is_empty()),
            "{added}"
        );
        assert_tangent_at_start(&d, &ellipse, &arc, &start);
    }
}

#[test]
fn the_arc_stays_tangent_at_its_start_when_its_radius_changes() {
    let mut d = with_sketch();
    let (ellipse, p) = tilted_ellipse(&mut d);
    let (arc, start) = arc_on(&mut d, &ellipse, p);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [ellipse]}),
    );
    constrain(&mut d, json!({"type": "tangent", "a": arc, "b": ellipse}));
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "radius", "curve": arc}, "value": 6}),
    );
    assert_tangent_at_start(&d, &ellipse, &arc, &start);
    let dimension = made["dimensions"][0].clone();
    assert!(dimension.is_string(), "{made}");
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": dimension,
               "value": 15}),
    );
    assert_tangent_at_start(&d, &ellipse, &arc, &start);
    let s = sketch(&d);
    let centre = at(&s, &id(&entity(&s, &arc)["center"]));
    assert!(
        (length(sub(at(&s, &start), centre)) - 15.0).abs() <= 1e-6,
        "the radius did not follow: {s}"
    );
}
