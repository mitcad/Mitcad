// SPDX-License-Identifier: MIT
//! Tangent and normal arcs from a point where two curves meet (mitcad#6010,
//! cloud report #2323): `sketch.arc` continued the first curve in the
//! sketch that ends at `from`, so an arc drawn to the other side of the
//! joint left along the wrong curve and looped round. Without `curve` it
//! now continues the curve leaving `from` nearest the way to `end`; with
//! `curve` that curve. The tangent constraint (a normal arc's hold) goes to
//! the chosen curve; a point with one curve keeps it whatever the end.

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

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6
}

/// The id of the point at `p`.
fn point_at(s: &Value, p: [f64; 2]) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["type"] == "point" && {
                let v = &e["at"];
                near([v[0].as_f64().unwrap(), v[1].as_f64().unwrap()], p)
            }
        })
        .unwrap_or_else(|| panic!("no point at {p:?} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// The unit direction the arc `arc` runs into itself from its end `from`.
fn into_arc(s: &Value, arc: &str, from: &str) -> [f64; 2] {
    let e = entity(s, arc);
    let c = at(s, e["center"].as_str().unwrap());
    let p = at(s, from);
    let r = ((p[0] - c[0]).powi(2) + (p[1] - c[1]).powi(2)).sqrt();
    // Counter-clockwise from the start.
    let t = [-(p[1] - c[1]) / r, (p[0] - c[0]) / r];
    if e["start"] == from {
        t
    } else {
        assert_eq!(e["end"], from, "{arc} does not end at {from}: {e}");
        [-t[0], -t[1]]
    }
}

/// The constraints of `kind` between the curves `a` and `b`.
fn tangents_between(s: &Value, a: &str, b: &str) -> usize {
    s["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|c| {
            c["type"] == "tangent" && ((c["a"] == a && c["b"] == b) || (c["a"] == b && c["b"] == a))
        })
        .count()
}

/// Two half circles joined smoothly at (0, 0): `left`, made first, from
/// (0, 0) over the top round (-10, 0) to (-20, 0), leaving (0, 0)
/// downward when continued; `right` from (0, 0) under (10, 0) to (20, 0),
/// leaving (0, 0) upward when continued. The joint's point and the arcs.
fn joint() -> (Document<MockKernel>, String, String, String) {
    let mut d = with_sketch();
    let left = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": [0, 0], "through": [-10, 10], "end": [-20, 0]}),
    );
    let left = left["made"][0].as_str().unwrap().to_owned();
    let p = point_at(&sketch(&d), [0.0, 0.0]);
    let right = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": p, "through": [10, -10], "end": [20, 0]}),
    );
    let right = right["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    // Continued past the joint: `left` goes on downward, `right` upward.
    let l = into_arc(&s, &left, &p);
    let r = into_arc(&s, &right, &p);
    assert!(
        near(l, [0.0, 1.0]) && near(r, [0.0, -1.0]),
        "{l:?} {r:?}: {s}"
    );
    (d, p, left, right)
}

#[test]
fn a_tangent_arc_from_a_joint_continues_the_curve_on_the_side_it_ends() {
    // Ended up and to the right: it continues `right` (it leaves upward),
    // though `left` is first in the sketch.
    let (mut d, p, left, right) = joint();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": p, "end": [10, 20]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    assert!(near(into_arc(&s, &arc, &p), [0.0, 1.0]), "{s}");
    assert_eq!(
        tangents_between(&s, &arc, &right),
        1,
        "{}",
        s["constraints"]
    );
    assert_eq!(tangents_between(&s, &arc, &left), 0, "{}", s["constraints"]);
    // Its centre on the joint's normal (the x axis) and its end where given:
    // (10, 20) and (0, 0) from (25, 0), radius 25.
    let e = entity(&s, &arc);
    assert!(
        near(at(&s, e["center"].as_str().unwrap()), [25.0, 0.0]),
        "{e}"
    );

    // Ended down and to the left: it continues `left` (it leaves downward).
    let (mut d, p, left, right) = joint();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": p, "end": [-10, -20]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    assert!(near(into_arc(&s, &arc, &p), [0.0, -1.0]), "{s}");
    assert_eq!(tangents_between(&s, &arc, &left), 1, "{}", s["constraints"]);
    assert_eq!(
        tangents_between(&s, &arc, &right),
        0,
        "{}",
        s["constraints"]
    );
}

#[test]
fn a_tangent_arc_continues_the_curve_it_names() {
    // `curve` overrides the end's side: from `left`, leaving downward,
    // round to (10, 20) above.
    let (mut d, p, left, right) = joint();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": p,
               "curve": left, "end": [10, 20]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    assert!(near(into_arc(&s, &arc, &p), [0.0, -1.0]), "{s}");
    assert_eq!(tangents_between(&s, &arc, &left), 1, "{}", s["constraints"]);
    assert_eq!(
        tangents_between(&s, &arc, &right),
        0,
        "{}",
        s["constraints"]
    );
    // A curve that does not end there is refused, in words.
    let s = sketch(&d);
    let far = point_at(&s, [-20.0, 0.0]);
    let error = rejected(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": far,
               "curve": right, "end": [-30, 10]}),
    );
    assert!(error.contains("does not end at"), "{error}");
}

#[test]
fn a_point_with_one_curve_keeps_it_whatever_the_end() {
    // The end behind the line: the arc still leaves along the line (+x)
    // and loops back, as before.
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [10, 0]}),
    );
    let s = sketch(&d);
    let p = point_at(&s, [10.0, 0.0]);
    let line = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["type"] == "line" && e["axis"].is_null())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "tangent", "from": p, "end": [0, 10]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    assert!(near(into_arc(&s, &arc, &p), [1.0, 0.0]), "{s}");
    assert_eq!(tangents_between(&s, &arc, &line), 1, "{}", s["constraints"]);
}

#[test]
fn a_normal_arc_from_a_joint_is_held_to_the_curve_it_names_or_is_drawn_from() {
    // An arc first, ending at (10, 0) and continued there downward, then a
    // line from (0, 0) to the same point, continued there along +x.
    let mut d = with_sketch();
    let arc = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": [10, 0], "through": [15, 5], "end": [20, 0]}),
    );
    assert!(arc["made"][0].is_string(), "{arc}");
    let p = point_at(&sketch(&d), [10.0, 0.0]);
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": p}),
    );
    let line = line["made"][0].as_str().unwrap().to_owned();
    // Named: square to the line, its centre on the line's x axis at
    // (27, 0) (through (10, 0) and (12, -8)), held there by a coincident;
    // unnamed, that end would take the arc, which leaves downward.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "normal", "from": p,
               "curve": line, "end": [12, -8]}),
    );
    let normal = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    let center = entity(&s, &normal)["center"].as_str().unwrap().to_owned();
    assert!(near(at(&s, &center), [27.0, 0.0]), "{s}");
    assert_eq!(construction_lines(&s), 0, "{s}");
    assert!(
        s["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["type"] == "coincident" && c["point"] == center && c["entity"] == line),
        "{}",
        s["constraints"]
    );
    // Unnamed, ended along +x: the line too (the arc is first in the
    // sketch); through (10, 0) and (20, -5), centre (16.25, 0).
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "three_point",
               "start": [10, 0], "through": [15, 5], "end": [20, 0]}),
    );
    let p = point_at(&sketch(&d), [10.0, 0.0]);
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": p}),
    );
    let line = line["made"][0].as_str().unwrap().to_owned();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "normal", "from": p, "end": [20, -5]}),
    );
    let normal = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    let center = entity(&s, &normal)["center"].as_str().unwrap().to_owned();
    assert!(near(at(&s, &center), [16.25, 0.0]), "{s}");
    assert!(
        s["constraints"]
            .as_array()
            .unwrap()
            .iter()
            .any(|c| c["type"] == "coincident" && c["point"] == center && c["entity"] == line),
        "{}",
        s["constraints"]
    );
    // No construction radius of the arc: it was not the one continued.
    assert_eq!(construction_lines(&s), 0, "{s}");
}

/// The sketch's construction lines (not its axes).
fn construction_lines(s: &Value) -> usize {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line" && e["construction"] == true && e["axis"].is_null())
        .count()
}
