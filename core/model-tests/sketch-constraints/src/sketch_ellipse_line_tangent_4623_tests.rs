// SPDX-License-Identifier: MIT
//! Tangent between a line and a full ellipse (mitcad#4623, cloud report
//! #1819), with the mock kernel: a fresh line by a tilted ellipse takes a
//! Tangent in either selection order and comes to touch the ellipse on the
//! side it is on, near where it was; it keeps that side when the ellipse's
//! minor radius changes and when the line is dragged, and the sketch
//! undoes, redoes, saves and opens with the line still touching. A line
//! whose end a Coincident holds on the ellipse is tangent at that end,
//! one degree of freedom less. Before, the sketch refused any tangent of
//! a line and an ellipse.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

use std::f64::consts::PI;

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

fn dot(a: [f64; 2], b: [f64; 2]) -> f64 {
    a[0] * b[0] + a[1] * b[1]
}

fn length(a: [f64; 2]) -> f64 {
    a[0].hypot(a[1])
}

fn wrap(t: f64) -> f64 {
    (t + PI).rem_euclid(2.0 * PI) - PI
}

/// An ellipse of the sketch: centre, major semi-axis and minor semi-axis
/// (the major one turned left).
struct Oval {
    c: [f64; 2],
    a: [f64; 2],
    b: [f64; 2],
}

fn oval(s: &Value, ellipse: &str) -> Oval {
    let e = entity(s, ellipse);
    let c = at(s, &id(&e["center"]));
    let a = sub(at(s, &id(&e["major"])), c);
    let k = e["minor_radius"].as_f64().unwrap() / length(a);
    Oval {
        c,
        a,
        b: [-a[1] * k, a[0] * k],
    }
}

impl Oval {
    fn at(&self, t: f64) -> [f64; 2] {
        [
            self.c[0] + self.a[0] * t.cos() + self.b[0] * t.sin(),
            self.c[1] + self.a[1] * t.cos() + self.b[1] * t.sin(),
        ]
    }

    fn tangent(&self, t: f64) -> [f64; 2] {
        let d = [
            -self.a[0] * t.sin() + self.b[0] * t.cos(),
            -self.a[1] * t.sin() + self.b[1] * t.cos(),
        ];
        [d[0] / length(d), d[1] / length(d)]
    }
}

/// A line's ends as ids.
fn line_ends(s: &Value, line: &str) -> (String, String) {
    let e = entity(s, line);
    (id(&e["start"]), id(&e["end"]))
}

/// How the line lies against the ellipse: the gap between the line and
/// the ellipse's nearer side (0 when it touches), the side of the line the
/// centre is on (+1 left of its direction) and the ellipse's parameter
/// where it comes nearest to the line.
fn contact(s: &Value, ellipse: &str, line: &str) -> (f64, f64, f64) {
    let o = oval(s, ellipse);
    let (p, q) = line_ends(s, line);
    let (p, q) = (at(s, &p), at(s, &q));
    let u = sub(q, p);
    let n = [-u[1] / length(u), u[0] / length(u)];
    let (na, nb) = (dot(n, o.a), dot(n, o.b));
    let amp = na.hypot(nb);
    let dc = dot(n, sub(o.c, p));
    let far = nb.atan2(na);
    if dc > 0.0 {
        ((dc - amp).abs(), 1.0, wrap(far + PI))
    } else {
        ((dc + amp).abs(), -1.0, far)
    }
}

/// The sketch solves, nothing redundant, and the line touches the
/// ellipse with the centre on `side` of it, near the parameter `t`.
fn assert_touching(s: &Value, ellipse: &str, line: &str, side: f64, t: f64, what: &str) -> f64 {
    assert!(s["error"].is_null(), "{what}: {s}");
    assert_eq!(s["redundant"], json!([]), "{what}: {s}");
    let (gap, now, contact_t) = contact(s, ellipse, line);
    assert!(gap <= TOL, "{what}: the line is {gap} off the ellipse: {s}");
    assert_eq!(
        now, side,
        "{what}: the line went over to the other side: {s}"
    );
    assert!(
        wrap(contact_t - t).abs() < 1.0,
        "{what}: the contact jumped from {t} to {contact_t}: {s}"
    );
    contact_t
}

/// The tilted ellipse: centre at the origin, major radius 20 at 30
/// degrees, minor radius 10 held by a dimension (returned with the
/// ellipse); its centre and major point fixed.
fn tilted_ellipse(d: &mut Document<MockKernel>) -> (String, Value) {
    let (sin, cos) = (PI / 6.0).sin_cos();
    let made = command(
        d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
               "major": [20.0 * cos, 20.0 * sin], "minor_radius": 10}),
    );
    let ellipse = id(&made["made"][0]);
    let s = sketch(d);
    let e = entity(&s, &ellipse);
    command(
        d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1",
               "entities": [e["center"].clone(), e["major"].clone()]}),
    );
    let dimension = command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "minor_radius", "ellipse": ellipse}, "value": 10}),
    )["dimensions"][0]
        .clone();
    assert!(dimension.is_string(), "{dimension}");
    (ellipse, dimension)
}

/// A line 16 long 3 outside the ellipse's point at the parameter `t0`,
/// turned 10 degrees from its tangent there.
fn line_by(d: &mut Document<MockKernel>, ellipse: &str, t0: f64) -> String {
    let o = oval(&sketch(d), ellipse);
    let (p, u) = (o.at(t0), o.tangent(t0));
    let n = [u[1], -u[0]];
    let (sin, cos) = 10f64.to_radians().sin_cos();
    let v = [u[0] * cos - u[1] * sin, u[0] * sin + u[1] * cos];
    let m = [p[0] + 3.0 * n[0], p[1] + 3.0 * n[1]];
    let made = command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1",
               "start": [m[0] - 8.0 * v[0], m[1] - 8.0 * v[1]],
               "end": [m[0] + 8.0 * v[0], m[1] + 8.0 * v[1]]}),
    );
    id(&made["made"][0])
}

fn reopened(d: &Document<MockKernel>) -> Document<MockKernel> {
    let json = d.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

#[test]
fn a_fresh_line_and_a_tilted_ellipse_touch_in_either_order() {
    for line_first in [true, false] {
        let mut d = with_sketch();
        let (ellipse, minor) = tilted_ellipse(&mut d);
        let t0 = 2.0;
        let line = line_by(&mut d, &ellipse, t0);
        let before = sketch(&d);
        // The nearer side and where the ellipse runs along the line there.
        let (_, side, nearer) = contact(&before, &ellipse, &line);
        let free = before["dof"].as_i64().unwrap();
        let (a, b) = if line_first {
            (&line, &ellipse)
        } else {
            (&ellipse, &line)
        };
        let added = constrain(&mut d, json!({"type": "tangent", "a": a, "b": b}));
        assert!(
            added["constraints"]
                .as_array()
                .is_some_and(|k| !k.is_empty()),
            "{added}"
        );
        let what = if line_first {
            "line first"
        } else {
            "ellipse first"
        };
        let s = sketch(&d);
        let mut t = assert_touching(&s, &ellipse, &line, side, nearer, what);
        assert_eq!(s["dof"].as_i64().unwrap(), free - 1, "{what}: {s}");

        // The ellipse changes: the line follows on its side.
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": minor,
                   "value": 13}),
        );
        t = assert_touching(&sketch(&d), &ellipse, &line, side, t, "minor radius 13");

        // The line dragged by its start, a little towards the ellipse.
        let s = sketch(&d);
        let (start, _) = line_ends(&s, &line);
        let p = at(&s, &start);
        let to = [p[0] - 0.15 * p[0] + 1.0, p[1] - 0.15 * p[1] - 0.5];
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": start, "to": to}),
        );
        let dragged = sketch(&d);
        let t_dragged = assert_touching(&dragged, &ellipse, &line, side, t, "dragged");
        assert!(
            length(sub(at(&dragged, &start), p)) > 1e-3,
            "the drag moved nothing: {dragged}"
        );

        // Undo and redo the drag; saved and opened again.
        command(&mut d, json!({"cmd": "undo"}));
        let undone = sketch(&d);
        assert_touching(&undone, &ellipse, &line, side, t, "undone");
        assert!(length(sub(at(&undone, &start), p)) < 1e-6, "{undone}");
        command(&mut d, json!({"cmd": "redo"}));
        let redone = sketch(&d);
        assert_touching(&redone, &ellipse, &line, side, t_dragged, "redone");
        assert!(
            length(sub(at(&redone, &start), at(&dragged, &start))) < 1e-6,
            "{redone}"
        );
        let opened = reopened(&d);
        let s = sketch(&opened);
        assert_touching(&s, &ellipse, &line, side, t_dragged, "opened again");
        assert_eq!(s["dof"].as_i64().unwrap(), free - 1, "opened again: {s}");
        assert!(
            length(sub(at(&s, &start), at(&dragged, &start))) < 1e-6,
            "opened again: {s}"
        );
    }
}

#[test]
fn a_line_whose_end_is_held_on_the_ellipse_is_tangent_at_that_end() {
    let mut d = with_sketch();
    let (ellipse, minor) = tilted_ellipse(&mut d);
    let o = oval(&sketch(&d), &ellipse);
    // From the ellipse's point at the parameter 1, out at 40 degrees to
    // its tangent there.
    let p = o.at(1.0);
    let u = o.tangent(1.0);
    let (sin, cos) = 40f64.to_radians().sin_cos();
    let v = [u[0] * cos - u[1] * sin, u[0] * sin + u[1] * cos];
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": p,
               "end": [p[0] + 12.0 * v[0], p[1] + 12.0 * v[1]]}),
    );
    let line = id(&made["made"][0]);
    let (end, far) = line_ends(&sketch(&d), &line);
    constrain(
        &mut d,
        json!({"type": "coincident", "point": end, "entity": ellipse}),
    );
    let free = sketch(&d)["dof"].as_i64().unwrap();
    constrain(&mut d, json!({"type": "tangent", "a": ellipse, "b": line}));
    let check = |d: &Document<MockKernel>, what: &str| {
        let s = sketch(d);
        assert!(s["error"].is_null(), "{what}: {s}");
        assert_eq!(s["redundant"], json!([]), "{what}: {s}");
        let o = oval(&s, &ellipse);
        let q = at(&s, &end);
        // The end in the ellipse's own axes, its parameter there.
        let r = sub(q, o.c);
        let (x, y) = (dot(r, o.a) / dot(o.a, o.a), dot(r, o.b) / dot(o.b, o.b));
        assert!(
            (x * x + y * y - 1.0).abs() <= TOL,
            "{what}: the end is off the ellipse: {s}"
        );
        let tangent = o.tangent(y.atan2(x));
        let w = sub(at(&s, &far), q);
        let cross = (tangent[0] * w[1] - tangent[1] * w[0]) / length(w);
        assert!(
            cross.abs() <= TOL,
            "{what}: the line leaves the tangent: {s}"
        );
        s
    };
    let s = check(&d, "tangent");
    // The end slides along the ellipse, the far end along the tangent.
    assert_eq!(s["dof"].as_i64().unwrap(), free - 1, "{s}");
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": minor,
               "value": 7}),
    );
    check(&d, "minor radius 7");
    let to = [at(&s, &far)[0] + 2.0, at(&s, &far)[1] + 3.0];
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": far, "to": to}),
    );
    check(&d, "dragged");
    let opened = reopened(&d);
    let s = check(&opened, "opened again");
    assert_eq!(s["dof"].as_i64().unwrap(), free - 1, "{s}");
}
