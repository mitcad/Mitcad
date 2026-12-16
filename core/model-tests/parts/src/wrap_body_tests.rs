// SPDX-License-Identifier: MIT
//! Wrap Body (mitcad#5024) in documents with the mock kernel: a plate 20
//! across the axis bent at R = 50 with its bottom as the neutral face, the
//! kernel's spec (the foot of the axis, its direction, the side away from
//! it, the radius), the remark on the angle and the copies that close a
//! full turn, the body keeping its id and its faces' names; Flip bending
//! the other way; and the refusals in words: an axis not parallel to the
//! neutral face, an axis on it, a body that reaches the axis and a body
//! wider than one full turn.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn rejected(doc: &mut Document<MockKernel>, value: Value) -> String {
    match add(doc, value) {
        Err(error) => error.to_string(),
        Ok(uid) => match status(doc, uid) {
            FeatureStatus::Failed(message) => message.agent_text().to_owned(),
            other => panic!("expected a failure, got {other:?}"),
        },
    }
}

fn last_wrap(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("wrap_body "))
        .cloned()
        .expect("a wrap")
}

/// A plate on XY, x from -10 to 10, y from 0 to 10, z from 0 to 2: its
/// body's uid.
fn plate(doc: &mut Document<MockKernel>) -> String {
    let uid = add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [-10, 0], "length": 20, "width": 10,
               "height": 2, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    format!("{uid}.b0")
}

/// Wrap Body of `body` with the plane z = 0 as its neutral face, round the
/// axis along y through (0, 0, `z`).
fn wrap(body: &str, z: f64, extra: Value) -> Value {
    let mut value = json!({"type": "wrap_body", "bodies": [body],
        "neutral": {"origin": [0, 0, 0], "normal": [0, 0, 1]},
        "axis": {"origin": [0, 0, z], "direction": [0, 1, 0]}});
    for (k, v) in extra.as_object().unwrap() {
        value[k] = v.clone();
    }
    value
}

#[test]
fn a_plate_wraps_round_an_axis_below_its_bottom() {
    let mut doc = Document::new(MockKernel::default());
    let body = plate(&mut doc);
    let uid = add(&mut doc, wrap(&body, -50.0, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The foot of the axis on the plane, along y, the plate away from the
    // axis along +z, R = 50.
    assert_eq!(
        last_wrap(&doc),
        "wrap_body origin [0, 0, 0] along [0, 1, 0] away [0, 0, 1] radius 50"
    );
    // 20 mm at 50 mm: 0.4 rad, 15.708 copies round; 16 close it at
    // 16 x 20 / 2 pi = 50.9296 mm.
    let remarks: Vec<String> = doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect();
    assert_eq!(
        remarks,
        vec![
            "the bodies wrap through 22.92 degrees about the axis: a full turn takes 15.708 \
             copies; 16 copies close it with the axis 50.9296 mm from the neutral face"
                .to_owned()
        ]
    );
    // The body keeps its id and its faces their names.
    let shape = doc.body_shape(body.parse().unwrap()).expect("the body");
    assert!(shape.history.starts_with("wrapped("), "{}", shape.history);
    let box_uid = body.trim_end_matches(".b0");
    for role in ["bottom", "top", "side0", "side1", "side2", "side3"] {
        assert!(
            shape
                .faces
                .iter()
                .any(|f| f.to_string() == format!("{box_uid}:{role}")),
            "{:?}",
            shape.faces
        );
    }
}

#[test]
fn a_whole_number_of_copies_is_said_as_such() {
    let mut doc = Document::new(MockKernel::default());
    let body = plate(&mut doc);
    // 20 mm is a sixth of the turn at 60 / pi mm.
    let radius = 60.0 / std::f64::consts::PI;
    let uid = add(&mut doc, wrap(&body, -radius, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let remarks: Vec<String> = doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect();
    assert_eq!(
        remarks,
        vec![
            "the bodies wrap through 60 degrees about the axis: 6 copies close a full turn"
                .to_owned()
        ]
    );
}

#[test]
fn flip_bends_the_other_way() {
    let mut doc = Document::new(MockKernel::default());
    let body = plate(&mut doc);
    let uid = add(&mut doc, wrap(&body, -50.0, json!({"flip": true}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Round the axis' mirror image 50 above: away from it is -z.
    assert_eq!(
        last_wrap(&doc),
        "wrap_body origin [0, 0, 0] along [0, 1, 0] away [0, 0, -1] radius 50"
    );
}

#[test]
fn wraps_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let body = plate(&mut doc);
    // An axis that climbs out of the plane.
    let mut slanted = wrap(&body, -50.0, json!({}));
    slanted["axis"]["direction"] = json!([0, 1, 0.1]);
    let error = rejected(&mut doc, slanted);
    assert!(
        error.contains("the axis is not parallel to the neutral face"),
        "{error}"
    );
    // An axis in the neutral plane.
    let error = rejected(&mut doc, wrap(&body, 0.0, json!({})));
    assert!(
        error.contains("the axis lies on the neutral face"),
        "{error}"
    );
    // The axis 1 above the bottom: the plate, 2 thick, reaches past it.
    let error = rejected(&mut doc, wrap(&body, 1.0, json!({})));
    assert!(error.contains("the body reaches the axis"), "{error}");
    // 20 across at R = 3: more than 2 pi 3 = 18.85.
    let error = rejected(&mut doc, wrap(&body, -3.0, json!({})));
    assert!(
        error.contains("the body would wrap past one full turn"),
        "{error}"
    );
    // A neutral face that is no plane and an axis that is no line are
    // refused before the feature runs.
    let mut no_plane = wrap(&body, -50.0, json!({}));
    no_plane["neutral"] = json!("x");
    assert!(!rejected(&mut doc, no_plane).is_empty());
}
