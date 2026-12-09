// SPDX-License-Identifier: MIT
//! A Tangent Near inside dimension on a full circle (mitcad#3971, a
//! follow-up of mitcad#3901): a circle of radius 10 cut by a fixed line,
//! its centre held on a fixed axis across it, 4 deep across the line. A
//! depth past the radius takes the centre across the line too; the cap
//! stays on the side it was placed on through value edits, undo, redo, a
//! recompute and saving and opening again (the sketch set up again from
//! its stored positions), because the dimension stores the side of the
//! line its cap is on (`cap`). One stored without it (placed before)
//! measures as before and takes the side when its value is next set.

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

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn dimension<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn id(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("no id: {v}"))
        .to_owned()
}

fn curve_of(made: &Value) -> String {
    made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(id)
        .find(|e| e.starts_with('c'))
        .unwrap()
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-6,
        "{what}: {actual} vs {expected}"
    );
}

/// The circle and its depth dimension of a sketch.
struct Cut {
    circle: String,
    depth: String,
}

/// A fixed line along y = 0 running to +x, a fixed axis along x = 0, and a
/// circle of radius 10 (a Diameter of 20) about (0, -6 sign), its centre on
/// the axis: the cap across the line is above it (the line's left) for
/// sign 1, below it (its right) for sign -1. The depth is placed 4 deep.
fn cut(sign: f64) -> (Document<MockKernel>, Cut) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let fixed = |d: &mut Document<MockKernel>, start: [f64; 2], end: [f64; 2]| {
        let made = command(
            d,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
        );
        command(
            d,
            json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": made["entities"]}),
        );
        curve_of(&made)
    };
    let line = fixed(&mut d, [-60.0, 0.0], [60.0, 0.0]);
    let axis = fixed(&mut d, [0.0, -40.0], [0.0, 40.0]);
    let made = command(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [0.0, -sign * 6.0], "radius": 10}),
    );
    let circle = id(&made["made"][0]);
    let centre = id(&entity(&sketch(&d), &circle)["center"]);
    command(
        &mut d,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "coincident", "point": centre, "entity": axis}}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "diameter", "curve": circle}, "value": 20}),
    );
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "tangent_distance", "circle": circle, "line": line,
                             "side": "inside"},
               "value": 4}),
    );
    let depth = id(&made["dimensions"][0]);
    (d, Cut { circle, depth })
}

/// The circle `h` deep across the line with its centre at `y`.
fn assert_depth(d: &Document<MockKernel>, k: &Cut, y: f64, h: f64) {
    let s = sketch(d);
    let g = &entity(&s, &k.circle)["geometry"];
    assert_close(g["radius"].as_f64().unwrap(), 10.0, "the radius");
    let c = &g["center"];
    assert_close(c[0].as_f64().unwrap(), 0.0, "the centre on the axis");
    assert_close(c[1].as_f64().unwrap(), y, "the centre");
    let dim = dimension(&s, &k.depth);
    assert_close(dim["measured"].as_f64().unwrap(), h, "measured");
    assert_eq!(dim["side"], "inside", "{dim}");
    assert_eq!(s["dof"], 0, "nothing left free: {s}");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
}

fn set_depth(d: &mut Document<MockKernel>, k: &Cut, h: f64) {
    command(
        d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k.depth,
               "value": h}),
    );
}

/// The side of the line the dimension's cap is written on.
fn cap(d: &Document<MockKernel>, k: &Cut) -> Value {
    dimension(&sketch(d), &k.depth)
        .get("cap")
        .cloned()
        .unwrap_or(Value::Null)
}

#[test]
fn a_circle_keeps_its_cap_past_the_radius_through_edits_and_reopening() {
    for (sign, side) in [(1.0, "left"), (-1.0, "right")] {
        let (mut d, k) = cut(sign);
        assert_depth(&d, &k, -sign * 6.0, 4.0);
        assert_eq!(cap(&d, &k), side, "the cap's side is written");
        // Past the radius: the centre goes across the line, 5 on the cap's
        // side for 15, and stays there through a recompute.
        set_depth(&mut d, &k, 15.0);
        assert_depth(&d, &k, sign * 5.0, 15.0);
        command(&mut d, json!({"cmd": "recompute"}));
        assert_depth(&d, &k, sign * 5.0, 15.0);
        set_depth(&mut d, &k, 25.0);
        assert_depth(&d, &k, sign * 15.0, 25.0);
        set_depth(&mut d, &k, 15.0);
        assert_depth(&d, &k, sign * 5.0, 15.0);
        // Undo and redo.
        command(&mut d, json!({"cmd": "undo"}));
        assert_depth(&d, &k, sign * 15.0, 25.0);
        command(&mut d, json!({"cmd": "redo"}));
        assert_depth(&d, &k, sign * 5.0, 15.0);
        command(&mut d, json!({"cmd": "recompute"}));
        assert_depth(&d, &k, sign * 5.0, 15.0);
        // Saved and opened again: set up from its stored positions, the
        // circle stays with its centre across the line.
        let saved = d.to_json();
        let file: Value = serde_json::from_str(&saved).unwrap();
        let written = file["features"][0]["dimensions"].as_array().unwrap();
        assert!(
            written
                .iter()
                .any(|w| w["type"] == "tangent_distance" && w["cap"] == side),
            "written in {written:?}"
        );
        let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(opened.to_json(), saved, "saving again");
        assert_depth(&opened, &k, sign * 5.0, 15.0);
        command(&mut opened, json!({"cmd": "recompute"}));
        assert_depth(&opened, &k, sign * 5.0, 15.0);
        // And back within the radius, on the same side.
        set_depth(&mut opened, &k, 4.0);
        assert_depth(&opened, &k, -sign * 6.0, 4.0);
    }
}

#[test]
fn a_circle_stored_without_its_cap_takes_it_when_its_value_is_set() {
    for (sign, side) in [(1.0, "left"), (-1.0, "right")] {
        let (d, k) = cut(sign);
        // As a sketch stored before the cap's side was written.
        let mut file: Value = serde_json::from_str(&d.to_json()).unwrap();
        for w in file["features"][0]["dimensions"]
            .as_array_mut()
            .unwrap()
            .iter_mut()
        {
            w.as_object_mut().unwrap().remove("cap");
        }
        let stored = file.to_string();
        let mut opened = Document::from_json(&stored, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(cap(&opened, &k), Value::Null, "nothing written on opening");
        assert_depth(&opened, &k, -sign * 6.0, 4.0);
        // Its value set past the radius: the cap stays where it was.
        set_depth(&mut opened, &k, 15.0);
        assert_eq!(cap(&opened, &k), side, "written with the value");
        assert_depth(&opened, &k, sign * 5.0, 15.0);
        command(&mut opened, json!({"cmd": "recompute"}));
        assert_depth(&opened, &k, sign * 5.0, 15.0);
        let saved = opened.to_json();
        let mut again = Document::from_json(&saved, MockKernel::default()).unwrap();
        again.recompute();
        assert_depth(&again, &k, sign * 5.0, 15.0);
    }
}
