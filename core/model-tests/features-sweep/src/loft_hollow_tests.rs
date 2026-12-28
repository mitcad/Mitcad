// SPDX-License-Identifier: MIT
//! A hollow loft (mitcad#3207) in documents with the mock kernel: two
//! sketch profiles of one hole each (rings of concentric circles) reach the
//! kernel's loft, the opening's side named after the holes' curves; editing
//! either outline lofts again. Holes that cannot make one are left out
//! (mitcad#5245): a ring paired with a filled profile either way round, a
//! profile of two holes and a surface loft give the kernel the outer
//! outlines, with a warning at each profile whose holes are left out naming
//! its section. Three rings, a center line and end conditions are refused
//! in words naming the sections with the holes. The geometry (one valid
//! solid open at both ends, its volume the outside's less the opening's; the
//! outer outlines' frustum) is checked in `geometry.loft_hollow` and
//! `cli.f3_failures`.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::notice::NoticePlace;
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

/// The rings as profiles of their circles (mitcad#7383: a 3D sketch's loop
/// with a hole out of its sketch plane comes so): the opening too, not the
/// refusal such sections gave before.
#[test]
fn rings_given_as_profiles_of_curves_loft_hollow() {
    let mut doc = rings();
    let ring = |sketch: &str| {
        json!({"type": "profile_curves",
               "entries": [{"sketch": sketch, "curves": ["c1", "c3"]}]})
    };
    let mut value = loft("F1", "F3", json!({}));
    value["sections"] = json!([ring("F1"), ring("F3")]);
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(loft_count(&doc), 1);
    let faces: Vec<String> = doc
        .body_shape(BodyUid::new(uid, 0))
        .expect("the hollow loft's body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    for name in ["side(c1)", "side(c3)"] {
        let name = format!("{uid}:{name}");
        assert!(faces.contains(&name), "{name} in {faces:?}");
    }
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

/// The names of the faces of the loft's body.
fn face_names(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.body_shape(BodyUid::new(uid, 0))
        .expect("the loft's body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

/// The feature computed, its warnings exactly `expected`, each placed at
/// the ring region `r{c1}` of its sketch.
fn assert_warned(doc: &Document<MockKernel>, uid: FeatureUid, expected: &[(&str, &str)]) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let messages: Vec<&str> = expected.iter().map(|(message, _)| *message).collect();
    assert_eq!(doc.warnings(uid), messages.as_slice());
    for (message, sketch) in expected {
        let places = doc
            .warning_places(uid)
            .iter()
            .find(|(m, _)| m == message)
            .map(|(_, places)| places.clone());
        assert_eq!(
            places,
            Some(vec![NoticePlace::region_of(sketch, "r{c1}")]),
            "{message}"
        );
    }
}

#[test]
fn a_ring_with_a_filled_profile_lofts_the_outer_outlines_with_a_warning() {
    let mut doc = rings();
    for surface in [false, true] {
        // The ring first, then the filled profile first: the warning names
        // the ring's section either way round, as a solid and as a surface.
        for (first, second, ring) in [("F1", "F4", 1), ("F4", "F1", 2)] {
            let before = loft_count(&doc);
            let uid = doc
                .add_feature(&def(loft(first, second, json!({"surface": surface}))), None)
                .unwrap()
                .uid;
            let message = format!(
                "section {ring}: the hole is not lofted: a hollow loft needs a hole in every \
                 section"
            );
            assert_warned(&doc, uid, &[(message.as_str(), "F1")]);
            // One loft of the outer outlines: no opening's side.
            assert_eq!(loft_count(&doc), before + 1);
            let faces = face_names(&doc, uid);
            assert!(faces.contains(&format!("{uid}:side(c1)")), "{faces:?}");
            assert!(!faces.contains(&format!("{uid}:side(c3)")), "{faces:?}");
        }
    }
    // A hole drawn in the filled profile: two rings, the hollow loft
    // without a warning.
    let uid = doc
        .add_feature(&def(loft("F1", "F4", json!({}))), None)
        .unwrap()
        .uid;
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F4", "center": [0, 0], "diameter": 20}),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    assert!(face_names(&doc, uid).contains(&format!("{uid}:side(c3)")));
}

#[test]
fn a_surface_through_two_rings_lofts_the_outer_outlines_with_a_warning() {
    let mut doc = rings();
    let uid = doc
        .add_feature(&def(loft("F1", "F3", json!({"surface": true}))), None)
        .unwrap()
        .uid;
    assert_warned(
        &doc,
        uid,
        &[
            (
                "section 1: the hole is not lofted: a surface loft goes through the outer \
                 outlines",
                "F1",
            ),
            (
                "section 2: the hole is not lofted: a surface loft goes through the outer \
                 outlines",
                "F3",
            ),
        ],
    );
    assert!(!face_names(&doc, uid).contains(&format!("{uid}:side(c3)")));
}

#[test]
fn a_profile_of_two_holes_lofts_the_outer_outlines_with_a_warning() {
    let mut doc = rings();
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
    assert_warned(
        &doc,
        uid,
        &[
            (
                "section 1: the holes are not lofted: a hollow loft needs one hole in every \
                 section",
                "F1",
            ),
            (
                "section 2: the hole is not lofted: a hollow loft needs one hole in every \
                 section",
                "F3",
            ),
        ],
    );
    assert!(!face_names(&doc, uid).contains(&format!("{uid}:side(c3)")));
}

#[test]
fn what_a_hollow_loft_does_not_take_is_refused_naming_the_sections() {
    let mut doc = rings();
    let refused = [
        (
            json!({"start_condition": {"type": "direction", "angle": 0, "weight": 1}}),
            "sections 1 and 2: unsupported: end conditions of a hollow loft",
        ),
        (
            json!({"centerline": {"start": [0, 0, 0], "end": [0, 0, 30]}}),
            "sections 1 and 2: unsupported: a hollow loft that is closed, along a center line or \
             through rails",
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
        message.contains(
            "sections 1, 2 and 3: unsupported: a hollow loft through more than two sections"
        ),
        "{message}"
    );
    // Refused before the kernel is asked.
    assert_eq!(loft_count(&doc), 0);
}
