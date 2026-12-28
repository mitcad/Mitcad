// SPDX-License-Identifier: MIT
//! The angle of a sketch text in a frame (mitcad#6990): `sketch.edit_text`'s
//! `angle` turns the frame's rectangle and the text about the frame's
//! corner; where a driving angle dimension holds the frame's direction, its
//! value changes; a frame held otherwise is refused in words. A new text
//! takes its frame already turned, and a text without a frame turns about
//! its anchor as before.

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

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

fn only_text(s: &Value) -> &Value {
    let texts = s["texts"].as_array().unwrap();
    assert_eq!(texts.len(), 1, "{s}");
    &texts[0]
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn assert_near(a: [f64; 2], b: [f64; 2], what: &str) {
    assert!(
        (a[0] - b[0]).abs() <= 1e-6 && (a[1] - b[1]).abs() <= 1e-6,
        "{what}: {a:?}, expected {b:?}"
    );
}

fn add_text(doc: &mut Document<MockKernel>, extra: Value) -> String {
    let mut cmd = json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "AB", "height": 5});
    for (k, v) in extra.as_object().unwrap() {
        cmd[k] = v.clone();
    }
    command(doc, cmd)["texts"][0].as_str().unwrap().to_owned()
}

/// A text in a frame 30 mm wide and 10 mm high whose corner is (4, 6),
/// turned by `degrees`.
fn framed_text(doc: &mut Document<MockKernel>, degrees: f64) -> String {
    let (s, c) = degrees.to_radians().sin_cos();
    let diagonal = [4.0 + 30.0 * c - 10.0 * s, 6.0 + 30.0 * s + 10.0 * c];
    add_text(
        doc,
        json!({"frame": {"corner": [4, 6], "diagonal": diagonal},
               "angle": format!("{degrees} deg")}),
    )
}

/// The ids of the frame's corner, x corner and y corner.
fn frame_of(s: &Value) -> Vec<String> {
    let frame: Vec<String> = only_text(s)["frame"]
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p.as_str().unwrap().to_owned())
        .collect();
    assert_eq!(frame.len(), 3, "{s}");
    frame
}

fn point(s: &Value, id: &str) -> [f64; 2] {
    let p = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"));
    xy(&p["at"])
}

/// The frame 30 mm by 10 mm from (4, 6) and its text run at `degrees`.
fn assert_turned(s: &Value, degrees: f64) {
    let frame = frame_of(s);
    let (sin, cos) = degrees.to_radians().sin_cos();
    assert_near(point(s, &frame[0]), [4.0, 6.0], "the frame's corner");
    assert_near(
        point(s, &frame[1]),
        [4.0 + 30.0 * cos, 6.0 + 30.0 * sin],
        &format!("{degrees}: the x corner"),
    );
    assert_near(
        point(s, &frame[2]),
        [4.0 - 10.0 * sin, 6.0 + 10.0 * cos],
        &format!("{degrees}: the y corner"),
    );
    let angle = only_text(s)["angle"].as_f64().unwrap();
    // A half turn is π or -π.
    let off = (angle - degrees.to_radians()).sin().abs()
        + (1.0 - (angle - degrees.to_radians()).cos()).abs();
    assert!(off <= 1e-6, "{degrees}: the text's angle {angle}");
    assert_near(xy(&only_text(s)["at"]), [4.0, 6.0], "the text's place");
}

fn turn(doc: &mut Document<MockKernel>, text: &str, angle: Value) {
    command(
        doc,
        json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": text, "angle": angle}),
    );
}

/// The id of the line whose ends are points `a` and `b`.
fn line_between(s: &Value, a: &str, b: &str) -> String {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| {
            e["type"] == "line"
                && ((e["start"] == a && e["end"] == b) || (e["start"] == b && e["end"] == a))
        })
        .unwrap_or_else(|| panic!("no line from {a} to {b} in {s}"))["id"]
        .as_str()
        .unwrap()
        .to_owned()
}

/// A fixed line along the x axis' direction, drawn to the right or to the
/// left, and a driving angle dimension of `value` from it to the bottom
/// side of the text's frame; returns the dimension's id.
fn dimensioned(doc: &mut Document<MockKernel>, to_right: bool, value: &str) -> String {
    let (start, end) = if to_right {
        ([0, -20], [40, -20])
    } else {
        ([40, -20], [0, -20])
    };
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    );
    let line = made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find_map(|e| e.as_str().filter(|e| e.starts_with('c')))
        .unwrap()
        .to_owned();
    command(
        doc,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [line]}),
    );
    let s = sketch(doc);
    let frame = frame_of(&s);
    let bottom = line_between(&s, &frame[0], &frame[1]);
    // The frame's corner stays where it is whatever the dimension turns.
    command(
        doc,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [frame[0]]}),
    );
    let made = command(
        doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "angle", "a": line, "b": bottom}, "value": value}),
    );
    made["dimensions"][0].as_str().unwrap().to_owned()
}

/// The angle the dimension measures, in degrees.
fn measured(s: &Value, dimension: &str) -> f64 {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == dimension)
        .unwrap_or_else(|| panic!("no {dimension} in {s}"))["measured"]
        .as_f64()
        .unwrap()
        .to_degrees()
}

#[test]
fn a_new_text_takes_its_frame_turned() {
    let mut d = with_sketch();
    framed_text(&mut d, 30.0);
    assert_turned(&sketch(&d), 30.0);
}

#[test]
fn an_angle_turns_the_frame_and_its_text_about_the_corner() {
    let mut d = with_sketch();
    let t = framed_text(&mut d, 0.0);
    assert_turned(&sketch(&d), 0.0);
    // Square to the axes (the sides' Horizontal and Vertical change
    // places), upside down, off the axes, and back; one undo step each.
    let turns = [90.0, 180.0, 30.0, 215.0, 0.0];
    for degrees in turns {
        turn(&mut d, &t, json!(format!("{degrees} deg")));
        assert_turned(&sketch(&d), degrees);
        let conflicts = sketch(&d)["conflicts"].clone();
        assert!(
            conflicts.as_array().is_none_or(|c| c.is_empty()),
            "{degrees}: {conflicts}"
        );
    }
    command(&mut d, json!({"cmd": "undo"}));
    assert_turned(&sketch(&d), 215.0);
    // The rest of the text is as it was, and it still has its frame.
    let s = sketch(&d);
    assert_eq!(only_text(&s)["text"], "AB");
    assert_eq!(only_text(&s)["height"].as_f64(), Some(5.0));
}

#[test]
fn a_driving_angle_dimension_takes_the_angle() {
    // The other line drawn either way: the dimension measures the angle
    // between the directions or its supplement.
    for to_right in [true, false] {
        let mut d = with_sketch();
        let t = framed_text(&mut d, 20.0);
        let k = dimensioned(&mut d, to_right, "20 deg");
        assert_turned(&sketch(&d), 20.0);
        for degrees in [50.0, 110.0, 35.0] {
            turn(&mut d, &t, json!(format!("{degrees} deg")));
            let s = sketch(&d);
            assert_turned(&s, degrees);
            let value = measured(&s, &k);
            assert!(
                (value - degrees).abs() <= 1e-6,
                "{to_right}, {degrees}: the dimension measures {value}"
            );
        }
        assert_eq!(sketch(&d)["dimensions"].as_array().unwrap().len(), 1);
    }
}

#[test]
fn an_expression_goes_to_the_angle_dimension() {
    let mut d = with_sketch();
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "Slope", "expression": "35 deg"}),
    );
    let t = framed_text(&mut d, 20.0);
    dimensioned(&mut d, true, "20 deg");
    turn(&mut d, &t, json!("Slope"));
    assert_turned(&sketch(&d), 35.0);
    // The dimension follows the parameter, and the frame the dimension.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "Slope", "expression": "60 deg"}),
    );
    let s = sketch(&d);
    let frame = frame_of(&s);
    let (corner, side) = (point(&s, &frame[0]), point(&s, &frame[1]));
    let direction = (side[1] - corner[1])
        .atan2(side[0] - corner[0])
        .to_degrees();
    assert!((direction - 60.0).abs() <= 1e-6, "the frame at {direction}");
}

#[test]
fn a_frame_held_otherwise_is_refused_and_stays() {
    let mut d = with_sketch();
    let t = framed_text(&mut d, 0.0);
    let frame = frame_of(&sketch(&d));
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [frame[0], frame[1]]}),
    );
    let before = d.to_json();
    let error = d
        .command(
            &json!({"cmd": "sketch.edit_text", "sketch": "F1", "id": t, "angle": "30 deg"})
                .to_string(),
        )
        .map(|r| panic!("must fail, got {r}"))
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("the text's frame cannot turn to this angle"),
        "{error}"
    );
    assert_eq!(d.to_json(), before, "nothing changed");
}

#[test]
fn a_text_without_a_frame_turns_about_its_anchor() {
    let mut d = with_sketch();
    let t = add_text(&mut d, json!({"at": [5, 7]}));
    turn(&mut d, &t, json!("30 deg"));
    let s = sketch(&d);
    assert_near(xy(&only_text(&s)["at"]), [5.0, 7.0], "the anchor");
    let angle = only_text(&s)["angle"].as_f64().unwrap();
    assert!((angle - 30f64.to_radians()).abs() <= 1e-9, "angle {angle}");
}
