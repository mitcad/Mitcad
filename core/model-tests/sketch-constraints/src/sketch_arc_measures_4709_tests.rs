// SPDX-License-Identifier: MIT
//! An arc's length along its curve (`arc_length`) and its sweep
//! (`arc_angle`) as the dimensions Sketch Dimension places on one arc by
//! itself (mitcad#4709, GitHub mitcad/Mitcad#1600), with no helper
//! geometry: driving below, at and above 180 degrees, changed across 180
//! degrees both ways, driven ones that only measure and follow the arc,
//! each kept through undo and redo and a saved and reopened design.

use std::f64::consts::PI;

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
        .unwrap_or_else(|| panic!("no dimension {id} in {s}"))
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

/// Adds a dimension of `kind` (`arc_length` or `arc_angle`) to the arc,
/// driving at `value` or driven when `value` is None; returns its id.
fn add(d: &mut Document<MockKernel>, arc: &str, kind: &str, value: Option<Value>) -> String {
    let mut cmd = json!({"cmd": "sketch.add_dimension", "sketch": "F1",
                         "dimension": {"type": kind, "arc": arc}, "text": [0, 20]});
    match value {
        Some(v) => cmd["value"] = v,
        None => cmd["driven"] = json!(true),
    }
    let made = command(d, cmd);
    made["dimensions"][0].as_str().unwrap().to_owned()
}

/// The arc swept `degrees` with its end on the circle there, the
/// dimension `k` measuring `measured`.
fn assert_arc(s: &Value, arc: &str, degrees: f64, k: &str, measured: f64) {
    assert_close(
        sweep(s, arc),
        degrees.to_radians(),
        &format!("{degrees}: sweep"),
    );
    let end = &entity(s, arc)["geometry"]["end"];
    let (sin, cos) = degrees.to_radians().sin_cos();
    assert_close(
        end[0].as_f64().unwrap(),
        10.0 * cos,
        &format!("{degrees}: end x"),
    );
    assert_close(
        end[1].as_f64().unwrap(),
        10.0 * sin,
        &format!("{degrees}: end y"),
    );
    assert_close(
        dimension(s, k)["measured"].as_f64().unwrap(),
        measured,
        &format!("{degrees}: {k} measured"),
    );
    assert!(s["conflicts"].as_array().unwrap().is_empty(), "{s}");
}

/// Saved and opened again: the same dimensions and arc.
fn reopened(d: &Document<MockKernel>, arc: &str, kind: &str) -> Document<MockKernel> {
    let json = d.to_json();
    let file: Value = serde_json::from_str(&json).unwrap();
    let written = file["features"][0]["dimensions"].as_array().unwrap();
    assert!(
        written.iter().any(|w| w["type"] == kind && w["arc"] == arc),
        "{kind}: written in {written:?}"
    );
    let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), json, "{kind}: saving again");
    opened
}

#[test]
fn an_arc_length_holds_the_length_along_the_curve_below_at_and_above_180_degrees() {
    for degrees in [90.0, 180.0, 270.0] {
        // Drawn a little off: the length moves the end to it, along the
        // curve (radius 10: 10 * the sweep in radians), not as a chord.
        let (mut d, arc) = arc(degrees - 3.0);
        let length = 10.0 * f64::to_radians(degrees);
        let k = add(&mut d, &arc, "arc_length", Some(json!(length)));
        let s = sketch(&d);
        assert_arc(&s, &arc, degrees, &k, length);
        assert_eq!(s["dof"], 0, "{degrees}: the length holds the end");

        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert!(
            s["dimensions"].as_array().unwrap().is_empty(),
            "{degrees}: undone"
        );
        assert_eq!(s["dof"], 1, "{degrees}: undone");
        command(&mut d, json!({"cmd": "redo"}));
        assert_arc(&sketch(&d), &arc, degrees, &k, length);

        let opened = reopened(&d, &arc, "arc_length");
        assert_arc(&sketch(&opened), &arc, degrees, &k, length);
    }
}

#[test]
fn a_changed_arc_length_moves_the_end_across_180_degrees_both_ways() {
    let (mut d, arc) = arc(90.0);
    let k = add(&mut d, &arc, "arc_length", Some(json!(5.0 * PI)));
    for degrees in [270.0, 100.0, 200.0, 179.0, 181.0, 120.0] {
        let length = 10.0 * f64::to_radians(degrees);
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k,
                   "value": length}),
        );
        assert_arc(&sketch(&d), &arc, degrees, &k, length);
    }
    // Undone step by step, across 180 degrees again.
    command(&mut d, json!({"cmd": "undo"}));
    assert_arc(&sketch(&d), &arc, 181.0, &k, 10.0 * f64::to_radians(181.0));
    command(&mut d, json!({"cmd": "undo"}));
    assert_arc(&sketch(&d), &arc, 179.0, &k, 10.0 * f64::to_radians(179.0));
    command(&mut d, json!({"cmd": "redo"}));
    assert_arc(&sketch(&d), &arc, 181.0, &k, 10.0 * f64::to_radians(181.0));
}

#[test]
fn an_arc_angle_on_a_drawn_arc_is_edited_across_180_degrees() {
    let (mut d, arc) = arc(60.0);
    let k = add(&mut d, &arc, "arc_angle", Some(json!("60 deg")));
    assert_arc(&sketch(&d), &arc, 60.0, &k, f64::to_radians(60.0));
    for degrees in [180.0, 250.0, 120.0, 300.0, 45.0] {
        command(
            &mut d,
            json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": k,
                   "value": format!("{degrees} deg")}),
        );
        assert_arc(&sketch(&d), &arc, degrees, &k, f64::to_radians(degrees));
    }
    command(&mut d, json!({"cmd": "undo"}));
    assert_arc(&sketch(&d), &arc, 300.0, &k, f64::to_radians(300.0));
    let opened = reopened(&d, &arc, "arc_angle");
    assert_arc(&sketch(&opened), &arc, 300.0, &k, f64::to_radians(300.0));
}

#[test]
fn driven_arc_lengths_and_angles_only_measure_and_follow_the_arc() {
    let (mut d, arc) = arc(90.0);
    let length = add(&mut d, &arc, "arc_length", None);
    let angle = add(&mut d, &arc, "arc_angle", None);
    let s = sketch(&d);
    assert_eq!(s["dof"], 1, "driven ones leave the end free");
    for k in [&length, &angle] {
        assert_eq!(dimension(&s, k)["driven"], true, "{k}");
    }
    assert_arc(&s, &arc, 90.0, &length, 5.0 * PI);
    assert_arc(&s, &arc, 90.0, &angle, PI / 2.0);

    // A driving sweep of 270 degrees moves the end: the driven ones follow
    // it, beyond 180 degrees.
    let driving = add(&mut d, &arc, "arc_angle", Some(json!("270 deg")));
    let s = sketch(&d);
    assert_eq!(s["dof"], 0);
    assert_arc(&s, &arc, 270.0, &driving, 1.5 * PI);
    assert_arc(&s, &arc, 270.0, &length, 15.0 * PI);
    assert_arc(&s, &arc, 270.0, &angle, 1.5 * PI);

    // Undo and redo; saved and reopened, still driven.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_arc(&s, &arc, 90.0, &length, 5.0 * PI);
    assert_arc(&s, &arc, 90.0, &angle, PI / 2.0);
    command(&mut d, json!({"cmd": "redo"}));
    let opened = reopened(&d, &arc, "arc_length");
    let s = sketch(&opened);
    for k in [&length, &angle] {
        assert_eq!(dimension(&s, k)["driven"], true, "{k} reopened");
    }
    assert_arc(&s, &arc, 270.0, &length, 15.0 * PI);
    assert_arc(&s, &arc, 270.0, &angle, 1.5 * PI);
}
