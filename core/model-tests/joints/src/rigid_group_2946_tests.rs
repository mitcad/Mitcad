// SPDX-License-Identifier: MIT
//! Rigid Groups hold their members where they were made (mitcad#2946,
//! GitHub mitcad/Mitcad#929): a group made after the joint that places one
//! of its members holds the others to it when that joint is driven, as a
//! group made before the joint does; the record survives an edit and the
//! file; a group that cannot hold says why in words; a member's own
//! placement moves the others; a group saved without the record joins its
//! members as before.
//!
//! Links are components without bodies: Base:1 grounded at the origin,
//! Arm:1 sliding along x on Base's point (0, 0, 10) (Joint1), Tool:1 free
//! at (0, 50, 10).

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::ids::{FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

fn uid(result: &Value) -> FeatureUid {
    result["uid"].as_str().unwrap().parse().unwrap()
}

/// A component without bodies, its occurrence at `at` in the root.
fn link(doc: &mut Document<MockKernel>, name: &str, at: Vec3) -> OccurrenceUid {
    let (_, o) = doc
        .create_component(Some(name), Transform::translation(at), false)
        .unwrap();
    o
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

struct Rig {
    doc: Document<MockKernel>,
    arm: OccurrenceUid,
    tool: OccurrenceUid,
    slide: FeatureUid,
}

/// The links (see the module docs); with `group_first`, Arm:1 and Tool:1
/// grouped before Joint1.
fn rig(group_first: bool) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let base = link(&mut doc, "Base", [0.0; 3]);
    doc.set_occurrence_grounded(base, true).unwrap();
    let arm = link(&mut doc, "Arm", [0.0; 3]);
    let tool = link(&mut doc, "Tool", [0.0, 50.0, 10.0]);
    if group_first {
        group(&mut doc);
    }
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}},
               "limits": {"tx": {"min": -50, "max": 50}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    Rig {
        doc,
        arm,
        tool,
        slide: uid(&joint),
    }
}

fn group(doc: &mut Document<MockKernel>) -> FeatureUid {
    let group = run(
        doc,
        json!({"cmd": "add_rigid_group", "occurrences": ["Arm:1", "Tool:1"]}),
    );
    assert_eq!(group["error"], Value::Null, "{group}");
    uid(&group)
}

fn drive(doc: &mut Document<MockKernel>, joint: FeatureUid, tx: f64) {
    run(
        doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"tx": tx}}),
    );
}

fn def(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"].clone()
}

/// Whether the group is in effect at the marker (`active` of the joints
/// query).
fn active(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    doc.rigid_groups().iter().any(|(group, _, _)| *group == uid)
}

#[test]
fn a_group_made_after_the_joint_holds_its_members_when_the_joint_is_driven() {
    let Rig {
        mut doc,
        arm,
        tool,
        slide,
    } = rig(false);
    assert_near(at(&doc, arm), [0.0, 0.0, 10.0], "Arm on its slide");
    let group = group(&mut doc);
    // Nothing moves; Tool:1 is recorded 50 along y from Arm:1.
    assert_near(at(&doc, tool), [0.0, 50.0, 10.0], "Tool where it was");
    let relative = def(&doc, group)["relative"].clone();
    assert_eq!(relative.as_array().map(Vec::len), Some(1), "{relative}");
    assert!((relative[0][1][3].as_f64().unwrap() - 50.0).abs() < 1e-9);
    assert!(active(&doc, group));

    // Joint1 comes before the group: driven, it moves Arm:1, and the group
    // brings Tool:1 along.
    drive(&mut doc, slide, 20.0);
    assert!(
        doc.status(group).unwrap().is_ok(),
        "{:?}",
        doc.status(group)
    );
    assert!(active(&doc, group));
    assert_near(at(&doc, arm), [20.0, 0.0, 10.0], "Arm driven");
    assert_near(at(&doc, tool), [20.0, 50.0, 10.0], "Tool with it");
    drive(&mut doc, slide, -10.0);
    assert_near(at(&doc, arm), [-10.0, 0.0, 10.0], "Arm driven back");
    assert_near(at(&doc, tool), [-10.0, 50.0, 10.0], "Tool with it");
}

#[test]
fn a_group_made_before_the_joint_keeps_working() {
    let Rig {
        mut doc,
        arm,
        tool,
        slide,
    } = rig(true);
    // Joint1 took the group along onto the slide.
    assert_near(at(&doc, arm), [0.0, 0.0, 10.0], "Arm on its slide");
    assert_near(at(&doc, tool), [0.0, 50.0, 20.0], "Tool with it");
    drive(&mut doc, slide, 20.0);
    assert_near(at(&doc, arm), [20.0, 0.0, 10.0], "Arm driven");
    assert_near(at(&doc, tool), [20.0, 50.0, 20.0], "Tool with it");
}

#[test]
fn the_record_survives_an_edit_and_the_file() {
    let Rig {
        mut doc,
        tool,
        slide,
        ..
    } = rig(false);
    let group = group(&mut doc);
    let recorded = def(&doc, group)["relative"].clone();
    // The same members: the record stays.
    let arm = def(&doc, group)["occurrences"][0].clone();
    let other = def(&doc, group)["occurrences"][1].clone();
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": group.to_string(),
               "def": {"type": "rigid_group", "occurrences": [arm, other]}}),
    );
    assert_eq!(def(&doc, group)["relative"], recorded);
    // Another order: recorded again, Arm:1 50 along -y from Tool:1.
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": group.to_string(),
               "def": {"type": "rigid_group", "occurrences": [other, arm]}}),
    );
    let again = def(&doc, group)["relative"].clone();
    assert!(
        (again[0][1][3].as_f64().unwrap() + 50.0).abs() < 1e-9,
        "{again}"
    );

    // Saved and opened: the same, and it still holds.
    let text = doc.to_json();
    assert!(text.contains("\"relative\""), "{text}");
    let mut copy = Document::from_json(&text, MockKernel::default()).unwrap();
    copy.recompute();
    assert_eq!(def(&copy, group), def(&doc, group));
    drive(&mut copy, slide, 30.0);
    assert_near(at(&copy, tool), [30.0, 50.0, 10.0], "Tool with Arm");
}

/// `value` without the rigid groups' records, as earlier versions saved
/// them.
fn without_records(value: &mut Value) {
    match value {
        Value::Object(map) => {
            if map.get("type") == Some(&json!("rigid_group")) {
                map.remove("relative");
            }
            map.values_mut().for_each(without_records);
        }
        Value::Array(items) => items.iter_mut().for_each(without_records),
        _ => {}
    }
}

#[test]
fn a_group_saved_without_the_record_joins_its_members_as_before() {
    let Rig {
        mut doc,
        arm,
        tool,
        slide,
    } = rig(false);
    let group = group(&mut doc);
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    without_records(&mut file);
    let text = file.to_string();
    assert!(!text.contains("\"relative\""), "{text}");
    let mut old = Document::from_json(&text, MockKernel::default()).unwrap();
    old.recompute();
    assert_eq!(def(&old, group).get("relative"), None);
    assert!(active(&old, group));
    // Joint1 before it moves Arm:1 alone, as it did.
    drive(&mut old, slide, 20.0);
    assert!(
        old.status(group).unwrap().is_ok(),
        "{:?}",
        old.status(group)
    );
    assert_near(at(&old, arm), [20.0, 0.0, 10.0], "Arm driven");
    assert_near(at(&old, tool), [0.0, 50.0, 10.0], "Tool stays");
}

#[test]
fn a_group_that_cannot_hold_says_why() {
    let Rig {
        mut doc,
        tool,
        slide,
        ..
    } = rig(false);
    doc.set_occurrence_grounded(tool, true).unwrap();
    let group = group(&mut doc);
    assert!(
        doc.status(group).unwrap().is_ok(),
        "{:?}",
        doc.status(group)
    );
    // Driven, Joint1 holds Arm:1 away from the grounded Tool:1.
    drive(&mut doc, slide, 20.0);
    match doc.status(group) {
        Some(FeatureStatus::Failed(error)) => {
            assert!(error.contains("Tool:1 is grounded"), "{error}");
            assert!(
                error.contains("the rigid group cannot hold them where it was made"),
                "{error}"
            );
        }
        other => panic!("{other:?}"),
    }
    assert!(!active(&doc, group));
    assert_near(at(&doc, tool), [0.0, 50.0, 10.0], "Tool grounded");
}

#[test]
fn a_member_s_own_placement_moves_the_others() {
    let mut doc = Document::new(MockKernel::default());
    let arm = link(&mut doc, "Arm", [0.0; 3]);
    let tool = link(&mut doc, "Tool", [0.0, 50.0, 10.0]);
    group(&mut doc);
    doc.set_occurrence_transform(tool, Transform::translation([0.0, 50.0, 40.0]), false)
        .unwrap();
    assert_near(at(&doc, tool), [0.0, 50.0, 40.0], "Tool set");
    assert_near(at(&doc, arm), [0.0, 0.0, 30.0], "Arm with it");
    // One undo step takes both back.
    doc.undo();
    assert_near(at(&doc, tool), [0.0, 50.0, 10.0], "Tool back");
    assert_near(at(&doc, arm), [0.0; 3], "Arm back");

    // A grounded member refuses it in words.
    doc.set_occurrence_grounded(arm, true).unwrap();
    let error = doc
        .set_occurrence_transform(tool, Transform::translation([0.0, 50.0, 40.0]), false)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("Tool:1 is in a rigid group with Arm:1, which is grounded"),
        "{error}"
    );
}
