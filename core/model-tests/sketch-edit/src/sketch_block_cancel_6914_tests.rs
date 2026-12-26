// SPDX-License-Identifier: MIT
//! Cancel Block and the sketch beside the block (mitcad#6914), through the
//! JSON api: a curve that the sketch had before the block was opened stays
//! as an edit made it meanwhile (a trimmed line, an airfoil made ordinary
//! geometry), and a text made while the block was open goes with its values.

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// The sketch F1, which must solve.
#[track_caller]
fn sketch(doc: &Document<MockKernel>) -> Value {
    assert_eq!(doc.status("F1".parse().unwrap()), Some(&FeatureStatus::Ok));
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

fn entity<'a>(s: &'a Value, id: &Value) -> Option<&'a Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == *id)
}

/// The ids of the points and curves of `s`, in order.
fn ids(s: &Value) -> Vec<String> {
    let mut ids: Vec<String> = s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect();
    ids.sort();
    ids
}

/// The names of the design's parameters.
fn parameters(doc: &Document<MockKernel>) -> Vec<String> {
    query(doc, json!({"query": "parameters"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|p| p["name"].as_str().unwrap().to_owned())
        .collect()
}

#[track_caller]
fn at(s: &Value, point: &Value, x: f64, y: f64) {
    let point = entity(s, point).unwrap_or_else(|| panic!("no {point} in {s}"));
    let here = [
        point["at"][0].as_f64().unwrap(),
        point["at"][1].as_f64().unwrap(),
    ];
    assert!(
        (here[0] - x).abs() < 1e-6 && (here[1] - y).abs() < 1e-6,
        "{here:?} is not at {x}, {y}"
    );
}

fn line(doc: &mut Document<MockKernel>, start: [f64; 2], end: [f64; 2]) -> Value {
    command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
    )["made"][0]
        .clone()
}

/// Sketch F1 with a line up from (0, -10) to (0, 10) made block Rib, and the
/// instance.
fn rib() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let upright = line(&mut doc, [0.0, -10.0], [0.0, 10.0]);
    let instance = command(
        &mut doc,
        json!({"cmd": "add_sketch_block", "sketch": "F1", "items": [upright], "name": "Rib"}),
    )["instance"]
        .clone();
    (doc, instance)
}

fn open(doc: &mut Document<MockKernel>, instance: &Value) {
    command(
        doc,
        json!({"cmd": "edit_sketch_block", "block": "Rib", "sketch": "F1", "instance": instance}),
    );
}

fn cancel(doc: &mut Document<MockKernel>) {
    command(doc, json!({"cmd": "finish_sketch_block", "cancel": true}));
    assert_eq!(
        query(doc, json!({"query": "sketch_blocks"}))["open"],
        Value::Null
    );
}

#[test]
fn a_line_trimmed_beside_the_open_block_stays_with_both_its_ends() {
    let (mut doc, instance) = rib();
    let across = line(&mut doc, [-20.0, 0.0], [20.0, 0.0]);
    open(&mut doc, &instance);
    command(
        &mut doc,
        json!({"cmd": "sketch.trim", "sketch": "F1", "curve": across, "at": [10, 0]}),
    );
    let trimmed = sketch(&doc);
    let was = entity(&trimmed, &across).unwrap().clone();
    // What is drawn in the block still goes.
    let drawn = line(&mut doc, [30.0, 5.0], [40.0, 5.0]);

    cancel(&mut doc);
    let after = sketch(&doc);
    assert_eq!(entity(&after, &across), Some(&was), "{after}");
    at(&after, &was["start"], -20.0, 0.0);
    at(&after, &was["end"], 0.0, 0.0);
    assert_eq!(entity(&after, &drawn), None);
    assert_eq!(ids(&after), ids(&trimmed), "nothing else came or went");
    assert_eq!(after["blocks"].as_array().unwrap().len(), 1);
}

#[test]
fn a_text_made_while_the_block_was_open_goes_and_an_older_one_stays() {
    let (mut doc, instance) = rib();
    for (name, expression) in [("Size", "4 mm"), ("Label", "left('XXXX'; 2)")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "value": "Label", "at": [0, 30],
               "height": "Size * 2"}),
    );
    let before = sketch(&doc);
    let named = parameters(&doc);
    assert_eq!(before["texts"].as_array().unwrap().len(), 1);

    open(&mut doc, &instance);
    // One that follows parameters, one in a frame of its own.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "value": "Label", "at": [0, 50],
               "height": "Size * 3"}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_text", "sketch": "F1", "text": "AB", "height": 5,
               "frame": {"corner": [40, 0], "diagonal": [80, 20]}}),
    );
    assert_eq!(sketch(&doc)["texts"].as_array().unwrap().len(), 3);

    cancel(&mut doc);
    let after = sketch(&doc);
    assert_eq!(after["texts"], before["texts"]);
    assert_eq!(ids(&after), ids(&before), "the frame goes with its text");
    assert_eq!(parameters(&doc), named, "no value of a text is left over");
}

/// A sharp airfoil given a trailing edge gets a point more, which its lower
/// surface ends in; made ordinary geometry, no record tells it from what the
/// edit of the block drew.
#[test]
fn an_airfoil_made_ordinary_geometry_beside_the_open_block_keeps_its_surfaces() {
    let (mut doc, instance) = rib();
    let airfoil = command(
        &mut doc,
        json!({"cmd": "sketch.airfoil", "sketch": "F1", "designation": "2412",
               "trailing_edge": {"type": "sharp"}, "y": 60}),
    )["airfoil"]
        .clone();
    open(&mut doc, &instance);
    command(
        &mut doc,
        json!({"cmd": "sketch.edit_airfoil", "sketch": "F1", "airfoil": airfoil["id"],
               "trailing_edge": {"type": "custom", "thickness": 1}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.convert_projected", "sketch": "F1", "entities": [airfoil["upper"]]}),
    );
    let before = sketch(&doc);

    cancel(&mut doc);
    let after = sketch(&doc);
    for surface in [&airfoil["upper"], &airfoil["lower"]] {
        let was = entity(&before, surface).unwrap();
        assert_eq!(entity(&after, surface), Some(was));
        for point in was["control"].as_array().unwrap() {
            assert_eq!(entity(&after, point), entity(&before, point), "{point}");
            assert!(entity(&after, point).is_some(), "{point}");
        }
    }
}
