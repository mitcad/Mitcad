// SPDX-License-Identifier: MIT
//! A rigid group of the root across levels (mitcad#4012, follow-up of
//! mitcad#4009), with the mock kernel: a design Switch with three
//! components and no joints (Base at its origin, Slider 30 along x, Cap 20
//! up, each a 10 × 10 × 5 block), linked whole into a new design as
//! Switch:1 at x = 100 and Switch:2 at x = 300, both Flexible; in the root
//! a block Bracket at y = 50 and a grounded block Post at y = -50.
//!
//! - Rigid Group's picks on Base inside Switch:1 and on Bracket keep their
//!   own paths (`Switch:1/Base:1`, `Bracket:1`); the group holds them
//!   together while a joint of the root moves Bracket onto Post, and
//!   while one moves Base onto Post instead. Switch's own placements, the
//!   linked file, Switch:1's other parts and Switch:2 do not change.
//! - DOF lists the group on both units; a drag of Bracket takes Base
//!   along; Move to Component offers Switch:1 with Bracket.
//! - Picks in two Flexible placements give a member in each, and such a
//!   group holds them together; with Switch:1 rigid the group joins
//!   nothing and says why.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::assembly::inverse;
use mitcad_model::datum::Vec3;
use mitcad_model::features::{FeatureDef, OccurrencePath, SketchPlane};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::rigid_group_members;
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

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

fn plus(a: Vec3, b: Vec3) -> Vec3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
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
fn component(doc: &mut Document<MockKernel>, name: &str, at: Vec3) -> OccurrenceUid {
    let parent = doc.assembly().active;
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    block(doc);
    doc.activate_component(parent).unwrap();
    occurrence
}

/// `switch.mitcad` in a folder of its own: Base, Slider and Cap, no joints.
fn switch_design(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let mut switch = Document::new(MockKernel::default());
    for (part, at) in [
        ("Base", [0.0; 3]),
        ("Slider", [30.0, 0.0, 0.0]),
        ("Cap", [0.0, 0.0, 20.0]),
    ] {
        component(&mut switch, part, at);
    }
    std::fs::write(dir.join("switch.mitcad"), switch.to_json()).unwrap();
    dir
}

/// The occurrence named `name` placed in `component`.
fn child(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.children(component)
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("{name} in the linked design"))
        .uid
}

/// The new design: Switch:1 and Switch:2 Flexible, Bracket and the
/// grounded Post in the root, the root active.
struct Rig {
    doc: Document<MockKernel>,
    dir: PathBuf,
    switch1: OccurrenceUid,
    switch2: OccurrenceUid,
    base: OccurrenceUid,
    slider: OccurrenceUid,
    cap: OccurrenceUid,
    bracket: OccurrenceUid,
    post: OccurrenceUid,
}

fn rig(name: &str) -> Rig {
    let dir = switch_design(name);
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "switch.mitcad", "base": dir.to_string_lossy(),
               "name": "Switch", "transform": {"translation": [100.0, 0.0, 0.0]}}),
    );
    let switch: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let switch1: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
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
    let bracket = component(&mut doc, "Bracket", [0.0, 50.0, 0.0]);
    let post = component(&mut doc, "Post", [0.0, -50.0, 0.0]);
    let grounded = run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": post.to_string(), "grounded": true}),
    );
    assert_eq!(grounded["error"], Value::Null, "{grounded}");
    let mut r = Rig {
        doc,
        dir,
        switch1,
        switch2,
        base,
        slider,
        cap,
        bracket,
        post,
    };
    r.flexible(switch1, true);
    r.flexible(switch2, true);
    assert_at(r.at(&[r.switch1, r.base]), [100.0, 0.0, 0.0], "Base");
    assert_at(r.at(&[r.bracket]), [0.0, 50.0, 0.0], "Bracket");
    r
}

impl Rig {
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

    /// The root's rigid group from picks on Base inside Switch:1 and on
    /// Bracket, as Rigid Group sends them; its entry in the `joints`
    /// query.
    fn group(&mut self) -> Value {
        let base = self.path(&[self.switch1, self.base]);
        let added = run(
            &mut self.doc,
            json!({"cmd": "add_rigid_group", "occurrences": [base, self.bracket.to_string()],
                   "component": "C0"}),
        );
        assert_eq!(added["error"], Value::Null, "{added}");
        let joints = query(&self.doc, json!({"query": "joints"}));
        joints["rigid_groups"][0].clone()
    }

    /// A rigid joint of the root putting the origin of `a` (a path from
    /// the root) on Post's.
    fn onto_post(&mut self, a: &[OccurrenceUid]) {
        let (a, post) = (self.path(a), self.post.to_string());
        let joint = run(
            &mut self.doc,
            json!({"cmd": "add_joint", "kind": "rigid",
                   "a": {"occurrence": a, "geometry": {"point": [0, 0, 0]}},
                   "b": {"occurrence": post, "geometry": {"point": [0, 0, 0]}}}),
        );
        assert_eq!(joint["solved"], true, "{joint}");
    }

    /// Base held where it was against Bracket: 100 along x, 50 back in y,
    /// not turned.
    fn assert_held(&self) {
        let bracket = self.doc.path_transform(&[self.bracket]);
        let base = self.doc.path_transform(&[self.switch1, self.base]);
        let relative = inverse(&bracket).after(&base);
        assert_at(
            relative.apply_point([0.0; 3]),
            [100.0, -50.0, 0.0],
            "Base against Bracket",
        );
        assert_at(
            relative.apply_vector([1.0, 0.0, 0.0]),
            [1.0, 0.0, 0.0],
            "Base not turned against Bracket",
        );
        assert_at(
            relative.apply_vector([0.0, 0.0, 1.0]),
            [0.0, 0.0, 1.0],
            "Base not turned against Bracket",
        );
    }

    /// Switch:1's other parts, Switch:2's parts, the design's own
    /// placements and the linked file stay as they were.
    fn assert_rest_unchanged(&self, file: &[u8]) {
        assert_at(
            self.at(&[self.switch1, self.slider]),
            [130.0, 0.0, 0.0],
            "Switch:1's Slider",
        );
        assert_at(
            self.at(&[self.switch1, self.cap]),
            [100.0, 0.0, 20.0],
            "Switch:1's Cap",
        );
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
        assert_at(self.at(&[self.switch1]), [100.0, 0.0, 0.0], "Switch:1");
        assert_at(self.at(&[self.switch2]), [300.0, 0.0, 0.0], "Switch:2");
        assert_eq!(self.file(), file, "the linked file does not change");
    }

    fn file(&self) -> Vec<u8> {
        std::fs::read(self.dir.join("switch.mitcad")).unwrap()
    }
}

#[test]
fn a_group_across_levels_holds_a_free_part_to_a_component_of_the_root() {
    let mut r = rig("rigid-group-4012-bracket");
    let file = r.file();
    let group = r.group();
    // Each pick keeps its own path: Base through Switch:1, Bracket placed
    // in the root.
    assert_eq!(
        group["paths"],
        json!([r.path(&[r.switch1, r.base]), r.bracket.to_string()]),
        "{group}"
    );
    assert_eq!(
        group["occurrences"],
        json!([r.base.to_string(), r.bracket.to_string()]),
        "{group}"
    );
    assert_eq!(group["names"], json!(["Base:1", "Bracket:1"]), "{group}");
    assert_eq!(group["active"], true, "{group}");
    assert_eq!(group["error"], Value::Null, "{group}");
    r.assert_held();

    // A joint of the root moves Bracket onto Post: Base comes along.
    r.onto_post(&[r.bracket]);
    assert_at(r.at(&[r.bracket]), [0.0, -50.0, 0.0], "Bracket on Post");
    assert_at(
        r.at(&[r.switch1, r.base]),
        [100.0, -100.0, 0.0],
        "Base with Bracket",
    );
    r.assert_held();
    r.assert_rest_unchanged(&file);
}

#[test]
fn a_joint_on_the_free_part_takes_the_component_of_the_root_along() {
    let mut r = rig("rigid-group-4012-base");
    let file = r.file();
    r.group();
    // A joint of the root moves Base onto Post: Bracket comes along.
    r.onto_post(&[r.switch1, r.base]);
    assert_at(
        r.at(&[r.switch1, r.base]),
        [0.0, -50.0, 0.0],
        "Base on Post",
    );
    assert_at(r.at(&[r.bracket]), [-100.0, 0.0, 0.0], "Bracket with Base");
    r.assert_held();
    r.assert_rest_unchanged(&file);
}

#[test]
fn dof_drag_and_move_to_component_follow_a_group_across_levels() {
    let mut r = rig("rigid-group-4012-drag");
    let file = r.file();
    let group = r.group();
    let uid: FeatureUid = group["uid"].as_str().unwrap().parse().unwrap();

    // DOF: Base under Switch:1 and Bracket are units of their own, each
    // with the group on it.
    let report = r.doc.joint_dof(ComponentUid::ROOT);
    let base = report
        .units
        .iter()
        .find(|u| u.under == vec![r.switch1] && u.occurrences.contains(&r.base))
        .unwrap_or_else(|| panic!("a unit with Base under Switch:1: {report:?}"));
    assert!(base.joints.contains(&uid), "{report:?}");
    let bracket = report
        .units
        .iter()
        .find(|u| u.under.is_empty() && u.occurrences.contains(&r.bracket))
        .unwrap_or_else(|| panic!("a unit with Bracket: {report:?}"));
    assert!(bracket.joints.contains(&uid), "{report:?}");
    assert!(
        !report.conflicting.contains(&uid) && !report.redundant.contains(&uid),
        "{report:?}"
    );

    // A drag of Bracket up takes Base along.
    r.doc
        .drag_occurrence_at(&[r.bracket], Some([0.0, 50.0, 0.0]), [0.0, 50.0, 15.0])
        .unwrap();
    let bracket_at = r.at(&[r.bracket]);
    let base_at = r.at(&[r.switch1, r.base]);
    assert!(bracket_at[2] > 1.0, "Bracket dragged up: {bracket_at:?}");
    let moved = [base_at[0] - 100.0, base_at[1], base_at[2]];
    assert!(
        moved.iter().map(|v| v * v).sum::<f64>().sqrt() > 1.0,
        "Base dragged along: {base_at:?}"
    );
    let bracket = r.doc.path_transform(&[r.bracket]);
    assert_at(
        inverse(&bracket).apply_point(base_at),
        [100.0, -50.0, 0.0],
        "Base still where the group holds it",
    );
    r.assert_rest_unchanged(&file);

    // Move to Component offers Switch:1, which Base goes with, together
    // with Bracket.
    assert_eq!(
        r.doc.rigid_group_of(&[vec![r.bracket]]),
        vec![vec![r.switch1]]
    );
}

#[test]
fn picks_in_two_flexible_placements_and_a_rigid_one_again() {
    let mut r = rig("rigid-group-4012-two");
    let a = r.doc.assembly();
    // Picks in two Flexible placements and in the root: one member each.
    assert_eq!(
        rigid_group_members(
            a,
            &[
                vec![r.switch1, r.base],
                vec![r.switch2, r.cap],
                vec![r.bracket],
                vec![r.switch1, r.base],
            ]
        ),
        vec![
            OccurrencePath(vec![r.switch1, r.base]),
            OccurrencePath(vec![r.switch2, r.cap]),
            OccurrencePath(vec![r.bracket]),
        ]
    );
    // Such a group holds Switch:2's Cap to Switch:1's Base while a joint
    // of the root moves Base.
    let (base, cap) = (r.path(&[r.switch1, r.base]), r.path(&[r.switch2, r.cap]));
    let added = run(
        &mut r.doc,
        json!({"cmd": "add_rigid_group", "occurrences": [base, cap], "component": "C0"}),
    );
    assert_eq!(added["error"], Value::Null, "{added}");
    let uid: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
    let entry = r.doc.features().find(|f| f.uid == uid).unwrap();
    let FeatureDef::RigidGroup(made) = &entry.def else {
        panic!("a rigid group: {:?}", entry.def);
    };
    assert!(made.across_levels());
    assert_eq!(
        made.levels()
            .iter()
            .map(|(chain, members)| (chain.to_vec(), members.clone()))
            .collect::<Vec<_>>(),
        vec![(vec![r.switch1], vec![0]), (vec![r.switch2], vec![1])]
    );

    // Switch:1 rigid: the group joins nothing and says why; Flexible
    // again, it is in effect.
    r.flexible(r.switch1, false);
    assert_eq!(
        r.doc.warnings(uid).to_vec(),
        vec![
            "Switch:1 is not Flexible, so its parts move only with it as a whole: select \
             Flexible on its row for the group to join them"
                .to_owned()
        ]
    );
    assert!(!r.doc.rigid_group_in_effect(uid));
    r.flexible(r.switch1, true);
    assert!(r.doc.warnings(uid).is_empty());
    assert!(r.doc.rigid_group_in_effect(uid));

    r.onto_post(&[r.switch1, r.base]);
    assert_at(
        r.at(&[r.switch1, r.base]),
        [0.0, -50.0, 0.0],
        "Base on Post",
    );
    assert_at(
        r.at(&[r.switch2, r.cap]),
        plus([0.0, -50.0, 0.0], [200.0, 0.0, 20.0]),
        "Switch:2's Cap with Switch:1's Base",
    );
    assert_at(
        r.at(&[r.switch2, r.base]),
        [300.0, 0.0, 0.0],
        "Switch:2's Base, not in the group",
    );
}
