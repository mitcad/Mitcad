// SPDX-License-Identifier: MIT
//! Wrap Body (mitcad#5024) in documents with the mock kernel: a plate 20
//! across the axis bent at R = 50 with its bottom as the neutral face, the
//! kernel's spec (the foot of the axis, its direction, the side away from
//! it, the radius), the remark on the angle and the copies that close a
//! full turn, the body keeping its id and its faces' names; Flip bending
//! the other way; and the refusals in words: an axis not parallel to the
//! neutral face, an axis on it, a body that reaches the axis and a body
//! wider than one full turn.
//!
//! Bend By Angle (mitcad#5420, GitHub #1739): a 200 mm row through 360
//! degrees at R = 200 / 2 pi, wrapped as a closed ring (the kernel told
//! it goes once round), the remark saying the radius, saved and opened
//! again with the same definition; 180 degrees half a ring; two bodies
//! side by side sharing the radius of their combined width, neither once
//! round; a wrap without an angle saved without one; the refusals of the
//! angle and of a body reaching the axis at the radius it gives.

use serde_json::{Value, json};

use mitcad_model::features::FeatureDef;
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
    let error = rejected(&mut doc, no_plane);
    assert!(error.contains("is not a plane or a planar face"), "{error}");
    let mut no_line = wrap(&body, -50.0, json!({}));
    no_line["axis"] = json!("xy");
    let error = rejected(&mut doc, no_line);
    assert!(
        error.contains("is not an axis, an edge or a face with an axis"),
        "{error}"
    );
}

/// A box on XY from x = `x0`, `length` across, y from 0 to 10, z from 0
/// to `height`: its body's uid.
fn strip(doc: &mut Document<MockKernel>, x0: f64, length: f64, height: f64) -> String {
    let uid = add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [x0, 0], "length": length, "width": 10,
               "height": height, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    format!("{uid}.b0")
}

fn remarks(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.remarks(uid).iter().map(|(m, _)| m.clone()).collect()
}

/// Whether the wrap `uid` bends through an angle.
fn has_angle(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    match &doc.feature(uid).expect("the wrap").def {
        FeatureDef::WrapBody(def) => def.angle.is_some(),
        other => panic!("not a wrap: {other:?}"),
    }
}

fn wraps(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with("wrap_body "))
        .cloned()
        .collect()
}

#[test]
fn a_row_bends_through_360_degrees_into_a_closed_ring() {
    let mut doc = Document::new(MockKernel::default());
    let body = strip(&mut doc, -100.0, 200.0, 2.0);
    // The axis 50 below only gives the direction and the side: R is
    // 200 / 2 pi, the line under the axis stays at s = 0, and the body
    // goes once round.
    let uid = add(&mut doc, wrap(&body, -50.0, json!({"angle": "360 deg"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = "wrap_body origin [0, 0, 0] along [0, 1, 0] away [0, 0, 1] radius 31.830988618 \
                full turn";
    assert_eq!(last_wrap(&doc), spec);
    assert_eq!(
        remarks(&doc, uid),
        vec![
            "the bodies wrap through 360 degrees about the axis at a radius of 31.831 mm"
                .to_owned()
        ]
    );
    let shape = doc.body_shape(body.parse().unwrap()).expect("the body");
    assert!(shape.history.starts_with("wrapped("), "{}", shape.history);

    // Saved with its angle, opened again: the same definition and wrap.
    assert!(has_angle(&doc, uid));
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    assert_eq!(
        loaded.feature(uid).unwrap().def,
        doc.feature(uid).unwrap().def
    );
    assert_eq!(last_wrap(&loaded), spec);
}

#[test]
fn a_row_bends_through_180_degrees_into_half_a_ring() {
    let mut doc = Document::new(MockKernel::default());
    let body = strip(&mut doc, -100.0, 200.0, 2.0);
    let uid = add(&mut doc, wrap(&body, -50.0, json!({"angle": "180 deg"}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // R = 200 / pi; not once round.
    assert_eq!(
        last_wrap(&doc),
        "wrap_body origin [0, 0, 0] along [0, 1, 0] away [0, 0, 1] radius 63.661977237"
    );
    assert_eq!(
        remarks(&doc, uid),
        vec![
            "the bodies wrap through 180 degrees about the axis at a radius of 63.662 mm"
                .to_owned()
        ]
    );
    // Flip bends the other way at the same radius (a fresh strip: the one
    // above is already bent).
    let mut other = Document::new(MockKernel::default());
    let body = strip(&mut other, -100.0, 200.0, 2.0);
    let flipped = add(
        &mut other,
        wrap(&body, -50.0, json!({"angle": "180 deg", "flip": true})),
    )
    .unwrap();
    assert_eq!(status(&other, flipped), FeatureStatus::Ok);
    assert!(
        last_wrap(&other).contains("away [0, 0, -1] radius 63.661977237"),
        "{}",
        last_wrap(&other)
    );
}

#[test]
fn bodies_side_by_side_share_the_radius_of_their_width() {
    let mut doc = Document::new(MockKernel::default());
    let left = strip(&mut doc, -100.0, 100.0, 2.0);
    let right = strip(&mut doc, 0.0, 100.0, 2.0);
    let mut value = wrap(&left, -50.0, json!({"angle": "360 deg"}));
    value["bodies"] = json!([left, right]);
    let uid = add(&mut doc, value).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Each half a turn at R = 200 / 2 pi: neither goes once round; the
    // first's start and the last's end meet.
    let all = wraps(&doc);
    assert!(all.len() >= 2, "{all:?}");
    for spec in &all[all.len() - 2..] {
        assert_eq!(
            spec,
            "wrap_body origin [0, 0, 0] along [0, 1, 0] away [0, 0, 1] radius 31.830988618"
        );
    }
}

#[test]
fn a_wrap_by_the_axis_distance_is_saved_without_an_angle() {
    let mut doc = Document::new(MockKernel::default());
    let body = plate(&mut doc);
    let uid = add(&mut doc, wrap(&body, -50.0, json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(!has_angle(&doc, uid));
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let written = saved["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "wrap_body")
        .expect("the wrap in the file");
    assert!(written.get("angle").is_none(), "{written}");
    // At R = 50 a body 2 pi 50 across goes once round in this mode too.
    let wide = strip(
        &mut doc,
        -50.0 * std::f64::consts::PI,
        100.0 * std::f64::consts::PI,
        2.0,
    );
    let whole = add(&mut doc, wrap(&wide, -50.0, json!({}))).unwrap();
    assert_eq!(status(&doc, whole), FeatureStatus::Ok);
    assert_eq!(
        last_wrap(&doc),
        "wrap_body origin [0, 0, 0] along [0, 1, 0] away [0, 0, 1] radius 50 full turn"
    );
}

#[test]
fn angles_are_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let body = plate(&mut doc);
    for angle in ["0 deg", "-90 deg", "400 deg"] {
        let error = rejected(&mut doc, wrap(&body, -50.0, json!({"angle": angle})));
        assert!(
            error.contains("the angle to bend through must be above 0 degrees and at most 360"),
            "{angle}: {error}"
        );
    }
    // A block 20 across and 10 thick through 360 degrees: R = 20 / 2 pi
    // = 3.18, and its far side is 10 beyond the neutral face, towards
    // the axis (the axis above it).
    let block = strip(&mut doc, -10.0, 20.0, 10.0);
    let error = rejected(&mut doc, wrap(&block, 50.0, json!({"angle": "360 deg"})));
    assert!(
        error.contains("the body reaches the axis at the radius this angle gives"),
        "{error}"
    );
    // An axis on the neutral face gives no side.
    let error = rejected(&mut doc, wrap(&body, 0.0, json!({"angle": "90 deg"})));
    assert!(
        error.contains("on the side the bodies are to bend towards"),
        "{error}"
    );
}
