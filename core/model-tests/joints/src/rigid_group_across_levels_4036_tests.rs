// SPDX-License-Identifier: MIT
//! Rigid groups across levels act as one (mitcad#4036, follow-up of
//! mitcad#4012), with the mock kernel: a design Switch with three
//! components and no joints (Base at its origin, Slider 30 along x, Cap 20
//! up, each a 10 × 10 × 5 block), placed twice in a new design as Switch:1
//! and Switch:2, both Flexible; in the root a block Bracket at y = 50. A
//! rigid group of the root holds Base inside Switch:1 to Bracket.
//!
//! - A Move of the root on Bracket carries Base along for Switch:1 alone;
//!   a Move of the root on Switch:1 carries Bracket. Switch linked: the
//!   file, the design's own placements and Switch:2 do not change.
//! - A Move of the Switch's own on Base (Switch a design of this file,
//!   Switch:1 turned a quarter about z) moves Bracket by the motion Base
//!   makes in Switch:1; Switch:2's and Switch:1's other parts stay.
//! - The holder question inside a linked design counts a group across
//!   levels by each member's whole path: another part of the Flexible
//!   placement is not held by it.

use std::f64::consts::FRAC_PI_2;
use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::joint_holder;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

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

/// A component of the active one named `name` at `at`, holding a block.
fn component(doc: &mut Document<MockKernel>, name: &str, at: Transform) -> OccurrenceUid {
    let parent = doc.assembly().active;
    let (_, occurrence) = doc.create_component(Some(name), at, true).unwrap();
    block(doc);
    doc.activate_component(parent).unwrap();
    occurrence
}

/// Base, Slider and Cap in the active component.
fn switch_parts(doc: &mut Document<MockKernel>) {
    for (part, at) in [
        ("Base", [0.0; 3]),
        ("Slider", [30.0, 0.0, 0.0]),
        ("Cap", [0.0, 0.0, 20.0]),
    ] {
        component(doc, part, Transform::translation(at));
    }
}

/// The occurrence named `name` placed in `component`.
fn child(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(component)
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("{name} in the Switch"))
        .uid
}

/// A quarter turn about z, then `to`.
fn turned_to(to: Vec3) -> Transform {
    Transform::translation(to)
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap())
}

struct Rig {
    doc: Document<MockKernel>,
    /// The folder of `switch.mitcad`, when the Switch is linked.
    dir: Option<PathBuf>,
    switch: ComponentUid,
    switch1: OccurrenceUid,
    switch2: OccurrenceUid,
    base: OccurrenceUid,
    slider: OccurrenceUid,
    cap: OccurrenceUid,
    bracket: OccurrenceUid,
}

/// The rig with the Switch linked from `switch.mitcad`: Switch:1 at
/// x = 100, Switch:2 at x = 300.
fn linked_rig(name: &str) -> Rig {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut switch = Document::new(MockKernel::default());
    switch_parts(&mut switch);
    std::fs::write(dir.join("switch.mitcad"), switch.to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "switch.mitcad", "base": dir.to_string_lossy(),
               "name": "Switch", "transform": {"translation": [100.0, 0.0, 0.0]}}),
    );
    let switch: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let switch1: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    finish(doc, Some(dir), switch, switch1)
}

/// The rig with the Switch a design of this file: Switch:1 turned a
/// quarter about z at x = 100, Switch:2 at x = 300.
fn local_rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (switch, switch1) = doc
        .create_component(Some("Switch"), turned_to([100.0, 0.0, 0.0]), true)
        .unwrap();
    switch_parts(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    finish(doc, None, switch, switch1)
}

fn finish(
    mut doc: Document<MockKernel>,
    dir: Option<PathBuf>,
    switch: ComponentUid,
    switch1: OccurrenceUid,
) -> Rig {
    let switch2 = doc
        .add_occurrence(
            switch,
            ComponentUid::ROOT,
            Transform::translation([300.0, 0.0, 0.0]),
        )
        .unwrap();
    let base = child(&doc, switch, "Base:1");
    let slider = child(&doc, switch, "Slider:1");
    let cap = child(&doc, switch, "Cap:1");
    let bracket = component(
        &mut doc,
        "Bracket",
        Transform::translation([0.0, 50.0, 0.0]),
    );
    let mut r = Rig {
        doc,
        dir,
        switch,
        switch1,
        switch2,
        base,
        slider,
        cap,
        bracket,
    };
    for o in [switch1, switch2] {
        let made = run(
            &mut r.doc,
            json!({"cmd": "set_occurrence_flexible", "occurrence": o.to_string(),
                   "flexible": true}),
        );
        assert_eq!(made["flexible"], true, "{made}");
    }
    assert_at(r.at(&[r.switch1, r.base]), [100.0, 0.0, 0.0], "Base");
    assert_at(r.at(&[r.bracket]), [0.0, 50.0, 0.0], "Bracket");
    r
}

impl Rig {
    /// Where a path from the root puts its last occurrence's origin.
    fn at(&self, path: &[OccurrenceUid]) -> Vec3 {
        self.doc.path_transform(path).apply_point([0.0; 3])
    }

    /// The root's rigid group of Base inside Switch:1 and Bracket.
    fn group(&mut self) {
        let base = format!("{}/{}", self.switch1, self.base);
        let added = run(
            &mut self.doc,
            json!({"cmd": "add_rigid_group", "occurrences": [base, self.bracket.to_string()],
                   "component": "C0"}),
        );
        assert_eq!(added["error"], Value::Null, "{added}");
    }

    /// Base inside Switch:1 against Bracket.
    fn relative(&self) -> Transform {
        let bracket = self.doc.path_transform(&[self.bracket]);
        let base = self.doc.path_transform(&[self.switch1, self.base]);
        inverse(&bracket).after(&base)
    }

    /// A Move feature of `component` at the end of the timeline moving
    /// `occurrence` by `by` in the component's coordinates; its uid.
    fn add_move(
        &mut self,
        component: ComponentUid,
        occurrence: OccurrenceUid,
        by: Vec3,
    ) -> FeatureUid {
        let added = run(
            &mut self.doc,
            json!({"cmd": "add_feature", "component": component.to_string(),
                   "def": {"type": "move_occurrence", "occurrences": [occurrence.to_string()],
                           "transform": {"type": "translate_xyz",
                                         "x": by[0], "y": by[1], "z": by[2]}}}),
        );
        assert_eq!(added["error"], Value::Null, "{added}");
        added["uid"].as_str().unwrap().parse().unwrap()
    }

    fn suppress(&mut self, feature: FeatureUid, suppressed: bool) {
        run(
            &mut self.doc,
            json!({"cmd": "suppress_feature", "uid": feature.to_string(),
                   "suppressed": suppressed}),
        );
    }

    /// Every feature succeeded.
    fn assert_all_ok(&self) {
        for item in self.doc.timeline() {
            assert!(
                item.status.is_some_and(|s| s.is_ok()),
                "{} failed: {:?}",
                item.entry.name,
                item.message()
            );
        }
    }

    /// Switch:2's parts as the linked design places them, the design's own
    /// placements, and the linked file as it was.
    fn assert_linked_unchanged(&self, file: &[u8]) {
        for (part, wanted) in [
            (self.base, [300.0, 0.0, 0.0]),
            (self.slider, [330.0, 0.0, 0.0]),
            (self.cap, [300.0, 0.0, 20.0]),
        ] {
            assert_at(self.at(&[self.switch2, part]), wanted, "Switch:2's part");
        }
        let made = |o: OccurrenceUid| {
            self.doc
                .assembly()
                .occurrence(o)
                .unwrap()
                .transform
                .apply_point([0.0; 3])
        };
        assert_at(made(self.base), [0.0; 3], "the design's Base");
        assert_at(made(self.slider), [30.0, 0.0, 0.0], "the design's Slider");
        assert_at(made(self.cap), [0.0, 0.0, 20.0], "the design's Cap");
        let dir = self.dir.as_ref().expect("a linked Switch");
        assert_eq!(
            std::fs::read(dir.join("switch.mitcad")).unwrap(),
            file,
            "the linked file does not change"
        );
    }
}

fn assert_same(found: &Transform, wanted: &Transform, what: &str) {
    assert_at(
        found.apply_point([0.0; 3]),
        wanted.apply_point([0.0; 3]),
        what,
    );
    for axis in [[1.0, 0.0, 0.0], [0.0, 0.0, 1.0]] {
        assert_at(found.apply_vector(axis), wanted.apply_vector(axis), what);
    }
}

/// A Move of the root on Bracket carries Base along inside Switch:1 alone;
/// suppressed, both go back.
#[test]
fn a_move_of_the_root_member_carries_the_free_part_for_its_placement() {
    let mut r = linked_rig("rigid-group-4036-move-bracket");
    let file = std::fs::read(r.dir.as_ref().unwrap().join("switch.mitcad")).unwrap();
    r.group();
    let held = r.relative();
    let lift = r.add_move(ComponentUid::ROOT, r.bracket, [0.0, 0.0, 30.0]);
    r.assert_all_ok();
    assert_at(r.at(&[r.bracket]), [0.0, 50.0, 30.0], "Bracket moved");
    assert_at(
        r.at(&[r.switch1, r.base]),
        [100.0, 0.0, 30.0],
        "Base carried along",
    );
    assert_same(&r.relative(), &held, "Base held to Bracket");
    assert_at(
        r.at(&[r.switch1, r.slider]),
        [130.0, 0.0, 0.0],
        "Switch:1's Slider",
    );
    assert_at(
        r.at(&[r.switch1, r.cap]),
        [100.0, 0.0, 20.0],
        "Switch:1's Cap",
    );
    assert_at(r.at(&[r.switch1]), [100.0, 0.0, 0.0], "Switch:1 itself");
    r.assert_linked_unchanged(&file);

    r.suppress(lift, true);
    assert_at(r.at(&[r.bracket]), [0.0, 50.0, 0.0], "Bracket back");
    assert_at(r.at(&[r.switch1, r.base]), [100.0, 0.0, 0.0], "Base back");
    r.suppress(lift, false);
    assert_at(
        r.at(&[r.switch1, r.base]),
        [100.0, 0.0, 30.0],
        "Base carried again",
    );
}

/// A Move of the root on Switch:1 whole moves Base inside it, and the group
/// takes Bracket along; Switch:2 stays.
#[test]
fn a_move_of_the_flexible_placement_carries_the_component_of_the_root() {
    let mut r = linked_rig("rigid-group-4036-move-placement");
    let file = std::fs::read(r.dir.as_ref().unwrap().join("switch.mitcad")).unwrap();
    r.group();
    let held = r.relative();
    r.add_move(ComponentUid::ROOT, r.switch1, [0.0, 0.0, 30.0]);
    r.assert_all_ok();
    assert_at(r.at(&[r.switch1, r.base]), [100.0, 0.0, 30.0], "Base");
    assert_at(
        r.at(&[r.bracket]),
        [0.0, 50.0, 30.0],
        "Bracket carried along",
    );
    assert_same(&r.relative(), &held, "Base held to Bracket");
    r.assert_linked_unchanged(&file);
}

/// The ticket's case: a Move of the Switch's own on Base, a free part of
/// the Flexible Switch:1 that the root's group holds to Bracket, moves
/// Bracket too, by the motion Base makes in Switch:1 (turned a quarter: 30
/// along the Switch's x is 30 along the root's y). Switch:2 shows the
/// Switch's Move on its Base; the other parts of both placements stay.
#[test]
fn a_move_of_the_free_part_moves_the_component_of_the_root_with_it() {
    let mut r = local_rig();
    r.group();
    let held = r.relative();
    let shift = r.add_move(r.switch, r.base, [30.0, 0.0, 0.0]);
    r.assert_all_ok();
    assert_at(
        r.at(&[r.switch1, r.base]),
        [100.0, 30.0, 0.0],
        "Switch:1's Base moved",
    );
    assert_at(
        r.at(&[r.bracket]),
        [0.0, 80.0, 0.0],
        "Bracket carried along",
    );
    assert_same(&r.relative(), &held, "Base held to Bracket");
    assert_at(
        r.at(&[r.switch1, r.slider]),
        [100.0, 30.0, 0.0],
        "Switch:1's Slider",
    );
    assert_at(
        r.at(&[r.switch1, r.cap]),
        [100.0, 0.0, 20.0],
        "Switch:1's Cap",
    );
    assert_at(
        r.at(&[r.switch2, r.base]),
        [330.0, 0.0, 0.0],
        "Switch:2's Base, moved by the Switch's Move",
    );
    assert_at(
        r.at(&[r.switch2, r.slider]),
        [330.0, 0.0, 0.0],
        "Switch:2's Slider",
    );
    assert_at(
        r.at(&[r.switch2, r.cap]),
        [300.0, 0.0, 20.0],
        "Switch:2's Cap",
    );

    r.suppress(shift, true);
    assert_at(r.at(&[r.bracket]), [0.0, 50.0, 0.0], "Bracket back");
    assert_at(r.at(&[r.switch1, r.base]), [100.0, 0.0, 0.0], "Base back");
}

/// A linked design Holder: Base, and Cap (Flexible in it) holding Top and
/// Core, with a group of the Holder across levels holding Top inside Cap:1
/// to Base. Linked whole at x = 100 and made rigid, the root active.
fn holder_design(name: &str) -> (Document<MockKernel>, [OccurrenceUid; 5]) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut holder = Document::new(MockKernel::default());
    component(&mut holder, "Base", Transform::IDENTITY);
    let (cap_component, cap) = holder
        .create_component(Some("Cap"), Transform::translation([0.0, 0.0, 20.0]), true)
        .unwrap();
    let top = component(&mut holder, "Top", Transform::IDENTITY);
    component(&mut holder, "Core", Transform::translation([0.0, 0.0, 5.0]));
    holder.activate_component(ComponentUid::ROOT).unwrap();
    let base = child(&holder, ComponentUid::ROOT, "Base:1");
    assert_eq!(child(&holder, cap_component, "Top:1"), top);
    let made = run(
        &mut holder,
        json!({"cmd": "set_occurrence_flexible", "occurrence": cap.to_string(),
               "flexible": true}),
    );
    assert_eq!(made["flexible"], true, "{made}");
    let group = run(
        &mut holder,
        json!({"cmd": "add_rigid_group", "occurrences": [format!("{cap}/{top}"), base.to_string()]}),
    );
    assert_eq!(group["error"], Value::Null, "{group}");
    std::fs::write(dir.join("holder.mitcad"), holder.to_json()).unwrap();

    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "holder.mitcad", "base": dir.to_string_lossy(),
               "name": "Holder", "transform": {"translation": [100.0, 0.0, 0.0]}}),
    );
    let holder_component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let holder1: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    // Rigid, so that the question offers Flexible on it.
    let made = run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": holder1.to_string(),
               "flexible": false}),
    );
    assert_eq!(made["flexible"], false, "{made}");
    let base = child(&doc, holder_component, "Base:1");
    let cap = child(&doc, holder_component, "Cap:1");
    let cap_component = doc.assembly().occurrence(cap).unwrap().component;
    let top = child(&doc, cap_component, "Top:1");
    let core = child(&doc, cap_component, "Core:1");
    (doc, [holder1, base, cap, top, core])
}

/// The holder question for picks on Core inside Cap and on Base: the
/// Holder's group holds Top, not the whole of the Flexible Cap:1, so
/// Flexible on Holder:1 frees Core from Base; picks on Top and on Base are
/// held together, named by the parts.
#[test]
fn the_holder_question_counts_a_group_across_levels_by_whole_paths() {
    let (doc, [holder1, base, cap, top, core]) = holder_design("rigid-group-4036-holder");
    let reach = |picks: Vec<Vec<OccurrenceUid>>| {
        let holder = joint_holder(doc.assembly(), &picks, ComponentUid::ROOT).unwrap();
        doc.joint_holder_reach(&holder, ComponentUid::ROOT)
            .flexible
            .expect("a Flexible route")
    };
    let free = reach(vec![vec![holder1, cap, core], vec![holder1, base]]);
    assert_eq!(free.make, vec![holder1]);
    assert_eq!(free.held, None, "Core is not held to Base");

    let held = reach(vec![vec![holder1, cap, top], vec![holder1, base]]);
    assert_eq!(
        held.held.as_deref(),
        Some("a rigid group or a rigid joint of Holder holds Top:1 and Base:1 together")
    );
}
