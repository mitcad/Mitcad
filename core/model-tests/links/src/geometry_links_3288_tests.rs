// SPDX-License-Identifier: MIT
//! The timeline's `geometry_links` (mitcad#3288, GitHub mitcad/Mitcad#969):
//! a feature's direct references to another component's geometry, each with
//! the feature whose geometry it uses and both occurrences, for the
//! Browser's markers on both ends. A sketch on another component's face and
//! the right one of two occurrences; nothing once the reference is gone.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::allow_attachments;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 x 5 block in the active component: its extrude, body and
/// top face.
fn block(doc: &mut Document<MockKernel>) -> (FeatureUid, BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (uid, BodyUid::new(uid, 0), format!("{uid}:end({region})"))
}

/// Root with A:1 (O1) holding a block and an empty B:1 (O2); B is active.
fn siblings() -> (Document<MockKernel>, FeatureUid, BodyUid, String) {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("A"), shift(100.0, 0.0, 10.0), true)
        .unwrap();
    let (extrude, body, face) = block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("B"), shift(0.0, 50.0, -3.0), true)
        .unwrap();
    allow_attachments(&mut doc);
    (doc, extrude, body, face)
}

/// Every feature of the timeline with `geometry_links`, by its uid.
fn linked(doc: &Document<MockKernel>) -> Vec<(String, Value)> {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|f| f.get("geometry_links").is_some())
        .map(|f| {
            (
                f["uid"].as_str().unwrap().to_owned(),
                f["geometry_links"].clone(),
            )
        })
        .collect()
}

#[test]
fn a_sketch_on_another_components_face_names_the_face_feature_and_both_occurrences() {
    let (mut doc, extrude, body, face) = siblings();
    let sketch = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": face, "body": body},
               "occurrence": "O1"}),
    )["uid"]
        .clone();
    let uid: FeatureUid = sketch.as_str().unwrap().parse().unwrap();
    assert!(doc.status(uid).unwrap().is_ok(), "{:?}", doc.status(uid));
    // The sketch alone: the block's extrude and its sketch, in A, list
    // none; the extrude is told by the sketch's entry.
    assert_eq!(
        linked(&doc),
        vec![(
            sketch.as_str().unwrap().to_owned(),
            json!([{"feature": extrude, "source": "O1", "target": "O2", "body": body}])
        )]
    );
    // The model's own list says the same.
    let links = doc.geometry_links(uid);
    assert_eq!(links.len(), 1);
    assert_eq!(links[0].feature, extrude);

    // The reference gone (the sketch undone): no entry anywhere.
    doc.undo();
    assert!(linked(&doc).is_empty(), "{:?}", linked(&doc));

    // A sketch on a plane of its own that projects the face: the same entry.
    let sketch = command(&mut doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    *doc.kernel().curves.borrow_mut() = vec![mitcad_model::kernel::Curve3::Line {
        start: [0.0, 0.0, 5.0],
        end: [10.0, 0.0, 5.0],
    }];
    command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": face, "body": body,
               "linked": true, "occurrence": "O1"}),
    );
    assert_eq!(
        linked(&doc),
        vec![(
            sketch.as_str().unwrap().to_owned(),
            json!([{"feature": extrude, "source": "O1", "target": "O2", "body": body}])
        )]
    );
}

#[test]
fn of_two_occurrences_the_one_the_face_was_picked_at_is_named() {
    let (mut doc, extrude, body, face) = siblings();
    // A placed again: A:2 (O3), beside A:1.
    let second = doc
        .add_occurrence(ComponentUid(1), ComponentUid::ROOT, shift(140.0, 0.0, 10.0))
        .unwrap();
    let sketch = command(
        &mut doc,
        json!({"cmd": "sketch.create", "plane": {"face": face, "body": body},
               "occurrence": second.to_string()}),
    )["uid"]
        .clone();
    let entries = linked(&doc);
    assert_eq!(entries.len(), 1, "{entries:?}");
    assert_eq!(entries[0].0, sketch.as_str().unwrap());
    assert_eq!(
        entries[0].1,
        json!([{"feature": extrude, "source": second.to_string(), "target": "O2", "body": body}])
    );
}
