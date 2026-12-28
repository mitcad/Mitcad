// SPDX-License-Identifier: MIT
//! A design linked with its components read at rest (mitcad#2695) when its
//! rest values do not hold together, and relationships the design adds or
//! moves earlier in its timeline read again in its order (mitcad#2902,
//! GitHub mitcad/Mitcad#929), with the mock kernel.
//!
//! The design: Base:1 grounded; Key:1 slides along x on it (Joint1, rest
//! 0, driven to 20 in the file) and is held by a ball joint (Joint2) on a
//! point of the root 20 along x, which cannot hold with Joint1 at rest;
//! Other:1 slides along x on the Base too (Joint3, driven in the file, no
//! rest), a mechanism of its own. Linked whole, Key's mechanism keeps the
//! values the file has, with a line saying so, and Other's comes in at
//! rest. A rigid group the design adds before its joints is read again
//! before them, and one added last goes after the design's joints and
//! before the joints the parent made later.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    doc.command(&text)
        .map(|reply| serde_json::from_str(&reply).unwrap())
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// A block of 10 × 10 × 5 at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

/// A component named `name` placed in the root at `at`, with a block.
fn part(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3], grounded: bool) {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block(doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    if grounded {
        doc.set_occurrence_grounded(occurrence, true).unwrap();
    }
}

/// A slider along x of `name`:1 on Base:1, its origin at `at`.
fn slide(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3], limits: Value) {
    let joint = run(
        doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": format!("{name}:1"), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": at}},
               "limits": {"tx": limits}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
}

/// The design (see the module docs), Other driven to `other` mm.
fn mechanism(other: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "Base", [0.0; 3], true);
    part(&mut doc, "Key", [0.0, 0.0, 10.0], false);
    slide(
        &mut doc,
        "Key",
        [0.0, 0.0, 10.0],
        json!({"min": -40, "max": 40, "rest": 0}),
    );
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "values": {"tx": 20}}),
    );
    let ball = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "ball",
               "a": {"occurrence": "Key:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [20, 0, 10]}}}),
    );
    assert_eq!(ball["solved"], true, "{ball}");
    part(&mut doc, "Other", [0.0, 20.0, 10.0], false);
    slide(
        &mut doc,
        "Other",
        [0.0, 20.0, 10.0],
        json!({"min": -40, "max": 40}),
    );
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": "Joint3", "values": {"tx": other}}),
    );
    doc
}

fn saved(name: &str, doc: &Document<MockKernel>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    write_source(&dir, doc);
    dir
}

fn write_source(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join("mechanism.mitcad"), doc.to_json()).unwrap();
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// The design inserted linked, whole, as `Mechanism`.
fn insert(doc: &mut Document<MockKernel>, dir: &Path) -> (ComponentUid, OccurrenceUid) {
    let reply = run(
        doc,
        json!({"cmd": "insert_component", "path": "mechanism.mitcad", "base": base(dir),
               "name": "Mechanism"}),
    );
    (
        reply["component"].as_str().unwrap().parse().unwrap(),
        reply["occurrence"].as_str().unwrap().parse().unwrap(),
    )
}

fn named(doc: &Document<MockKernel>, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("no occurrence {name}"))
        .uid
}

/// Where the origin of `name` is through the linked occurrence.
fn at(doc: &Document<MockKernel>, linked: OccurrenceUid, name: &str) -> Vec3 {
    let part = named(doc, name);
    doc.path_transform(&[linked, part]).apply_point([0.0; 3])
}

/// The features made for the design's relationships, in this design's
/// timeline order.
fn tree_features(doc: &Document<MockKernel>, linked: ComponentUid) -> Vec<FeatureUid> {
    let tree = doc
        .assembly()
        .component(linked)
        .unwrap()
        .link
        .clone()
        .unwrap()
        .tree
        .expect("linked with its components");
    let made: Vec<FeatureUid> = tree.features.iter().map(|f| f.feature).collect();
    doc.features()
        .map(|f| f.uid)
        .filter(|uid| made.contains(uid))
        .collect()
}

fn position(doc: &Document<MockKernel>, uid: FeatureUid) -> usize {
    doc.features()
        .position(|f| f.uid == uid)
        .expect("in the timeline")
}

fn is_group(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    matches!(doc.feature(uid).unwrap().def, FeatureDef::RigidGroup(_))
}

#[test]
fn a_mechanism_that_does_not_hold_at_rest_keeps_the_file_s_values() {
    let source = mechanism(5.0);
    let dir = saved("2902-rest", &source);
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir);

    // All three joints come in and hold: Key's mechanism as the file has
    // it (Joint1 driven to 20, which the ball joint needs), Other's at
    // rest (0, not the 5 it was driven to).
    let made = tree_features(&doc, linked);
    assert_eq!(made.len(), 3, "{made:?}");
    let report: Value =
        serde_json::from_str(&doc.query(&json!({"query": "joints"}).to_string()).unwrap()).unwrap();
    for j in report["joints"].as_array().unwrap() {
        assert_eq!(j["solved"], true, "{report}");
    }
    assert_near(at(&doc, occurrence, "Key:1"), [20.0, 0.0, 10.0], "Key");
    assert_near(at(&doc, occurrence, "Other:1"), [0.0, 20.0, 10.0], "Other");

    // Read again (the file changed): the same, with a line in words.
    write_source(&dir, &mechanism(7.0));
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Mechanism", "base": base(&dir)}),
    );
    let messages = reply["messages"].to_string();
    assert!(
        messages.contains(
            "Some joints of mechanism.mitcad do not hold together at their rest values, so \
             they keep the positions the file was saved with"
        ),
        "{messages}"
    );
    assert!(!messages.contains("no longer has the joint"), "{messages}");
    assert_eq!(tree_features(&doc, linked), made, "the joints kept");
    assert_near(at(&doc, occurrence, "Key:1"), [20.0, 0.0, 10.0], "Key");
    assert_near(at(&doc, occurrence, "Other:1"), [0.0, 20.0, 10.0], "Other");
}

#[test]
fn a_design_without_such_a_mechanism_comes_in_at_rest_without_a_line() {
    // Without the ball joint, Key's slider comes in at its rest value.
    let mut source = mechanism(5.0);
    let ball = source.features().find(|f| f.name == "Joint2").unwrap().uid;
    run(
        &mut source,
        json!({"cmd": "delete_feature", "uid": ball.to_string()}),
    );
    let dir = saved("2902-rest-plain", &source);
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir);
    assert_eq!(tree_features(&doc, linked).len(), 2);
    assert_near(
        at(&doc, occurrence, "Key:1"),
        [0.0, 0.0, 10.0],
        "Key at rest",
    );
    assert_near(at(&doc, occurrence, "Other:1"), [0.0, 20.0, 10.0], "Other");

    // Read again (the file changed): no line about rest values.
    run(
        &mut source,
        json!({"cmd": "drive_joint", "joint": "Joint3", "values": {"tx": 9}}),
    );
    write_source(&dir, &source);
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Mechanism", "base": base(&dir)}),
    );
    assert_eq!(reply["updated"], json!([linked.to_string()]), "{reply}");
    let messages = reply["messages"].to_string();
    assert!(!messages.contains("rest values"), "{messages}");
}

/// The design with Pin:1 above the Key, and a rigid group of the Key and
/// the Pin when `group`: before the joints (`first`) or last.
fn grouped(group: bool, first: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "Base", [0.0; 3], true);
    part(&mut doc, "Key", [0.0, 0.0, 10.0], false);
    part(&mut doc, "Pin", [0.0, 0.0, 20.0], false);
    slide(
        &mut doc,
        "Key",
        [0.0, 0.0, 10.0],
        json!({"min": -40, "max": 40}),
    );
    if group {
        run(
            &mut doc,
            json!({"cmd": "add_rigid_group", "occurrences": ["Key:1", "Pin:1"]}),
        );
        if first {
            let uid = doc
                .features()
                .find(|f| matches!(f.def, FeatureDef::RigidGroup(_)))
                .unwrap()
                .uid;
            let joint = doc
                .features()
                .position(|f| matches!(f.def, FeatureDef::Joint(_)))
                .unwrap();
            run(
                &mut doc,
                json!({"cmd": "reorder_feature", "uid": uid.to_string(), "index": joint}),
            );
        }
    }
    doc
}

#[test]
fn a_rigid_group_the_design_adds_before_its_joint_is_read_again_before_it() {
    let dir = saved("2902-group-first", &grouped(false, false));
    let mut doc = Document::new(MockKernel::default());
    let (linked, _) = insert(&mut doc, &dir);
    assert_eq!(tree_features(&doc, linked).len(), 1);

    write_source(&dir, &grouped(true, true));
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Mechanism", "base": base(&dir)}),
    );
    let made = tree_features(&doc, linked);
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(is_group(&doc, made[0]), "the group before the joint");
}

#[test]
fn a_rigid_group_the_design_adds_last_goes_before_the_parent_s_later_joints() {
    let dir = saved("2902-group-last", &grouped(false, false));
    let mut doc = Document::new(MockKernel::default());
    let (linked, occurrence) = insert(&mut doc, &dir);
    doc.set_occurrence_flexible(occurrence, true).unwrap();
    doc.set_occurrence_grounded(occurrence, true).unwrap();
    // A joint of this design on the linked Pin, made after the link.
    let pin = named(&doc, "Pin:1");
    let parent = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "ball",
               "a": {"occurrence": format!("{occurrence}/{pin}"),
                     "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 20]}}}),
    );
    assert_eq!(parent["solved"], true, "{parent}");
    let parent: FeatureUid = parent["uid"].as_str().unwrap().parse().unwrap();

    write_source(&dir, &grouped(true, false));
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Mechanism", "base": base(&dir)}),
    );
    let made = tree_features(&doc, linked);
    assert_eq!(made.len(), 2, "{made:?}");
    assert!(
        is_group(&doc, made[1]),
        "the group after the design's joint"
    );
    assert!(
        position(&doc, made[1]) < position(&doc, parent),
        "the group before the joint made here after the link"
    );
}
