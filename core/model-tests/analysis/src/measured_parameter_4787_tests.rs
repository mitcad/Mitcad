// SPDX-License-Identifier: MIT
//! Measured Parameter while a sub-component is active (mitcad#4787), with
//! the mock kernel, whose `measure` gives an edge's length
//! (`measures_edge_lengths`; a box's edges lie on its bounds,
//! `box_edges`). An assembly: Frame placed in the root, holding a box and
//! Pin, placed in Frame, holding another box. With Frame active the
//! feature goes into Frame's timeline, which reads its picks' occurrence
//! paths from Frame: its own box's edges without a path, Pin's box's edge
//! through Pin's occurrence. Both features hold, and their parameters
//! follow an edit of the measured boxes. The paths from the root, as the
//! view picks them, do not lead from Frame: such a feature fails, which is
//! why the application makes the paths relative before it adds the
//! feature (`app/commands/InspectCommands.cpp`, `placeParameterOffers`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn value_of(doc: &Document<MockKernel>, name: &str) -> f64 {
    let found = query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == name)
        .cloned()
        .unwrap_or_else(|| panic!("no parameter {name}"));
    assert_eq!(found["kind"], "reference", "{found}");
    found["value"]
        .as_f64()
        .unwrap_or_else(|| panic!("{found} has no value"))
}

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))
}

#[track_caller]
fn holds(doc: &Document<MockKernel>, uid: &str) {
    let found = status(doc, uid);
    assert_eq!(found["status"], "ok", "{found}");
}

#[track_caller]
fn near(actual: f64, expected: f64) {
    assert!(
        (actual - expected).abs() < 1e-9,
        "{actual} instead of {expected}"
    );
}

/// The assembly, with Frame active: Frame (its occurrence the first
/// returned) 100 mm along X in the root, its box F1 40 x 20 x 10 (length
/// `frame_length`); Pin (the second occurrence) 40 mm along Y in Frame,
/// its box F2 30 x 10 x 10 (length `pin_length`).
fn assembly() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    doc.kernel().box_edges.set(true);
    doc.kernel().measures_selections.set(true);
    doc.kernel().measures_edge_lengths.set(true);
    let frame = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Frame",
               "transform": {"translation": [100, 0, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "frame_length = 40", "width": 20, "height": 10,
               "operation": "new_body"}}),
    );
    let pin = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Pin",
               "transform": {"translation": [0, 40, 0]}}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": "pin_length = 30", "width": 10, "height": 10,
               "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "Frame"}),
    );
    let occurrence = |answer: &Value| answer["occurrence"].as_str().unwrap().to_owned();
    (doc, occurrence(&frame), occurrence(&pin))
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    let added = command(doc, json!({"cmd": "add_feature", "def": def}));
    added["uid"].as_str().unwrap().to_owned()
}

/// An edge of a box, with the occurrence path that places it (none: the
/// feature's component's own).
fn edge(body: &str, name: &str, occurrence: Option<&str>) -> Value {
    let mut pick = json!({"geometry": {"body": body, "edge": name}});
    if let Some(path) = occurrence {
        pick["occurrence"] = json!(path);
    }
    pick
}

#[test]
fn with_a_sub_component_active_its_picks_hold_and_follow_its_geometry() {
    let (mut doc, _, pin) = assembly();
    let frame_component = status(&doc, "F1")["component"].clone();
    // Frame's own box: three top edges, 40 + 20 + 40.
    let total = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "total_length1 = 100 mm",
               "value": "total_length",
               "picks": [edge("F1.b0", "E{F1:side0|F1:top}", None),
                         edge("F1.b0", "E{F1:side1|F1:top}", None),
                         edge("F1.b0", "E{F1:side2|F1:top}", None)]}),
    );
    assert_eq!(status(&doc, &total)["component"], frame_component);
    holds(&doc, &total);
    near(value_of(&doc, "total_length1"), 100.0);
    // Pin's box, which Frame reaches through Pin's occurrence: 30.
    let length = add(
        &mut doc,
        json!({"type": "measured_parameter", "parameter": "length1 = 30 mm",
               "value": "length",
               "picks": [edge("F2.b0", "E{F2:side0|F2:top}", Some(&pin))]}),
    );
    assert_eq!(status(&doc, &length)["component"], frame_component);
    holds(&doc, &length);
    near(value_of(&doc, "length1"), 30.0);
    // The boxes edited: the parameters follow.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "frame_length", "value": 50}),
    );
    holds(&doc, &total);
    near(value_of(&doc, "total_length1"), 120.0);
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "pin_length", "value": 35}),
    );
    holds(&doc, &length);
    near(value_of(&doc, "length1"), 35.0);
}

#[test]
fn paths_from_the_root_do_not_lead_from_the_active_sub_component() {
    let (mut doc, frame, pin) = assembly();
    // Frame's box seen through Frame's own occurrence, Pin's through
    // Frame's and Pin's, as the view picks them: Frame has neither.
    for (body, name, path) in [
        ("F1.b0", "E{F1:side0|F1:top}", frame.clone()),
        ("F2.b0", "E{F2:side0|F2:top}", format!("{frame}/{pin}")),
    ] {
        // Added (the check leaves a path that leads nowhere to the
        // recompute), and failing there: the path does not lead from Frame.
        let measured = add(
            &mut doc,
            json!({"type": "measured_parameter", "parameter": "length9 = 1 mm",
                   "value": "length", "picks": [edge(body, name, Some(&path))]}),
        );
        let failed = status(&doc, &measured);
        assert_eq!(failed["status"], "error", "{path}: {failed}");
        command(&mut doc, json!({"cmd": "undo"}));
    }
}
