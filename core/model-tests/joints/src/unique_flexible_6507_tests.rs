// SPDX-License-Identifier: MIT
//! Make Unique of flexible occurrences, and of what moves in them
//! (mitcad#6507), with the mock kernel: the parts stay where the occurrence
//! had them, its joint values and the places of its free parts are the
//! copy's, and motion studies and Assembly Positions move what they moved.
//! Reparent Occurrence of a flexible occurrence out of another one: the
//! study and the Position move its joint where it is now.
//!
//! The components have no bodies: the joints are on fixed points of their
//! coordinates, as in `flexible_tests.rs`.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{ComponentCopy, Document};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn query(doc: &Doc, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

#[track_caller]
fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// The Arm's tip in its coordinates.
const TIP: Vec3 = [50.0, 0.0, 0.0];

/// The Arm's tip where a path from the root has it.
fn tip(doc: &Doc, path: &[OccurrenceUid]) -> Vec3 {
    doc.path_transform(path).apply_point(TIP)
}

/// The copy's occurrence of `part`.
fn copied(copy: &ComponentCopy, part: OccurrenceUid) -> OccurrenceUid {
    copy.occurrences
        .get(&part)
        .copied()
        .unwrap_or_else(|| panic!("{part} is copied"))
}

/// A Hinge in the active component: its Arm turns on a pin at its origin
/// (a revolute joint of the Hinge's own). The Hinge's component and
/// occurrence, the Arm's occurrence and the joint; the Hinge is active.
fn hinge(doc: &mut Doc) -> (ComponentUid, OccurrenceUid, OccurrenceUid, FeatureUid) {
    let (component, placed) = doc
        .create_component(Some("Hinge"), Transform::IDENTITY, true)
        .unwrap();
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(component).unwrap();
    let joint = run(
        doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let joint = joint["uid"].as_str().unwrap().parse().unwrap();
    (component, placed, arm, joint)
}

fn drive(doc: &mut Doc, joint: FeatureUid, flexible: OccurrenceUid, rz: &str) {
    run(
        doc,
        json!({"cmd": "drive_joint", "joint": joint, "occurrence": flexible.to_string(),
               "values": {"rz": rz}}),
    );
}

/// A study turning a joint a quarter in its 10 steps, for a flexible
/// occurrence alone or in its own component.
fn add_study(doc: &mut Doc, name: &str, joint: FeatureUid, flexible: Option<OccurrenceUid>) {
    let mut key = json!({"joint": joint, "motion": "rz", "points": [[0, 0], [10, "90 deg"]]});
    if let Some(flexible) = flexible {
        key["occurrence"] = json!(flexible);
    }
    run(
        doc,
        json!({"cmd": "add_motion_study", "name": name, "steps": 10, "keys": [key]}),
    );
}

/// The joint and the occurrence of each key of a study.
fn keys(doc: &Doc, name: &str) -> Vec<(FeatureUid, Option<OccurrenceUid>)> {
    let studies = doc.motion_studies();
    let study = studies.iter().find(|s| s.name == name).unwrap();
    study.keys.iter().map(|k| (k.joint, k.occurrence)).collect()
}

/// The joint, the occurrence and the value of each entry of a Position.
fn position(doc: &Doc, name: &str) -> Vec<(String, Option<String>, f64)> {
    let listed = query(doc, json!({"query": "assembly_positions"}));
    let positions = listed["positions"].as_array().unwrap();
    let found = positions.iter().find(|p| p["name"] == name).unwrap();
    let text = |v: &Value| v.as_str().map(str::to_owned);
    found["joints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|j| {
            (
                text(&j["joint"]).unwrap(),
                j.get("occurrence").and_then(text),
                j["value"].as_f64().unwrap(),
            )
        })
        .collect()
}

/// The own values of a flexible occurrence.
fn position_values(doc: &Doc, flexible: OccurrenceUid) -> Vec<(FeatureUid, f64)> {
    let occurrence = doc.assembly().occurrence(flexible).unwrap();
    let flex = occurrence.flexible.as_ref().expect("still flexible");
    flex.position
        .iter()
        .filter_map(|(joint, motions)| Some((*joint, *motions.get(&Motion::Rz)?)))
        .collect()
}

/// D1: Hinge:1 of two is flexible with its Arm turned a quarter. Made
/// unique, the Arm is where it was, the value is the copied joint's, the
/// other Hinge is as it was, and Undo gives everything back.
#[test]
fn a_flexible_occurrence_made_unique_keeps_its_pose() {
    let mut doc = Document::new(MockKernel::default());
    let (_, h1, arm, joint) = hinge(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let aside = Transform::translation([200.0, 0.0, 0.0]);
    let h2 = doc.copy_occurrence(h1, Some(aside)).unwrap();
    doc.set_occurrence_flexible(h1, true).unwrap();
    drive(&mut doc, joint, h1, "90 deg");
    assert_near(tip(&doc, &[h1, arm]), [0.0, 50.0, 0.0], "turned");

    let (_, copy) = doc.make_unique(h1).unwrap();
    let (new_arm, new_joint) = (copied(&copy, arm), copy.features[&joint]);
    assert_ne!(new_joint, joint);
    assert_near(
        tip(&doc, &[h1, new_arm]),
        [0.0, 50.0, 0.0],
        "Hinge:1's arm where it was",
    );
    assert_near(
        tip(&doc, &[h2, arm]),
        [250.0, 0.0, 0.0],
        "Hinge:2's arm where it was",
    );
    let values = position_values(&doc, h1);
    assert_eq!(values.len(), 1, "{values:?}");
    assert_eq!(values[0].0, new_joint, "the value is the copy's joint's");
    assert!((values[0].1 - FRAC_PI_2).abs() < 1e-9, "{values:?}");

    // The copy's joint is driven on from there.
    drive(&mut doc, new_joint, h1, "0 deg");
    assert_near(tip(&doc, &[h1, new_arm]), TIP, "driven back");
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_near(tip(&doc, &[h1, arm]), [0.0, 50.0, 0.0], "undone");
    let values = position_values(&doc, h1);
    assert_eq!(values.len(), 1, "{values:?}");
    assert_eq!(values[0].0, joint);
}

/// D1: a part without joints, dragged in a flexible occurrence alone, is
/// where it was dragged to after Make Unique.
#[test]
fn a_part_dragged_in_a_flexible_occurrence_stays_there_when_it_is_made_unique() {
    let mut doc = Document::new(MockKernel::default());
    let (gantry, g1) = doc
        .create_component(
            Some("Gantry"),
            Transform::translation([0.0, 0.0, 100.0]),
            true,
        )
        .unwrap();
    let along = Transform::translation([0.0, 150.0, 0.0]);
    let (_, carriage) = doc
        .create_component(Some("Carriage"), along, false)
        .unwrap();
    doc.activate_component(gantry).unwrap();
    doc.create_component(Some("Foot"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let above = Transform::translation([0.0, 0.0, 500.0]);
    let g2 = doc.copy_occurrence(g1, Some(above)).unwrap();
    doc.set_occurrence_flexible(g1, true).unwrap();
    run(
        &mut doc,
        json!({"cmd": "drag_occurrence", "occurrence": format!("{g1}/{carriage}"),
               "point": [0, 150, 0], "target": [0, 150, 40]}),
    );
    let at = |doc: &Doc, path: &[OccurrenceUid]| doc.path_transform(path).apply_point([0.0; 3]);
    let was = at(&doc, &[g1, carriage]);
    assert_near(was, [0.0, 150.0, 140.0], "dragged");

    let (_, copy) = doc.make_unique(g1).unwrap();
    let new = copied(&copy, carriage);
    assert_near(at(&doc, &[g1, new]), was, "where it was dragged to");
    let flex = doc.assembly().occurrence(g1).unwrap().flexible.clone();
    let flex = flex.expect("still flexible");
    assert!(flex.placement(&[new]).is_some(), "kept for the copy's part");
    assert!(flex.placement(&[carriage]).is_none(), "{flex:?}");
    assert_near(
        at(&doc, &[g2, carriage]),
        [0.0, 150.0, 500.0],
        "Gantry:2's Carriage",
    );
}

/// D2: a study and a Position move the joint of a flexible occurrence for
/// it alone; made unique, they move its copy, and the other values stay.
#[test]
fn studies_and_positions_of_a_flexible_occurrence_follow_make_unique() {
    let mut doc = Document::new(MockKernel::default());
    let (_, h1, arm, joint) = hinge(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let aside = Transform::translation([200.0, 0.0, 0.0]);
    let h2 = doc.copy_occurrence(h1, Some(aside)).unwrap();
    doc.set_occurrence_flexible(h1, true).unwrap();
    add_study(&mut doc, "Inside", joint, Some(h1));
    add_study(&mut doc, "Own", joint, None);
    drive(&mut doc, joint, h1, "90 deg");
    run(
        &mut doc,
        json!({"cmd": "capture_assembly_position", "name": "Up"}),
    );
    drive(&mut doc, joint, h1, "0 deg");
    assert_eq!(position(&doc, "Up").len(), 2, "{:?}", position(&doc, "Up"));

    // Hinge:1, the flexible one.
    let (_, copy) = doc.make_unique(h1).unwrap();
    let (new_arm, new_joint) = (copied(&copy, arm), copy.features[&joint]);
    assert_eq!(keys(&doc, "Inside"), [(new_joint, Some(h1))]);
    run(
        &mut doc,
        json!({"cmd": "play_study", "study": "Inside", "step": 10}),
    );
    assert_near(tip(&doc, &[h1, new_arm]), [0.0, 50.0, 0.0], "Inside played");
    assert_near(tip(&doc, &[h2, arm]), [250.0, 0.0, 0.0], "Inside: Hinge:2");
    doc.undo().unwrap();
    // The joint's own value moved Hinge:2; it still does.
    run(
        &mut doc,
        json!({"cmd": "play_study", "study": "Own", "step": 10}),
    );
    assert_near(tip(&doc, &[h2, arm]), [200.0, 50.0, 0.0], "Own played");
    assert_near(tip(&doc, &[h1, new_arm]), TIP, "Own: Hinge:1");
    doc.undo().unwrap();

    let up = position(&doc, "Up");
    let inside: Vec<_> = up.iter().filter(|(_, o, _)| o.is_some()).collect();
    assert_eq!(inside.len(), 1, "{up:?}");
    assert_eq!(inside[0].0, new_joint.to_string(), "{up:?}");
    assert_eq!(inside[0].1, Some(h1.to_string()), "{up:?}");
    run(
        &mut doc,
        json!({"cmd": "show_assembly_position", "position": "Up"}),
    );
    assert_near(tip(&doc, &[h1, new_arm]), [0.0, 50.0, 0.0], "Up shown");
    assert_near(tip(&doc, &[h2, arm]), [250.0, 0.0, 0.0], "Up: Hinge:2");
}

/// D2: a joint's own value moves every rigid placement; the one made
/// unique has a joint of its own, which the study moves beside it.
#[test]
fn a_study_of_a_joint_placed_twice_moves_both_after_make_unique() {
    let mut doc = Document::new(MockKernel::default());
    let (_, h1, arm, joint) = hinge(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let aside = Transform::translation([200.0, 0.0, 0.0]);
    let h2 = doc.copy_occurrence(h1, Some(aside)).unwrap();
    add_study(&mut doc, "Swing", joint, None);

    let (_, copy) = doc.make_unique(h2).unwrap();
    let (new_arm, new_joint) = (copied(&copy, arm), copy.features[&joint]);
    assert_eq!(keys(&doc, "Swing"), [(joint, None), (new_joint, None)]);
    run(
        &mut doc,
        json!({"cmd": "play_study", "study": "Swing", "step": 10}),
    );
    assert_near(tip(&doc, &[h1, arm]), [0.0, 50.0, 0.0], "Hinge:1's arm");
    assert_near(
        tip(&doc, &[h2, new_arm]),
        [200.0, 50.0, 0.0],
        "Hinge:2's arm",
    );
}

/// A Frame holding a flexible Hinge, itself flexible in the root.
struct Nested {
    doc: Doc,
    frame: OccurrenceUid,
    hinge: OccurrenceUid,
    arm: OccurrenceUid,
    joint: FeatureUid,
}

fn nested() -> Nested {
    let mut doc = Document::new(MockKernel::default());
    let (frame, frame_at) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    let (_, hinge, arm, joint) = hinge(&mut doc);
    doc.activate_component(frame).unwrap();
    doc.set_occurrence_grounded(hinge, true).unwrap();
    doc.set_occurrence_flexible(hinge, true).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_flexible(frame_at, true).unwrap();
    doc.set_occurrence_grounded(frame_at, true).unwrap();
    Nested {
        doc,
        frame: frame_at,
        hinge,
        arm,
        joint,
    }
}

/// D1: the flexible Frame turns the joint of the flexible Hinge inside it;
/// with the Hinge made unique in the Frame, and with the Frame itself made
/// unique, the Arm stays where the Frame has it.
#[test]
fn a_joint_nested_in_flexible_occurrences_keeps_its_value() {
    for whole in [false, true] {
        let mut n = nested();
        drive(&mut n.doc, n.joint, n.frame, "90 deg");
        let was = tip(&n.doc, &[n.frame, n.hinge, n.arm]);
        assert_near(was, [0.0, 50.0, 0.0], "turned in the Frame");
        let unique = if whole { n.frame } else { n.hinge };
        let (_, copy) = n.doc.make_unique(unique).unwrap();
        let hinge = if whole {
            copied(&copy, n.hinge)
        } else {
            n.hinge
        };
        let arm = copied(&copy, n.arm);
        assert_near(
            tip(&n.doc, &[n.frame, hinge, arm]),
            was,
            "the arm where it was",
        );
        let values = position_values(&n.doc, n.frame);
        assert_eq!(values.len(), 1, "{values:?}");
        assert_eq!(values[0].0, copy.features[&n.joint], "{values:?}");
    }
}

/// D2: the Hinge goes from the flexible Frame to the root. A study and a
/// Position that turned its Arm for the Frame alone turn it for the Hinge.
#[test]
fn studies_and_positions_follow_a_hinge_out_of_a_flexible_frame() {
    let mut n = nested();
    add_study(&mut n.doc, "Swing", n.joint, Some(n.frame));
    drive(&mut n.doc, n.joint, n.frame, "90 deg");
    run(
        &mut n.doc,
        json!({"cmd": "capture_assembly_position", "name": "Up"}),
    );
    drive(&mut n.doc, n.joint, n.frame, "0 deg");
    let frame = Some(n.frame.to_string());
    let up = position(&n.doc, "Up");
    assert!(up.iter().any(|(_, o, _)| *o == frame), "{up:?}");

    run(
        &mut n.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": format!("{}/{}", n.frame, n.hinge),
               "parent": ""}),
    );
    assert_eq!(keys(&n.doc, "Swing"), [(n.joint, Some(n.hinge))]);
    run(
        &mut n.doc,
        json!({"cmd": "play_study", "study": "Swing", "step": 10}),
    );
    let turned = [0.0, 50.0, 0.0];
    assert_near(tip(&n.doc, &[n.hinge, n.arm]), turned, "Swing played");
    n.doc.undo().unwrap();

    let up = position(&n.doc, "Up");
    let value = |o: Option<OccurrenceUid>| {
        let o = o.map(|o| o.to_string());
        let mut found = up.iter().filter(|(_, at, _)| *at == o);
        let first = found.next().map(|(_, _, value)| *value);
        assert!(found.next().is_none(), "one value each: {up:?}");
        first
    };
    assert_eq!(value(Some(n.frame)), None, "{up:?}");
    let kept = value(Some(n.hinge)).unwrap_or_else(|| panic!("{up:?}"));
    assert!((kept - FRAC_PI_2).abs() < 1e-9, "{up:?}");
    run(
        &mut n.doc,
        json!({"cmd": "show_assembly_position", "position": "Up"}),
    );
    assert_near(tip(&n.doc, &[n.hinge, n.arm]), turned, "Up shown");
}
