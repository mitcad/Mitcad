// SPDX-License-Identifier: MIT
//! Deleting a part, or a feature of it, that another occurrence is joined to
//! (mitcad#1820, mitcad#7950), with the mock kernel: a plate (a block in a
//! component of its own) and a pin joined to the plate's top. A ring is in a
//! rigid group with the pin, and a cap is joined to the pin's top with the
//! pin as the joint's first side: with nothing fixed any longer, a joint
//! moves its first side, so that the cap's old place would pull the pin away.
//! Deleting the plate, or its extrude or its sketch with their dependents,
//! takes the plate's joint along, as before, but pin, ring and cap stay
//! where they were (within 1e-6 mm) instead of falling back to their stored
//! placements; undo brings the plate, the joint and those placements back.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin: the
//! planar end face's middle is (5, 5, 5) with the normal +Z, the start
//! face's (5, 5, 0) with -Z.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A 10 x 10 x 5 block in a component of its own, placed at `at` in the
/// root: its occurrence, sketch, extrude and body.
fn block(
    doc: &mut Document<MockKernel>,
    name: &str,
    at: [f64; 3],
) -> (OccurrenceUid, FeatureUid, FeatureUid, BodyUid) {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (occurrence, sketch, uid, BodyUid::new(uid, 0))
}

/// A joint's side: the face of `role` of the block `body` in `name`.
fn side(doc: &Document<MockKernel>, name: &str, body: BodyUid, role: &str) -> Value {
    let face = doc
        .body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .map(ToString::to_string)
        .unwrap();
    json!({"occurrence": format!("{name}:1"), "geometry": {"body": body, "face": face}})
}

fn join(doc: &mut Document<MockKernel>, a: Value, b: Value) -> FeatureUid {
    let answer = command(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid", "flip": true, "a": a, "b": b}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    answer["uid"].as_str().unwrap().parse().unwrap()
}

/// Within 1e-6 mm (and its axes within 1e-6).
fn same(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() < 1e-6)
        && (0..3).all(|r| (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() < 1e-6))
}

fn joints(doc: &Document<MockKernel>) -> usize {
    doc.features()
        .filter(|e| matches!(e.def, FeatureDef::Joint(_)))
        .count()
}

/// The plate (grounded or not) at the origin, the pin joined bottom on top
/// of it, the ring grouped with the pin and the cap joined on the pin.
struct Rig {
    doc: Document<MockKernel>,
    plate: OccurrenceUid,
    sketch: FeatureUid,
    extrude: FeatureUid,
    pin: OccurrenceUid,
    ring: OccurrenceUid,
    cap: OccurrenceUid,
    /// The joint of the pin on the plate, and the cap's on the pin.
    joint: FeatureUid,
    cap_joint: FeatureUid,
}

impl Rig {
    fn new(grounded: bool, moved: bool) -> Self {
        let mut doc = Document::new(MockKernel::default());
        let (plate, sketch, extrude, plate_body) = block(&mut doc, "Plate", [0.0; 3]);
        let (pin, _, _, pin_body) = block(&mut doc, "Pin", [100.0, 0.0, 0.0]);
        let (ring, ..) = block(&mut doc, "Ring", [60.0, -40.0, 20.0]);
        let (cap, _, _, cap_body) = block(&mut doc, "Cap", [0.0, 200.0, 90.0]);
        if grounded {
            doc.set_occurrence_grounded(plate, true).unwrap();
        }
        let group = command(
            &mut doc,
            json!({"cmd": "add_rigid_group", "occurrences": ["Pin:1", "Ring:1"]}),
        );
        assert_eq!(group["error"], Value::Null, "{group}");
        if moved {
            // A Move of the pin on the timeline before the joint, which
            // takes the ring along: what they keep must take it into account.
            command(
                &mut doc,
                json!({"cmd": "add_feature",
                       "def": {"type": "move_occurrence", "occurrences": [pin.to_string()],
                               "transform": {"type": "translate_xyz", "x": 0, "y": 30, "z": -7}}}),
            );
        }
        let on_plate = [
            side(&doc, "Pin", pin_body, "start"),
            side(&doc, "Plate", plate_body, "end"),
        ];
        let on_pin = [
            side(&doc, "Pin", pin_body, "end"),
            side(&doc, "Cap", cap_body, "start"),
        ];
        let [a, b] = on_plate;
        let joint = join(&mut doc, a, b);
        let [a, b] = on_pin;
        let cap_joint = join(&mut doc, a, b);
        Self {
            doc,
            plate,
            sketch,
            extrude,
            pin,
            ring,
            cap,
            joint,
            cap_joint,
        }
    }

    fn parts(&self) -> [(&'static str, OccurrenceUid); 4] {
        [
            ("plate", self.plate),
            ("pin", self.pin),
            ("ring", self.ring),
            ("cap", self.cap),
        ]
    }

    /// Where the parts are.
    fn placed(&self) -> Vec<Option<Transform>> {
        self.parts()
            .iter()
            .map(|(_, o)| self.doc.placement(*o))
            .collect()
    }

    /// The parts' own placements.
    fn stored(&self) -> Vec<Transform> {
        self.parts()
            .iter()
            .map(|(_, o)| self.doc.assembly().occurrence(*o).unwrap().transform)
            .collect()
    }

    /// Deletes with `delete` and checks: the plate's joint went with it, the
    /// cap's holds, and every part that is left stays where it was; undo
    /// brings all back.
    fn delete_moves_nothing(&mut self, delete: Value) {
        let (placed, stored) = (self.placed(), self.stored());
        // The joints put the pin on the plate and the cap on the pin.
        let height = |i: usize| placed[i].unwrap().translation[2];
        assert!((height(1) - height(0) - 5.0).abs() < 1e-6, "{placed:?}");
        assert!((height(3) - height(1) - 5.0).abs() < 1e-6, "{placed:?}");
        command(&mut self.doc, delete.clone());
        assert!(self.doc.feature(self.joint).is_none(), "{delete}");
        assert_eq!(joints(&self.doc), 1, "{delete}: only the cap's joint");
        assert!(
            matches!(self.doc.status(self.cap_joint), Some(FeatureStatus::Ok)),
            "{delete}: the cap's joint does not hold"
        );
        for ((name, occurrence), was) in self.parts().iter().zip(&placed) {
            if *name == "plate" && self.doc.assembly().occurrence(*occurrence).is_none() {
                continue;
            }
            let (now, was) = (self.doc.placement(*occurrence).unwrap(), was.unwrap());
            assert!(
                same(&now, &was),
                "{delete}: the {name} moved: {now:?}, was {was:?}"
            );
        }
        // Undo: the plate, its joint and the parts' own placements back.
        command(&mut self.doc, json!({"cmd": "undo"}));
        assert!(self.doc.feature(self.joint).is_some());
        assert_eq!(joints(&self.doc), 2);
        for (back, was) in self.stored().iter().zip(&stored) {
            assert!(same(back, was), "{delete}: {back:?}, was {was:?}");
        }
        for (back, was) in self.placed().iter().zip(&placed) {
            assert!(same(&back.unwrap(), &was.unwrap()), "{delete}");
        }
    }
}

#[test]
fn deleting_the_body_a_part_is_joined_to_leaves_the_part_where_it_is() {
    // The plate grounded or not, and the pin moved by a Move before the joint.
    for (grounded, moved) in [(true, false), (false, false), (true, true)] {
        let mut rig = Rig::new(grounded, moved);
        let (sketch, extrude) = (rig.sketch, rig.extrude);
        for delete in [
            json!({"cmd": "delete_feature", "uid": extrude, "dependents": true}),
            // Its sketch, which takes the extrude and the joint along.
            json!({"cmd": "delete_feature", "uid": sketch, "dependents": true}),
            json!({"cmd": "delete_occurrence", "occurrence": "Plate:1"}),
            // As the application's Delete does it.
            json!({"cmd": "delete_set", "features": [extrude]}),
            json!({"cmd": "delete_set", "components": ["Plate:1"]}),
        ] {
            rig.delete_moves_nothing(delete);
        }
    }
}

/// A joint picked itself holds nothing: the pin does not stay on the plate.
#[test]
fn a_joint_deleted_itself_lets_its_part_go() {
    let mut rig = Rig::new(true, false);
    let on_plate = rig.doc.placement(rig.pin).unwrap();
    let joint = rig.joint;
    command(
        &mut rig.doc,
        json!({"cmd": "delete_set", "features": [joint]}),
    );
    let now = rig.doc.placement(rig.pin).unwrap();
    assert!(!same(&now, &on_plate), "the pin is still at {now:?}");
}
