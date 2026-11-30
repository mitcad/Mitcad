// SPDX-License-Identifier: MIT
//! Joints that reach into an occurrence given a copy of its component
//! (Make Unique, mitcad#2705), with the mock kernel.
//!
//! The design is like the reported package's: a sub-assembly (`Sub`) placed
//! twice, with a part (`Pin`, a 10 x 10 x 5 block) inside it, and a grounded
//! base in the root. Joints of the root reach into the pin of each
//! sub-assembly occurrence. The `.f3d` import gives an occurrence inside a
//! copied document a copy of its component when the design arranges its
//! inside differently (`Document::make_unique`); before, the joints of the
//! outer components kept the original's inner occurrence after it, so
//! their path went through the copy into the original and they failed
//! ("Pin:1 is placed in Sub, not in Sub (1)"). Now the joints through the
//! occurrence name the copy's occurrence and geometry, the joints through
//! the other occurrence keep the original's, and all recompute; a joint
//! whose path still goes through the wrong component says which side
//! cannot be found, in words.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, GeomRef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, ValueInput};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 x 5 block in the active component: its body.
fn block_in(doc: &mut Document<MockKernel>) -> BodyUid {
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

fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .map(ToString::to_string)
        .unwrap()
}

fn uid(result: &Value) -> FeatureUid {
    assert_eq!(result["error"], Value::Null, "{result}");
    result["uid"].as_str().unwrap().parse().unwrap()
}

fn path(occurrences: &[OccurrenceUid]) -> String {
    occurrences
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

struct Rig {
    doc: Document<MockKernel>,
    sub: ComponentUid,
    sub1: OccurrenceUid,
    sub2: OccurrenceUid,
    pin1: OccurrenceUid,
    pin_body: BodyUid,
    /// A joint of the base's top and the pin's bottom in `Sub:1`.
    kept: FeatureUid,
    /// The same joint in `Sub:2`, which gets a copy of `Sub`; with
    /// `as_built`, an as-built joint of the base and the pin in `Sub:2`
    /// instead, its motion frame on the pin's top.
    reaching: FeatureUid,
}

fn rig(as_built: bool) -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, base1) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let base_body = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base1, true).unwrap();
    let (sub, sub1) = doc
        .create_component(Some("Sub"), shift(0.0, 50.0, 0.0), true)
        .unwrap();
    let (_, pin1) = doc
        .create_component(Some("Pin"), shift(20.0, 0.0, 0.0), true)
        .unwrap();
    let pin_body = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // A second occurrence of the sub-assembly: its pin is the same
    // occurrence of the shared component.
    let sub2 = doc
        .copy_occurrence(sub1, Some(shift(0.0, 100.0, 0.0)))
        .unwrap();
    assert_eq!(doc.assembly().occurrences_of(sub).count(), 2);

    let base_top = json!({"occurrence": base1.to_string(),
        "geometry": {"body": base_body, "face": face(&doc, base_body, "end")}});
    let pin_start = face(&doc, pin_body, "start");
    let pin_bottom = |o: OccurrenceUid| {
        json!({"occurrence": path(&[o, pin1]),
            "geometry": {"body": pin_body, "face": pin_start}})
    };
    let kept = uid(&run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid", "a": pin_bottom(sub1), "b": base_top}),
    ));
    let command = if as_built {
        json!({"cmd": "add_as_built_joint", "kind": "rigid",
               "a": path(&[sub2, pin1]), "b": base1.to_string(),
               "origin": {"occurrence": path(&[sub2, pin1]),
                          "geometry": {"body": pin_body, "face": face(&doc, pin_body, "end")}}})
    } else {
        json!({"cmd": "add_joint", "kind": "rigid", "a": pin_bottom(sub2), "b": base_top})
    };
    let reaching = uid(&run(&mut doc, command));
    let rig = Rig {
        doc,
        sub,
        sub1,
        sub2,
        pin1,
        pin_body,
        kept,
        reaching,
    };
    rig.assert_ok(kept);
    rig.assert_ok(reaching);
    rig
}

impl Rig {
    fn assert_ok(&self, joint: FeatureUid) {
        assert_eq!(
            self.doc.status(joint),
            Some(&FeatureStatus::Ok),
            "{joint}: {:?}",
            self.doc.status(joint)
        );
    }

    /// Side A of a joint: its occurrence path and its geometry.
    fn side_a(&self, joint: FeatureUid) -> (Vec<OccurrenceUid>, GeomRef) {
        match &self.doc.feature(joint).unwrap().def {
            FeatureDef::Joint(j) => (j.a.occurrence.0.clone(), j.a.geometry.clone()),
            other => panic!("{joint} is no joint: {other:?}"),
        }
    }

    fn body_of(geometry: &GeomRef) -> BodyUid {
        match geometry {
            GeomRef::Face { body, .. } => *body,
            other => panic!("not a face: {other:?}"),
        }
    }
}

impl Rig {
    /// Makes `Sub:2` unique: the copy, its pin and the pin's body.
    fn make_unique(&mut self) -> (ComponentUid, OccurrenceUid, BodyUid) {
        let joints = self.joint_count();
        let (copy, copied) = self.doc.make_unique(self.sub2).unwrap();
        assert_ne!(copy, self.sub);
        let pin_copy = copied.occurrences[&self.pin1];
        let body_copy = BodyUid::new(copied.features[&self.pin_body.feature], 0);
        assert_eq!(
            self.doc.assembly().occurrence(pin_copy).unwrap().parent,
            copy
        );
        // The copy's features come before the joint that names them now.
        let position = |uid: FeatureUid| self.doc.features().position(|f| f.uid == uid).unwrap();
        let (made, joint) = (position(body_copy.feature), position(self.reaching));
        assert!(
            made < joint,
            "the copy's extrude at {made}, the joint at {joint}"
        );
        assert_eq!(self.joint_count(), joints);
        (copy, pin_copy, body_copy)
    }

    fn joint_count(&self) -> usize {
        self.doc
            .features()
            .filter(|f| matches!(f.def, FeatureDef::Joint(_) | FeatureDef::AsBuiltJoint(_)))
            .count()
    }
}

#[test]
fn joints_through_an_occurrence_made_unique_name_the_copy() {
    let mut rig = rig(false);
    let (_, pin_copy, body_copy) = rig.make_unique();

    // The joint through Sub:2 names the copy's pin and the copy's body.
    let (path, geometry) = rig.side_a(rig.reaching);
    assert_eq!(path, [rig.sub2, pin_copy]);
    assert_eq!(Rig::body_of(&geometry), body_copy);
    // The joint through Sub:1 keeps the original's.
    let (path, geometry) = rig.side_a(rig.kept);
    assert_eq!(path, [rig.sub1, rig.pin1]);
    assert_eq!(Rig::body_of(&geometry), rig.pin_body);
    // Both recompute.
    rig.assert_ok(rig.kept);
    rig.assert_ok(rig.reaching);

    // One step of undo takes the copy and the joint's new path back.
    rig.doc.undo().unwrap();
    let (path, geometry) = rig.side_a(rig.reaching);
    assert_eq!(path, [rig.sub2, rig.pin1]);
    assert_eq!(Rig::body_of(&geometry), rig.pin_body);
    rig.assert_ok(rig.reaching);
}

#[test]
fn an_as_built_joint_through_an_occurrence_made_unique_follows_the_copy() {
    let mut rig = rig(true);
    let (_, pin_copy, body_copy) = rig.make_unique();
    // Its side and its motion frame name the copy's pin and body.
    match &rig.doc.feature(rig.reaching).unwrap().def {
        FeatureDef::AsBuiltJoint(j) => {
            assert_eq!(j.a.0, [rig.sub2, pin_copy]);
            let origin = j.origin.as_ref().unwrap();
            assert_eq!(origin.occurrence.0, [rig.sub2, pin_copy]);
            assert_eq!(Rig::body_of(&origin.geometry), body_copy);
        }
        other => panic!("no as-built joint: {other:?}"),
    }
    rig.assert_ok(rig.kept);
    rig.assert_ok(rig.reaching);
}

#[test]
fn a_joint_side_through_the_wrong_component_says_which_side_is_not_found() {
    let mut rig = rig(false);
    rig.doc.make_unique(rig.sub2).unwrap();
    // A joint whose side A still goes through Sub:2 into the original's
    // pin, as the import wrote them before.
    let feature: Value = serde_json::from_str(
        &rig.doc
            .query(&json!({"query": "feature", "uid": rig.kept}).to_string())
            .unwrap(),
    )
    .unwrap();
    let mut def = feature["def"].clone();
    def["a"]["occurrence"] = json!(path(&[rig.sub2, rig.pin1]));
    let def: FeatureDef<ValueInput> = serde_json::from_value(def).unwrap();
    let wanted = "Origin A cannot be found: an occurrence on its path is placed in another \
                  component than the path leads through";
    match rig.doc.add_feature(&def, None) {
        Ok(added) => match rig.doc.status(added.uid) {
            Some(FeatureStatus::Failed(error)) => {
                let text = error.to_string();
                assert!(text.contains(wanted), "{text}");
                // Not the names of the two components, which look alike.
                assert!(!text.contains("Sub (1)"), "{text}");
            }
            other => panic!("the joint does not fail: {other:?}"),
        },
        Err(e) => assert!(e.to_string().contains(wanted), "{e}"),
    }
}
