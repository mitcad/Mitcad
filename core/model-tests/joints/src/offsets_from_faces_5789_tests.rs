// SPDX-License-Identifier: MIT
//! Joint origins on a point of a face and offsets measured from faces
//! (mitcad#5789, GitHub mitcad/Mitcad#1154) with the mock kernel, boxes
//! whose sides, edges and corners lie on their bounds:
//!
//! - an origin on a corner, an edge's middle or a circle's centre takes a
//!   planar face as its direction: z along the face's outward normal, the
//!   origin at the point; a box joined corner to corner on a plate's top
//!   lands flush on two edges and follows the corner when the plate grows;
//! - X Offset and Y Offset measured from a face of each side keep the box
//!   flush with the plate's front and left faces whatever the plate's
//!   size, also with Angle 90°; 5 mm keeps 5 mm; the `joints` query lists
//!   the references and the plain offsets;
//! - the references follow Replace Component, a reparent, Update Link and
//!   a linked design shown by its envelope; a design linked with its
//!   components takes the plain offsets;
//! - what cannot work is refused in words; the design file keeps the
//!   references, an edit keeps them, and a design saved before opens with
//!   the same placements.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, VertexName};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, InsertOptions};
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

/// Why a command did not give a joint that holds: its refusal, or the
/// added feature's error (the feature then deleted again, so that the
/// next joint is the only one on the sides).
fn failure(doc: &mut Document<MockKernel>, cmd: Value) -> String {
    match command(doc, cmd) {
        Err(e) => e,
        Ok(reply) => {
            let error = reply["error"]
                .as_str()
                .unwrap_or_else(|| panic!("no failure: {reply}"))
                .to_owned();
            run(doc, json!({"cmd": "delete_feature", "uid": reply["uid"]}));
            error
        }
    }
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

fn json_vec(value: &Value) -> Vec3 {
    std::array::from_fn(|i| value[i].as_f64().unwrap())
}

fn uid(value: &Value) -> FeatureUid {
    value["uid"].as_str().unwrap().parse().unwrap()
}

/// The mock kernel with boxes whose sides are planes, whose edges and
/// corners lie on their bounds.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    kernel.box_edges.set(true);
    kernel.box_vertices.set(true);
    kernel
}

/// A box of `length` × `width` × `height` (numbers or expressions) at the
/// origin of the active component: x 0..length, y 0..width, z 0..height.
/// Its sides: bottom, top, side0 (front, -y), side1 (right, +x), side2
/// (back, +y), side3 (left, -x).
fn box_body(doc: &mut Document<MockKernel>, length: Value, width: Value, height: Value) -> BodyUid {
    let made = run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": length, "width": width, "height": height, "operation": "new_body"}}),
    );
    BodyUid::new(uid(&made), 0)
}

/// The face of `body` with the role `role`.
fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap_or_else(|| panic!("no face {role}"))
        .to_string()
}

/// The corner of `body` where three of its sides meet.
fn corner(doc: &Document<MockKernel>, body: BodyUid, roles: [&str; 3]) -> String {
    let [a, b, c] = roles.map(|r| face(doc, body, r));
    format!("V{{{a}|{b}|{c}}}")
        .parse::<VertexName>()
        .unwrap()
        .to_string()
}

/// The edge of `body` where two of its sides meet.
fn edge(doc: &Document<MockKernel>, body: BodyUid, roles: [&str; 2]) -> String {
    let [a, b] = roles.map(|r| face(doc, body, r));
    format!("E{{{a}|{b}}}")
        .parse::<EdgeName>()
        .unwrap()
        .to_string()
}

/// A side of a joint (or of an offset's reference): a face of `body` on
/// `occurrence`.
fn on_face(
    doc: &Document<MockKernel>,
    occurrence: OccurrenceUid,
    body: BodyUid,
    role: &str,
) -> Value {
    json!({"occurrence": occurrence.to_string(),
           "geometry": {"body": body, "face": face(doc, body, role)}})
}

/// A grounded plate (`Plate:1`, `plate_l` × `plate_w` × 10, its top at
/// z = 10) and a box (`Box:1`, 20 × 30 × 15) placed away from it.
struct Rig {
    doc: Document<MockKernel>,
    plate: OccurrenceUid,
    boxed: OccurrenceUid,
    box_component: ComponentUid,
    plate_body: BodyUid,
    box_body: BodyUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(kernel());
    for (name, value) in [("plate_l", "100 mm"), ("plate_w", "60 mm")] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value}),
        );
    }
    let (_, plate) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = box_body(&mut doc, json!("plate_l"), json!("plate_w"), json!(10));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(plate, true).unwrap();
    let (box_component, boxed) = doc
        .create_component(Some("Box"), Transform::translation([200.0, 0.0, 0.0]), true)
        .unwrap();
    let box_body = box_body(&mut doc, json!(20), json!(30), json!(15));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Rig {
        doc,
        plate,
        boxed,
        box_component,
        plate_body,
        box_body,
    }
}

impl Rig {
    fn plate_face(&self, role: &str) -> Value {
        on_face(&self.doc, self.plate, self.plate_body, role)
    }

    fn box_face(&self, role: &str) -> Value {
        on_face(&self.doc, self.boxed, self.box_body, role)
    }

    /// The box's bottom face on the plate's top face, turned over (Flip),
    /// with the offsets and references `extra` gives.
    fn face_joint(&self, extra: Value) -> Value {
        let mut cmd = json!({"cmd": "add_joint", "kind": "rigid", "flip": true,
                             "a": self.box_face("bottom"), "b": self.plate_face("top")});
        for (key, value) in extra.as_object().unwrap() {
            cmd[key] = value.clone();
        }
        cmd
    }

    /// X Offset measured from the box's left face to the plate's left
    /// face, Y Offset from the box's front face to the plate's front face.
    fn flush_left_and_front(&self) -> Value {
        json!({"x_offset": {"a": self.box_face("side3"), "b": self.plate_face("side3")},
               "y_offset": {"a": self.box_face("side0"), "b": self.plate_face("side0")}})
    }

    /// Why `cmd` gave no joint that holds ([`failure`]).
    fn refusal(&mut self, cmd: Value) -> String {
        failure(&mut self.doc, cmd)
    }

    fn add(&mut self, cmd: Value) -> FeatureUid {
        let added = run(&mut self.doc, cmd);
        assert_eq!(added["error"], Value::Null, "{added}");
        let joint = uid(&added);
        assert_eq!(self.doc.status(joint), Some(&FeatureStatus::Ok));
        joint
    }

    fn placement(&self) -> Transform {
        self.doc.placement(self.boxed).unwrap()
    }

    /// Where the box's own origin is now.
    fn box_at(&self) -> Vec3 {
        self.placement().apply_point([0.0; 3])
    }

    fn resize_plate(&mut self, length: &str, width: &str) {
        for (name, value) in [("plate_l", length), ("plate_w", width)] {
            run(
                &mut self.doc,
                json!({"cmd": "set_parameter", "name": name, "expression": value}),
            );
        }
    }

    fn joint_json(&self, joint: FeatureUid) -> Value {
        let joints = query(&self.doc, json!({"query": "joints"}));
        joints["joints"]
            .as_array()
            .unwrap()
            .iter()
            .find(|j| j["uid"] == joint.to_string())
            .unwrap()
            .clone()
    }
}

#[test]
fn a_box_joined_corner_to_corner_on_the_plates_top_lands_flush() {
    let mut rig = rig();
    // The box's back right bottom corner aimed along its bottom (-Z), on
    // the plate's back right top corner aimed along its top (+Z); Flip
    // turns the box's frame over, so the box stands on the plate, its axes
    // the plate's. No offsets.
    let a = json!({"occurrence": rig.boxed.to_string(),
                   "geometry": {"body": rig.box_body,
                                "vertex": corner(&rig.doc, rig.box_body, ["bottom", "side1", "side2"])},
                   "direction": {"geometry": {"body": rig.box_body,
                                              "face": face(&rig.doc, rig.box_body, "bottom")}}});
    let b = json!({"occurrence": rig.plate.to_string(),
                   "geometry": {"body": rig.plate_body,
                                "vertex": corner(&rig.doc, rig.plate_body, ["top", "side1", "side2"])},
                   "direction": {"geometry": {"body": rig.plate_body,
                                              "face": face(&rig.doc, rig.plate_body, "top")}}});
    let joint = rig.add(json!({"cmd": "add_joint", "kind": "rigid", "flip": true, "a": a, "b": b}));
    // Box corner (20, 30, 0) on plate corner (100, 60, 10): flush with the
    // plate's right and back faces, on its top, not turned.
    assert_near(rig.box_at(), [80.0, 30.0, 10.0], "placed");
    assert_near(
        rig.placement().apply_vector([1.0, 0.0, 0.0]),
        [1.0, 0.0, 0.0],
        "x",
    );
    assert_near(
        rig.placement().apply_vector([0.0, 0.0, 1.0]),
        [0.0, 0.0, 1.0],
        "z",
    );
    let shown = rig.joint_json(joint);
    assert_near(
        json_vec(&shown["frames"]["b"]["origin"]),
        [100.0, 60.0, 10.0],
        "b's origin",
    );
    assert_near(
        json_vec(&shown["frames"]["b"]["z_axis"]),
        [0.0, 0.0, 1.0],
        "b's z",
    );
    assert_eq!(
        shown["b"]["direction"]["geometry"]["face"],
        json!(face(&rig.doc, rig.plate_body, "top")),
        "{shown}"
    );

    // The plate made longer and wider: the box goes with the corner.
    rig.resize_plate("150 mm", "80 mm");
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_near(rig.box_at(), [130.0, 50.0, 10.0], "after the plate grew");
}

#[test]
fn a_circle_and_an_edge_middle_take_the_faces_normal_as_their_z() {
    let rig = rig();
    let plate_top = face(&rig.doc, rig.plate_body, "top");
    let plate_bottom = face(&rig.doc, rig.plate_body, "bottom");
    // A circle on the plate's back edge, its normal up: without a
    // direction its frame's z is +Z, with the plate's bottom as the
    // direction the bottom's outward normal, -Z.
    let circle = edge(&rig.doc, rig.plate_body, ["top", "side2"]);
    rig.doc.kernel().edge_curves.borrow_mut().insert(
        circle.clone(),
        CurveGeometry::Circle {
            center: [50.0, 60.0, 10.0],
            normal: [0.0, 0.0, 1.0],
            radius: 5.0,
            start: [55.0, 60.0, 10.0],
            end: [55.0, 60.0, 10.0],
        },
    );
    let frame = |direction: Option<&str>, edge: &str| {
        let mut q = json!({"query": "joint_frame", "occurrence": "Plate:1",
                           "geometry": {"body": rig.plate_body, "edge": edge}});
        if let Some(face) = direction {
            q["direction"] = json!({"geometry": {"body": rig.plate_body, "face": face}});
        }
        query(&rig.doc, q)
    };
    let plain = frame(None, &circle);
    assert_near(json_vec(&plain["z_axis"]), [0.0, 0.0, 1.0], "circle alone");
    let aimed = frame(Some(&plate_bottom), &circle);
    assert_near(
        json_vec(&aimed["origin"]),
        [50.0, 60.0, 10.0],
        "circle's centre",
    );
    assert_near(
        json_vec(&aimed["z_axis"]),
        [0.0, 0.0, -1.0],
        "bottom's normal",
    );

    // The front top edge (along X): alone z along it, with the top as the
    // direction its middle with z up.
    let front = edge(&rig.doc, rig.plate_body, ["top", "side0"]);
    let plain = frame(None, &front);
    assert_near(
        json_vec(&plain["origin"]),
        [50.0, 0.0, 10.0],
        "edge's middle",
    );
    assert_eq!(json_vec(&plain["z_axis"])[2], 0.0, "{plain}");
    let aimed = frame(Some(&plate_top), &front);
    assert_near(
        json_vec(&aimed["origin"]),
        [50.0, 0.0, 10.0],
        "edge's middle",
    );
    assert_near(json_vec(&aimed["z_axis"]), [0.0, 0.0, 1.0], "top's normal");
    assert_near(json_vec(&aimed["x_axis"]), [1.0, 0.0, 0.0], "the default x");

    // An origin plane as the direction of a point: its normal.
    let aimed = query(
        &rig.doc,
        json!({"query": "joint_frame", "occurrence": "Plate:1",
               "geometry": {"body": rig.plate_body,
                            "vertex": corner(&rig.doc, rig.plate_body, ["top", "side0", "side3"])},
               "direction": {"geometry": "yz"}}),
    );
    assert_near(json_vec(&aimed["origin"]), [0.0, 0.0, 10.0], "corner");
    assert_near(json_vec(&aimed["z_axis"]), [1.0, 0.0, 0.0], "YZ's normal");
}

#[test]
fn offsets_from_faces_keep_the_box_flush_when_the_plate_changes() {
    let mut rig = rig();
    // Without references the box's bottom sits on the top's middle.
    let plain = rig.add(rig.face_joint(json!({})));
    assert_near(rig.box_at(), [40.0, 15.0, 10.0], "on the middle");
    run(
        &mut rig.doc,
        json!({"cmd": "delete_feature", "uid": plain.to_string()}),
    );

    // X Offset and Y Offset 0 from the left and front faces: flush there.
    let joint = rig.add(rig.face_joint(json!({"offset_from": rig.flush_left_and_front()})));
    assert_near(rig.box_at(), [0.0, 0.0, 10.0], "flush left and front");
    let shown = rig.joint_json(joint);
    assert_eq!(
        shown["offset_from"]["x_offset"]["a"]["geometry"]["face"],
        json!(face(&rig.doc, rig.box_body, "side3")),
        "{shown}"
    );
    assert_eq!(
        shown["offset_from"]["y_offset"]["b"]["occurrence"],
        json!("Plate:1"),
        "{shown}"
    );
    // The plain offsets the joint placed by: from the top's middle.
    assert!(
        (shown["offsets"]["x_offset"].as_f64().unwrap() + 40.0).abs() < 1e-9,
        "{shown}"
    );
    assert!(
        (shown["offsets"]["y_offset"].as_f64().unwrap() + 15.0).abs() < 1e-9,
        "{shown}"
    );
    assert_eq!(shown["offsets"]["offset"], json!(0.0), "{shown}");

    // The plate's size changes: still flush.
    rig.resize_plate("150 mm", "80 mm");
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_near(rig.box_at(), [0.0, 0.0, 10.0], "after the plate grew");
    rig.resize_plate("70 mm", "40 mm");
    assert_near(rig.box_at(), [0.0, 0.0, 10.0], "after the plate shrank");

    // 5 mm keeps 5 mm from the left face.
    let feature = query(
        &rig.doc,
        json!({"query": "feature", "uid": joint.to_string()}),
    );
    let mut def = feature["def"].clone();
    def["x_offset"] = json!("5 mm");
    run(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_near(rig.box_at(), [5.0, 0.0, 10.0], "5 mm from the left");
    rig.resize_plate("120 mm", "90 mm");
    assert_near(rig.box_at(), [5.0, 0.0, 10.0], "still 5 mm");
}

#[test]
fn offsets_from_faces_with_angle_90() {
    let mut rig = rig();
    // A quarter turn: the joint's X runs along the plate's Y, its Y along
    // the plate's -X. X Offset from the box's left face to the plate's
    // front face, Y Offset from the box's front face to the plate's right
    // face: the box, turned, stands in the plate's front right corner.
    let joint = rig.add(rig.face_joint(json!({
        "angle": "90 deg",
        "offset_from": {
            "x_offset": {"a": rig.box_face("side3"), "b": rig.plate_face("side0")},
            "y_offset": {"a": rig.box_face("side0"), "b": rig.plate_face("side1")}}})));
    assert_near(rig.box_at(), [100.0, 0.0, 10.0], "front right corner");
    assert_near(
        rig.placement().apply_vector([1.0, 0.0, 0.0]),
        [0.0, 1.0, 0.0],
        "turned",
    );
    rig.resize_plate("150 mm", "80 mm");
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_near(rig.box_at(), [150.0, 0.0, 10.0], "after the plate grew");
}

#[test]
fn what_cannot_be_measured_is_refused_in_words() {
    let mut rig = rig();
    // The box's bottom is not square to the joint's X axis.
    let error = rig.refusal(rig.face_joint(json!({"offset_from": {
        "x_offset": {"a": rig.box_face("bottom"), "b": rig.plate_face("side3")}}})));
    assert!(
        error.contains("X Offset: the face on Box:1 is not square to the joint's X axis"),
        "{error}"
    );

    // A curved face.
    let round = face(&rig.doc, rig.box_body, "side1");
    rig.doc.kernel().surfaces.borrow_mut().insert(
        round,
        SurfaceGeometry::Cylinder {
            origin: [10.0, 15.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 10.0,
        },
    );
    let error = rig.refusal(rig.face_joint(json!({"offset_from": {
        "x_offset": {"a": rig.box_face("side1"), "b": rig.plate_face("side3")}}})));
    assert!(
        error.contains("X Offset: the face on Box:1 is curved"),
        "{error}"
    );

    // A reference on the other side's component.
    let error = rig.refusal(rig.face_joint(json!({"offset_from": {
        "y_offset": {"a": rig.plate_face("side0"), "b": rig.plate_face("side0")}}})));
    assert!(
        error.contains("Y Offset: the reference on side A is on another component than origin A"),
        "{error}"
    );

    // A direction on a face origin: the face gives its own Z axis.
    let mut a = rig.box_face("bottom");
    a["direction"] = json!({"geometry": {"body": rig.box_body,
                                         "face": face(&rig.doc, rig.box_body, "side0")}});
    let b = rig.plate_face("top");
    let error = rig.refusal(json!({"cmd": "add_joint", "kind": "rigid", "a": a, "b": b}));
    assert!(
        error.contains("a direction is only for an origin on a point or on an edge"),
        "{error}"
    );
}

#[test]
fn the_design_file_and_an_edit_keep_the_references() {
    let mut rig = rig();
    let joint = rig.add(rig.face_joint(json!({"offset_from": rig.flush_left_and_front()})));
    let text = rig.doc.to_json();
    assert!(text.contains("\"offset_from\""), "{text}");
    let mut copy = Document::from_json(&text, kernel()).unwrap();
    copy.recompute();
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.boxed), rig.doc.placement(rig.boxed));
    assert_eq!(
        query(&copy, json!({"query": "joints"})),
        query(&rig.doc, json!({"query": "joints"}))
    );
    // Edit Joint loads the definition with its references and gives it
    // back with an angle: the references stay.
    let feature = query(&copy, json!({"query": "feature", "uid": joint.to_string()}));
    let mut def = feature["def"].clone();
    assert!(def["offset_from"]["x_offset"]["a"].is_object(), "{def}");
    def["offset"] = json!("2 mm");
    run(
        &mut copy,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(copy.status(joint), Some(&FeatureStatus::Ok));
    assert_near(
        copy.placement(rig.boxed).unwrap().apply_point([0.0; 3]),
        [0.0, 0.0, 12.0],
        "2 mm up, still flush",
    );
    match &copy.feature(joint).unwrap().def {
        FeatureDef::Joint(j) => {
            assert!(j.offset_from.x_offset.is_some() && j.offset_from.y_offset.is_some());
            assert!(j.offset_from.offset.is_none());
        }
        other => panic!("no joint: {other:?}"),
    }
}

#[test]
fn a_design_saved_before_opens_with_the_same_placements() {
    let mut rig = rig();
    rig.add(rig.face_joint(json!({"x_offset": "3 mm", "angle": "30 deg"})));
    let text = rig.doc.to_json();
    assert!(!text.contains("offset_from"), "{text}");
    let mut copy = Document::from_json(&text, kernel()).unwrap();
    copy.recompute();
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.boxed), rig.doc.placement(rig.boxed));
}

#[test]
fn replace_component_keeps_the_references() {
    let mut rig = rig();
    // A wider box of the same build, made before the joint (what replaces
    // an occurrence must be made before the features that hold it).
    let (wider, _) = rig
        .doc
        .create_component(
            Some("Wide box"),
            Transform::translation([0.0, 300.0, 0.0]),
            true,
        )
        .unwrap();
    box_body(&mut rig.doc, json!(26), json!(30), json!(15));
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    let joint = rig.add(rig.face_joint(json!({"offset_from": rig.flush_left_and_front()})));
    // It replaces the box.
    run(
        &mut rig.doc,
        json!({"cmd": "replace_component", "occurrence": rig.boxed.to_string(),
               "with": wider.to_string()}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_near(rig.box_at(), [0.0, 0.0, 10.0], "the wider box flush");
    let FeatureDef::Joint(j) = &rig.doc.feature(joint).unwrap().def else {
        panic!("no joint");
    };
    let x = j.offset_from.x_offset.as_ref().unwrap();
    assert_eq!(x.a.occurrence, j.a.occurrence);
    // The references are the wider box's faces.
    let on: Vec<ComponentUid> = j
        .offset_from
        .origins()
        .filter_map(|(a, _)| match &a.geometry {
            mitcad_model::features::GeomRef::Face { body, .. } => rig.doc.body_component(*body),
            _ => None,
        })
        .collect();
    assert_eq!(on, [wider, wider]);
    assert_ne!(rig.box_component, wider);
}

#[test]
fn a_reparent_keeps_the_references_on_the_sides_paths() {
    let mut rig = rig();
    let joint = rig.add(rig.face_joint(json!({"offset_from": rig.flush_left_and_front()})));
    let (frame_component, frame) = rig
        .doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    rig.doc.activate_component(ComponentUid::ROOT).unwrap();
    // The box with the plate into Frame: the joint goes with them, its
    // sides' paths and its references' from Frame.
    run(
        &mut rig.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": rig.boxed.to_string(),
               "with": [rig.plate.to_string()], "parent": frame.to_string()}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    assert_eq!(rig.doc.feature(joint).unwrap().component, frame_component);
    let FeatureDef::Joint(j) = &rig.doc.feature(joint).unwrap().def else {
        panic!("no joint");
    };
    assert_eq!(j.a.occurrence.0, [rig.boxed], "{:?}", j.a.occurrence);
    assert_eq!(j.b.occurrence.0, [rig.plate], "{:?}", j.b.occurrence);
    assert_eq!(j.offset_from.origins().count(), 2);
    for (a, b) in j.offset_from.origins() {
        assert_eq!(a.occurrence, j.a.occurrence);
        assert_eq!(b.occurrence, j.b.occurrence);
    }
    let world = rig
        .doc
        .path_transform(&[frame, rig.boxed])
        .apply_point([0.0; 3]);
    assert_near(world, [0.0, 0.0, 10.0], "still flush");
}

// Linked designs.

/// The plate as a design of its own: a box of `length` × 60 × 10.
fn plate_design(length: f64) -> Document<MockKernel> {
    let mut doc = Document::new(kernel());
    box_body(&mut doc, json!(length), json!(60), json!(10));
    doc
}

fn write(dir: &Path, name: &str, doc: &Document<MockKernel>) {
    std::fs::write(dir.join(name), doc.to_json()).unwrap();
}

#[test]
fn update_link_and_the_envelope_keep_the_references() {
    let dir = mitcad_model::testing::unique_temp_dir("5789-linked-plate");
    write(&dir, "plate.mitcad", &plate_design(100.0));
    let base = dir.to_string_lossy().into_owned();
    let mut doc = Document::new(kernel());
    let options = InsertOptions {
        base: Some(dir.clone()),
        name: Some("Plate".to_owned()),
        ..InsertOptions::default()
    };
    let (linked, plate) = doc.insert_component("plate.mitcad", &options).unwrap();
    doc.set_occurrence_grounded(plate, true).unwrap();
    let (_, boxed) = doc
        .create_component(Some("Box"), Transform::translation([200.0, 0.0, 0.0]), true)
        .unwrap();
    let box_body = box_body(&mut doc, json!(20), json!(30), json!(15));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // The mock kernel reads a linked design's bodies as imported shapes,
    // whose faces have no roles and no geometry: on the plate's side the
    // joint and the references take its origin planes. The box's bottom
    // on the plate's xy plane, its left face flush with the plate's yz
    // plane and its front face with the xz plane: the box's own origin on
    // the plate's.
    let plane = |name: &str| json!({"occurrence": plate.to_string(), "geometry": name});
    let cmd = json!({"cmd": "add_joint", "kind": "rigid", "flip": true,
                     "a": on_face(&doc, boxed, box_body, "bottom"),
                     "b": plane("xy"),
                     "offset_from": {
                         "x_offset": {"a": on_face(&doc, boxed, box_body, "side3"),
                                      "b": plane("yz")},
                         "y_offset": {"a": on_face(&doc, boxed, box_body, "side0"),
                                      "b": plane("xz")}}});
    let joint = uid(&run(&mut doc, cmd));
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    let at = |doc: &Document<MockKernel>| doc.placement(boxed).unwrap().apply_point([0.0; 3]);
    assert_near(at(&doc), [0.0; 3], "on the plate's origin");
    let references = |doc: &Document<MockKernel>| {
        let FeatureDef::Joint(j) = &doc.feature(joint).unwrap().def else {
            panic!("no joint");
        };
        j.offset_from.clone()
    };
    let made = references(&doc);
    assert_eq!(made.origins().count(), 2);

    // The plate's file changed: Update Link keeps the references.
    write(&dir, "plate.mitcad", &plate_design(140.0));
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base}),
    );
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    assert_eq!(references(&doc), made, "after Update Link");
    assert_near(at(&doc), [0.0; 3], "after Update Link");

    // Shown by its envelope: the references are kept.
    run(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": plate.to_string(),
               "base": base, "detail": 4}),
    );
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    assert_eq!(references(&doc), made, "by its envelope");
    assert_near(at(&doc), [0.0; 3], "by its envelope");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_design_linked_with_its_components_takes_the_plain_offsets() {
    // The source: the rig's plate and box joined with offsets measured
    // from faces, flush left and front.
    let mut source = rig();
    source.add(source.face_joint(json!({"offset_from": source.flush_left_and_front()})));
    let dir = mitcad_model::testing::unique_temp_dir("5789-linked-tree");
    write(&dir, "pair.mitcad", &source.doc);
    let mut doc = Document::new(kernel());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "pair.mitcad",
               "base": dir.to_string_lossy(), "name": "Pair"}),
    );
    let linked: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let occurrence: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    // The linked component's joint: fixed frames, the plain offsets, no
    // references.
    let copied: Vec<_> = doc
        .features()
        .filter(|f| f.component == linked)
        .filter_map(|f| match &f.def {
            FeatureDef::Joint(j) => Some((f.uid, j.clone())),
            _ => None,
        })
        .collect();
    assert_eq!(copied.len(), 1, "{copied:?}");
    let (joint, def) = &copied[0];
    assert!(def.offset_from.is_empty(), "{def:?}");
    assert!(def.x_offset.is_some() && def.y_offset.is_some(), "{def:?}");
    assert_eq!(doc.status(*joint), Some(&FeatureStatus::Ok));
    // The box where the source has it, in the link's occurrence.
    let a = doc.assembly();
    let inner = a
        .occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == "Box:1")
        .unwrap()
        .uid;
    let world = doc
        .path_transform(&[occurrence, inner])
        .apply_point([0.0; 3]);
    let expected = doc
        .path_transform(&[occurrence])
        .apply_point(source.box_at());
    assert_near(world, expected, "the box as in its design");
    mitcad_model::testing::remove_temp(&dir);
}
