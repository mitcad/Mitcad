// SPDX-License-Identifier: MIT
//! The Snap Fit's catch square to a face, its other side, its rule and the
//! window in a mating body (mitcad#6982) with the mock kernel: where the
//! arm and the window lie (the mock's bodies are their bounds), what the
//! rule gives, and what is refused in words. The exact shapes are in
//! tools/cli/tests/snap_fit_6982.json.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn add(doc: &mut Doc, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn edit(doc: &mut Doc, uid: FeatureUid, value: Value) {
    doc.edit_feature(uid, &def(value)).unwrap();
}

fn status(doc: &Doc, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Doc, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// A box of `size` from `at`; its faces are `top`, `side1` (towards +X),
/// `side3` (towards -X) and so on.
fn block(doc: &mut Doc, at: [f64; 3], size: [f64; 3]) -> FeatureUid {
    let uid = add(
        doc,
        json!({"type": "box", "plane": {"type": "fixed", "origin": at, "normal": [0, 0, 1],
               "x_axis": [1, 0, 0]}, "corner": [0, 0], "length": size[0], "width": size[1],
               "height": size[2], "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    uid
}

/// A mock kernel that knows a box's faces as flat ones.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel
}

/// A document with a 60 x 40 x 20 block at the origin.
fn with_block() -> (Doc, FeatureUid) {
    let mut doc = Document::new(kernel());
    let base = block(&mut doc, [0.0; 3], [60.0, 40.0, 20.0]);
    (doc, base)
}

fn face(of: FeatureUid, role: &str) -> Value {
    json!({"body": BodyUid::new(of, 0), "face": format!("{of}:{role}")})
}

/// A snap fit on the block's top at the edge towards +X: 12 long, 1.5
/// thick, 6 wide, its catch 1 deep and 2 long; with `more` over it, a null
/// taking a field out.
fn snap(base: FeatureUid, more: Value) -> Value {
    let mut made = json!({"type": "snap_fit", "body": BodyUid::new(base, 0),
        "face": format!("{base}:top"), "point": [60, 20, 20], "length": 12, "thickness": 1.5,
        "width": 6, "catch_depth": 1, "catch_length": 2, "square_to": face(base, "side1")});
    let fields = made.as_object_mut().unwrap();
    for (key, value) in more.as_object().unwrap() {
        if value.is_null() {
            fields.remove(key);
        } else {
            fields.insert(key.clone(), value.clone());
        }
    }
    made
}

/// The box round a body.
fn bounds(doc: &Doc, of: FeatureUid) -> [[f64; 3]; 2] {
    let b = doc.body_shape(BodyUid::new(of, 0)).unwrap().bounds.unwrap();
    [b.min, b.max]
}

fn assert_bounds(doc: &Doc, of: FeatureUid, min: [f64; 3], max: [f64; 3]) {
    let found = bounds(doc, of);
    for (got, want) in found.iter().flatten().zip(min.iter().chain(&max)) {
        assert!((got - want).abs() < 1e-9, "{found:?}, not {min:?} {max:?}");
    }
}

#[test]
fn the_catch_points_square_to_a_face_flipped_and_on_the_other_side() {
    let (mut doc, base) = with_block();
    let uid = add(&mut doc, snap(base, json!({}))).unwrap();
    // The arm's face stands on the point, its catch 1 out of the wall.
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_bounds(&doc, base, [0.0; 3], [61.0, 40.0, 32.0]);
    // The same as the direction itself.
    let by_direction = json!({"square_to": null, "hook": [1, 0, 0]});
    edit(&mut doc, uid, snap(base, by_direction));
    assert_bounds(&doc, base, [0.0; 3], [61.0, 40.0, 32.0]);
    // Flipped, the arm's thickness lies outside instead.
    edit(&mut doc, uid, snap(base, json!({"flip": true})));
    assert_bounds(&doc, base, [0.0; 3], [61.5, 40.0, 32.0]);
    // On the other side it grows down from the bottom.
    for fit_foot in [false, true] {
        let more = json!({"other_side": true, "fit_foot": fit_foot});
        edit(&mut doc, uid, snap(base, more));
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
        assert_bounds(&doc, base, [0.0, 0.0, -12.0], [61.0, 40.0, 20.0]);
    }
    let both = json!({"other_side": true, "flip": true});
    edit(&mut doc, uid, snap(base, both));
    assert_bounds(&doc, base, [0.0, 0.0, -12.0], [61.5, 40.0, 20.0]);
    // A face across the arm gives the catch no way.
    let across = json!({"square_to": face(base, "bottom")});
    edit(&mut doc, uid, snap(base, across));
    let e = error(&doc, uid);
    assert!(e.contains("pick a wall beside the arm"), "{e}");
}

#[test]
fn a_catch_needs_one_way_to_point_and_the_mating_body_is_another() {
    let (mut doc, base) = with_block();
    for (more, words) in [
        (
            json!({"square_to": null}),
            "a snap fit needs the way its catch points",
        ),
        (json!({"hook": [1, 0, 0]}), "not both"),
        (
            json!({"mating_face": face(base, "side3")}),
            "must be another body than the one the snap fit stands on",
        ),
        (json!({"rule": base}), "is not a plastic rule"),
        (json!({"clearance": -1}), "must not be negative"),
    ] {
        let e = add(&mut doc, snap(base, more)).unwrap_err().to_string();
        assert!(e.contains(words), "{e}, not {words}");
    }
}

#[test]
fn an_arm_outside_its_rules_walls_is_a_warning() {
    let (mut doc, base) = with_block();
    let rule = add(
        &mut doc,
        json!({"type": "plastic_rule", "rule_name": "ABS", "thickness": 1.5,
               "min_thickness": 1.2, "max_thickness": 3.5}),
    )
    .unwrap();
    let uid = add(&mut doc, snap(base, json!({"rule": rule}))).unwrap();
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    for (thickness, words) in [
        (
            1,
            "the snap fit's arm 1 mm is thinner than the smallest wall of PlasticRule1, 1.2 mm",
        ),
        (
            4,
            "the snap fit's arm 4 mm is thicker than the largest wall of PlasticRule1, 3.5 mm",
        ),
    ] {
        let more = json!({"rule": rule, "thickness": thickness});
        edit(&mut doc, uid, snap(base, more));
        assert_eq!(status(&doc, uid), FeatureStatus::Ok);
        assert_eq!(doc.warnings(uid).join("; "), words);
    }
}

#[test]
fn the_mating_body_gets_a_window_wider_by_the_clearance() {
    let (mut doc, base) = with_block();
    let rule = add(
        &mut doc,
        json!({"type": "plastic_rule", "rule_name": "ABS", "thickness": 1.5}),
    )
    .unwrap();
    // A piece of wall 1 thick, 3 beyond the arm: smaller than the window,
    // so that the mock's box round both is the window's.
    let mate = block(&mut doc, [63.0, 18.0, 30.5], [1.0, 4.0, 1.0]);
    let with = |more: Value| {
        let mut all = json!({"rule": rule, "mating_face": face(mate, "side3")});
        for (key, value) in more.as_object().unwrap() {
            all[key] = value.clone();
        }
        snap(base, all)
    };
    let uid = add(&mut doc, with(json!({}))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // The arm as without a window; the window 2 long from 10 up the arm and
    // 6 wide with the rule's 0.1 on every side, 1 and 0.1 deep into the
    // wall (it starts 5 % of that before it).
    assert_bounds(&doc, base, [0.0; 3], [61.0, 40.0, 32.0]);
    assert_bounds(&doc, mate, [63.0 - 0.055, 16.9, 29.9], [64.1, 23.1, 32.1]);
    // A clearance of its own; through the wall instead of as deep as the
    // catch.
    edit(&mut doc, uid, with(json!({"clearance": 0.5})));
    assert_bounds(&doc, mate, [63.0 - 0.075, 16.5, 29.5], [64.5, 23.5, 32.5]);
    edit(&mut doc, uid, with(json!({"window_through": true})));
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!((bounds(&doc, mate)[1][0] - 64.05).abs() < 1e-9);
    // The rule's clearance changed: the window follows.
    edit(&mut doc, uid, with(json!({})));
    edit(
        &mut doc,
        rule,
        json!({"type": "plastic_rule", "rule_name": "ABS", "thickness": 1.5, "clearance": 0.3}),
    );
    assert!((bounds(&doc, mate)[1][0] - 64.3).abs() < 1e-9);
    // A face that looks the other way.
    let away = json!({"mating_face": face(mate, "side1")});
    edit(&mut doc, uid, with(away));
    let e = error(&doc, uid);
    assert!(e.contains("must face the catch"), "{e}");
    // One behind the arm.
    let behind = block(&mut doc, [30.0, 18.0, 30.5], [1.0, 4.0, 1.0]);
    let missed = add(
        &mut doc,
        with(json!({"mating_face": face(behind, "side3")})),
    )
    .unwrap();
    let e = error(&doc, missed);
    assert!(e.contains("does not meet the mating body"), "{e}");
}

#[test]
fn a_snap_fit_repeats_as_a_feature_unless_it_cuts_a_window() {
    let (mut doc, base) = with_block();
    let mate = block(&mut doc, [63.0, 0.0, 25.0], [4.0, 40.0, 15.0]);
    let mirror = |feature: FeatureUid| {
        json!({"type": "mirror", "objects": {"type": "features", "features": [feature]},
               "plane": {"origin": [30, 0, 0], "normal": [1, 0, 0]}})
    };
    let plain = add(&mut doc, snap(base, json!({}))).unwrap();
    add(&mut doc, mirror(plain)).unwrap();
    let mated = add(
        &mut doc,
        snap(
            base,
            json!({"point": [60, 10, 20], "mating_face": face(mate, "side3")}),
        ),
    )
    .unwrap();
    let e = add(&mut doc, mirror(mated)).unwrap_err().to_string();
    assert!(
        e.contains("it also cuts the window in its mating body"),
        "{e}"
    );
}

#[test]
fn a_snap_fit_saved_before_the_new_options_is_written_and_built_as_before() {
    let (mut doc, base) = with_block();
    let before = snap(base, json!({"square_to": null, "hook": [1, 0, 0]}));
    let uid = add(&mut doc, before.clone()).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap();
    let keys = |of: &Value| {
        let mut keys: Vec<String> = of.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&feature["def"]), keys(&before));
    // And it opens again as it was.
    let mut again = Document::from_json(&doc.to_json(), kernel()).unwrap();
    again.recompute();
    assert_eq!(status(&again, uid), FeatureStatus::Ok);
    assert_bounds(&again, base, [0.0; 3], [61.0, 40.0, 32.0]);
}
