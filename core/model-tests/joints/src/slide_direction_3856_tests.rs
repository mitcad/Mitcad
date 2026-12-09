// SPDX-License-Identifier: MIT
//! An as-built slider along a picked line (mitcad#3856, GitHub
//! mitcad/Mitcad#1286) with the mock kernel: a rack placed askew slides
//! along its own straight edge (or a construction axis of it), not along
//! an axis of the frame, with its limits, rest and drive; the line is kept
//! by the design file and an edit, reversed on request, shown by the
//! `joints` query, refused on other kinds, and a line that is gone fails
//! the joint in words. A slider without one slides as before. A circular
//! edge is no line (mitcad#3914): the joint fails in words instead of
//! sliding along the circle's axis.

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName, REPLACED_ROLE};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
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

/// `from` moved `by` along `along`.
fn along(from: Vec3, along: Vec3, by: f64) -> Vec3 {
    std::array::from_fn(|i| from[i] + by * along[i])
}

/// A block of `width` × 10 × 5 at the origin of the active component.
fn block(doc: &mut Document<MockKernel>, width: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(width), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(feature, 0)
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

/// A grounded frame (`Frame:1`, at the origin) and a rack (`Rack:1`)
/// placed askew: turned about Y and about Z and moved away, so that its
/// long edge (its own +X, a straight edge, and a construction axis along
/// it) is along no axis of the frame or of the design.
struct Rig {
    doc: Document<MockKernel>,
    rack: OccurrenceUid,
    rack_body: BodyUid,
    edge: String,
    axis: FeatureUid,
    /// Where the rack is placed before any joint.
    tilt: Transform,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(frame, true).unwrap();
    let tilt = Transform::translation([40.0, 5.0, 20.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], -0.25).unwrap())
        .after(&Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], 0.4).unwrap());
    let (_, rack) = doc.create_component(Some("Rack"), tilt, true).unwrap();
    let rack_body = block(&mut doc, 30.0);
    let axis = uid(&command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "fixed", "origin": [0, 0, 0], "direction": [1, 0, 0]}}}),
    ));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let edge = line_edge(&doc, rack_body, [0.0, 0.0, 0.0], [30.0, 0.0, 0.0]);
    Rig {
        doc,
        rack,
        rack_body,
        edge,
        axis,
        tilt,
    }
}

impl Rig {
    /// The rack's long edge, as the panel's Slide Direction gives it.
    fn edge_line(&self) -> Value {
        json!({"occurrence": "Rack:1", "geometry": {"body": self.rack_body, "edge": self.edge}})
    }

    /// The way the rack's long edge runs in the design.
    fn edge_direction(&self) -> Vec3 {
        self.tilt.apply_vector([1.0, 0.0, 0.0])
    }

    /// An as-built slider of the rack on the frame along `slide_axis` Y,
    /// with limits -5 to 20 mm and a rest at 3 mm, and `extra` fields.
    fn slider(&mut self, extra: Value) -> Value {
        let mut cmd = json!({"cmd": "add_as_built_joint", "kind": "slider", "slide_axis": "y",
                             "a": "Rack:1", "b": "Frame:1",
                             "limits": {"ty": {"min": -5, "max": 20, "rest": 3}}});
        for (key, value) in extra.as_object().unwrap() {
            cmd[key] = value.clone();
        }
        command(&mut self.doc, cmd)
    }

    fn rack_origin(&self) -> Vec3 {
        self.doc.placement(self.rack).unwrap().apply_point([0.0; 3])
    }

    /// The rack is where it was, moved `by` along `way`, not turned.
    fn assert_rack_moved(&self, way: Vec3, by: f64) {
        let placed = self.doc.placement(self.rack).unwrap();
        assert_near(
            placed.apply_point([0.0; 3]),
            along(self.tilt.translation, way, by),
        );
        for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
            assert_near(placed.apply_vector(axis), self.tilt.apply_vector(axis));
        }
    }

    fn drive(&mut self, joint: FeatureUid, ty: f64) -> Result<(), String> {
        let cmd = json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"ty": ty}});
        self.doc
            .command(&cmd.to_string())
            .map(|_| ())
            .map_err(|e| e.to_string())
    }

    fn joint_json(&self, joint: FeatureUid) -> Value {
        joint_json(&self.doc, joint)
    }
}

fn joint_json(doc: &Document<MockKernel>, joint: FeatureUid) -> Value {
    let joints = query(doc, json!({"query": "joints"}));
    joints["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == joint.to_string())
        .unwrap()
        .clone()
}

/// The copy of `doc` its design file opens to, with the mock kernel's
/// edges of `doc` (the mock's geometry is the test's, not the file's).
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel
        .edge_curves
        .borrow_mut()
        .clone_from(&doc.kernel().edge_curves.borrow());
    let mut copy = Document::from_json(&doc.to_json(), kernel).unwrap();
    copy.recompute();
    copy
}

#[test]
fn an_askew_rack_slides_along_its_edge_with_limits_rest_and_drive() {
    let mut rig = rig();
    let added = rig.slider(json!({"slide_direction": rig.edge_line()}));
    assert_eq!(added["error"], Value::Null, "{added}");
    let joint = uid(&added);
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let way = rig.edge_direction();
    // At its rest: 3 mm along the edge, not along the frame's Y.
    rig.assert_rack_moved(way, 3.0);
    let shown = rig.joint_json(joint);
    assert_eq!(shown["motions"], json!(["ty"]), "{shown}");
    assert_eq!(shown["slide_axis"], json!("y"), "{shown}");
    assert!(
        (shown["values"]["ty"].as_f64().unwrap() - 3.0).abs() < 1e-9,
        "{shown}"
    );
    // The motion frame's Y is the edge's way; the query names the line.
    assert_near(json_vec(&shown["frames"]["b"]["y_axis"]), way);
    assert_near(json_vec(&shown["frames"]["a"]["y_axis"]), way);
    assert_eq!(
        shown["slide_direction"]["geometry"]["edge"],
        json!(rig.edge),
        "{shown}"
    );
    assert_eq!(shown["slide_direction"]["occurrence"], json!("Rack:1"));
    assert_eq!(shown["slide_reverse"], json!(false));

    // Driven to 12 mm: along the edge; past the limits: refused.
    rig.drive(joint, 12.0).unwrap();
    rig.assert_rack_moved(way, 12.0);
    let past = rig.drive(joint, 25.0).unwrap_err();
    assert!(past.contains("outside its limits"), "{past}");
    rig.assert_rack_moved(way, 12.0);
    // Its position given back: at rest again.
    command(
        &mut rig.doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"ty": null}}),
    );
    rig.assert_rack_moved(way, 3.0);
}

#[test]
fn the_line_survives_the_design_file_and_drives_after_reopening() {
    let mut rig = rig();
    let joint = uid(&rig.slider(json!({"slide_direction": rig.edge_line()})));
    rig.drive(joint, 12.0).unwrap();
    let text = rig.doc.to_json();
    assert!(text.contains("\"slide_direction\""), "{text}");
    let mut copy = reopened(&rig.doc);
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.rack), rig.doc.placement(rig.rack));
    assert_eq!(
        query(&copy, json!({"query": "joints"})),
        query(&rig.doc, json!({"query": "joints"}))
    );
    // Limits, rest and drive as before.
    let shown = joint_json(&copy, joint);
    assert_eq!(
        shown["limits"]["ty"],
        json!({"min": -5.0, "max": 20.0, "rest": 3.0}),
        "{shown}"
    );
    command(
        &mut copy,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"ty": 7}}),
    );
    let way = rig.edge_direction();
    assert_near(
        copy.placement(rig.rack).unwrap().apply_point([0.0; 3]),
        along(rig.tilt.translation, way, 7.0),
    );
    command(
        &mut copy,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": {"ty": null}}),
    );
    assert_near(
        copy.placement(rig.rack).unwrap().apply_point([0.0; 3]),
        along(rig.tilt.translation, way, 3.0),
    );
}

#[test]
fn an_edit_keeps_the_line_and_reverse_slides_the_other_way() {
    let mut rig = rig();
    let joint = uid(&rig.slider(json!({"slide_direction": rig.edge_line()})));
    rig.drive(joint, 12.0).unwrap();
    // The panel's edit: the definition as the `feature` query gives it,
    // with Reverse on.
    let feature = query(
        &rig.doc,
        json!({"query": "feature", "uid": joint.to_string()}),
    );
    let mut def = feature["def"].clone();
    assert_eq!(
        def["slide_direction"]["geometry"]["edge"],
        json!(rig.edge),
        "{def}"
    );
    def["slide_reverse"] = json!(true);
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let way = rig.edge_direction();
    let back = way.map(|v| -v);
    rig.assert_rack_moved(back, 12.0);
    assert_near(
        json_vec(&rig.joint_json(joint)["frames"]["b"]["y_axis"]),
        back,
    );
    assert_eq!(rig.joint_json(joint)["slide_reverse"], json!(true));

    // The line taken away: the slide is along the frame's Y again.
    let mut def = query(
        &rig.doc,
        json!({"query": "feature", "uid": joint.to_string()}),
    )["def"]
        .clone();
    let map = def.as_object_mut().unwrap();
    map.remove("slide_direction");
    map.remove("slide_reverse");
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    rig.assert_rack_moved([0.0, 1.0, 0.0], 12.0);
}

#[test]
fn a_construction_axis_of_the_rack_gives_the_line_too() {
    let mut rig = rig();
    let added = rig.slider(json!({
        "slide_direction": {"occurrence": "Rack:1", "geometry": rig.axis.to_string()}}));
    let joint = uid(&added);
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    rig.assert_rack_moved(rig.edge_direction(), 3.0);
    rig.drive(joint, -4.0).unwrap();
    rig.assert_rack_moved(rig.edge_direction(), -4.0);
}

#[test]
fn a_slider_without_a_line_slides_along_its_frame_as_before() {
    let mut rig = rig();
    let joint = uid(&rig.slider(json!({})));
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    // B's coordinates: the frame's (the design's) Y.
    rig.assert_rack_moved([0.0, 1.0, 0.0], 3.0);
    rig.drive(joint, 10.0).unwrap();
    rig.assert_rack_moved([0.0, 1.0, 0.0], 10.0);
    let shown = rig.joint_json(joint);
    assert_eq!(shown.get("slide_direction"), None, "{shown}");
    assert!(!rig.doc.to_json().contains("slide_direction"));
}

#[test]
fn only_sliders_take_a_line_and_reverse_needs_one() {
    let mut rig = rig();
    let line = rig.edge_line();
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "add_as_built_joint", "kind": "revolute", "a": "Rack:1", "b": "Frame:1",
               "slide_direction": line}),
    );
    assert!(
        error.contains("slide_direction is for slider joints"),
        "{error}"
    );
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "add_as_built_joint", "kind": "slider", "a": "Rack:1", "b": "Frame:1",
               "slide_reverse": true}),
    );
    assert!(
        error.contains("slide_reverse needs a slide_direction"),
        "{error}"
    );
    // A face is no line.
    let face = rig.doc.body_shape(rig.rack_body).unwrap().faces[0].to_string();
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "add_as_built_joint", "kind": "slider", "a": "Rack:1", "b": "Frame:1",
               "slide_direction": {"occurrence": "Rack:1",
                                   "geometry": {"body": rig.rack_body, "face": face}}}),
    );
    assert!(error.contains("slide_direction"), "{error}");
    // Nothing was added; the rack is where it was.
    assert_near(rig.rack_origin(), rig.tilt.translation);
}

#[test]
fn a_line_that_is_gone_fails_the_joint_in_words() {
    let mut rig = rig();
    let joint = uid(&rig.slider(json!({"slide_direction": rig.edge_line()})));
    // As Replace Component marks a line it found no match for
    // (mitcad#3388): on a face no face is.
    let gone = FaceName::new(rig.rack_body.feature, REPLACED_ROLE, None).to_string();
    let mut def = query(
        &rig.doc,
        json!({"query": "feature", "uid": joint.to_string()}),
    )["def"]
        .clone();
    def["slide_direction"]["geometry"] = json!({"body": rig.rack_body, "face": gone});
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    let shown = rig.joint_json(joint);
    let error = shown["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("the line the slider slides along is gone"),
        "{shown}"
    );
    assert!(error.contains("pick a new direction"), "{shown}");
    // The design keeps the line, so an edit can give a new one.
    assert!(rig.doc.to_json().contains(REPLACED_ROLE));
}

/// A circular edge of the rack's body (mitcad#3914): its circle about the
/// rack's own Z axis.
fn circle_edge(rig: &Rig) -> String {
    let (a, b) = &rig.doc.body_shape(rig.rack_body).unwrap().edges[1];
    let edge = format!("E{{{a}|{b}}}")
        .parse::<EdgeName>()
        .unwrap()
        .to_string();
    assert_ne!(edge, rig.edge);
    let start = [18.0, 5.0, 5.0];
    rig.doc.kernel().edge_curves.borrow_mut().insert(
        edge.clone(),
        CurveGeometry::Circle {
            center: [15.0, 5.0, 5.0],
            normal: [0.0, 0.0, 1.0],
            radius: 3.0,
            start,
            end: start,
        },
    );
    edge
}

#[test]
fn a_circular_edge_is_refused_as_the_line_in_words() {
    // mitcad#3914: the line was resolved as an axis, so a circular edge
    // given through the API slid the rack along the circle's axis.
    let mut rig = rig();
    let circle = circle_edge(&rig);
    let added = rig.slider(json!({"slide_direction": {"occurrence": "Rack:1",
        "geometry": {"body": rig.rack_body, "edge": circle}}}));
    let joint = uid(&added);
    assert_ne!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let shown = rig.joint_json(joint);
    let error = shown["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("the slider's direction is a curved edge"),
        "{shown}"
    );
    assert!(
        error.contains("a straight edge, a sketch line or an axis"),
        "{shown}"
    );
    // In words: no edge names or coordinates.
    assert!(!error.contains(&circle), "{shown}");
    // Not slid along the circle's axis (the rack's own Z): where it was.
    assert_near(rig.rack_origin(), rig.tilt.translation);

    // Its straight edge given instead: the joint holds and slides along it.
    let mut def = query(
        &rig.doc,
        json!({"query": "feature", "uid": joint.to_string()}),
    )["def"]
        .clone();
    // The stored def names the occurrence by its id: only the geometry
    // changes.
    def["slide_direction"]["geometry"] = rig.edge_line()["geometry"].clone();
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    rig.assert_rack_moved(rig.edge_direction(), 3.0);
}

#[test]
fn a_circular_edge_turned_from_a_straight_one_fails_the_joint() {
    // The line picked straight and the edge later made circular (its
    // component changed): the joint fails in words instead of sliding
    // along the circle's axis (mitcad#3914).
    let mut rig = rig();
    let joint = uid(&rig.slider(json!({"slide_direction": rig.edge_line()})));
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let start = [3.0, 0.0, 0.0];
    rig.doc.kernel().edge_curves.borrow_mut().insert(
        rig.edge.clone(),
        CurveGeometry::Circle {
            center: [0.0; 3],
            normal: [0.0, 0.0, 1.0],
            radius: 3.0,
            start,
            end: start,
        },
    );
    // The design opened again with the edge circular (computed afresh).
    let copy = reopened(&rig.doc);
    assert_ne!(copy.status(joint), Some(&FeatureStatus::Ok));
    let shown = joint_json(&copy, joint);
    let error = shown["error"].as_str().unwrap_or_default();
    assert!(
        error.contains("the slider's direction is a curved edge"),
        "{shown}"
    );
}
