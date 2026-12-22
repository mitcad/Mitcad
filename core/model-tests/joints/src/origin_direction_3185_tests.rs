// SPDX-License-Identifier: MIT
//! A joint origin on a point aimed along a direction (mitcad#3185, GitHub
//! mitcad/Mitcad#1044) with the mock kernel: the origin stays at the
//! point, its z axis follows a straight edge or an axis of the same
//! component (reversed on request), the frame follows the point and the
//! direction when they move or turn, the direction is kept by the design
//! file and shown by the `joints` query, other origins and constraint rows
//! refuse one, and a linked design shown by its envelope keeps the
//! direction's frame as it keeps the origin's.

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, SurfaceGeometry, Vec3};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, VertexName};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, InsertOptions};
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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn assert_near(a: Vec3, b: Vec3) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-9), "{a:?} != {b:?}");
}

fn json_vec(value: &Value) -> Vec3 {
    std::array::from_fn(|i| value[i].as_f64().unwrap())
}

fn uid(value: &Value) -> FeatureUid {
    value["uid"].as_str().unwrap().parse().unwrap()
}

/// A block of `width` × 10 × 5 at x = `x` in the active component.
fn block(doc: &mut Document<MockKernel>, x: f64, width: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(width), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(feature, 0)
}

/// A vertex of `body` (three of its faces) at `at`, as the mock kernel
/// gives it.
fn vertex_at(doc: &Document<MockKernel>, body: BodyUid, at: Vec3) -> String {
    let faces = &doc.body_shape(body).unwrap().faces;
    let vertex = format!("V{{{}|{}|{}}}", faces[0], faces[1], faces[2])
        .parse::<VertexName>()
        .unwrap()
        .to_string();
    doc.kernel()
        .vertex_points
        .borrow_mut()
        .insert(vertex.clone(), at);
    vertex
}

/// An edge of `body`, straight from `start` to `end`.
fn line_edge(doc: &Document<MockKernel>, body: BodyUid, start: Vec3, end: Vec3) -> String {
    let (a, b) = &doc.body_shape(body).unwrap().edges[0];
    let edge = format!("E{{{a}|{b}}}")
        .parse::<EdgeName>()
        .unwrap()
        .to_string();
    doc.kernel()
        .edge_curves
        .borrow_mut()
        .insert(edge.clone(), CurveGeometry::Line { start, end });
    edge
}

/// A plate (`Plate:1`, grounded, at the origin) with a construction point
/// at (10, 10, 5) and a construction axis along +Y, and a pin (`Pin:1`, at
/// x = 100) with a vertex at its origin and a straight edge along +X.
struct Rig {
    doc: Document<MockKernel>,
    plate: OccurrenceUid,
    pin: OccurrenceUid,
    pin_body: BodyUid,
    point: FeatureUid,
    axis: FeatureUid,
    vertex: String,
    edge: String,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (plate_component, plate) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 0.0, 10.0);
    doc.activate_component(plate_component).unwrap();
    let point = uid(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "fixed", "point": [10, 10, 5]}}}),
    ));
    let axis = uid(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "fixed", "origin": [0, 0, 0], "direction": [0, 1, 0]}}}),
    ));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(plate, true).unwrap();
    let (_, pin) = doc
        .create_component(Some("Pin"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    let pin_body = block(&mut doc, 0.0, 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let vertex = vertex_at(&doc, pin_body, [0.0, 0.0, 0.0]);
    let edge = line_edge(&doc, pin_body, [0.0, 0.0, 0.0], [10.0, 0.0, 0.0]);
    Rig {
        doc,
        plate,
        pin,
        pin_body,
        point,
        axis,
        vertex,
        edge,
    }
}

impl Rig {
    /// The pin's vertex aimed along its edge.
    fn pin_side(&self) -> Value {
        json!({"occurrence": "Pin:1",
               "geometry": {"body": self.pin_body, "vertex": self.vertex},
               "direction": {"geometry": {"body": self.pin_body, "edge": self.edge}}})
    }

    /// The plate's construction point aimed along its axis.
    fn plate_side(&self, reverse: bool) -> Value {
        let mut side = json!({"occurrence": "Plate:1", "geometry": self.point.to_string(),
                              "direction": {"geometry": self.axis.to_string()}});
        if reverse {
            side["direction"]["reverse"] = json!(true);
        }
        side
    }

    fn joint(&mut self, b: Value) -> FeatureUid {
        let cmd = json!({"cmd": "add_joint", "kind": "rigid", "a": self.pin_side(), "b": b});
        let added = command(&mut self.doc, cmd);
        assert_eq!(added["error"], Value::Null, "{added}");
        uid(&added)
    }

    fn placement(&self) -> Transform {
        self.doc.placement(self.pin).unwrap()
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
fn a_vertex_origin_turns_its_z_axis_along_the_direction() {
    let mut rig = rig();
    let joint = rig.joint(rig.plate_side(false));
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    // Pin: z along its edge (+X), x the default for it (+Y), y = +Z.
    // Plate: z along the axis (+Y), x the default (+X), y = -Z. The pin's
    // vertex goes to the point, its frame onto the plate's.
    let placed = rig.placement();
    assert_near(placed.apply_point([0.0; 3]), [10.0, 10.0, 5.0]);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, 1.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, -1.0]);
    // The joint's frames: at the points, z along the directions.
    let shown = rig.joint_json(joint);
    let frames = &shown["frames"];
    assert_near(json_vec(&frames["a"]["origin"]), [10.0, 10.0, 5.0]);
    assert_near(json_vec(&frames["b"]["origin"]), [10.0, 10.0, 5.0]);
    assert_near(json_vec(&frames["a"]["z_axis"]), [0.0, 1.0, 0.0]);
    assert_near(json_vec(&frames["b"]["z_axis"]), [0.0, 1.0, 0.0]);
    // The query names each side's direction.
    assert_eq!(
        shown["b"]["direction"],
        json!({"geometry": rig.axis.to_string()}),
        "{shown}"
    );
    assert_eq!(
        shown["a"]["direction"]["geometry"]["edge"],
        json!(rig.edge),
        "{shown}"
    );

    // The axis turned to +Z: the plate's frame turns with it (x +X,
    // y +Y), its origin stays at the point.
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": rig.axis.to_string(),
               "def": {"type": "construction_axis",
                       "definition": {"type": "fixed", "origin": [0, 0, 0], "direction": [0, 0, 1]}}}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let placed = rig.placement();
    assert_near(placed.apply_point([0.0; 3]), [10.0, 10.0, 5.0]);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
    assert_near(placed.apply_vector([0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0]);

    // The point moved: the origin goes with it, the turn stays.
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": rig.point.to_string(),
               "def": {"type": "construction_point",
                       "definition": {"type": "fixed", "point": [20, 10, 5]}}}),
    );
    let placed = rig.placement();
    assert_near(placed.apply_point([0.0; 3]), [20.0, 10.0, 5.0]);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
}

#[test]
fn a_reversed_direction_turns_the_frame_the_other_way() {
    let mut rig = rig();
    let joint = rig.joint(rig.plate_side(true));
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    // Plate: z -Y, x the default (+X), y = +Z.
    let placed = rig.placement();
    assert_near(placed.apply_point([0.0; 3]), [10.0, 10.0, 5.0]);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 1.0, 0.0]), [1.0, 0.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);

    // The `joint_frame` query aims a pick before the joint exists, as the
    // panel's preview does.
    let frame = query(
        &rig.doc,
        json!({"query": "joint_frame", "occurrence": "Plate:1",
               "geometry": rig.point.to_string(),
               "direction": {"geometry": rig.axis.to_string(), "reverse": true}}),
    );
    assert_near(json_vec(&frame["origin"]), [10.0, 10.0, 5.0]);
    assert_near(json_vec(&frame["z_axis"]), [0.0, -1.0, 0.0]);
    assert_near(json_vec(&frame["x_axis"]), [1.0, 0.0, 0.0]);
    // Without a direction the point keeps the component's axes.
    let frame = query(
        &rig.doc,
        json!({"query": "joint_frame", "occurrence": "Plate:1",
               "geometry": rig.point.to_string()}),
    );
    assert_near(json_vec(&frame["z_axis"]), [0.0, 0.0, 1.0]);
}

#[test]
fn a_direction_survives_the_design_file_and_an_edit() {
    let mut rig = rig();
    let joint = rig.joint(rig.plate_side(true));
    let text = rig.doc.to_json();
    assert!(text.contains("\"direction\""), "{text}");
    // The copy's kernel knows the pin's vertex and edge as the rig's does
    // (the mock's geometry is the test's, not the file's).
    let kernel = MockKernel::default();
    kernel
        .vertex_points
        .borrow_mut()
        .clone_from(&rig.doc.kernel().vertex_points.borrow());
    kernel
        .edge_curves
        .borrow_mut()
        .clone_from(&rig.doc.kernel().edge_curves.borrow());
    let mut copy = Document::from_json(&text, kernel).unwrap();
    copy.recompute();
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.pin), rig.doc.placement(rig.pin));
    assert_eq!(
        query(&copy, json!({"query": "joints"})),
        query(&rig.doc, json!({"query": "joints"}))
    );

    // An edit that keeps the definition and adds an angle keeps the
    // direction: the pin turns a quarter about the plate's z (-Y).
    let feature = query(
        &rig.doc,
        json!({"query": "feature", "uid": joint.to_string()}),
    );
    let mut def = feature["def"].clone();
    assert_eq!(def["b"]["direction"]["reverse"], json!(true), "{def}");
    def["angle"] = json!("90 deg");
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let placed = rig.placement();
    assert_near(placed.apply_point([0.0; 3]), [10.0, 10.0, 5.0]);
    // Still along the plate's reversed axis.
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [0.0, -1.0, 0.0]);
}

#[test]
fn ordinary_origins_and_constraint_rows_take_no_direction() {
    let mut rig = rig();
    let face = rig
        .doc
        .body_shape(rig.pin_body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "start")
        .unwrap()
        .to_string();
    let plate_side = rig.plate_side(false);
    // On a face: the face gives the frame's axes.
    let cmd = json!({"cmd": "add_joint", "kind": "rigid",
                     "a": {"occurrence": "Pin:1", "geometry": {"body": rig.pin_body, "face": face},
                           "direction": {"geometry": {"body": rig.pin_body, "edge": rig.edge}}},
                     "b": plate_side});
    let error = refused(&mut rig.doc, cmd);
    // In words (mitcad#5789: an edge's origin takes one too).
    assert!(
        error.contains("only for an origin on a point or on an edge"),
        "{error}"
    );
    // A point gives no direction.
    let cmd = json!({"cmd": "add_joint", "kind": "rigid",
                     "a": {"occurrence": "Pin:1",
                           "geometry": {"body": rig.pin_body, "vertex": rig.vertex},
                           "direction": {"geometry": {"body": rig.pin_body, "vertex": rig.vertex}}},
                     "b": plate_side});
    let error = refused(&mut rig.doc, cmd);
    assert!(error.contains("direction"), "{error}");
    // Without directions a vertex keeps the component's axes, as before.
    let joint = rig.joint(json!({"occurrence": "Plate:1", "geometry": rig.point.to_string()}));
    let joint_json = rig.joint_json(joint);
    assert_near(
        json_vec(&joint_json["frames"]["b"]["z_axis"]),
        [0.0, 0.0, 1.0],
    );
    assert_eq!(joint_json["b"].get("direction"), None, "{joint_json}");
    // A constraint row's reference.
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "add_feature", "def": {"type": "constraint_set", "rows": [
            {"type": "align",
             "a": {"occurrence": rig.pin.to_string(),
                   "geometry": {"body": rig.pin_body, "vertex": rig.vertex},
                   "direction": {"geometry": {"body": rig.pin_body, "edge": rig.edge}}},
             "b": {"occurrence": rig.plate.to_string(), "geometry": rig.point.to_string()}}]}}),
    );
    assert!(error.contains("only a joint's origin"), "{error}");
}

// A linked design (mitcad#1276): the direction's frame is kept with the
// origin's while the design is shown by its envelope.

/// A machine of two blocks 90 mm apart.
fn machine() -> Document<MockKernel> {
    let mut part = Document::new(MockKernel::default());
    block(&mut part, 0.0, 10.0);
    block(&mut part, 100.0, 10.0);
    part
}

fn envelope(doc: &mut Document<MockKernel>, dir: &std::path::Path, o: OccurrenceUid, extra: Value) {
    let mut cmd = json!({"cmd": "set_link_envelope", "occurrence": o.to_string(),
                         "base": dir.to_string_lossy()});
    for (key, value) in extra.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(doc, cmd);
}

#[test]
fn a_linked_design_keeps_the_direction_while_shown_by_its_envelope() {
    let dir = mitcad_model::testing::unique_temp_dir("3185-envelope-direction");
    std::fs::write(dir.join("machine.mitcad"), machine().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let options = InsertOptions {
        base: Some(dir.clone()),
        name: Some("Machine".to_owned()),
        ..InsertOptions::default()
    };
    let (linked, first) = doc.insert_component("machine.mitcad", &options).unwrap();
    let second = doc
        .copy_occurrence(first, Some(Transform::translation([0.0, 200.0, 0.0])))
        .unwrap();
    // A plate under the machines.
    let (plate_component, plate) = doc
        .create_component(
            Some("Plate"),
            Transform::translation([0.0, 0.0, -50.0]),
            true,
        )
        .unwrap();
    let plate_body = block(&mut doc, 0.0, 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(plate, true).unwrap();
    assert_eq!(doc.body_component(plate_body), Some(plate_component));
    let plate_top = doc
        .body_shape(plate_body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == "end")
        .unwrap()
        .to_string();
    // The machine's first body: a vertex at its origin, aimed along the
    // axis of one of its faces, a cylinder along +X.
    let machine_body = doc
        .bodies()
        .iter()
        .map(|b| b.uid)
        .find(|b| doc.body_component(*b) == Some(linked))
        .unwrap();
    let vertex = vertex_at(&doc, machine_body, [0.0; 3]);
    let round = doc.body_shape(machine_body).unwrap().faces[3].to_string();
    doc.kernel().surfaces.borrow_mut().insert(
        round.clone(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 5.0, 2.5],
            axis: [1.0, 0.0, 0.0],
            radius: 2.0,
        },
    );
    let joint = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": second.to_string(),
                     "geometry": {"body": machine_body, "vertex": vertex},
                     "direction": {"geometry": {"body": machine_body, "face": round}}},
               "b": {"occurrence": plate.to_string(),
                     "geometry": {"body": plate_body, "face": plate_top}}}),
    ));
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    // The machine's +X along the plate's normal, its vertex at the top's
    // middle.
    let joined = doc.placement(second).unwrap();
    assert_near(joined.apply_point([0.0; 3]), [5.0, 5.0, -45.0]);
    assert_near(joined.apply_vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);

    // Machine:2 by its envelope, then Machine:1: the linked component is
    // switched and keeps both frames, the vertex's and the face's; the
    // joint holds where it was.
    envelope(&mut doc, &dir, second, json!({"detail": 4}));
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    assert_eq!(doc.placement(second), Some(joined));
    envelope(&mut doc, &dir, first, json!({}));
    let link = doc
        .assembly()
        .component(linked)
        .and_then(|c| c.link.clone())
        .unwrap();
    assert_eq!(link.envelope, Some(4.0));
    assert_eq!(link.frames.len(), 2, "{:?}", link.frames);
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    let kept = doc.placement(second).unwrap();
    assert_near(kept.apply_point([0.0; 3]), [5.0, 5.0, -45.0]);
    assert_near(kept.apply_vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);

    // In full again: the frames come from the design's bodies.
    envelope(&mut doc, &dir, first, json!({"envelope": false}));
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    let full = doc.placement(second).unwrap();
    assert_near(full.apply_vector([1.0, 0.0, 0.0]), [0.0, 0.0, 1.0]);
    mitcad_model::testing::remove_temp(&dir);
}
