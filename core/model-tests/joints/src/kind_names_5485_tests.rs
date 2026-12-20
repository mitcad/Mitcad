// SPDX-License-Identifier: MIT
//! Joints and motion links named after their type (mitcad#5485, GitHub
//! mitcad/Mitcad#1751) with the mock kernel: `name_by_kind` on
//! `add_feature`, `add_joint` and `add_motion_link` names a new one
//! `<Kind><n>`, numbered per word; `follow_kind` on `edit_feature` renames
//! one whose type the edit changes while its name is automatic, in the
//! edit's undo step; a name the user gave stays, and without the options
//! every name is as before (Joint<n>, MotionLink<n>).
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin. The
//! plate (Plate:1) is grounded; the pin (Pin:1) slides along x on its top,
//! the knob (Knob:1) and the wheel (Wheel:1) turn about z on it, the cap
//! (Cap:1) is held on it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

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

fn uid(answer: &Value) -> FeatureUid {
    answer["uid"].as_str().unwrap().parse().unwrap()
}

fn name(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    doc.feature(uid).unwrap().name.clone()
}

/// A feature's definition as the `feature` query gives it (its values by
/// their parameters' names), for a command's `def`; without the values a
/// joint of another kind would refuse.
fn def_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let query = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    let mut def = answer["def"].clone();
    for key in ["position", "limits", "start"] {
        def.as_object_mut().unwrap().remove(key);
    }
    def
}

fn with_kind(mut def: Value, kind: &str) -> Value {
    def["kind"] = json!(kind);
    def
}

struct Rig {
    doc: Document<MockKernel>,
    /// The joints' `a` and `b` for `add_joint`, by part.
    pin: Value,
    knob: Value,
    wheel: Value,
    cap: Value,
    top: Value,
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
    let (_, pin_body) = part(&mut doc, "Pin", [100.0, 0.0, 0.0]);
    let (_, knob_body) = part(&mut doc, "Knob", [0.0, 100.0, 0.0]);
    let (_, wheel_body) = part(&mut doc, "Wheel", [0.0, 200.0, 0.0]);
    let (_, cap_body) = part(&mut doc, "Cap", [0.0, 300.0, 0.0]);
    doc.set_occurrence_grounded(plate, true).unwrap();
    let top = json!({"occurrence": "Plate:1",
                     "geometry": {"body": plate_body, "face": face(&doc, plate_body, "end")}});
    let bottom = |o: &str, body: BodyUid| json!({"occurrence": o, "geometry": {"body": body, "face": face(&doc, body, "start")}});
    Rig {
        pin: bottom("Pin:1", pin_body),
        knob: bottom("Knob:1", knob_body),
        wheel: bottom("Wheel:1", wheel_body),
        cap: bottom("Cap:1", cap_body),
        top,
        doc,
    }
}

impl Rig {
    fn run(&mut self, cmd: Value) -> Value {
        command(&mut self.doc, cmd)
    }

    /// `add_joint` of `kind` from `a` onto the plate's top, named after its
    /// kind when `by_kind`.
    fn joint(&mut self, a: &Value, kind: &str, by_kind: bool) -> FeatureUid {
        let mut cmd = json!({"cmd": "add_joint", "kind": kind, "flip": true,
                             "a": a, "b": self.top});
        if kind == "slider" {
            cmd["slide_axis"] = json!("x");
        }
        if by_kind {
            cmd["name_by_kind"] = json!(true);
        }
        uid(&self.run(cmd))
    }

    fn edit(&mut self, uid: FeatureUid, def: Value, follow: bool) {
        let mut cmd = json!({"cmd": "edit_feature", "uid": uid.to_string(), "def": def});
        if follow {
            cmd["follow_kind"] = json!(true);
        }
        self.run(cmd);
    }
}

#[test]
fn new_joints_are_named_after_their_kind_when_asked() {
    let mut rig = rig();
    let (pin, knob, wheel, cap) = (
        rig.pin.clone(),
        rig.knob.clone(),
        rig.wheel.clone(),
        rig.cap.clone(),
    );
    let slider = rig.joint(&pin, "slider", true);
    assert_eq!(name(&rig.doc, slider), "Slider1");
    let first = rig.joint(&knob, "revolute", true);
    assert_eq!(name(&rig.doc, first), "Revolute1");
    assert_eq!(rig.doc.undo_label(), Some("Add Revolute1"));
    // Not asked: the default name, as before (two joints before it).
    let plain = rig.joint(&wheel, "revolute", false);
    assert_eq!(name(&rig.doc, plain), "Joint3");
    // The same joint through add_feature, as the Joint panel adds it.
    let def = def_of(&rig.doc, plain);
    rig.run(json!({"cmd": "delete_feature", "uid": plain.to_string()}));
    let added = rig.run(json!({"cmd": "add_feature", "def": def, "name_by_kind": true}));
    assert_eq!(added["name"], "Revolute2", "{added}");
    let rigid = rig.joint(&cap, "rigid", true);
    assert_eq!(name(&rig.doc, rigid), "Rigid1");
    // A name given wins over the kind's.
    let def = with_kind(def_of(&rig.doc, rigid), "rigid");
    rig.run(json!({"cmd": "delete_feature", "uid": rigid.to_string()}));
    let named = rig.run(json!({"cmd": "add_feature", "def": def, "name": "Lid",
                               "name_by_kind": true}));
    assert_eq!(named["name"], "Lid");
}

#[test]
fn a_kind_edit_renames_an_automatic_name_in_its_undo_step() {
    let mut rig = rig();
    let (pin, knob, wheel, cap) = (
        rig.pin.clone(),
        rig.knob.clone(),
        rig.wheel.clone(),
        rig.cap.clone(),
    );
    let knob = rig.joint(&knob, "revolute", true);
    let wheel = rig.joint(&wheel, "revolute", true);
    assert_eq!(name(&rig.doc, wheel), "Revolute2");

    // Revolute1 made rigid: Rigid1, the number kept, in the edit's step.
    let depth = rig.doc.undo_depth();
    rig.edit(knob, with_kind(def_of(&rig.doc, knob), "rigid"), true);
    assert_eq!(name(&rig.doc, knob), "Rigid1");
    assert_eq!(rig.doc.undo_depth(), depth + 1);
    assert_eq!(rig.doc.undo_label(), Some("Edit Rigid1"));
    rig.run(json!({"cmd": "undo"}));
    assert_eq!(name(&rig.doc, knob), "Revolute1");
    assert_eq!(def_of(&rig.doc, knob)["kind"], "revolute");
    rig.run(json!({"cmd": "redo"}));
    assert_eq!(name(&rig.doc, knob), "Rigid1");
    rig.run(json!({"cmd": "undo"}));
    assert_eq!(name(&rig.doc, knob), "Revolute1");

    // Revolute1 made rigid while Rigid1 exists: the next free, Rigid2.
    let cap = rig.joint(&cap, "rigid", true);
    assert_eq!(name(&rig.doc, cap), "Rigid1");
    rig.edit(knob, with_kind(def_of(&rig.doc, knob), "rigid"), true);
    assert_eq!(name(&rig.doc, knob), "Rigid2");

    // A default name follows too: Joint4 becomes Rigid4.
    let pin = rig.joint(&pin, "revolute", false);
    assert_eq!(name(&rig.doc, pin), "Joint4");
    rig.edit(pin, with_kind(def_of(&rig.doc, pin), "rigid"), true);
    assert_eq!(name(&rig.doc, pin), "Rigid4");
    // An edit that keeps the kind renames nothing.
    rig.edit(pin, def_of(&rig.doc, pin), true);
    assert_eq!(name(&rig.doc, pin), "Rigid4");
}

#[test]
fn a_users_name_stays_and_nothing_follows_unless_asked() {
    let mut rig = rig();
    let (knob, wheel) = (rig.knob.clone(), rig.wheel.clone());
    let knob = rig.joint(&knob, "revolute", true);
    let wheel = rig.joint(&wheel, "revolute", true);
    // Renamed by the user: kept on a kind edit.
    rig.run(json!({"cmd": "rename_feature", "uid": knob.to_string(), "name": "Hinge"}));
    rig.edit(knob, with_kind(def_of(&rig.doc, knob), "rigid"), true);
    assert_eq!(name(&rig.doc, knob), "Hinge");
    // Without follow_kind: the name stays as it is.
    rig.edit(wheel, with_kind(def_of(&rig.doc, wheel), "rigid"), false);
    assert_eq!(name(&rig.doc, wheel), "Revolute2");
    // A name of another kind's word than its own before the edit is not
    // automatic: the wheel is rigid, named Revolute2, and made a ball.
    rig.edit(wheel, with_kind(def_of(&rig.doc, wheel), "ball"), true);
    assert_eq!(name(&rig.doc, wheel), "Revolute2");
}

#[test]
fn motion_links_are_named_after_their_type_and_follow_it() {
    let mut rig = rig();
    let (pin, knob, wheel) = (rig.pin.clone(), rig.knob.clone(), rig.wheel.clone());
    let slider = rig.joint(&pin, "slider", false);
    let knob = rig.joint(&knob, "revolute", false);
    let wheel = rig.joint(&wheel, "revolute", false);
    // Not asked: MotionLink<n>, as before.
    let plain = rig.run(json!({"cmd": "add_motion_link",
                               "a": {"joint": knob.to_string(), "motion": "rz"},
                               "b": {"joint": slider.to_string(), "motion": "tx"},
                               "coupling": {"type": "rack_pinion", "radius": 2}}));
    assert_eq!(plain["name"], "MotionLink1", "{plain}");
    rig.run(json!({"cmd": "delete_feature", "uid": plain["uid"]}));
    // A rack and pinion asked by its type.
    let rack = rig.run(json!({"cmd": "add_motion_link",
                              "a": {"joint": knob.to_string(), "motion": "rz"},
                              "b": {"joint": slider.to_string(), "motion": "tx"},
                              "coupling": {"type": "rack_pinion", "radius": 2},
                              "name_by_kind": true}));
    assert_eq!(rack["name"], "RackPinion1", "{rack}");
    // Gears through add_feature, as the Motion Link panel adds them.
    let gears = rig.run(json!({"cmd": "add_feature", "name_by_kind": true,
        "def": {"type": "motion_link",
                "a": {"joint": knob.to_string(), "motion": "rz"},
                "b": {"joint": wheel.to_string(), "motion": "rz"},
                "coupling": {"type": "gear", "ra": 6, "rb": 3}}}));
    assert_eq!(gears["name"], "Gears1", "{gears}");
    // Made a ratio: Ratio1, in the edit's undo step.
    let link = uid(&gears);
    let mut def = def_of(&rig.doc, link);
    def["coupling"] = json!({"type": "ratio", "ratio": 2});
    let depth = rig.doc.undo_depth();
    rig.edit(link, def, true);
    assert_eq!(name(&rig.doc, link), "Ratio1");
    assert_eq!(rig.doc.undo_depth(), depth + 1);
    // Renamed by the user: kept when its type changes.
    rig.run(json!({"cmd": "rename_feature", "uid": link.to_string(), "name": "Drive"}));
    let mut def = def_of(&rig.doc, link);
    def["coupling"] = json!({"type": "gear", "ra": 6, "rb": 3});
    rig.edit(link, def, true);
    assert_eq!(name(&rig.doc, link), "Drive");
}
