// SPDX-License-Identifier: MIT
//! A coil's flat ends (mitcad#3361), with the mock kernel: Flat Start,
//! Start Transition, End Transition and Flat End reach the kernel as a
//! helix's `ends` (the start's flat part and transition, the end's
//! transition and flat part, radians) for a start only, an end only and
//! both, also on a clockwise, tapered coil of a square section placed on a
//! rotated plane; they are kept by an edit and by saving and opening; a
//! coil without them reaches the kernel as before; a spiral, a negative
//! angle and a flat part of a full turn are refused.

use std::f64::consts::{FRAC_PI_2, PI};

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, String> {
    doc.add_feature(&def(value), None)
        .map(|added| added.uid)
        .map_err(|e| e.to_string())
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

/// The angles of the last coil's ends the kernel got (none without them).
fn ends(doc: &Document<MockKernel>) -> Option<[f64; 4]> {
    let spec = last_spec(doc);
    assert!(spec.starts_with("coil "), "{spec}");
    let (_, angles) = spec.split_once(" ends ")?;
    let angles: Vec<f64> = angles
        .split_whitespace()
        .map(|a| a.parse().unwrap())
        .collect();
    Some(angles.try_into().unwrap())
}

fn assert_ends(doc: &Document<MockKernel>, expected: [f64; 4]) {
    let got = ends(doc).unwrap_or_else(|| panic!("no ends in {}", last_spec(doc)));
    for (g, e) in got.iter().zip(expected) {
        assert!((g - e).abs() < 1e-9, "ends {got:?}, expected {expected:?}");
    }
}

fn feature_def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let answer: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    answer["def"].clone()
}

/// A circular-section coil of 3 turns of pitch 10 on XY, with `extra`.
fn coil(extra: Value) -> Value {
    let mut value = json!({"type": "coil", "plane": "xy", "center": [0, 0], "diameter": 40,
        "helix": {"type": "revolutions_and_pitch", "revolutions": 3, "pitch": 10},
        "section_size": 4, "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

#[test]
fn a_coils_flat_ends_reach_the_kernel_and_are_kept() {
    let mut b = block();
    // No ends: the kernel gets the coil as before.
    let plain = add(&mut b.doc, coil(json!({}))).unwrap();
    assert_eq!(b.doc.status(plain), Some(&FeatureStatus::Ok));
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with(
            "diameter 40 revolutions 3 pitch 10 angle 0 spiral false clockwise false \
             Circular OnCenter size 4"
        ),
        "{spec}"
    );
    assert_eq!(ends(&b.doc), None);
    assert!(feature_def(&b.doc, plain).get("start").is_none());
    assert!(feature_def(&b.doc, plain).get("end").is_none());

    // A start only: a flat part of 270 degrees and a transition of 90.
    let uid = add(
        &mut b.doc,
        coil(json!({"start": {"flat_angle": "270 deg", "transition_angle": "90 deg"}})),
    )
    .unwrap();
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_ends(&b.doc, [1.5 * PI, FRAC_PI_2, 0.0, 0.0]);

    // Edited to an end only.
    b.doc
        .edit_feature(
            uid,
            &def(coil(
                json!({"end": {"flat_angle": "180 deg", "transition_angle": "90 deg"}}),
            )),
        )
        .unwrap();
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_ends(&b.doc, [0.0, 0.0, FRAC_PI_2, PI]);
    assert!(feature_def(&b.doc, uid).get("start").is_none());
    assert!(feature_def(&b.doc, uid).get("end").is_some());

    // Both ends, on a clockwise, tapered coil of a square section on a
    // rotated plane (XZ), its height given.
    b.doc
        .edit_feature(
            uid,
            &def(
                json!({"type": "coil", "plane": "xz", "center": [10, 5], "diameter": 40,
                "helix": {"type": "revolutions_and_height", "revolutions": 4, "height": 30},
                "angle": "5 deg", "clockwise": true, "section": "square",
                "section_size": 3, "operation": "new_body",
                "start": {"flat_angle": "90 deg", "transition_angle": "45 deg"},
                "end": {"flat_angle": "90 deg", "transition_angle": "45 deg"}}),
            ),
        )
        .unwrap();
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    let spec = last_spec(&b.doc);
    assert!(
        spec.contains("axis [-0.0, 1.0, 0.0]")
            && spec.contains("revolutions 4 pitch 7.5")
            && spec.contains("clockwise true Square"),
        "{spec}"
    );
    assert_ends(&b.doc, [FRAC_PI_2, PI / 4.0, PI / 4.0, FRAC_PI_2]);

    // Saved and opened: the same definition, the angles' expressions kept.
    let saved = feature_def(&b.doc, uid);
    let reopened = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(feature_def(&reopened, uid), saved);
    // In the file: each angle a parameter with its expression, in the
    // order flat start, start transition, end transition, flat end.
    let file: Value = serde_json::from_str(&reopened.to_json()).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "coil" && f.get("start").is_some())
        .expect("the coil with ends in the file");
    let expressions: Vec<String> = [
        ("start", "flat_angle"),
        ("start", "transition_angle"),
        ("end", "transition_angle"),
        ("end", "flat_angle"),
    ]
    .iter()
    .map(|(side, key)| {
        let name = &feature[side][key];
        file["parameters"]
            .as_array()
            .unwrap()
            .iter()
            .find(|p| &p["name"] == name)
            .map(|p| p["expression"].as_str().unwrap_or_default().to_owned())
            .unwrap_or_default()
    })
    .collect();
    assert_eq!(expressions, ["90 deg", "45 deg", "45 deg", "90 deg"]);
}

#[test]
fn a_coils_flat_ends_are_checked() {
    let mut b = block();
    // A spiral has none.
    let message = add(
        &mut b.doc,
        coil(
            json!({"helix": {"type": "spiral", "revolutions": 2, "pitch": 6},
                    "end": {"flat_angle": "90 deg", "transition_angle": 0}}),
        ),
    )
    .unwrap_err();
    assert!(
        message.contains("a spiral coil has no flat ends"),
        "{message}"
    );
    // Angles of zero or more.
    let message = add(
        &mut b.doc,
        coil(json!({"start": {"flat_angle": "-10 deg", "transition_angle": 0}})),
    )
    .unwrap_err();
    assert!(
        message.contains("the coil's flat start must be an angle of zero or more"),
        "{message}"
    );
    let message = add(
        &mut b.doc,
        coil(json!({"end": {"flat_angle": 0, "transition_angle": "-1 deg"}})),
    )
    .unwrap_err();
    assert!(message.contains("end transition"), "{message}");
    // A flat part of a full turn lies on itself.
    let message = add(
        &mut b.doc,
        coil(json!({"end": {"flat_angle": "360 deg", "transition_angle": "90 deg"}})),
    )
    .unwrap_err();
    assert!(
        message.contains("the coil's flat end must be less than a full turn"),
        "{message}"
    );
    // A transition longer than a turn is fine.
    let uid = add(
        &mut b.doc,
        coil(json!({"start": {"flat_angle": 0, "transition_angle": "540 deg"}})),
    )
    .unwrap();
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_ends(&b.doc, [0.0, 3.0 * PI, 0.0, 0.0]);
}
