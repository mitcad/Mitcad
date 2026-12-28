// SPDX-License-Identifier: MIT
//! A new linked subassembly starts Flexible when its mechanism can move
//! (mitcad#3608, GitHub mitcad/Mitcad#1220) with the mock kernel.
//!
//! A design whose Arm turns on a revolute hinge, and one whose Key slides
//! along x within ±40 mm, on a grounded Base, inserted linked: the new
//! placement is Flexible at once, in the insertion's one undo step; its
//! part drags and its joint drives for it alone, within its limits, and the
//! `joints` query lists its values (what the Browser's Animate uses); the
//! source file stays as it was. Rigid-only, jointless and fully held
//! designs (a slider whose limits leave no travel) stay rigid, as does a
//! row of a configured design that suppresses the only movable joint; the
//! other row, and a second insert that reuses its component, start
//! Flexible. The same mechanism inserted twice keeps a pose per placement,
//! and Flexible turned off for one stays off through saving, reopening and
//! updating the link. A flexible placement nested in the design counts, a
//! rigid one does not, and the nested state stays as the design has it.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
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

/// A component `name` placed in the active component at `at`, with a
/// block; the active component stays.
fn part(doc: &mut Document<MockKernel>, name: &str, at: Vec3) -> OccurrenceUid {
    let active = doc.assembly().active;
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block(doc);
    doc.activate_component(active).unwrap();
    occurrence
}

/// A design of Base:1 at the origin, grounded, and `moving`:1 at
/// `at`, joined by `joint` (an `add_joint` command without its sides,
/// none for no joint): side a on the moving part's origin, side b on the
/// Base at the same place.
fn mechanism(moving: &str, at: Vec3, joint: Option<Value>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let base = part(&mut doc, "Base", [0.0; 3]);
    doc.set_occurrence_grounded(base, true).unwrap();
    part(&mut doc, moving, at);
    if let Some(mut joint) = joint {
        joint["cmd"] = json!("add_joint");
        joint["a"] = json!({"occurrence": format!("{moving}:1"), "geometry": {"point": [0, 0, 0]}});
        joint["b"] = json!({"occurrence": "Base:1", "geometry": {"point": at}});
        let added = run(&mut doc, joint);
        assert_eq!(added["solved"], true, "{added}");
    }
    doc
}

/// The Key sliding along x on the Base within ±40 mm.
fn slider() -> Document<MockKernel> {
    slider_within(40.0)
}

/// The Key sliding along x on the Base within ±`limit` mm.
fn slider_within(limit: f64) -> Document<MockKernel> {
    mechanism(
        "Key",
        [0.0, 0.0, 10.0],
        Some(json!({"kind": "slider", "slide_axis": "x",
                    "limits": {"tx": {"min": -limit, "max": limit}}})),
    )
}

/// The Arm turning about z on the Base, its origin on the hinge's axis.
fn hinge() -> Document<MockKernel> {
    mechanism(
        "Arm",
        [0.0, 0.0, 10.0],
        Some(json!({"kind": "revolute", "limits": {"rz": {"min": "-120 deg", "max": "120 deg"}}})),
    )
}

/// `doc` written to `file` in a folder of its own.
fn saved(name: &str, file: &str, doc: &Document<MockKernel>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::write(dir.join(file), doc.to_json()).unwrap();
    dir
}

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// `file` inserted linked with `more` (`config`, `transform`): its
/// component and occurrence.
fn insert(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    file: &str,
    more: Value,
) -> (ComponentUid, OccurrenceUid) {
    let mut cmd = json!({"cmd": "insert_component", "path": file, "base": base(dir)});
    for (key, value) in more.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    let reply = run(doc, cmd);
    (
        reply["component"].as_str().unwrap().parse().unwrap(),
        reply["occurrence"].as_str().unwrap().parse().unwrap(),
    )
}

/// The occurrence placed in `linked` whose component is named after
/// `name` (`Key`, `Key 2`).
fn inside(doc: &Document<MockKernel>, linked: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(linked)
        .find(|o| a.name(o.component).starts_with(name))
        .unwrap_or_else(|| panic!("no {name} in {}", a.name(linked)))
        .uid
}

/// Where the origin of `part` is through the placement `placed`.
fn at(doc: &Document<MockKernel>, placed: OccurrenceUid, part: OccurrenceUid) -> Vec3 {
    doc.path_transform(&[placed, part]).apply_point([0.0; 3])
}

#[test]
fn a_linked_slider_starts_flexible_and_drags_alone_in_one_undo_step() {
    let dir = saved("3608-slider", "slider.mitcad", &slider());
    let source = std::fs::read_to_string(dir.join("slider.mitcad")).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let (linked, first) = insert(&mut doc, &dir, "slider.mitcad", json!({}));
    assert!(doc.is_flexible(first), "a linked slider starts Flexible");
    // One undo step: the placement and its Flexible state together.
    assert_eq!(doc.undo_label(), Some("Insert slider.mitcad"));
    let key = inside(&doc, linked, "Key");
    assert_near(at(&doc, first, key), [0.0, 0.0, 10.0], "at rest");

    // A second placement of the same file, apart: Flexible of its own.
    let (other, second) = insert(
        &mut doc,
        &dir,
        "slider.mitcad",
        json!({"transform": {"translation": [200, 0, 0]}}),
    );
    assert!(doc.is_flexible(second));
    let other_key = inside(&doc, other, "Key");

    // Dragged at once: the Key slides along the design's joint for the
    // first placement alone.
    run(
        &mut doc,
        json!({"cmd": "drag_occurrence", "occurrence": format!("{first}/{key}"),
               "point": [0, 0, 10], "target": [30, 0, 10]}),
    );
    assert_near(at(&doc, first, key), [30.0, 0.0, 10.0], "dragged");
    assert_near(
        at(&doc, second, other_key),
        [200.0, 0.0, 10.0],
        "the other placement keeps its pose",
    );
    // Driven, as the Drive Joint dialog's values and Animate drive it, for
    // the second alone; its limits hold.
    let joint = doc
        .features()
        .find(|f| f.component == other && f.name.starts_with("Joint"))
        .unwrap()
        .uid;
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(),
               "occurrence": second.to_string(), "values": {"tx": -20}}),
    );
    assert_near(at(&doc, second, other_key), [180.0, 0.0, 10.0], "driven");
    assert_near(at(&doc, first, key), [30.0, 0.0, 10.0], "the first stays");
    let refused = command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(),
               "occurrence": second.to_string(), "values": {"tx": 50}}),
    )
    .unwrap_err();
    assert!(refused.contains("outside its limits"), "{refused}");
    // The joints query has the placement's values, for Animate.
    let joints = query(&doc, json!({"query": "joints"}));
    let listed = joints["flexible"].as_array().unwrap();
    assert!(
        listed
            .iter()
            .any(|f| f["occurrence"] == json!(second.to_string())),
        "{joints}"
    );
    // The design's definition and its file stay as they were.
    let refused = command(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"tx": 5}}),
    )
    .unwrap_err();
    assert!(refused.contains("linked from"), "{refused}");
    assert_eq!(
        std::fs::read_to_string(dir.join("slider.mitcad")).unwrap(),
        source
    );
    assert!(doc.assembly().component(linked).unwrap().link.is_some());

    // Undone: the drags and drives, then the second insert removes its
    // placement and its Flexible state at once; redone, both come back.
    while doc.assembly().occurrence(second).is_some() {
        doc.undo().expect("an undo step");
    }
    assert!(doc.is_flexible(first));
    doc.redo().expect("the insert again");
    assert!(doc.is_flexible(second));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_linked_hinge_starts_flexible_and_turns_for_its_placement_alone() {
    let dir = saved("3608-hinge", "hinge.mitcad", &hinge());
    let mut doc = Document::new(MockKernel::default());
    let (linked, first) = insert(&mut doc, &dir, "hinge.mitcad", json!({}));
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([200.0, 0.0, 0.0])))
        .unwrap();
    assert!(doc.is_flexible(first));
    let arm = inside(&doc, linked, "Arm");
    let joint = doc
        .features()
        .find(|f| f.component == linked && f.name.starts_with("Joint"))
        .unwrap()
        .uid;
    // A point of the Arm off the hinge's axis turns about it, for the
    // first placement alone.
    let off = |doc: &Document<MockKernel>, placed: OccurrenceUid| {
        doc.path_transform(&[placed, arm])
            .apply_point([10.0, 0.0, 0.0])
    };
    assert_near(off(&doc, first), [10.0, 0.0, 10.0], "at rest");
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(),
               "occurrence": first.to_string(), "values": {"rz": "90 deg"}}),
    );
    let turned = off(&doc, first);
    assert!(
        turned[0].abs() < 1e-6 && (turned[1].abs() - 10.0).abs() < 1e-6,
        "turned a quarter about the hinge: {turned:?}"
    );
    assert_near(off(&doc, second), [210.0, 0.0, 10.0], "the copy stays");
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn rigid_only_jointless_and_fully_held_designs_stay_rigid() {
    let designs = [
        (
            "rigid",
            mechanism("Key", [0.0, 0.0, 10.0], Some(json!({"kind": "rigid"}))),
        ),
        ("jointless", mechanism("Key", [0.0, 0.0, 10.0], None)),
        (
            "held",
            mechanism(
                "Key",
                [0.0, 0.0, 10.0],
                Some(json!({"kind": "slider", "slide_axis": "x",
                            "limits": {"tx": {"min": 0, "max": 0}}})),
            ),
        ),
    ];
    for (name, design) in designs {
        let dir = saved(&format!("3608-{name}"), "part.mitcad", &design);
        let mut doc = Document::new(MockKernel::default());
        let (_, occurrence) = insert(&mut doc, &dir, "part.mitcad", json!({}));
        assert!(!doc.is_flexible(occurrence), "{name} stays rigid");
        // The Browser's Flexible still makes it so.
        doc.set_occurrence_flexible(occurrence, true).unwrap();
        assert!(doc.is_flexible(occurrence), "{name}");
        std::fs::remove_dir_all(dir).unwrap();
    }
    // A copy is no linked placement: rigid as before.
    let dir = saved("3608-copy", "slider.mitcad", &slider());
    let mut doc = Document::new(MockKernel::default());
    let (_, copied) = insert(&mut doc, &dir, "slider.mitcad", json!({"link": false}));
    assert!(!doc.is_flexible(copied));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn flexible_turned_off_stays_off_through_saving_reopening_and_updating() {
    let dir = saved("3608-override", "slider.mitcad", &slider());
    let mut doc = Document::new(MockKernel::default());
    let (_, first) = insert(&mut doc, &dir, "slider.mitcad", json!({}));
    let (_, second) = insert(
        &mut doc,
        &dir,
        "slider.mitcad",
        json!({"transform": {"translation": [200, 0, 0]}}),
    );
    doc.set_occurrence_flexible(second, false).unwrap();
    assert!(
        doc.undo_label().is_some_and(|l| l.ends_with(" Rigid")),
        "{:?}",
        doc.undo_label()
    );
    assert!(doc.is_flexible(first));
    assert!(!doc.is_flexible(second));
    let path = dir.join("holder.mitcad");
    std::fs::write(&path, doc.to_json()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json_at(&text, &path, MockKernel::default()).unwrap();
    assert!(opened.is_flexible(first));
    assert!(!opened.is_flexible(second));
    // The design changes: its limits wider. Read again, each placement
    // keeps its own state.
    std::fs::write(dir.join("slider.mitcad"), slider_within(60.0).to_json()).unwrap();
    let done = opened.update_links_done(Some(&dir)).unwrap();
    assert!(!done.updated.is_empty(), "{done:?}");
    assert!(opened.is_flexible(first));
    assert!(!opened.is_flexible(second));
    std::fs::remove_dir_all(dir).unwrap();
}

/// The hinge with a parameter Swing and the rows Moving (Swing 1) and
/// Held (Swing 0), whose hinge is suppressed when Swing is below 1.
fn configured_hinge() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Swing", "expression": "1"}),
    );
    let base = part(&mut doc, "Base", [0.0; 3]);
    doc.set_occurrence_grounded(base, true).unwrap();
    part(&mut doc, "Arm", [0.0, 0.0, 10.0]);
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    run(
        &mut doc,
        json!({"cmd": "suppress_feature", "uid": joint["uid"], "expression": "Swing < 1"}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Swing"], "closed": true, "default": "Moving",
            "rows": [{"name": "Moving", "values": {"Swing": "1"}},
                     {"name": "Held", "values": {"Swing": "0"}}]}}),
    );
    doc
}

#[test]
fn a_row_that_suppresses_the_only_movable_joint_stays_rigid_and_a_reused_one_is_flexible() {
    let dir = saved("3608-configured", "hinge.mitcad", &configured_hinge());
    let mut doc = Document::new(MockKernel::default());
    let (held, rigid) = insert(&mut doc, &dir, "hinge.mitcad", json!({"config": "Held"}));
    assert!(
        !doc.is_flexible(rigid),
        "the row suppresses the only movable joint"
    );
    let (moving, first) = insert(&mut doc, &dir, "hinge.mitcad", json!({"config": "Moving"}));
    assert_ne!(moving, held);
    assert!(doc.is_flexible(first), "the row keeps the hinge");
    // The same row again places the same component: Flexible as well, with
    // a pose of its own.
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "hinge.mitcad", "base": base(&dir),
               "config": "Moving", "transform": {"translation": [200, 0, 0]}}),
    );
    assert_eq!(reply["reused"], true, "{reply}");
    assert_eq!(reply["component"], json!(moving.to_string()));
    let second: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    assert!(doc.is_flexible(second));
    let joint = doc
        .features()
        .find(|f| f.component == moving && f.name.starts_with("Joint"))
        .unwrap()
        .uid;
    run(
        &mut doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(),
               "occurrence": second.to_string(), "values": {"rz": "90 deg"}}),
    );
    let arm = inside(&doc, moving, "Arm");
    let off = |doc: &Document<MockKernel>, placed: OccurrenceUid| {
        doc.path_transform(&[placed, arm])
            .apply_point([10.0, 0.0, 0.0])
    };
    assert_near(off(&doc, first), [10.0, 0.0, 10.0], "the first stays");
    let turned = off(&doc, second);
    assert!(
        (turned[0] - 200.0).abs() < 1e-6 && (turned[1].abs() - 10.0).abs() < 1e-6,
        "the second turned: {turned:?}"
    );
    std::fs::remove_dir_all(dir).unwrap();
}

/// A design whose root places Rig:1, a subassembly holding the slider
/// (its Base grounded, its Key on its joint); Rig:1 flexible in the design
/// when `flexible`. The root has no joint of its own.
fn nested(flexible: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let (_, placed) = doc
        .create_component(Some("Rig"), Transform::IDENTITY, true)
        .unwrap();
    let base = part(&mut doc, "Base", [0.0; 3]);
    doc.set_occurrence_grounded(base, true).unwrap();
    part(&mut doc, "Key", [0.0, 0.0, 10.0]);
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x",
               "a": {"occurrence": "Key:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 10]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // A second part beside Rig:1, so that the root keeps its level.
    part(&mut doc, "Plate", [50.0, 0.0, 0.0]);
    doc.set_occurrence_grounded(placed, true).unwrap();
    if flexible {
        doc.set_occurrence_flexible(placed, true).unwrap();
    }
    doc
}

#[test]
fn a_nested_flexible_placement_counts_and_keeps_its_state() {
    for flexible in [false, true] {
        let dir = saved(
            &format!("3608-nested-{flexible}"),
            "rig.mitcad",
            &nested(flexible),
        );
        let mut doc = Document::new(MockKernel::default());
        let (linked, occurrence) = insert(&mut doc, &dir, "rig.mitcad", json!({}));
        assert_eq!(
            doc.is_flexible(occurrence),
            flexible,
            "the outer placement moves only through a flexible Rig:1"
        );
        let rig = inside(&doc, linked, "Rig");
        assert_eq!(doc.is_flexible(rig), flexible, "Rig:1 as the design has it");
        std::fs::remove_dir_all(dir).unwrap();
    }
}
