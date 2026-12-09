// SPDX-License-Identifier: MIT
//! A Delete Face whose faces around close over the deleted faces on the
//! same surfaces says so (mitcad#3795, cloud report #1384), with the mock
//! kernel: the body keeps its shape, which looks as if nothing was deleted
//! (a region of a face split by a sketch, the sketch still drawn there).
//! The notice is a remark (information in the result of `add_feature`,
//! nothing in the timeline's level); the feature is built and replaces the
//! body as before. A kernel that cannot place points inside the deleted
//! faces, or a deleted face the kernel lists no points of, says nothing.
//! The real geometry (a disc split out of a block's top deleted, a
//! rounding deleted) is `cli.delete_face_closed_over`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::delete_face::CLOSED_OVER;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A document with a 10 mm cube (`F1`, body `F1.b0`, its first face
/// `F1:bottom`).
fn cube(kernel: MockKernel) -> Document<MockKernel> {
    let mut doc = Document::new(kernel);
    doc.add_feature(
        &def(
            json!({"type": "box", "plane": {"type": "origin", "plane": "xy"},
                    "corner": [0.0, 0.0], "length": 10.0, "width": 10.0, "height": 10.0,
                    "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    doc
}

/// Adds a delete of `face` of the cube through the JSON api: its uid and
/// the command's result.
fn delete(doc: &mut Document<MockKernel>, face: &str) -> (FeatureUid, Value) {
    let command = json!({"cmd": "add_feature",
                         "def": {"type": "delete_face", "body": "F1.b0", "faces": [face]}});
    let reply: Value = serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap();
    let uid = reply["uid"].as_str().expect("uid").parse().unwrap();
    (uid, reply)
}

/// The feature with `uid` is built without a warning, and has changed the
/// cube's body.
fn assert_built(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    let body = doc.body_shape("F1.b0".parse().unwrap()).expect("the body");
    assert!(body.history.starts_with("delete("), "{}", body.history);
}

#[test]
fn a_delete_closed_over_by_the_faces_around_says_the_shape_is_unchanged() {
    // The mock's points inside the cube's first face are the centres of
    // its bounds' faces, and the delete keeps the bounds: every point lies
    // on the healed body's faces.
    let kernel = MockKernel::default();
    kernel.copies_by_bounds.set(true);
    let mut doc = cube(kernel);
    let (uid, reply) = delete(&mut doc, "F1:bottom");
    assert_eq!(reply["remarks"], json!([CLOSED_OVER]), "{reply}");
    let notices = reply["notices"].as_array().expect("notices");
    assert!(
        notices
            .iter()
            .any(|n| n["level"] == "info" && n["message"] == CLOSED_OVER),
        "{reply}"
    );
    assert_built(&doc, uid);
    // Information only: the timeline marks nothing.
    let timeline: Value =
        serde_json::from_str(&doc.query(r#"{"query": "timeline"}"#).unwrap()).unwrap();
    let feature = timeline["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .expect("the delete in the timeline")
        .clone();
    assert_eq!(feature["status"], "ok", "{feature}");
    assert_eq!(feature["level"], Value::Null, "{feature}");
}

#[test]
fn a_delete_says_nothing_without_points_inside_the_deleted_faces() {
    // A kernel that cannot place points inside faces.
    let mut doc = cube(MockKernel::default());
    let (uid, reply) = delete(&mut doc, "F1:bottom");
    assert_eq!(reply.get("remarks"), None, "{reply}");
    assert_built(&doc, uid);

    // The mock lists points of the cube's first face only: a delete of its
    // top has none to measure.
    let kernel = MockKernel::default();
    kernel.copies_by_bounds.set(true);
    let mut doc = cube(kernel);
    let (uid, reply) = delete(&mut doc, "F1:top");
    assert_eq!(reply.get("remarks"), None, "{reply}");
    assert_built(&doc, uid);
}
