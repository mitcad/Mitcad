// SPDX-License-Identifier: MIT
//! A rigid group of the root on the free parts of a Flexible placement of
//! a linked design (mitcad#4009, follow-up of mitcad#4005), with the mock
//! kernel: a design Switch with three components and no joints, Base at
//! its origin, Slider 30 along x and Cap 20 up, Cap holding three
//! components of its own (Top at its origin, Core 5 and Pad 10 above it),
//! each a 10 × 10 × 5 block, linked whole into a new design as Switch:1 at
//! x = 100 and made Flexible there.
//!
//! - Rigid Group's picks on Base and on Top (inside Cap) give members
//!   through Switch:1 (`Switch:1/Base:1`, `Switch:1/Cap:1`); the group
//!   holds Base and Cap together while a rigid joint of the root moves
//!   Base onto Slider, Cap's components with it. Switch's own placements,
//!   the linked file and a second Flexible placement of Switch (Switch:2,
//!   whose Base a joint of the root moves alone) do not change.
//! - DOF counts Base and Cap as one unit under Switch:1; a drag of Cap
//!   takes Base along.
//! - A group of top-level occurrences reads and saves as before (uids);
//!   picks in two places keep their own paths (a group across levels
//!   since mitcad#4012); with Switch:1 rigid again the group joins
//!   nothing and says why.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, OccurrencePath, SketchPlane};
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::joints::rigid_group_members;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

fn minus(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}

/// A 10 × 10 × 5 block at the origin in the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// `switch.mitcad` in a folder of its own: Base, Slider and Cap (with Top,
/// Core and Pad in it), no joints.
fn switch_design(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut switch = Document::new(MockKernel::default());
    for (part, at) in [("Base", [0.0; 3]), ("Slider", [30.0, 0.0, 0.0])] {
        switch
            .create_component(Some(part), Transform::translation(at), true)
            .unwrap();
        block(&mut switch);
        switch.activate_component(ComponentUid::ROOT).unwrap();
    }
    let (cap, _) = switch
        .create_component(Some("Cap"), Transform::translation([0.0, 0.0, 20.0]), true)
        .unwrap();
    for (part, z) in [("Top", 0.0), ("Core", 5.0), ("Pad", 10.0)] {
        switch
            .create_component(Some(part), Transform::translation([0.0, 0.0, z]), true)
            .unwrap();
        block(&mut switch);
        switch.activate_component(cap).unwrap();
    }
    switch.activate_component(ComponentUid::ROOT).unwrap();
    std::fs::write(dir.join("switch.mitcad"), switch.to_json()).unwrap();
    dir
}

/// The new design with Switch:1 linked at x = 100 and made Flexible, the
/// root active.
struct Linked {
    doc: Document<MockKernel>,
    dir: PathBuf,
    switch: ComponentUid,
    switch1: OccurrenceUid,
    base: OccurrenceUid,
    slider: OccurrenceUid,
    cap: OccurrenceUid,
    top: OccurrenceUid,
    core: OccurrenceUid,
    pad: OccurrenceUid,
}

/// The occurrence named `name` placed in `component`.
fn child(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(component)
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("{name} in the linked design"))
        .uid
}

fn linked(name: &str) -> Linked {
    let dir = switch_design(name);
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "switch.mitcad", "base": dir.to_string_lossy(),
               "name": "Switch", "transform": {"translation": [100.0, 0.0, 0.0]}}),
    );
    let switch: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let switch1: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    let base = child(&doc, switch, "Base:1");
    let slider = child(&doc, switch, "Slider:1");
    let cap = child(&doc, switch, "Cap:1");
    let cap_component = doc.assembly().occurrence(cap).unwrap().component;
    let top = child(&doc, cap_component, "Top:1");
    let core = child(&doc, cap_component, "Core:1");
    let pad = child(&doc, cap_component, "Pad:1");
    let mut l = Linked {
        doc,
        dir,
        switch,
        switch1,
        base,
        slider,
        cap,
        top,
        core,
        pad,
    };
    l.flexible(switch1, true);
    assert_at(l.at(&[l.switch1, l.base]), [100.0, 0.0, 0.0], "Base");
    assert_at(l.at(&[l.switch1, l.cap, l.top]), [100.0, 0.0, 20.0], "Top");
    l
}

impl Linked {
    /// Where a path from the root puts its last occurrence's origin.
    fn at(&self, path: &[OccurrenceUid]) -> Vec3 {
        self.doc.path_transform(path).apply_point([0.0; 3])
    }

    fn path(&self, path: &[OccurrenceUid]) -> String {
        path.iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("/")
    }

    fn flexible(&mut self, o: OccurrenceUid, flexible: bool) {
        let made = run(
            &mut self.doc,
            json!({"cmd": "set_occurrence_flexible", "occurrence": o.to_string(),
                   "flexible": flexible}),
        );
        assert_eq!(made["flexible"], flexible, "{made}");
    }

    /// The root's rigid group from picks on Base and on Top (inside Cap),
    /// as Rigid Group sends them; its entry in the `joints` query.
    fn group(&mut self) -> Value {
        let (base, top) = (
            self.path(&[self.switch1, self.base]),
            self.path(&[self.switch1, self.cap, self.top]),
        );
        let added = run(
            &mut self.doc,
            json!({"cmd": "add_rigid_group", "occurrences": [base, top], "component": "C0"}),
        );
        assert_eq!(added["error"], Value::Null, "{added}");
        self.group_json()
    }

    fn group_json(&self) -> Value {
        let joints = query(&self.doc, json!({"query": "joints"}));
        joints["rigid_groups"][0].clone()
    }

    /// The design's own placements of its parts stay as it has them.
    fn assert_design_unchanged(&self) {
        let made = |o: OccurrenceUid| self.doc.assembly().occurrence(o).unwrap().transform;
        for (o, wanted) in [
            (self.base, [0.0; 3]),
            (self.slider, [30.0, 0.0, 0.0]),
            (self.cap, [0.0, 0.0, 20.0]),
            (self.top, [0.0; 3]),
            (self.core, [0.0, 0.0, 5.0]),
            (self.pad, [0.0, 0.0, 10.0]),
        ] {
            assert_at(
                made(o).apply_point([0.0; 3]),
                wanted,
                "the design's own placement",
            );
        }
        assert_at(
            self.at(&[self.switch1]),
            [100.0, 0.0, 0.0],
            "Switch:1 itself",
        );
    }

    fn file(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("switch.mitcad")).unwrap()
    }
}

#[test]
fn a_root_rigid_group_holds_free_parts_of_a_flexible_linked_placement_together() {
    let mut l = linked("rigid-group-4009-joint");
    let before = l.file();
    // A second placement of Switch, Flexible too, at x = 300.
    let switch2 = l
        .doc
        .add_occurrence(
            l.switch,
            ComponentUid::ROOT,
            Transform::translation([300.0, 0.0, 0.0]),
        )
        .unwrap();
    l.flexible(switch2, true);

    let group = l.group();
    // Members through Switch:1: Base, and Cap (Top is inside Cap, which is
    // rigid in Switch).
    assert_eq!(
        group["paths"],
        json!([l.path(&[l.switch1, l.base]), l.path(&[l.switch1, l.cap])]),
        "{group}"
    );
    assert_eq!(
        group["occurrences"],
        json!([l.base.to_string(), l.cap.to_string()]),
        "{group}"
    );
    assert_eq!(group["names"], json!(["Base:1", "Cap:1"]), "{group}");
    assert_eq!(group["active"], true, "{group}");
    assert_eq!(group["error"], Value::Null, "{group}");

    // A rigid joint of the root moves Base onto Slider: Cap comes along.
    let (base, slider) = (l.path(&[l.switch1, l.base]), l.path(&[l.switch1, l.slider]));
    let joint = run(
        &mut l.doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": base, "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": slider, "geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let base_at = l.at(&[l.switch1, l.base]);
    let slider_at = l.at(&[l.switch1, l.slider]);
    let top_at = l.at(&[l.switch1, l.cap, l.top]);
    assert!(
        (base_at[0] - 100.0).abs() > 1.0 || (slider_at[0] - 130.0).abs() > 1.0,
        "the joint moved a side: Base {base_at:?}, Slider {slider_at:?}"
    );
    assert_at(base_at, slider_at, "Base's origin on Slider's");
    // The group holds Cap where it was against Base, its components with it.
    assert_at(
        minus(top_at, base_at),
        [0.0, 0.0, 20.0],
        "Cap held 20 above Base",
    );
    assert_at(
        minus(l.at(&[l.switch1, l.cap, l.core]), top_at),
        [0.0, 0.0, 5.0],
        "Core with Cap",
    );
    assert_at(
        minus(l.at(&[l.switch1, l.cap, l.pad]), top_at),
        [0.0, 0.0, 10.0],
        "Pad with Cap",
    );

    // Switch:2, Flexible as well: the group is Switch:1's alone. A joint of
    // the root moves its Base onto its Slider; its Cap stays.
    let (base2, slider2) = (l.path(&[switch2, l.base]), l.path(&[switch2, l.slider]));
    let joint2 = run(
        &mut l.doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": base2, "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": slider2, "geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint2["solved"], true, "{joint2}");
    assert_at(
        l.at(&[switch2, l.base]),
        l.at(&[switch2, l.slider]),
        "Switch:2's Base on its Slider",
    );
    assert_at(
        l.at(&[switch2, l.cap, l.top]),
        [300.0, 0.0, 20.0],
        "Switch:2's Cap where the design places it",
    );
    // Switch:1 as the group and its joint left it.
    assert_at(
        minus(l.at(&[l.switch1, l.cap, l.top]), l.at(&[l.switch1, l.base])),
        [0.0, 0.0, 20.0],
        "Switch:1's Cap still held to its Base",
    );
    l.assert_design_unchanged();
    assert_eq!(l.file(), before, "the linked file does not change");
}

#[test]
fn dof_and_drag_follow_the_group_of_free_parts() {
    let mut l = linked("rigid-group-4009-drag");
    l.group();
    // One unit of Base and Cap under Switch:1.
    let report = l.doc.joint_dof(ComponentUid::ROOT);
    let unit = report
        .units
        .iter()
        .find(|u| u.under == vec![l.switch1] && u.occurrences.contains(&l.base))
        .unwrap_or_else(|| panic!("a unit with Base under Switch:1: {report:?}"));
    assert!(unit.occurrences.contains(&l.cap), "{report:?}");
    assert!(
        !report
            .units
            .iter()
            .any(|u| u.under == vec![l.switch1] && u.occurrences == vec![l.cap]),
        "Cap is not a unit of its own: {report:?}"
    );

    // A drag of Cap up takes Base along, for Switch:1 alone.
    l.doc
        .drag_occurrence_at(
            &[l.switch1, l.cap],
            Some([0.0, 0.0, 20.0]),
            [0.0, 0.0, 35.0],
        )
        .unwrap();
    let base_at = l.at(&[l.switch1, l.base]);
    let top_at = l.at(&[l.switch1, l.cap, l.top]);
    assert!(top_at[2] > 21.0, "Cap dragged up: {top_at:?}");
    assert!(base_at[2] > 1.0, "Base dragged along with Cap: {base_at:?}");
    let apart = minus(top_at, base_at);
    let length = (apart[0].powi(2) + apart[1].powi(2) + apart[2].powi(2)).sqrt();
    assert!(
        (length - 20.0).abs() < 1e-6,
        "Cap still 20 from Base: {top_at:?} {base_at:?}"
    );
    assert_at(
        l.at(&[l.switch1, l.slider]),
        [130.0, 0.0, 0.0],
        "Slider, which nothing joins, stays",
    );
    l.assert_design_unchanged();
}

#[test]
fn rigid_group_members_and_their_files() {
    let mut l = linked("rigid-group-4009-members");
    let a = l.doc.assembly();
    // Picks inside one Flexible placement: through it.
    assert_eq!(
        rigid_group_members(a, &[vec![l.switch1, l.base], vec![l.switch1, l.cap, l.top]]),
        vec![
            OccurrencePath(vec![l.switch1, l.base]),
            OccurrencePath(vec![l.switch1, l.cap])
        ]
    );
    // Two picks in one part: one member.
    assert_eq!(
        rigid_group_members(
            a,
            &[
                vec![l.switch1, l.cap, l.top],
                vec![l.switch1, l.cap, l.core]
            ]
        ),
        vec![OccurrencePath(vec![l.switch1, l.cap])]
    );

    // A block of the root beside it.
    let (_, post) = l
        .doc
        .create_component(Some("Post"), Transform::translation([0.0, 50.0, 0.0]), true)
        .unwrap();
    block(&mut l.doc);
    l.doc.activate_component(ComponentUid::ROOT).unwrap();
    // Picks in two places keep their own paths since mitcad#4012: a group
    // across levels (rigid_group_across_levels_4012_tests.rs).
    assert_eq!(
        rigid_group_members(l.doc.assembly(), &[vec![l.switch1, l.base], vec![post]]),
        vec![
            OccurrencePath(vec![l.switch1, l.base]),
            OccurrencePath(vec![post])
        ]
    );

    // A group of top-level occurrences reads and saves as before: uids.
    let def: FeatureDef<ValueInput> = serde_json::from_value(json!({
        "type": "rigid_group",
        "occurrences": [l.switch1.to_string(), post.to_string()]
    }))
    .unwrap();
    let FeatureDef::RigidGroup(group) = &def else {
        panic!("a rigid group: {def:?}");
    };
    assert_eq!(group.own(), Some(vec![l.switch1, post]));
    assert!(group.within().is_empty());
    let saved = serde_json::to_value(&def).unwrap();
    assert_eq!(
        saved["occurrences"],
        json!([l.switch1.to_string(), post.to_string()]),
        "{saved}"
    );
    // One through Switch:1, saved as paths.
    let group = l.group();
    assert_eq!(group["error"], Value::Null, "{group}");
    let uid: mitcad_model::ids::FeatureUid = group["uid"].as_str().unwrap().parse().unwrap();
    let entry = l.doc.features().find(|f| f.uid == uid).unwrap();
    let FeatureDef::RigidGroup(made) = &entry.def else {
        panic!("a rigid group: {:?}", entry.def);
    };
    let saved = serde_json::to_value(&made.occurrences).unwrap();
    assert_eq!(
        saved,
        json!([
            format!("{}/{}", l.switch1, l.base),
            format!("{}/{}", l.switch1, l.cap)
        ]),
        "{saved}"
    );
    let again: Vec<OccurrencePath> = serde_json::from_value(saved).unwrap();
    assert_eq!(again, made.occurrences, "the members read back as saved");
    assert_eq!(made.within(), [l.switch1]);
}

#[test]
fn a_rigid_placement_lets_the_group_join_nothing_and_says_why() {
    let mut l = linked("rigid-group-4009-rigid-again");
    let group = l.group();
    let uid: mitcad_model::ids::FeatureUid = group["uid"].as_str().unwrap().parse().unwrap();
    l.flexible(l.switch1, false);
    let warnings = l.doc.warnings(uid).to_vec();
    assert_eq!(
        warnings,
        vec![
            "Switch:1 is not Flexible, so its parts move only with it as a whole: select \
             Flexible on its row for the group to join them"
                .to_owned()
        ],
        "{warnings:?}"
    );
    assert!(!l.doc.rigid_group_in_effect(uid));
    // Flexible again: in effect.
    l.flexible(l.switch1, true);
    assert!(l.doc.warnings(uid).is_empty());
    assert!(l.doc.rigid_group_in_effect(uid));
    l.assert_design_unchanged();
}
