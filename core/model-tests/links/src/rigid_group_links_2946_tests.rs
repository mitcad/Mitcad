// SPDX-License-Identifier: MIT
//! A Rigid Group made in a parent of linked subassemblies (mitcad#2946,
//! GitHub mitcad/Mitcad#929), with the mock kernel: a parent with one
//! linked subassembly sliding on a rail and one free, and a grown parent
//! with seven, five of them on rails. A new group made last, after the
//! rails' joints, holds its members when a rail's joint is driven, in both;
//! a group made before the joints keeps working beside it.
//!
//! The linked design: Base:1 grounded, Key:1 sliding along x on it (a
//! joint of its own), so that each linked subassembly brings a joint of
//! its own. The parent: Frame:1 grounded; the linked occurrence k slides
//! along x on Frame's point (0, 100 k, 0).

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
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

fn uid(reply: &Value) -> FeatureUid {
    reply["uid"].as_str().unwrap().parse().unwrap()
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
fn part(doc: &mut Document<MockKernel>, name: &str, at: Vec3, grounded: bool) {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block(doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    if grounded {
        doc.set_occurrence_grounded(occurrence, true).unwrap();
    }
}

/// The linked design (see the module docs), saved in a folder of its own.
fn design(name: &str) -> std::path::PathBuf {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "Base", [0.0; 3], true);
    part(&mut doc, "Key", [0.0, 0.0, 10.0], false);
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Key:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}},
               "limits": {"tx": {"min": -40, "max": 40, "rest": 0}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::write(dir.join("slide.mitcad"), doc.to_json()).unwrap();
    dir
}

/// The design inserted linked, whole: its occurrence in the root.
fn insert(doc: &mut Document<MockKernel>, dir: &Path) -> OccurrenceUid {
    let reply = run(
        doc,
        json!({"cmd": "insert_component", "path": "slide.mitcad",
               "base": dir.to_string_lossy()}),
    );
    reply["occurrence"].as_str().unwrap().parse().unwrap()
}

/// The linked occurrence `o`, the `k`th, sliding along x on Frame's point
/// (0, 100 k, 0).
fn rail(doc: &mut Document<MockKernel>, o: OccurrenceUid, k: usize) -> FeatureUid {
    let y = 100.0 * k as f64;
    let joint = run(
        doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": o.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Frame:1", "geometry": {"point": [0, y, 0]}},
               "limits": {"tx": {"min": -50, "max": 50}}, "start": {"tx": 0}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    uid(&joint)
}

fn group(doc: &mut Document<MockKernel>, members: [OccurrenceUid; 2]) -> FeatureUid {
    let reply = run(
        doc,
        json!({"cmd": "add_rigid_group",
               "occurrences": [members[0].to_string(), members[1].to_string()]}),
    );
    assert_eq!(reply["error"], Value::Null, "{reply}");
    uid(&reply)
}

fn drive(doc: &mut Document<MockKernel>, joint: FeatureUid, tx: f64) {
    run(
        doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"tx": tx}}),
    );
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

fn plus(p: Vec3, x: f64) -> Vec3 {
    [p[0] + x, p[1], p[2]]
}

/// Whether the group is ok and in effect at the marker.
fn holds(doc: &Document<MockKernel>, group: FeatureUid) -> bool {
    doc.status(group).is_some_and(|s| s.is_ok())
        && doc.rigid_groups().iter().any(|(g, _, _)| *g == group)
}

/// A parent with Frame:1 and `count` linked subassemblies.
fn parent(dir: &Path, count: usize) -> (Document<MockKernel>, Vec<OccurrenceUid>) {
    let mut doc = Document::new(MockKernel::default());
    part(&mut doc, "Frame", [0.0; 3], true);
    let linked = (0..count).map(|_| insert(&mut doc, dir)).collect();
    (doc, linked)
}

#[test]
fn a_new_group_in_a_small_parent_holds_its_members_for_an_earlier_joint() {
    let dir = design("2946-links-one");
    let (mut doc, linked) = parent(&dir, 2);
    let (first, free) = (linked[0], linked[1]);
    let slide = rail(&mut doc, first, 1);
    assert_near(at(&doc, first), [0.0, 100.0, 0.0], "on its rail");
    let free_at = at(&doc, free);
    // Made after the rail's joint.
    let group = group(&mut doc, [first, free]);
    assert!(holds(&doc, group));
    assert_near(at(&doc, free), free_at, "nothing moved");

    drive(&mut doc, slide, 25.0);
    assert!(holds(&doc, group), "{:?}", doc.status(group));
    assert_near(at(&doc, first), [25.0, 100.0, 0.0], "driven");
    assert_near(at(&doc, free), plus(free_at, 25.0), "held to it");
}

#[test]
fn a_new_group_in_a_parent_of_seven_linked_subassemblies_holds_its_members() {
    let dir = design("2946-links-seven");
    let (mut doc, linked) = parent(&dir, 7);
    // An older group, made before the joints: the first two move as one.
    let older = group(&mut doc, [linked[0], linked[1]]);
    let mut rails = std::collections::BTreeMap::new();
    for k in [0, 2, 3, 4, 5] {
        rails.insert(k, rail(&mut doc, linked[k], k + 1));
    }
    let second_at = at(&doc, linked[1]);
    let seventh_at = at(&doc, linked[6]);
    let fifth_at = at(&doc, linked[4]);
    assert_near(at(&doc, linked[2]), [0.0, 300.0, 0.0], "third on its rail");
    // The new group, made last: the third and the seventh, which no joint
    // places.
    let newer = group(&mut doc, [linked[2], linked[6]]);
    assert!(holds(&doc, newer));
    assert_near(at(&doc, linked[6]), seventh_at, "nothing moved");

    // The third's rail driven: the seventh follows it.
    drive(&mut doc, rails[&2], 15.0);
    assert!(holds(&doc, newer), "{:?}", doc.status(newer));
    assert_near(at(&doc, linked[2]), [15.0, 300.0, 0.0], "third driven");
    assert_near(at(&doc, linked[6]), plus(seventh_at, 15.0), "seventh held");
    // The older group still works: the first's rail takes the second along.
    drive(&mut doc, rails[&0], 20.0);
    assert!(holds(&doc, older), "{:?}", doc.status(older));
    assert_near(at(&doc, linked[0]), [20.0, 100.0, 0.0], "first driven");
    assert_near(at(&doc, linked[1]), plus(second_at, 20.0), "second with it");
    // The others stay.
    assert_near(at(&doc, linked[4]), fifth_at, "fifth stays");
    assert_near(at(&doc, linked[6]), plus(seventh_at, 15.0), "seventh stays");
}
