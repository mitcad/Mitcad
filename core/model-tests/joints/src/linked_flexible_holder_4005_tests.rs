// SPDX-License-Identifier: MIT
//! Joints and constraints of the root between parts of a linked design
//! (mitcad#4005, GitHub mitcad/Mitcad#1365), with the mock kernel, built
//! like the report: a design Switch with three components and no joints,
//! Base at its origin, Slider 30 along x and Cap 20 up, Cap holding three
//! components of its own (Top at its origin, Core 5 and Pad 10 above it),
//! each with a 10 × 10 × 5 block, is linked whole into a new design as
//! Switch:1 at x = 100. It comes in rigid (no joint with travel).
//!
//! - The `joint_holder` query for a pick on Base and one on Top (inside
//!   Cap), the root active: the holder is Switch, which this design cannot
//!   change (`editable` false, `linked` Switch); making Switch:1 Flexible
//!   frees the picks (`flexible.make` Switch:1, no `held`). Once Switch:1
//!   is Flexible, the picks are free there (`flexible.free`). With Switch's
//!   own rigid group on Base and Cap, Flexible would not free them, in
//!   words. A local rigid subassembly stays editable (Make it in … stays).
//! - A constraint of the root between Base and Top with Switch:1 rigid is
//!   refused in words that point to Flexible on its row; with Switch:1
//!   Flexible it holds, Cap moves with its three components, and a rigid
//!   joint of the root between Slider and Top holds too. The design's own
//!   placements and the linked file do not change.
//! - Pose Component on Cap is refused as a part of the linked design, with
//!   Flexible on Switch:1 pointed to.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::joints::joint_holder;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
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

/// A command's answer, or its refusal's words.
fn answer_or_refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => result,
        Err(e) => e.to_string(),
    }
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

fn distance(a: Vec3, b: Vec3) -> f64 {
    ((a[0] - b[0]).powi(2) + (a[1] - b[1]).powi(2) + (a[2] - b[2]).powi(2)).sqrt()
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
/// Core and Pad in it), no joints; with `grouped` a rigid group of its root
/// on Base and Cap.
fn switch_design(name: &str, grouped: bool) -> PathBuf {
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
    if grouped {
        let group = run(
            &mut switch,
            json!({"cmd": "add_rigid_group", "occurrences": ["Base:1", "Cap:1"]}),
        );
        assert_eq!(group["error"], Value::Null, "{group}");
    }
    std::fs::write(dir.join("switch.mitcad"), switch.to_json()).unwrap();
    dir
}

/// The new design with Switch:1 linked at x = 100, the root active.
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

fn linked(name: &str, grouped: bool) -> Linked {
    let dir = switch_design(name, grouped);
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "switch.mitcad", "base": dir.to_string_lossy(),
               "name": "Switch", "transform": {"translation": [100.0, 0.0, 0.0]}}),
    );
    let switch: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let switch1: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    // No joint with travel: it comes in rigid.
    assert!(
        !doc.is_flexible(switch1),
        "a design without joints comes in rigid"
    );
    let base = child(&doc, switch, "Base:1");
    let slider = child(&doc, switch, "Slider:1");
    let cap = child(&doc, switch, "Cap:1");
    let cap_component = doc.assembly().occurrence(cap).unwrap().component;
    let top = child(&doc, cap_component, "Top:1");
    let core = child(&doc, cap_component, "Core:1");
    let pad = child(&doc, cap_component, "Pad:1");
    let l = Linked {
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

    /// The `joint_holder` answer for a pick on Base and one on Top, the
    /// root active.
    fn holder(&self) -> Value {
        let base = self.path(&[self.switch1, self.base]);
        let top = self.path(&[self.switch1, self.cap, self.top]);
        query(
            &self.doc,
            json!({"query": "joint_holder", "occurrences": [base, top]}),
        )
    }

    /// A constraint set of the root lining Top's xy plane up with Base's:
    /// Top 20 above Base until it holds.
    fn constraint(&self) -> Value {
        json!({"cmd": "add_constraint_set", "component": "C0",
               "rows": [{"type": "align", "flip": true, "offset": 0,
                         "a": {"occurrence": self.path(&[self.switch1, self.cap, self.top]),
                               "geometry": "xy"},
                         "b": {"occurrence": self.path(&[self.switch1, self.base]),
                               "geometry": "xy"}}]})
    }

    fn make_flexible(&mut self) {
        let made = run(
            &mut self.doc,
            json!({"cmd": "set_occurrence_flexible", "occurrence": self.switch1.to_string()}),
        );
        assert_eq!(made["flexible"], true, "{made}");
    }

    /// The linked design's own placements of its parts stay as it has them.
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
fn a_linked_rigid_holder_offers_flexible_never_itself() {
    let l = linked("holder-4005-rigid", false);
    let answer = l.holder();
    assert_eq!(answer["component"], l.switch.to_string(), "{answer}");
    assert_eq!(answer["relation"], "above", "{answer}");
    // Switch changes only with its own file.
    assert_eq!(answer["editable"], false, "{answer}");
    assert_eq!(answer["linked"], l.switch.to_string(), "{answer}");
    assert_eq!(answer["linked_name"], "Switch", "{answer}");
    // Flexible on Switch:1 frees Base and Cap: the root's feature places them.
    let flexible = &answer["flexible"];
    assert_eq!(
        flexible["occurrences"],
        json!([l.switch1.to_string()]),
        "{answer}"
    );
    assert_eq!(flexible["names"], json!(["Switch:1"]), "{answer}");
    assert_eq!(flexible["make"], json!([l.switch1.to_string()]), "{answer}");
    assert_eq!(flexible["make_names"], json!(["Switch:1"]), "{answer}");
    assert_eq!(flexible["free"], false, "{answer}");
    assert_eq!(flexible["held"], Value::Null, "{answer}");

    // The model's own function, the same.
    let paths = vec![vec![l.switch1, l.base], vec![l.switch1, l.cap, l.top]];
    let holder = joint_holder(l.doc.assembly(), &paths, ComponentUid::ROOT).unwrap();
    let reach = l.doc.joint_holder_reach(&holder, ComponentUid::ROOT);
    assert!(!reach.editable);
    assert_eq!(reach.linked, Some(l.switch));
    let route = reach.flexible.expect("a Flexible route");
    assert_eq!(route.chain, vec![l.switch1]);
    assert_eq!(route.make, vec![l.switch1]);
    assert!(route.held.is_none() && !route.free());

    // A part inside Cap and Cap's own other part: Cap is the holder, inside
    // the linked design too; Flexible on Switch:1 alone does not free
    // them (Cap:1 is rigid in Switch, which changes only in its own file).
    let top = l.path(&[l.switch1, l.cap, l.top]);
    let core = l.path(&[l.switch1, l.cap, l.core]);
    let inner = query(
        &l.doc,
        json!({"query": "joint_holder", "occurrences": [top, core]}),
    );
    assert_eq!(inner["editable"], false, "{inner}");
    assert_eq!(inner["linked"], l.switch.to_string(), "{inner}");
    let held = inner["flexible"]["held"].as_str().unwrap_or_default();
    assert!(held.starts_with("Cap:1 is rigid in Switch"), "{inner}");
    assert!(!held.contains(&l.cap.to_string()), "{inner}");
}

#[test]
fn a_flexible_linked_placement_needs_no_question() {
    let mut l = linked("holder-4005-flexible", false);
    l.make_flexible();
    let answer = l.holder();
    assert_eq!(answer["editable"], false, "{answer}");
    let flexible = &answer["flexible"];
    assert_eq!(flexible["make"], json!([]), "{answer}");
    assert_eq!(flexible["free"], true, "{answer}");
    assert_eq!(flexible["held"], Value::Null, "{answer}");
}

#[test]
fn flexible_does_not_free_parts_the_design_holds_together() {
    let l = linked("holder-4005-grouped", true);
    let answer = l.holder();
    let held = answer["flexible"]["held"].as_str().unwrap_or_default();
    assert_eq!(
        held, "a rigid group or a rigid joint of Switch holds Base:1 and Cap:1 together",
        "{answer}"
    );
    // The refusal of the root's constraint does not point to Flexible.
    let mut l = l;
    let constraint = l.constraint();
    let refused = answer_or_refusal(&mut l.doc, constraint);
    assert!(refused.contains("both sides move as one"), "{refused}");
    assert!(!refused.contains("select Flexible"), "{refused}");
}

#[test]
fn a_local_rigid_subassembly_stays_the_holder() {
    // A subassembly of this design: Make it in … stays (mitcad#1856).
    let mut doc = Document::new(MockKernel::default());
    let (_, bracket1) = doc
        .create_component(Some("Bracket"), Transform::IDENTITY, true)
        .unwrap();
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    let (_, pin) = doc
        .create_component(Some("Pin"), Transform::translation([20.0, 0.0, 0.0]), false)
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let answer = query(
        &doc,
        json!({"query": "joint_holder",
               "occurrences": [format!("{bracket1}/{arm}"), format!("{bracket1}/{pin}")]}),
    );
    assert_eq!(answer["relation"], "above", "{answer}");
    assert_eq!(answer["editable"], true, "{answer}");
    assert_eq!(answer["linked"], Value::Null, "{answer}");
    assert_eq!(
        answer["flexible"]["make"],
        json!([bracket1.to_string()]),
        "{answer}"
    );
}

#[test]
fn a_root_constraint_between_free_parts_of_a_flexible_linked_placement_holds() {
    let mut l = linked("holder-4005-constraint", false);
    // Rigid: refused in words that point to Flexible.
    let constraint = l.constraint();
    let refused = answer_or_refusal(&mut l.doc, constraint);
    assert!(
        refused.contains(
            "both sides move as one (both are in Switch:1, which is rigid; select Flexible on its \
             row in the Browser so that its parts move apart)"
        ),
        "{refused}"
    );
    // The words name the placement, never its uid (the result's `places`
    // carry the uid for the Browser on purpose).
    let words = serde_json::from_str::<Value>(&refused)
        .ok()
        .and_then(|v| v["error"].as_str().map(str::to_string))
        .unwrap_or_else(|| refused.clone());
    assert!(!words.contains(&l.switch1.to_string()), "{words}");

    let mut l = linked("holder-4005-constraint-flexible", false);
    let before = l.file();
    l.make_flexible();
    let constraint = l.constraint();
    let set = run(&mut l.doc, constraint);
    assert_eq!(set["solved"], true, "{set}");
    let base = l.at(&[l.switch1, l.base]);
    let top = l.at(&[l.switch1, l.cap, l.top]);
    assert!(
        (top[2] - base[2]).abs() < 1e-6,
        "Top on Base's plane: {top:?} {base:?}"
    );
    // Cap's own components move with it.
    let core = l.at(&[l.switch1, l.cap, l.core]);
    let pad = l.at(&[l.switch1, l.cap, l.pad]);
    assert!(
        (distance(top, core) - 5.0).abs() < 1e-6,
        "Core with Cap: {top:?} {core:?}"
    );
    assert!(
        (distance(top, pad) - 10.0).abs() < 1e-6,
        "Pad with Cap: {top:?} {pad:?}"
    );
    // Slider, which nothing joins, stays where the design places it.
    assert_at(l.at(&[l.switch1, l.slider]), [130.0, 0.0, 0.0], "Slider");
    l.assert_design_unchanged();
    assert_eq!(l.file(), before, "the linked file does not change");
}

#[test]
fn a_root_joint_between_free_parts_of_a_flexible_linked_placement_holds() {
    let mut l = linked("holder-4005-joint", false);
    let before = l.file();
    l.make_flexible();
    let (slider, top) = (
        l.path(&[l.switch1, l.slider]),
        l.path(&[l.switch1, l.cap, l.top]),
    );
    let joint = run(
        &mut l.doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": slider, "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": top, "geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let slider = l.at(&[l.switch1, l.slider]);
    let top = l.at(&[l.switch1, l.cap, l.top]);
    assert_at(slider, top, "Slider's origin on Top's");
    let core = l.at(&[l.switch1, l.cap, l.core]);
    assert!(
        (distance(top, core) - 5.0).abs() < 1e-6,
        "Core with Cap: {top:?} {core:?}"
    );
    // Base, which nothing joins, stays.
    assert_at(l.at(&[l.switch1, l.base]), [100.0, 0.0, 0.0], "Base");
    l.assert_design_unchanged();
    assert_eq!(l.file(), before, "the linked file does not change");
}

/// The x axis of a path's last occurrence in the design.
fn x_axis(l: &Linked, path: &[OccurrenceUid]) -> Vec3 {
    let t = l.doc.path_transform(path);
    let (o, x) = (t.apply_point([0.0; 3]), t.apply_point([1.0, 0.0, 0.0]));
    [x[0] - o[0], x[1] - o[1], x[2] - o[2]]
}

#[test]
fn a_root_joint_on_free_parts_drives_and_drags_for_the_placement_alone() {
    // A revolute joint of the root from Slider to Top, driven to 90°, as
    // Animate Joint drives it: Slider and Cap turn against each other,
    // Cap's components with it.
    let mut l = linked("holder-4005-drive", false);
    l.make_flexible();
    let (slider, top) = (
        l.path(&[l.switch1, l.slider]),
        l.path(&[l.switch1, l.cap, l.top]),
    );
    let joint = run(
        &mut l.doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": slider, "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": top, "geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let uid = joint["uid"].as_str().unwrap().to_owned();
    let driven = l.doc.command(
        &json!({"cmd": "drive_joint", "joint": uid, "values": {"rz": "90 deg"}}).to_string(),
    );
    assert!(driven.is_ok(), "{driven:?}");
    let (a, b) = (
        x_axis(&l, &[l.switch1, l.slider]),
        x_axis(&l, &[l.switch1, l.cap, l.top]),
    );
    let dot = a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
    assert!(
        dot.abs() < 1e-6,
        "turned 90° against each other: {a:?} {b:?}"
    );
    let (top_at, core_at) = (
        l.at(&[l.switch1, l.cap, l.top]),
        l.at(&[l.switch1, l.cap, l.core]),
    );
    assert_at(l.at(&[l.switch1, l.slider]), top_at, "Slider on Top");
    assert!(
        (distance(top_at, core_at) - 5.0).abs() < 1e-6,
        "Core with Cap: {top_at:?} {core_at:?}"
    );
    l.assert_design_unchanged();

    // A slider joint of the root along z from Top to Base: Cap dragged up
    // along it (points in Switch's coordinates), for Switch:1 alone.
    let mut l = linked("holder-4005-drag", false);
    l.make_flexible();
    let (top, base) = (
        l.path(&[l.switch1, l.cap, l.top]),
        l.path(&[l.switch1, l.base]),
    );
    let joint = run(
        &mut l.doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "z",
               "a": {"occurrence": top, "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": base, "geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    l.doc
        .drag_occurrence_at(
            &[l.switch1, l.cap],
            Some([0.0, 0.0, 20.0]),
            [0.0, 0.0, 35.0],
        )
        .unwrap();
    let top_at = l.at(&[l.switch1, l.cap, l.top]);
    assert!(
        top_at[2] > 21.0 && (top_at[0] - 100.0).abs() < 1e-6 && top_at[1].abs() < 1e-6,
        "Cap dragged up along the slider: {top_at:?}"
    );
    assert_at(
        l.at(&[l.switch1, l.cap, l.core]),
        [top_at[0], top_at[1], top_at[2] + 5.0],
        "Core with Cap",
    );
    l.assert_design_unchanged();
}

#[test]
fn pose_component_on_a_linked_part_points_to_flexible() {
    let mut l = linked("holder-4005-pose", false);
    let by = Transform::translation([0.0, 0.0, 5.0]);
    // Top, a part of Cap inside the linked design, as the reporter posed.
    let refused = l
        .doc
        .pose_occurrence(&[l.switch1, l.cap, l.top], &by)
        .unwrap_err()
        .to_string();
    assert!(
        refused.starts_with("Cap is part of Switch, which is linked from "),
        "{refused}"
    );
    assert!(
        refused.ends_with(
            "; it changes only with that file. To move its parts in this design, select Flexible \
             on Switch:1's row in the Browser and place them with joints and constraints"
        ),
        "{refused}"
    );
    // Cap itself, placed in Switch.
    let refused = l
        .doc
        .pose_occurrence(&[l.switch1, l.cap], &by)
        .unwrap_err()
        .to_string();
    assert!(refused.starts_with("Switch is linked from "), "{refused}");
    assert!(
        refused.contains("select Flexible on Switch:1's row in the Browser"),
        "{refused}"
    );
    // Flexible: still refused (the design's part is posed only in its own
    // design), its free parts move through joints and drags.
    l.make_flexible();
    let refused = l
        .doc
        .pose_occurrence(&[l.switch1, l.cap], &by)
        .unwrap_err()
        .to_string();
    assert!(
        refused.ends_with(
            "Switch:1 is Flexible: drag its free parts, or place them with joints and \
             constraints of this design"
        ),
        "{refused}"
    );
    l.assert_design_unchanged();
}
