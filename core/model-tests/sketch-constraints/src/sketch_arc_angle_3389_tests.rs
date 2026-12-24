// SPDX-License-Identifier: MIT
//! An arc's sweep as a dimension (mitcad#3389): `arc_angle` (`arc`) holds
//! the angle from the arc's start to its end, counter-clockwise, more than
//! 0 and less than 360 degrees, so that a sweep of 180 degrees or more
//! (Center Point Arc's typed Angle) stays a dimension too. It is kept
//! through undo and redo and a saved and reopened design, a changed value
//! moves the arc's end across 180 degrees in either direction, a scaled
//! sketch keeps it, and a value outside its range is refused.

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

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// The sketch's dimensions of `kind`.
fn dimensions<'a>(s: &'a Value, kind: &str) -> Vec<&'a Value> {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["type"] == kind)
        .collect()
}

/// The arc's sweep as its solved geometry has it.
fn sweep(s: &Value, arc: &str) -> f64 {
    let g = &entity(s, arc)["geometry"];
    g["end_angle"].as_f64().unwrap() - g["start_angle"].as_f64().unwrap()
}

fn assert_close(actual: f64, expected: f64, what: &str) {
    assert!(
        (actual - expected).abs() <= 1e-6,
        "{what}: {actual} vs {expected}"
    );
}

/// A sketch with an arc of radius 10 about the origin from (10, 0),
/// counter-clockwise to `drawn` degrees, its centre and start fixed (only
/// its end is free). Returns the document and the arc.
fn arc(drawn: f64) -> (Document<MockKernel>, String) {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let (sin, cos) = drawn.to_radians().sin_cos();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [0, 0],
               "start": [10, 0], "end": [10.0 * cos, 10.0 * sin]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    let s = sketch(&d);
    let a = entity(&s, &arc);
    command(
        &mut d,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1",
               "entities": [a["center"].clone(), a["start"].clone()]}),
    );
    assert_eq!(sketch(&d)["dof"], 1, "the end is free");
    (d, arc)
}

/// Adds the arc's sweep dimension at `degrees`; returns its id.
fn add_sweep(d: &mut Document<MockKernel>, arc: &str, degrees: f64) -> String {
    let made = command(
        d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "arc_angle", "arc": arc},
               "value": format!("{degrees} deg")}),
    );
    made["dimensions"][0].as_str().unwrap().to_owned()
}

fn assert_sweep(s: &Value, arc: &str, degrees: f64) {
    let value = degrees.to_radians();
    assert_close(sweep(s, arc), value, &format!("{degrees}: the arc's sweep"));
    let kept = dimensions(s, "arc_angle");
    assert_eq!(kept.len(), 1, "{degrees}: one sweep dimension in {s}");
    assert_eq!(kept[0]["arc"], arc);
    assert_close(
        kept[0]["measured"].as_f64().unwrap(),
        value,
        &format!("{degrees}: the measured sweep"),
    );
    assert_eq!(s["dof"], 0, "{degrees}: the sweep holds the end");
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
}

#[test]
fn sweeps_of_90_180_270_and_359_degrees_stay_dimensions() {
    for degrees in [90.0, 180.0, 270.0, 359.0] {
        // Drawn a little off, as a pointer leaves it: the dimension moves
        // the end to the value.
        let (mut d, arc) = arc(degrees - 0.5);
        add_sweep(&mut d, &arc, degrees);
        assert_sweep(&sketch(&d), &arc, degrees);

        // Undo takes it back, redo brings it again.
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert!(dimensions(&s, "arc_angle").is_empty(), "{degrees}: undone");
        assert_eq!(s["dof"], 1, "{degrees}: undone");
        command(&mut d, json!({"cmd": "redo"}));
        assert_sweep(&sketch(&d), &arc, degrees);

        // Saved and opened again: the same dimension and arc.
        let json = d.to_json();
        let file: Value = serde_json::from_str(&json).unwrap();
        let written = file["features"][0]["dimensions"].as_array().unwrap();
        assert!(
            written
                .iter()
                .any(|w| w["type"] == "arc_angle" && w["arc"] == arc.as_str()),
            "{degrees}: written in {written:?}"
        );
        let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(opened.to_json(), json, "{degrees}: saving again");
        assert_sweep(&sketch(&opened), &arc, degrees);
    }
}

#[test]
fn a_changed_sweep_moves_the_end_across_180_degrees_both_ways() {
    let (mut d, arc) = arc(90.0);
    let k = add_sweep(&mut d, &arc, 90.0);
    for degrees in [270.0, 100.0, 359.0, 30.0, 200.0, 179.0, 181.0] {
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k,
                   "value": format!("{degrees} deg")}),
        );
        let s = sketch(&d);
        assert_sweep(&s, &arc, degrees);
        let end = entity(&s, &arc)["geometry"]["end"].clone();
        let (sin, cos) = f64::to_radians(degrees).sin_cos();
        assert_close(end[0].as_f64().unwrap(), 10.0 * cos, "end x");
        assert_close(end[1].as_f64().unwrap(), 10.0 * sin, "end y");
    }
    // Its parameter is an angle, as a person writes it.
    let s = sketch(&d);
    let name = dimensions(&s, "arc_angle")[0]["value"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut d,
        json!({"cmd": "set_parameter", "name": name, "value": "300 deg"}),
    );
    assert_sweep(&sketch(&d), &arc, 300.0);
    // And undone step by step.
    command(&mut d, json!({"cmd": "undo"}));
    assert_sweep(&sketch(&d), &arc, 181.0);
    command(&mut d, json!({"cmd": "undo"}));
    assert_sweep(&sketch(&d), &arc, 179.0);
}

#[test]
fn a_sweep_outside_0_to_360_degrees_is_taken_modulo_a_turn() {
    // Normalized as every angle (mitcad#5804): 400 degrees holds 40, -30
    // holds 330.
    for (value, holds) in [("400 deg", 40.0), ("-30 deg", 330.0)] {
        let (mut d, arc) = arc(90.0);
        command(
            &mut d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "arc_angle", "arc": arc}, "value": value}),
        );
        let s = sketch(&d);
        assert_close(sweep(&s, &arc), f64::to_radians(holds), value);
        assert_eq!(s["dof"], 0, "{value}: the sweep holds the end");
    }
}

#[test]
fn a_sweep_that_comes_to_0_degrees_or_on_another_curve_is_refused() {
    let (mut d, arc) = arc(90.0);
    for value in ["0 deg", "360 deg", "720 deg", "-360 deg"] {
        let e = rejected(
            &mut d,
            json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                   "dimension": {"type": "arc_angle", "arc": arc}, "value": value}),
        );
        assert!(
            e.contains("must be more than 0 and less than 360 degrees"),
            "{value}: {e}"
        );
    }
    let k = add_sweep(&mut d, &arc, 90.0);
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k,
               "value": "360 deg"}),
    );
    assert!(
        e.contains("must be more than 0 and less than 360 degrees"),
        "{e}"
    );
    assert_sweep(&sketch(&d), &arc, 90.0);
    // A line has no sweep.
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [30, 0], "end": [40, 0]}),
    );
    let line = line["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap()
        .to_owned();
    let e = rejected(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "arc_angle", "arc": line}, "value": "90 deg"}),
    );
    assert!(
        e.contains("not an arc") || e.contains("expected arc"),
        "{e}"
    );
}

#[test]
fn a_scaled_sketch_keeps_its_sweeps() {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    let made = command(
        &mut d,
        json!({"cmd": "sketch.arc", "sketch": "F1", "mode": "center", "center": [0, 0],
               "start": [10, 0], "end": [0, -10]}),
    );
    let arc = made["made"][0].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "radius", "curve": arc}, "value": 10}),
    );
    add_sweep(&mut d, &arc, 270.0);
    command(
        &mut d,
        json!({"cmd": "sketch.scale", "sketch": "F1", "factor": 2, "center": [0, 0]}),
    );
    let s = sketch(&d);
    assert_close(
        entity(&s, &arc)["geometry"]["radius"].as_f64().unwrap(),
        20.0,
        "the radius scaled",
    );
    assert_close(sweep(&s, &arc), 270f64.to_radians(), "the sweep kept");
    assert_close(
        dimensions(&s, "arc_angle")[0]["measured"].as_f64().unwrap(),
        270f64.to_radians(),
        "the sweep dimension kept",
    );
}
