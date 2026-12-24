// SPDX-License-Identifier: MIT
//! Horizontal and vertical distances with a stored direction (mitcad#5804):
//! no value is refused for its sign, a negative one puts the point on the
//! other side, a plain negative number is kept as its size with the
//! direction turned around, an older design's signed and unsigned
//! distances open in place, a half turn and a quarter turn keep the values,
//! and angles are taken modulo a whole turn.

use std::f64::consts::{FRAC_PI_2, PI};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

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

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// A new document with an empty Sketch1 (F1).
fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn point_at(s: &Value, id: &str) -> [f64; 2] {
    let e = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"));
    [e["at"][0].as_f64().unwrap(), e["at"][1].as_f64().unwrap()]
}

/// Asserts that point `id` is at `at`.
fn assert_at(s: &Value, id: &str, at: [f64; 2]) {
    let [x, y] = point_at(s, id);
    assert!(
        close(x, at[0]) && close(y, at[1]),
        "{id} at ({x}, {y}), not {at:?}: {s}"
    );
}

/// The id of the point at a position.
fn point_id(s: &Value, at: [f64; 2]) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["type"] == "point"
                && close(e["at"][0].as_f64().unwrap(), at[0])
                && close(e["at"][1].as_f64().unwrap(), at[1])
        })
        .unwrap_or_else(|| panic!("no point at {at:?} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

fn dimension(s: &Value, id: &str) -> Value {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|x| x["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn measured(s: &Value, id: &str) -> f64 {
    dimension(s, id)["measured"].as_f64().unwrap()
}

fn add_dimension(d: &mut Document<MockKernel>, dimension: Value, value: Value) -> String {
    let added = command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "dimension": dimension,
               "value": value}),
    );
    added["dimensions"][0].as_str().unwrap().to_owned()
}

fn set_dimension(d: &mut Document<MockKernel>, id: &str, value: Value) {
    command(
        d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": id, "value": value}),
    );
}

/// The fixed p1 at (0, 0) and a line from it to p3 at `end`, with a
/// horizontal and a vertical distance from p1 to p3 at `values` (added
/// without a direction); returns their ids.
fn ray(d: &mut Document<MockKernel>, end: [f64; 2], values: [Value; 2]) -> [String; 2] {
    command(
        d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
    );
    let line = command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": "p1", "end": end}),
    );
    assert_eq!(line["entities"], json!(["p3", "c2"]), "{line}");
    let [x, y] = values;
    [
        add_dimension(
            d,
            json!({"type": "horizontal_distance", "a": "p1", "b": "p3"}),
            x,
        ),
        add_dimension(
            d,
            json!({"type": "vertical_distance", "a": "p1", "b": "p3"}),
            y,
        ),
    ]
}

#[test]
fn distances_driven_by_cos_and_sin_follow_the_angle_through_every_quadrant() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "r", "value": "50 mm"}),
    );
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "a", "value": "30 deg"}),
    );
    let [h, v] = ray(
        &mut d,
        [40.0, 30.0],
        [json!("r * cos(a)"), json!("r * sin(a)")],
    );
    // Every quadrant in steps and in jumps, on the axes too, and back:
    // x has the sign of cos(a), y of sin(a), and the value its sign.
    for degrees in [
        30.0, 90.0, 120.0, 180.0, 210.0, 270.0, 300.0, 45.0, 225.0, 135.0, 315.0, 30.0,
    ] {
        command(
            &mut d,
            json!({"cmd": "set_parameter", "name": "a", "value": format!("{degrees} deg")}),
        );
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{degrees}: {s}");
        let t = f64::to_radians(degrees);
        let [x, y] = point_at(&s, "p3");
        assert!(
            (x - 50.0 * t.cos()).abs() < 1e-6 && (y - 50.0 * t.sin()).abs() < 1e-6,
            "{degrees}: ({x}, {y})"
        );
        assert!((measured(&s, &h) - 50.0 * t.cos()).abs() < 1e-6, "{s}");
        assert!((measured(&s, &v) - 50.0 * t.sin()).abs() < 1e-6, "{s}");
        // The expression keeps its sign inside it; the direction stays.
        assert_eq!(dimension(&s, &h)["expression"], "r * cos(a)", "{s}");
        assert!(dimension(&s, &h).get("reversed").is_none(), "{s}");
        assert_eq!(dimension(&s, &h)["signed"], true, "{s}");
    }
}

#[test]
fn a_typed_negative_number_puts_the_point_on_the_other_side() {
    let mut d = with_sketch();
    // Drawn to the right and up; typed -20 and 15: the point goes left.
    let [h, v] = ray(&mut d, [30.0, 15.0], [json!(-20), json!(15)]);
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    assert_at(&s, "p3", [-20.0, 15.0]);
    // Kept as its size, the direction turned around.
    assert!(close(measured(&s, &h), 20.0), "{s}");
    assert_eq!(dimension(&s, &h)["reversed"], true, "{s}");
    // Typed as text with a unit too, on an existing dimension: back right.
    set_dimension(&mut d, &h, json!("-25 mm"));
    let s = sketch(&d);
    let [x, _] = point_at(&s, "p3");
    assert!(close(x, 25.0), "{s}");
    assert!(close(measured(&s, &h), 25.0), "{s}");
    assert!(dimension(&s, &h).get("reversed").is_none(), "{s}");
    // A positive value keeps the side it has.
    set_dimension(&mut d, &v, json!(40));
    let [_, y] = point_at(&sketch(&d), "p3");
    assert!(close(y, 40.0));
    set_dimension(&mut d, &v, json!(-40));
    let [_, y] = point_at(&sketch(&d), "p3");
    assert!(close(y, -40.0));
    // An expression keeps its sign inside it: below zero, the other way.
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "w", "value": "12 mm"}),
    );
    set_dimension(&mut d, &h, json!("-w"));
    let s = sketch(&d);
    assert_eq!(dimension(&s, &h)["expression"], "-w", "{s}");
    let [x, _] = point_at(&s, "p3");
    assert!(close(x, -12.0), "{s}");
    assert!(close(measured(&s, &h), -12.0), "{s}");
    // Undo takes the turned direction back with the value.
    command(&mut d, json!({"cmd": "undo"}));
    let [x, _] = point_at(&sketch(&d), "p3");
    assert!(close(x, 25.0));
}

/// The saved design's first sketch feature's dimensions.
fn saved_dimensions(json: &mut Value) -> &mut Vec<Value> {
    json["features"][0]["dimensions"].as_array_mut().unwrap()
}

#[test]
fn an_older_design_s_unsigned_distances_open_in_place() {
    let mut d = with_sketch();
    // Left of p1 and below it.
    let [h, v] = ray(&mut d, [-30.0, -20.0], [json!(30), json!(20)]);
    let mut saved: Value = serde_json::from_str(&d.to_json()).unwrap();
    for dimension in saved_dimensions(&mut saved).iter_mut() {
        // As written before mitcad#5804: the size, no direction.
        assert_eq!(dimension["reversed"], true, "{dimension}");
        let map = dimension.as_object_mut().unwrap();
        map.remove("signed");
        map.remove("reversed");
    }
    let mut loaded = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    loaded.recompute();
    let s = sketch(&loaded);
    assert!(s["error"].is_null(), "{s}");
    assert_at(&s, "p3", [-30.0, -20.0]);
    // The direction read once from the saved positions, and written.
    let mut again: Value = serde_json::from_str(&loaded.to_json()).unwrap();
    for dimension in saved_dimensions(&mut again).iter() {
        assert_eq!(dimension["signed"], true, "{dimension}");
        assert_eq!(dimension["reversed"], true, "{dimension}");
    }
    // A new value moves the point further on its side.
    set_dimension(&mut loaded, &h, json!(45));
    set_dimension(&mut loaded, &v, json!(5));
    let s = sketch(&loaded);
    assert_at(&s, "p3", [-45.0, -5.0]);
}

#[test]
fn an_older_design_s_signed_distances_open_in_place() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.add_point", "sketch": "F1", "at": [0, 0], "fixed": true}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": "p1", "end": [30, 20]}),
    );
    let mut ids = Vec::new();
    for kind in ["horizontal_distance", "vertical_distance"] {
        ids.push(add_dimension(
            &mut d,
            json!({"type": kind, "a": "p1", "b": "p3", "signed": true}),
            json!(25),
        ));
    }
    let (h, v) = (ids[0].clone(), ids[1].clone());
    // A signed dimension saved with a negative number, as older versions
    // wrote one: `b - a` is -25.
    let name = dimension(&sketch(&d), &h)["value"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": name, "value": "-25 mm"}),
    );
    assert_at(&sketch(&d), "p3", [-25.0, 25.0]);
    let mut saved: Value = serde_json::from_str(&d.to_json()).unwrap();
    for dimension in saved_dimensions(&mut saved).iter() {
        assert_eq!(dimension["signed"], true, "{dimension}");
        assert!(dimension.get("reversed").is_none(), "{dimension}");
    }
    let mut loaded = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    loaded.recompute();
    let s = sketch(&loaded);
    assert!(s["error"].is_null(), "{s}");
    assert_at(&s, "p3", [-25.0, 25.0]);
    // The next edit of the sketch keeps the plain negative number as its
    // size the other way round: shown and typed again as 25, in place.
    set_dimension(&mut loaded, &v, json!(30));
    let s = sketch(&loaded);
    assert_at(&s, "p3", [-25.0, 30.0]);
    assert!(close(measured(&s, &h), 25.0), "{s}");
    assert_eq!(dimension(&s, &h)["reversed"], true, "{s}");
    set_dimension(&mut loaded, &h, json!(40));
    assert_at(&sketch(&loaded), "p3", [-40.0, 30.0]);
}

/// A free line from (10, 0) to (40, 0) with a horizontal distance of 30
/// between its ends; returns the start's and end's ids and the dimension.
fn free_line(d: &mut Document<MockKernel>) -> (String, String, String) {
    command(
        d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [10, 0], "end": [40, 0]}),
    );
    let s = sketch(d);
    let (a, b) = (point_id(&s, [10.0, 0.0]), point_id(&s, [40.0, 0.0]));
    let k = add_dimension(
        d,
        json!({"type": "horizontal_distance", "a": a, "b": b}),
        json!(30),
    );
    (a, b, k)
}

#[test]
fn a_half_turn_and_a_quarter_turn_keep_the_value_and_turn_the_direction() {
    let mut d = with_sketch();
    let (a, b, k) = free_line(&mut d);
    // A half turn about the origin: b ends left of a; the direction turns
    // around, so the value 30 still holds there.
    command(
        &mut d,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": ["c1"],
               "rotate": {"center": [0, 0], "angle": PI}}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let (pa, pb) = (point_at(&s, &a), point_at(&s, &b));
    assert!(close(pa[0], -10.0) && close(pb[0], -40.0), "{s}");
    assert_eq!(dimension(&s, &k)["type"], "horizontal_distance", "{s}");
    assert_eq!(dimension(&s, &k)["reversed"], true, "{s}");
    assert!(close(measured(&s, &k), 30.0), "{s}");
    // A bigger value moves b further left.
    set_dimension(&mut d, &k, json!(50));
    let s = sketch(&d);
    let (pa, pb) = (point_at(&s, &a), point_at(&s, &b));
    assert!(close(pa[0] - pb[0], 50.0), "{s}");
    // A quarter turn clockwise: the distance becomes vertical, b above a
    // after the half turn, so the direction turns again.
    command(
        &mut d,
        json!({"cmd": "sketch.move", "sketch": "F1", "entities": ["c1"],
               "rotate": {"center": [0, 0], "angle": -FRAC_PI_2}}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let (pa, pb) = (point_at(&s, &a), point_at(&s, &b));
    assert_eq!(dimension(&s, &k)["type"], "vertical_distance", "{s}");
    assert!(close(pb[1] - pa[1], 50.0), "({pa:?}, {pb:?}) {s}");
    assert!(dimension(&s, &k).get("reversed").is_none(), "{s}");
    assert!(close(measured(&s, &k), 50.0), "{s}");
}

#[test]
fn a_mirror_leaves_the_original_distance_where_it_is() {
    let mut d = with_sketch();
    let (a, b, k) = free_line(&mut d);
    let axis = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, -10], "end": [0, 10]}),
    );
    let axis = axis["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.mirror", "sketch": "F1", "entities": ["c1"], "axis": axis}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    assert_at(&s, &a, [10.0, 0.0]);
    assert_at(&s, &b, [40.0, 0.0]);
    assert!(close(measured(&s, &k), 30.0), "{s}");
    assert!(dimension(&s, &k).get("reversed").is_none(), "{s}");
    // The copy lies on the mirror line's other side.
    point_id(&s, [-40.0, 0.0]);
}

#[test]
fn angles_are_taken_modulo_a_whole_turn() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [40, 0]}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": ["c1"]}),
    );
    let end = point_id(&sketch(&d), [40.0, 0.0]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": end, "end": [50, 10]}),
    );
    let s = sketch(&d);
    let side = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "line")
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .find(|id| id != "c1")
        .unwrap();
    let driving = add_dimension(
        &mut d,
        json!({"type": "angle", "a": "c1", "b": side}),
        json!("45 deg"),
    );
    let driven = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "driven": true,
               "dimension": {"type": "angle", "a": "c1", "b": side}}),
    );
    let driven = driven["dimensions"][0].as_str().unwrap().to_owned();
    // 315 holds 45, -60 holds 60, 400 holds 40.
    for (value, holds) in [("315 deg", 45.0), ("-60 deg", 60.0), ("400 deg", 40.0)] {
        set_dimension(&mut d, &driving, json!(value));
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{value}: {s}");
        assert!(
            close(measured(&s, &driven), f64::to_radians(holds)),
            "{value}: {s}"
        );
    }
}
