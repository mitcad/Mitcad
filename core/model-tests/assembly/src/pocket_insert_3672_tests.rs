// SPDX-License-Identifier: MIT
//! Pocket Insert from an axis and face: geometry and placement stay in
//! one transaction, even when either is in a different component.

use mitcad_model::features::{FeatureDef, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, Transform};
use serde_json::{Value, json};

fn block(doc: &mut Document<MockKernel>, centre: [f64; 2], width: f64, height: f64) -> BodyUid {
    let uid = doc
        .add_feature(&block_def(centre, width, height), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

pub(crate) fn block_def(centre: [f64; 2], width: f64, height: f64) -> FeatureDef<ValueInput> {
    def(json!({
        "type": "box", "plane": "xy", "corner": centre.map(|v| v - width / 2.0),
        "length": width, "width": width, "height": height, "operation": "new_body",
    }))
}

fn pocket_kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    kernel.cuts_by_bounds.set(true);
    kernel
}

pub(crate) fn sample() -> (Document<MockKernel>, Value, BodyUid, BodyUid, OccurrenceUid) {
    let kernel = pocket_kernel();
    kernel.insertion_axis_incomplete.set(true);
    let mut doc = Document::new(kernel);
    let (holder, at) = doc
        .create_component(
            Some("Holder"),
            Transform::translation([40.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let target = block(&mut doc, [5.0, 5.0], 10.0, 5.0);
    doc.set_occurrence_grounded(at, true).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, part_at) = doc
        .create_component(
            Some("Part"),
            Transform::translation([200.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let part = block(&mut doc, [0.0, 0.0], 4.0, 2.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let input = json!({
        "type": "pocket_insert",
        "context": {"component": "C0", "occurrence": ""},
        "target": {"component": holder, "occurrence": at.to_string(), "body": target},
        "target_axis": {"origin": [4.0, 5.0, 0.0], "direction": [0, 0, 1]},
        "target_face": {"body": target, "face": format!("{}:top", target.feature)},
        "exit_face": {"body": target, "face": format!("{}:side1", target.feature)},
        "part_occurrence": part_at.to_string(),
        "part_face": {"body": part, "face": format!("{}:bottom", part.feature)},
        "part_axis": "z",
        "offset": 1.0, "angle": 0.25, "clearance": 0.2,
    });
    (doc, input, target, part, part_at)
}

fn close(actual: [f64; 3], expected: [f64; 3]) {
    for (a, b) in actual.into_iter().zip(expected) {
        assert!((a - b).abs() < 1.0e-6, "{actual:?} != {expected:?}");
    }
}

#[test]
fn the_pocket_and_seat_edit_recompute_and_undo_together() {
    let (mut doc, mut input, target, part, part_at) = sample();
    let original = doc.placement(part_at).unwrap();
    let target_before = doc.body_shape(target).unwrap().history.clone();
    let part_before = doc.body_shape(part).unwrap().history.clone();
    let preview = doc.preview_add(&def(input.clone()), None).unwrap();
    assert_eq!(preview.status, FeatureStatus::Ok);
    assert!(preview.tool);
    assert!(
        preview
            .remarks
            .iter()
            .any(|(message, places)| message.contains("choose Back") && !places.is_empty())
    );
    let frame = preview.pocket_insert_frame.unwrap();
    close(frame.translation, [44.0, 5.0, 4.0]);
    close(frame.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]);
    assert_eq!(doc.placement(part_at), Some(original));

    let undo = doc.undo_depth();
    let uid = doc.add_feature(&def(input.clone()), None).unwrap().uid;
    assert_eq!(doc.undo_depth(), undo + 1);
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.joint_result(uid).is_some());
    close(
        doc.placement(part_at).unwrap().translation,
        [44.0, 5.0, 4.0],
    );
    assert!(
        doc.body_shape(target)
            .unwrap()
            .history
            .contains("insertion_prism(axis")
    );
    assert_eq!(doc.body_shape(part).unwrap().history, part_before);
    doc.undo();
    assert_eq!(doc.body_shape(target).unwrap().history, target_before);
    assert_eq!(doc.placement(part_at), Some(original));
    doc.redo();

    input["sweep_from"] = json!("back");
    input["offset"] = json!(2.0);
    let preview = doc.preview_edit(uid, &def(input.clone())).unwrap();
    assert_eq!(preview.status, FeatureStatus::Ok);
    assert!(preview.remarks.is_empty());
    doc.edit_feature(uid, &def(input)).unwrap();
    close(
        doc.placement(part_at).unwrap().translation,
        [44.0, 5.0, 3.0],
    );
    assert!(
        doc.body_shape(target)
            .unwrap()
            .history
            .contains("insertion_prism(back")
    );
    let swept_before = doc.kernel().calls.borrow()["insertion_prism"];
    doc.edit_feature(part.feature, &block_def([0.0, 0.0], 5.0, 2.0))
        .unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.kernel().calls.borrow()["insertion_prism"] > swept_before);
    close(
        doc.placement(part_at).unwrap().translation,
        [44.0, 5.0, 3.0],
    );
    let saved = doc.to_json();
    let mut reopened = Document::from_json(&saved, pocket_kernel()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.status(uid), Some(&FeatureStatus::Ok));
    close(
        reopened.placement(part_at).unwrap().translation,
        [44.0, 5.0, 3.0],
    );
    assert_eq!(reopened.to_json(), saved);
}

#[test]
fn a_part_that_cannot_be_seated_leaves_the_target_unchanged() {
    let (mut doc, input, target, _part, part_at) = sample();
    let target_before = doc.body_shape(target).unwrap().history.clone();
    let original = doc.placement(part_at);
    doc.set_occurrence_grounded(part_at, true).unwrap();
    let uid = doc.add_feature(&def(input), None).unwrap().uid;
    assert!(doc.kernel().calls.borrow().contains_key("insertion_prism"));
    assert!(doc.status(uid).unwrap().failure().is_some());
    assert_eq!(doc.body_shape(target).unwrap().history, target_before);
    assert_eq!(doc.placement(part_at), original);
    assert!(doc.joint_result(uid).is_none());
}
