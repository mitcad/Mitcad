// SPDX-License-Identifier: MIT
//! A posed component keeps its as-built shape (mitcad#4340, GitHub
//! mitcad/Mitcad#1508): a cut from another component lands on it where it
//! lands as built, and the Assembly Pose moves the cut part rigidly.
//!
//! Two unjoined components, each a block of 10 × 10 × 5, stacked; a cut
//! with both explicitly selected goes through both. Posing either of them
//! (the cut part or the component the cut is made in) moves where it is
//! shown and changes no body's shape in its own coordinates (the mock's
//! history writes where the cut's tool lay on it); Reset Pose gives the
//! same bodies again. For an Extrude Cut made in the first component, as
//! the reporter made it, and for a Hole made in the root.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, Transform};

/// The mock cuts only what the tool overlaps by its bounds.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    kernel
}

/// A block of 10 × 10 × 5 at the active component's origin.
fn block(doc: &mut Document<MockKernel>) -> BodyUid {
    let uid = doc
        .add_feature(
            &def(json!({"type": "box", "plane": "xy", "corner": [0, 0],
                        "length": 10, "width": 10, "height": 5,
                        "operation": "new_body"})),
            None,
        )
        .unwrap()
        .uid;
    BodyUid::new(uid, 0)
}

struct Rig {
    doc: Document<MockKernel>,
    /// The lower and the upper component, each with its occurrence and its
    /// block.
    parts: [(ComponentUid, OccurrenceUid, BodyUid); 2],
}

/// The lower component at z = `lower`, the upper one 5 above it, both
/// unjoined, the root active.
fn rig(lower: f64) -> Rig {
    let mut doc = Document::new(kernel());
    let mut parts = Vec::new();
    for (name, z) in [("Lower", lower), ("Upper", lower + 5.0)] {
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (component, occurrence) = doc
            .create_component(Some(name), Transform::translation([0.0, 0.0, z]), true)
            .unwrap();
        let body = block(&mut doc);
        parts.push((component, occurrence, body));
    }
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Rig {
        doc,
        parts: parts.try_into().unwrap(),
    }
}

impl Rig {
    /// Both components by name, as an explicit scope includes them.
    fn included(&self) -> Value {
        let included: Vec<Value> = self
            .parts
            .iter()
            .map(|(c, o, _)| json!({"component": c, "occurrence": o.to_string()}))
            .collect();
        json!({"type": "explicit", "included": included})
    }

    /// Each block's shape in its own component's coordinates.
    fn shapes(&self) -> Vec<String> {
        self.parts
            .iter()
            .map(|(_, _, body)| self.doc.body_shape(*body).unwrap().history.clone())
            .collect()
    }

    fn shown_at(&self, i: usize) -> [f64; 3] {
        self.doc.placement(self.parts[i].1).unwrap().translation
    }

    /// Posing each component sideways, within the cutter's reach, and
    /// resetting the pose changes neither block's shape, while the posed
    /// one is shown moved and back.
    fn assert_poses_keep_the_shapes(&mut self, cut: FeatureUid) {
        assert_eq!(self.doc.status(cut), Some(&FeatureStatus::Ok));
        let built = self.shapes();
        for shape in &built {
            assert!(shape.starts_with("cut("), "both blocks are cut: {built:?}");
        }
        let features = self.doc.features().count();
        for (i, by) in [(1, [3.0, 0.0, 0.0]), (0, [0.0, 2.0, 0.0])] {
            let occurrence = self.parts[i].1;
            let before = self.shown_at(i);
            self.doc
                .pose_occurrence(&[occurrence], &Transform::translation(by))
                .unwrap();
            let shown = self.shown_at(i);
            for k in 0..3 {
                assert!(
                    (shown[k] - before[k] - by[k]).abs() < 1e-9,
                    "posed: {shown:?} from {before:?}"
                );
            }
            assert_eq!(self.doc.status(cut), Some(&FeatureStatus::Ok));
            assert_eq!(
                self.shapes(),
                built,
                "a pose of component {i} changes no shape"
            );
            assert_eq!(self.doc.features().count(), features, "no timeline entry");
            assert!(self.doc.reset_assembly_pose(occurrence).unwrap());
            assert_eq!(self.shown_at(i), before, "reset shows it as built");
            assert_eq!(self.shapes(), built, "Reset Pose changes no shape");
        }
    }
}

#[test]
fn an_extrude_cut_through_a_posed_component_keeps_its_place_on_it() {
    // Lower at z 0 to 5, Upper at 5 to 10; the cut made in Lower, as the
    // reporter made it, 10 up from Lower's XY plane through both.
    let mut rig = rig(0.0);
    let (lower, lower_occurrence, _) = rig.parts[0];
    rig.doc.activate_component(lower).unwrap();
    let sketch = rig.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = rig
        .doc
        .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let cut = json!({"type": "extrude",
        "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": 10}, "operation": "cut",
        "cut_scope": {"context": {"component": lower,
                                  "occurrence": lower_occurrence.to_string()},
                      "targets": rig.included()}});
    let uid = rig.doc.add_feature(&def(cut), None).unwrap().uid;
    rig.assert_poses_keep_the_shapes(uid);
}

#[test]
fn a_hole_through_a_posed_component_keeps_its_place_on_it() {
    // Lower at z -10 to -5, Upper at -5 to 0; a hole from the root's XY
    // plane down through both.
    let mut rig = rig(-10.0);
    let hole = json!({"type": "hole",
        "placement": {"type": "plane", "plane": "xy", "points": [[5, 5, 0]]},
        "diameter": 3, "extent": {"type": "through_all"},
        "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                      "targets": rig.included()}});
    let uid = rig.doc.add_feature(&def(hole), None).unwrap().uid;
    rig.assert_poses_keep_the_shapes(uid);
}

#[test]
fn a_cut_made_while_its_target_is_posed_lands_where_it_lands_as_built() {
    // The same cut, made once with Upper as built and once with Upper
    // posed: the same shapes.
    let made = |posed: bool| {
        let mut rig = rig(0.0);
        let upper = rig.parts[1].1;
        if posed {
            rig.doc
                .pose_occurrence(&[upper], &Transform::translation([3.0, 0.0, 0.0]))
                .unwrap();
        }
        let sketch = rig.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = rig
            .doc
            .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
            .unwrap()
            .region;
        let cut = json!({"type": "extrude",
            "profiles": [{"sketch": sketch, "region": region}],
            "extent": {"type": "distance", "distance": 10}, "operation": "cut",
            "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                          "targets": rig.included()}});
        // Its preview cuts the posed part where the cut will land.
        let preview = rig.doc.preview_add(&def(cut.clone()), None).unwrap();
        assert_eq!(preview.status, FeatureStatus::Ok);
        let uid = rig.doc.add_feature(&def(cut), None).unwrap().uid;
        assert_eq!(rig.doc.status(uid), Some(&FeatureStatus::Ok));
        rig.shapes()
    };
    let built = made(false);
    assert!(built.iter().all(|s| s.starts_with("cut(")), "{built:?}");
    assert_eq!(made(true), built);
}
