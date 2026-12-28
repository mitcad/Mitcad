// SPDX-License-Identifier: MIT
//! Drags checked against contact sets that stay responsive (mitcad#3048),
//! with the mock kernel: a drag goes on from where its last preview ended
//! (`from`, answered as `reached`), asks where it starts only of the pairs
//! that pass through each other at a sample, and a cancel of the job stops
//! its check and changes nothing.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin, and its
//! overlap of two bodies is that of their placed boxes, or none at all with
//! `clear_overlaps` (boxes that meet while the solids stay clear, as
//! meshing gears). The plate (Plate:1) is grounded at the origin; the pin
//! (Pin:1) slides along x on the plate's top (x from `tx` to `tx + 10`,
//! z from 5 to 10); the wall (Wall:1, grounded) stands on it from x = 20 to
//! 30; the knob (Knob:1, Joint2) and the wheel (Wheel:1, Joint3) turn about
//! z on the plate's top, about (5, 5), their boxes on each other.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A 10 x 10 x 5 block in the active component.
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
        .unwrap()
        .to_string()
}

struct Rig {
    doc: Document<MockKernel>,
    pin: OccurrenceUid,
    knob: OccurrenceUid,
    knob_joint: FeatureUid,
    wheel_joint: FeatureUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let part = |doc: &mut Document<MockKernel>, name: &str, at: [f64; 3]| {
        let (_, o) = doc
            .create_component(Some(name), Transform::translation(at), true)
            .unwrap();
        let body = block_in(doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        (o, body)
    };
    let (plate, plate_body) = part(&mut doc, "Plate", [0.0; 3]);
    let (pin, pin_body) = part(&mut doc, "Pin", [100.0, 0.0, 0.0]);
    let (wall, _) = part(&mut doc, "Wall", [20.0, 0.0, 5.0]);
    let (knob, knob_body) = part(&mut doc, "Knob", [0.0, 100.0, 0.0]);
    let (_, wheel_body) = part(&mut doc, "Wheel", [0.0, 200.0, 0.0]);
    doc.set_occurrence_grounded(plate, true).unwrap();
    doc.set_occurrence_grounded(wall, true).unwrap();
    let top = json!({"occurrence": "Plate:1",
                     "geometry": {"body": plate_body, "face": face(&doc, plate_body, "end")}});
    let bottom = |doc: &Document<MockKernel>, o: &str, body: BodyUid| json!({"occurrence": o, "geometry": {"body": body, "face": face(doc, body, "start")}});
    let pin_bottom = bottom(&doc, "Pin:1", pin_body);
    let knob_bottom = bottom(&doc, "Knob:1", knob_body);
    let wheel_bottom = bottom(&doc, "Wheel:1", wheel_body);
    let uid = |v: &Value| v["uid"].as_str().unwrap().parse().unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
               "a": pin_bottom, "b": top, "position": {"tx": 0}}),
    );
    let knob_joint = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "flip": true,
               "a": knob_bottom, "b": top, "position": {"rz": 0}}),
    ));
    let wheel_joint = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "flip": true,
               "a": wheel_bottom, "b": top}),
    ));
    Rig {
        doc,
        pin,
        knob,
        knob_joint,
        wheel_joint,
    }
}

impl Rig {
    fn run(&mut self, cmd: Value) -> Value {
        command(&mut self.doc, cmd)
    }

    fn value(&self, joint: FeatureUid, motion: Motion) -> f64 {
        self.doc.joint_value(joint, motion)
    }

    fn pin_x(&self) -> f64 {
        self.doc.placement(self.pin).unwrap().translation[0]
    }

    /// The knob and the wheel as a gear pair (the wheel turns twice as
    /// fast, the other way) in a contact set, their boxes on each other
    /// and their solids clear.
    fn gear_pair(&mut self) {
        let added = self.run(json!({"cmd": "add_motion_link",
            "a": {"joint": "Joint2", "motion": "rz"}, "b": {"joint": "Joint3", "motion": "rz"},
            "coupling": {"type": "gear", "ra": 6, "rb": 3}}));
        assert_eq!(added["solved"], true, "{added}");
        self.run(json!({"cmd": "add_contact_set", "occurrences": ["Knob:1", "Wheel:1"]}));
        self.doc.kernel().clear_overlaps.set(true);
    }

    fn overlaps_asked(&self) -> usize {
        self.doc.kernel().count("overlap_volumes")
    }
}

/// The knob's side at x = 10 (z 7.5, half way up the knob) turned by
/// `angle` about the knob's axis.
fn on_knob(angle: f64) -> [f64; 3] {
    [5.0 + 5.0 * angle.cos(), 5.0 + 5.0 * angle.sin(), 7.5]
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() < tol
}

fn point(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| value[i].as_f64().unwrap())
}

#[test]
fn a_gear_pair_whose_boxes_meet_drags_through_as_one_step() {
    let mut rig = rig();
    rig.gear_pair();
    let grab = on_knob(0.0);
    let target = on_knob(0.5);
    // The whole way from the grabbed point (2.5 mm): two samples, one
    // overlap check each, and none where the drag starts, as the way is
    // clear.
    let asked = rig.overlaps_asked();
    let whole = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Knob:1", "point": grab, "target": target}),
    );
    assert!(whole.get("contact").is_none(), "{whole}");
    assert_eq!(rig.overlaps_asked(), asked + 2, "{whole}");
    let reached = point(&whole["reached"]);
    assert!((0..3).all(|i| near(reached[i], target[i], 1e-9)), "{whole}");

    // On from the last preview's end (0.25 mm): one sample.
    let from = on_knob(0.45);
    let asked = rig.overlaps_asked();
    let on = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Knob:1", "point": grab, "from": from,
               "target": target}),
    );
    assert!(on.get("contact").is_none(), "{on}");
    assert_eq!(rig.overlaps_asked(), asked + 1, "{on}");
    let knob = on["values"][rig.knob_joint.to_string()]["rz"]
        .as_f64()
        .unwrap();
    assert!(near(knob.abs(), 0.5, 1e-3), "{on}");

    // The release from there keeps both linked positions in one step.
    let asked = rig.overlaps_asked();
    let released = rig.run(json!({"cmd": "drag_occurrence", "occurrence": "Knob:1",
                                  "point": grab, "from": from, "target": target}));
    assert!(released.get("contact").is_none(), "{released}");
    assert_eq!(rig.overlaps_asked(), asked + 1, "{released}");
    let knob = rig.value(rig.knob_joint, Motion::Rz);
    let wheel = rig.value(rig.wheel_joint, Motion::Rz);
    assert!(near(knob.abs(), 0.5, 1e-3), "{knob}");
    assert!(near(wheel, -2.0 * knob, 1e-6), "{knob} {wheel}");
    // The grabbed point of the knob (its own coordinates) went to the
    // target: the knob turned the way it was pulled.
    let grabbed = rig
        .doc
        .placement(rig.knob)
        .unwrap()
        .apply_point([10.0, 5.0, 2.5]);
    assert!(
        (0..3).all(|i| near(grabbed[i], target[i], 5e-3)),
        "{grabbed:?}, not {target:?}"
    );
    assert_eq!(rig.doc.undo_label(), Some("Drag Knob:1"));
    rig.doc.undo();
    assert!(near(rig.value(rig.knob_joint, Motion::Rz), 0.0, 1e-9));
    assert!(near(rig.value(rig.wheel_joint, Motion::Rz), 0.0, 1e-9));
}

#[test]
fn a_drag_on_from_its_last_preview_still_stops_at_a_contact() {
    let mut rig = rig();
    rig.run(json!({"cmd": "add_contact_set", "occurrences": ["Pin:1", "Wall:1"]}));
    // The last preview ended clear at tx = 7; the mouse went on far past
    // the wall: the pin stops where it touches it (tx = 10), and the
    // grabbed point is reached there.
    let dragged = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Pin:1", "point": [5, 5, 10],
               "from": [12, 5, 10], "target": [45, 5, 10]}),
    );
    assert_eq!(dragged["contact"]["set"], "Contact1", "{dragged}");
    let x = dragged["placements"][0]["transform"][0][3]
        .as_f64()
        .unwrap();
    assert!(near(x, 10.0, 0.05), "{x}");
    let reached = point(&dragged["reached"]);
    assert!(near(reached[0], 15.0, 0.05), "{dragged}");

    // Released so, the pin stays at the wall and the answer says why.
    let released = rig.run(json!({"cmd": "drag_occurrence", "occurrence": "Pin:1",
                                  "point": [5, 5, 10], "from": [12, 5, 10],
                                  "target": [45, 5, 10]}));
    assert_eq!(released["contact"]["set"], "Contact1", "{released}");
    assert!(near(rig.pin_x(), 10.0, 0.05), "{}", rig.pin_x());
}

#[test]
fn a_cancel_during_the_release_check_keeps_the_positions() {
    let mut rig = rig();
    rig.gear_pair();
    let grab = on_knob(0.0);
    let target = on_knob(0.5);
    // With a job's monitor, the check runs where the kernel can stop it.
    let monitor = Arc::new(RecomputeMonitor::default());
    rig.doc.set_monitor(Some(monitor.clone()));
    let interruptible = rig.doc.kernel().count("interruptible");
    let preview = rig
        .doc
        .joint_drag_from(&[rig.knob], Some(grab), None, target)
        .unwrap();
    assert!(preview.contact.is_none());
    assert!(rig.doc.kernel().count("interruptible") > interruptible);

    // The user cancels while the release's overlap check runs: the kernel
    // stops inside it, and nothing changes.
    let label = rig.doc.undo_label().map(str::to_owned);
    *rig.doc.kernel().cancel_on.borrow_mut() = Some(("overlap_volumes", monitor.clone()));
    rig.doc.kernel().stop_on_cancel.set(true);
    assert_eq!(
        rig.doc
            .drag_occurrence_from(&[rig.knob], Some(grab), None, target),
        Err(ModelError::Cancelled)
    );
    assert_eq!(rig.doc.undo_label().map(str::to_owned), label);
    assert!(near(rig.value(rig.knob_joint, Motion::Rz), 0.0, 1e-9));
    assert!(near(rig.value(rig.wheel_joint, Motion::Rz), 0.0, 1e-9));

    // Without the cancel the same drag is kept.
    rig.doc.kernel().cancel_on.borrow_mut().take();
    rig.doc.kernel().stop_on_cancel.set(false);
    rig.doc.set_monitor(None);
    rig.doc
        .drag_occurrence_from(&[rig.knob], Some(grab), None, target)
        .unwrap();
    assert!(near(rig.value(rig.knob_joint, Motion::Rz).abs(), 0.5, 1e-3));
}
