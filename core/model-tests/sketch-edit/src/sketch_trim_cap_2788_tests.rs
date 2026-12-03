// SPDX-License-Identifier: MIT
//! Sketch Trim of a circle's cap cut off by a chord whose ends are held on
//! the circle (mitcad#2788), through the api: after the circle's diameter
//! parameter changed (the sketch's stored positions are then not those
//! shown), one click on the cap removes it between the chord's ends, the
//! lower arc and the chord stay where they were shown, and one undo brings
//! the circle back.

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

fn entities(s: &Value) -> &Vec<Value> {
    s["entities"].as_array().unwrap()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    entities(s)
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn text(v: &Value) -> String {
    v.as_str().unwrap().to_owned()
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn at(s: &Value, id: &str) -> [f64; 2] {
    xy(&entity(s, id)["at"])
}

fn dist(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// The id of the one curve of a type.
fn curve_of_type(s: &Value, kind: &str) -> String {
    let found: Vec<&Value> = entities(s).iter().filter(|e| e["type"] == kind).collect();
    assert_eq!(found.len(), 1, "one {kind} in {s}");
    text(&found[0]["id"])
}

/// Every point's id and position.
fn points(s: &Value) -> Vec<(String, [f64; 2])> {
    entities(s)
        .iter()
        .filter(|e| e["type"] == "point")
        .map(|e| (text(&e["id"]), xy(&e["at"])))
        .collect()
}

#[test]
fn one_click_on_the_cap_removes_it_and_keeps_the_chord() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "dia", "expression": "40 mm"}),
    );
    // A circle about a fixed centre, its diameter the parameter.
    command(
        &mut d,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": "dia"}),
    );
    let s = sketch(&d);
    let circle = curve_of_type(&s, "circle");
    let centre = text(&entity(&s, &circle)["center"]);
    // A level chord 8 mm above the centre, both ends held on the circle.
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [-18, 8], "end": [18, 8]}),
    );
    let chord = text(&made["made"][0]);
    let s = sketch(&d);
    let (left, right) = (
        text(&entity(&s, &chord)["start"]),
        text(&entity(&s, &chord)["end"]),
    );
    for constraint in [
        json!({"type": "coincident", "point": left, "entity": circle}),
        json!({"type": "coincident", "point": right, "entity": circle}),
        json!({"type": "horizontal", "line": chord}),
    ] {
        command(
            &mut d,
            json!({"cmd": "sketch.add_constraint", "sketch": "F1", "constraint": constraint}),
        );
    }
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "value": 8,
               "dimension": {"type": "vertical_distance", "a": centre, "b": left}}),
    );
    // The diameter changed outside the sketch: shown at 49 mm, stored as
    // drawn at 40 mm.
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": "dia", "expression": "49 mm"}),
    );
    let before = sketch(&d);
    let x = (24.5f64 * 24.5 - 64.0).sqrt();
    assert!(dist(at(&before, &left), [-x, 8.0]) <= 1e-6, "{before}");
    assert!(dist(at(&before, &right), [x, 8.0]) <= 1e-6, "{before}");
    let constraints = before["constraints"].as_array().unwrap().len();

    // One click halfway along the cap.
    command(
        &mut d,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": circle, "at": [0, 24.5]}),
    );
    let s = sketch(&d);
    // The circle is an arc from the chord's left end round below to its
    // right end, on the circle as it was.
    let arc = entity(&s, &circle);
    assert_eq!(arc["type"], "arc", "{s}");
    assert_eq!(
        (text(&arc["start"]), text(&arc["end"])),
        (left.clone(), right.clone())
    );
    let g = &arc["geometry"];
    assert!((g["radius"].as_f64().unwrap() - 24.5).abs() <= 1e-6, "{g}");
    assert!(dist(xy(&g["start"]), [-x, 8.0]) <= 1e-6, "{g}");
    assert!(dist(xy(&g["end"]), [x, 8.0]) <= 1e-6, "{g}");
    // It runs below the chord: more than half a turn, through the bottom.
    let (from, to) = (
        g["start_angle"].as_f64().unwrap(),
        g["end_angle"].as_f64().unwrap(),
    );
    assert!(to - from > std::f64::consts::PI, "{g}");
    let bottom = 1.5 * std::f64::consts::PI;
    let through = (bottom - from).rem_euclid(std::f64::consts::TAU);
    assert!(through < to - from, "the bottom is off the arc: {g}");
    // The chord stays between the same points, and nothing moved.
    let line = entity(&s, &chord);
    assert_eq!(line["type"], "line", "{s}");
    assert_eq!((text(&line["start"]), text(&line["end"])), (left, right));
    for (id, was) in points(&before) {
        let now = at(&s, &id);
        assert!(dist(now, was) <= 1e-6, "{id} moved from {was:?} to {now:?}");
    }
    assert_eq!(curve_of_type(&s, "line"), chord);

    // One undo brings the circle back with its chord as they were.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(entity(&s, &circle)["type"], "circle", "{s}");
    assert_eq!(
        s["constraints"].as_array().unwrap().len(),
        constraints,
        "{s}"
    );
    for (id, was) in points(&before) {
        let now = at(&s, &id);
        assert!(
            dist(now, was) <= 1e-6,
            "{id} at {now:?} after the undo, was {was:?}"
        );
    }
}
