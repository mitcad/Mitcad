// SPDX-License-Identifier: MIT
//! Fan (mitcad#8138) in the timeline with the mock kernel: the definitions of
//! `fan_start` make the bodies they say under numbers that stay, undo, redo
//! and saving keep them, and a fan that cannot be made leaves nothing. The
//! values against each other are `features/fan/tests.rs`'s, the solids
//! OCCT's: `tools/cli/fan-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Design = Document<MockKernel>;

fn run(doc: &mut Design, value: Value) -> Result<Value, String> {
    doc.command(&value.to_string())
        .map(|answer| serde_json::from_str(&answer).unwrap())
        .map_err(|e| e.to_string())
}

#[track_caller]
fn command(doc: &mut Design, value: Value) -> Value {
    let shown = value.to_string();
    run(doc, value).unwrap_or_else(|e| panic!("{shown}: {e}"))
}

#[track_caller]
fn query(doc: &Design, value: Value) -> Value {
    let answer = doc
        .query(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// What `fan_start` gives, on the XY plane.
fn started(doc: &Design, asked: Value) -> Value {
    let mut def = query(doc, asked)["definition"].clone();
    def["plane"] = json!("xy");
    def
}

fn bodies(doc: &Design) -> Vec<String> {
    query(doc, json!({"query": "bodies"}))
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            format!(
                "{} {}",
                b["uid"].as_str().unwrap(),
                b["name"].as_str().unwrap()
            )
        })
        .collect()
}

#[track_caller]
fn good(doc: &Design) -> Value {
    let feature = query(doc, json!({"query": "feature", "uid": "F1"}));
    assert_eq!(feature["status"], "ok", "{feature}");
    feature["def"].clone()
}

#[test]
fn every_kind_keeps_its_bodies_through_edits_undo_and_saving() {
    for (kind, every) in [
        ("axial", vec!["F1.b0 Rotor", "F1.b1 Housing"]),
        ("ducted", vec!["F1.b0 Rotor", "F1.b1 Housing"]),
        ("blower", vec!["F1.b0 Rotor", "F1.b1 Housing", "F1.b2 Lid"]),
    ] {
        let mut doc = Document::new(MockKernel::default());
        let empty = doc.to_json();
        let def = started(&doc, json!({"query": "fan_start", "kind": kind}));
        command(&mut doc, json!({"cmd": "add_feature", "def": def}));
        let mut def = good(&doc);
        assert_eq!(bodies(&doc), every, "{kind}");
        // The housing left out, and then the rotor instead of it.
        for (part, gone) in [("housing", 1), ("rotor", 0)] {
            def["leave_out"] = json!([part]);
            command(
                &mut doc,
                json!({"cmd": "edit_feature", "uid": "F1", "def": def}),
            );
            good(&doc);
            let mut left = every.clone();
            left.remove(gone);
            assert_eq!(bodies(&doc), left, "{kind} without its {part}");
        }
        let last = doc.to_json();
        let mut opened = Document::from_json(&last, MockKernel::default()).unwrap();
        opened.recompute();
        assert_eq!(opened.to_json(), last, "{kind}");
        good(&opened);
        for _ in 0..3 {
            command(&mut doc, json!({"cmd": "undo"}));
        }
        assert_eq!(doc.to_json(), empty, "{kind}");
        for _ in 0..3 {
            command(&mut doc, json!({"cmd": "redo"}));
        }
        assert_eq!(doc.to_json(), last, "{kind}");
    }
}

#[test]
fn the_blades_of_a_fan_are_read_and_changed_as_a_propellers() {
    let mut doc = Document::new(MockKernel::default());
    let def = started(
        &doc,
        json!({"query": "fan_start", "kind": "axial", "with": ["ring"]}),
    );
    command(&mut doc, json!({"cmd": "add_feature", "def": def}));
    let blade = |doc: &Design| query(doc, json!({"query": "propeller_blade", "uid": "F1"}));
    let before = blade(&doc);
    assert_eq!(before["blades"], 7);
    // Halfway into the ring, but the last station still the whole radius.
    let fan = query(&doc, json!({"query": "fan", "uid": "F1"}));
    assert_eq!(before["diameter"], fan["diameter"]);
    let ratio = before["stations"][1]["radius_ratio"].as_f64().unwrap();
    assert!((ratio - 0.7).abs() < 1e-9, "{ratio}");
    let added = command(
        &mut doc,
        json!({"cmd": "add_propeller_station", "uid": "F1", "station": {"radius_ratio": "85 %"}}),
    );
    assert_eq!(
        (&added["station"], &added["index"]),
        (&json!("s4"), &json!(2))
    );
    assert_eq!(blade(&doc)["stations"].as_array().unwrap().len(), 4);
}

#[test]
fn what_makes_no_fan_leaves_the_design_as_it_was() {
    let mut doc = Document::new(MockKernel::default());
    let empty = doc.to_json();
    let ducted = started(&doc, json!({"query": "fan_start", "kind": "ducted"}));
    for (field, value, says) in [
        ("bore", json!({"diameter": 40}), "the bore is too large"),
        (
            "frame",
            json!({"size": 120, "depth": 25, "inset": 1}),
            "no such part",
        ),
        ("operation", json!("join"), "bodies of its own"),
        ("tip_gap", Value::Null, "needs a tip gap"),
        ("stations", json!([]), "two stations or more"),
    ] {
        let mut def = ducted.clone();
        if value.is_null() {
            def.as_object_mut().unwrap().remove(field);
        } else {
            def[field] = value;
        }
        let error = run(&mut doc, json!({"cmd": "add_feature", "def": def})).unwrap_err();
        assert!(error.contains(says), "{field}: {error}");
        assert_eq!(doc.to_json(), empty, "{field}");
    }
    let shown = doc
        .preview(&json!({"cmd": "add_feature", "def": ducted}).to_string())
        .unwrap();
    let shown: Value = serde_json::from_str(&shown).unwrap();
    assert_eq!(shown["fan"]["stator_blades"], 5, "{shown}");
    assert_eq!(shown["propeller"]["blades"], 6);
    assert_eq!(doc.to_json(), empty);
}
