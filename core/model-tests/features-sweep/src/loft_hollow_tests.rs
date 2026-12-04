// SPDX-License-Identifier: MIT
//! A hollow loft (mitcad#3207) in documents with the mock kernel: two
//! sketch profiles of one hole each (rings of concentric circles) reach the
//! kernel's loft, the opening's side named after the holes' curves; editing
//! either outline lofts again; a ring paired with a filled profile, a
//! profile of two holes, three sections, a surface, a center line and end
//! conditions are refused in words. The geometry (one valid solid open at
//! both ends, its volume the outside's less the opening's) is checked in
//! `geometry.loft_hollow` and `cli.f3_failures`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The lofts the kernel was asked for.
fn loft_count(doc: &Document<MockKernel>) -> usize {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|spec| spec.starts_with("loft "))
        .count()
}

/// Sketch1 (F1) on XY: a ring of a 40 mm circle (c1, its diameter the
/// parameter `outer`) round a 30 mm one (c3: each circle's centre point
/// takes the id after it, p2). Plane1 (F2) 30 mm up;
/// Sketch2 (F3) on it: a ring of 24 mm (c1) round 20 mm (c3, the parameter
/// `inner`), so the gaps between the outlines differ at the two ends;
/// Sketch3 (F4) on it: a filled 24 mm circle (c1); Sketch4 (F5) on it: a
/// third ring, 30 mm round 10 mm. Every ring's region is `r{c1}`.
fn rings() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "outer", "value": "40 mm"},
            {"cmd": "add_parameter", "name": "inner", "value": "20 mm"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": "outer"},
            {"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 30},
            {"cmd": "add_feature", "def": {"type": "construction_plane",
              "definition": {"type": "offset", "plane": "xy", "distance": 30}}},
            {"cmd": "sketch.create", "plane": "F2"},
            {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": 24},
            {"cmd": "sketch.add_circle", "sketch": "F3", "center": [0, 0], "diameter": "inner"},
            {"cmd": "sketch.create", "plane": "F2"},
            {"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": 24},
            {"cmd": "sketch.create", "plane": "F2"},
            {"cmd": "sketch.add_circle", "sketch": "F5", "center": [0, 0], "diameter": 30},
            {"cmd": "sketch.add_circle", "sketch": "F5", "center": [0, 0], "diameter": 10},
        ]),
    );
    doc
}

fn loft(first: &str, second: &str, extra: Value) -> Value {
    let mut value = json!({"type": "loft", "sections": [
        {"type": "profile", "sketch": first, "region": "r{c1}"},
        {"type": "profile", "sketch": second, "region": "r{c1}"}],
        "operation": "new_body"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

#[test]
fn two_rings_loft_into_one_body_with_the_openings_side() {
    let mut doc = rings();
    let uid = doc
        .add_feature(&def(loft("F1", "F3", json!({}))), None)
        .unwrap()
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(loft_count(&doc), 1);
    let faces: Vec<String> = doc
        .body_shape(BodyUid::new(uid, 0))
        .expect("the hollow loft's body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    for name in ["side(c1)", "side(c3)", "start(r{c1})", "end(r{c1})"] {
        let name = format!("{uid}:{name}");
        assert!(faces.contains(&name), "{name} in {faces:?}");
    }
    // Ruled and with edges merged, as the panel sends it, alike.
    let ruled = doc
        .add_feature(
            &def(loft(
                "F1",
                "F3",
                json!({"ruled": true, "tangent_edges": "merge"}),
            )),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(doc.status(ruled), Some(&FeatureStatus::Ok));
}

#[test]
fn editing_either_outline_lofts_again() {
    let mut doc = rings();
    let uid = doc
        .add_feature(&def(loft("F1", "F3", json!({}))), None)
        .unwrap()
        .uid;
    let before = loft_count(&doc);
    // The opening's outline at the second section.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "inner", "value": 16}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(loft_count(&doc), before + 1);
    // The outside's outline at the first section.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "outer", "value": 44}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(loft_count(&doc), before + 2);
}

#[test]
fn a_ring_with_a_filled_profile_is_refused_in_words() {
    let mut doc = rings();
    let uid = doc
        .add_feature(&def(loft("F1", "F4", json!({}))), None)
        .unwrap()
        .uid;
    let message = error(&doc, uid);
    assert!(
        message.contains(
            "section 2: unsupported: the section has no hole, and a hollow loft needs one in every \
             section"
        ),
        "{message}"
    );
    // The filled one first: the same about section 1.
    let uid = doc
        .add_feature(&def(loft("F4", "F1", json!({}))), None)
        .unwrap()
        .uid;
    let message = error(&doc, uid);
    assert!(
        message.contains("section 1: unsupported: the section has no hole"),
        "{message}"
    );
    // Refused before the kernel is asked.
    assert_eq!(loft_count(&doc), 0);
}

#[test]
fn what_a_hollow_loft_does_not_take_is_refused_in_words() {
    let mut doc = rings();
    let refused = [
        (
            json!({"start_condition": {"type": "direction", "angle": 0, "weight": 1}}),
            "unsupported: end conditions of a hollow loft",
        ),
        (
            json!({"surface": true}),
            "unsupported: a surface loft through sections with holes",
        ),
        (
            json!({"centerline": {"start": [0, 0, 0], "end": [0, 0, 30]}}),
            "unsupported: a hollow loft that is closed, along a center line or through rails",
        ),
    ];
    for (extra, expected) in refused {
        let uid = doc
            .add_feature(&def(loft("F1", "F3", extra)), None)
            .unwrap()
            .uid;
        let message = error(&doc, uid);
        assert!(message.contains(expected), "{expected}: {message}");
    }
    // Three rings.
    let mut three = loft("F1", "F3", json!({}));
    three["sections"]
        .as_array_mut()
        .unwrap()
        .push(json!({"type": "profile", "sketch": "F5", "region": "r{c1}"}));
    let uid = doc.add_feature(&def(three), None).unwrap().uid;
    let message = error(&doc, uid);
    assert!(
        message.contains("unsupported: a hollow loft through more than two sections"),
        "{message}"
    );
    // A profile of two holes.
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [17.5, 0], "diameter": 2}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [-17.5, 0], "diameter": 2}),
    );
    let uid = doc
        .add_feature(&def(loft("F1", "F3", json!({}))), None)
        .unwrap()
        .uid;
    let message = error(&doc, uid);
    assert!(
        message.contains("section 1: unsupported: a loft section with more than one hole"),
        "{message}"
    );
    assert_eq!(loft_count(&doc), 0);
}
