// SPDX-License-Identifier: MIT
//! A joint's X Offset and Y Offset beside Offset (mitcad#4298, GitHub
//! mitcad/Mitcad#1154) with the mock kernel: a rail joined edge to edge
//! onto a base, slid along the joint's x and y so that it lies on the
//! base's top face with its front flush with the base's front face (and,
//! with Offset, its end flush with the base's end); the transform with all
//! three offsets and Angle; the values kept by the design file, an edit
//! and a change of the rail; a joint saved without them opens as before.

use serde_json::{Value, json};

use mitcad_model::datum::{CurveGeometry, Vec3};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::EdgeName;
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

fn assert_near(a: Vec3, b: Vec3) {
    assert!((0..3).all(|i| (a[i] - b[i]).abs() < 1e-9), "{a:?} != {b:?}");
}

fn uid(value: &Value) -> FeatureUid {
    value["uid"].as_str().unwrap().parse().unwrap()
}

/// A block of `width` × 10 × 5 at the origin of the active component,
/// with its extrude.
fn block(doc: &mut Document<MockKernel>, width: f64) -> (FeatureUid, BodyUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(width), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (feature, BodyUid::new(feature, 0))
}

/// An edge of `body`, straight from `start` to `end` (the mock kernel's
/// geometry for it).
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

/// A base (`Base:1`, grounded, at the origin) whose top front edge runs
/// from (0, 0, 5) to (100, 0, 5), and a rail (`Rail:1`, at x = 200), a
/// bar of 40 × 6 × 4 in its own coordinates, whose top back edge runs
/// from (0, 6, 4) to (40, 6, 4).
///
/// Both edges' joint frames have z along +X, x along +Y and y along +Z
/// (the default x axis of a z along X), at their middles: the base's at
/// (50, 0, 5), the rail's at (20, 6, 4). Without offsets the rail's top
/// back edge lies on the base's top front edge; X Offset 6 and Y Offset 4
/// put its bottom on the base's top face (z = 5) and its front in the
/// base's front face (y = 0), and Offset -30 its end in the base's end
/// face (x = 0).
struct Rig {
    doc: Document<MockKernel>,
    rail: OccurrenceUid,
    rail_extrude: FeatureUid,
    rail_body: BodyUid,
    rail_edge: String,
    base_body: BodyUid,
    base_edge: String,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    let (_, base_body) = block(&mut doc, 100.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base, true).unwrap();
    let (_, rail) = doc
        .create_component(
            Some("Rail"),
            Transform::translation([200.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let (rail_extrude, rail_body) = block(&mut doc, 40.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let base_edge = line_edge(&doc, base_body, [0.0, 0.0, 5.0], [100.0, 0.0, 5.0]);
    let rail_edge = line_edge(&doc, rail_body, [0.0, 6.0, 4.0], [40.0, 6.0, 4.0]);
    Rig {
        doc,
        rail,
        rail_extrude,
        rail_body,
        rail_edge,
        base_body,
        base_edge,
    }
}

impl Rig {
    /// `add_joint` of a rigid joint from the rail's edge onto the base's,
    /// with `values` (offsets, angle) added to the command.
    fn joint(&mut self, values: Value) -> Value {
        let mut cmd = json!({"cmd": "add_joint", "kind": "rigid",
            "a": {"occurrence": "Rail:1",
                  "geometry": {"body": self.rail_body, "edge": self.rail_edge}},
            "b": {"occurrence": "Base:1",
                  "geometry": {"body": self.base_body, "edge": self.base_edge}}});
        for (key, value) in values.as_object().unwrap() {
            cmd[key] = value.clone();
        }
        let added = command(&mut self.doc, cmd);
        assert_eq!(added["error"], Value::Null, "{added}");
        assert_eq!(self.doc.status(uid(&added)), Some(&FeatureStatus::Ok));
        added
    }

    fn placement(&self) -> Transform {
        self.doc.placement(self.rail).unwrap()
    }

    fn def(&self, joint: FeatureUid) -> Value {
        query(
            &self.doc,
            json!({"query": "feature", "uid": joint.to_string()}),
        )["def"]
            .clone()
    }

    /// The value of the parameter a definition's field names.
    fn value(&self, def: &Value, field: &str) -> f64 {
        let name = def[field]
            .as_str()
            .unwrap_or_else(|| panic!("{field}: {def}"));
        let parameters = query(&self.doc, json!({"query": "parameters"}));
        parameters
            .as_array()
            .unwrap()
            .iter()
            .find(|p| p["name"] == name)
            .and_then(|p| p["value"].as_f64())
            .unwrap_or_else(|| panic!("{name}: {parameters}"))
    }

    /// A copy of the design read from its file, with the mock kernel's
    /// edges (the test's geometry, not the file's).
    fn reopened(&self) -> Document<MockKernel> {
        let kernel = MockKernel::default();
        kernel
            .edge_curves
            .borrow_mut()
            .clone_from(&self.doc.kernel().edge_curves.borrow());
        let mut copy = Document::from_json(&self.doc.to_json(), kernel).unwrap();
        copy.recompute();
        copy
    }
}

/// The rail lies on the base's top face, its front in the base's front
/// face: its own bottom (z = 0) at z = 5, its own front (y = 0) at y = 0,
/// not turned.
fn assert_flush_on_top_and_front(placed: &Transform) {
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 1.0, 0.0]), [0.0, 1.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, 0.0, 1.0]);
    let corner = placed.apply_point([0.0; 3]);
    assert!((corner[1]).abs() < 1e-9, "front not flush: {corner:?}");
    assert!(
        (corner[2] - 5.0).abs() < 1e-9,
        "bottom not on top: {corner:?}"
    );
}

#[test]
fn x_offset_and_y_offset_put_the_rail_flush_on_two_faces() {
    let mut rig = rig();
    // Offset alone (the joint before mitcad#4298): the rail's top back
    // edge on the base's top front edge, its end flush with the base's.
    let joint = uid(&rig.joint(json!({"offset": -30})));
    let placed = rig.placement();
    assert_near(placed.apply_point([0.0; 3]), [0.0, -6.0, 1.0]);
    // Edit Joint slides it along the joint's x (+Y) and y (+Z) as well: on
    // the top face, the fronts flush, the ends still flush.
    let mut def = rig.def(joint);
    def["x_offset"] = json!(6);
    def["y_offset"] = json!("4 mm");
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let placed = rig.placement();
    assert_flush_on_top_and_front(&placed);
    assert_near(placed.apply_point([0.0; 3]), [0.0, 0.0, 5.0]);
    let def = rig.def(joint);
    assert_eq!(rig.value(&def, "x_offset"), 6.0);
    assert_eq!(rig.value(&def, "y_offset"), 4.0);
    assert_eq!(rig.value(&def, "offset"), -30.0);
    // The parameters are the joint's, by their fields.
    for field in ["x_offset", "y_offset"] {
        let uses = query(
            &rig.doc,
            json!({"query": "parameter_uses", "name": def[field]}),
        );
        assert_eq!(uses["uses"][0]["slot"], field, "{uses}");
    }
}

#[test]
fn the_offsets_follow_the_angle_in_the_joint_s_frame() {
    let mut rig = rig();
    let added = rig.joint(json!({"x_offset": 6, "y_offset": 4, "offset": -30,
                                 "angle": "90 deg"}));
    assert_eq!(added["parameters"].as_array().unwrap().len(), 4, "{added}");
    // frame_a = frame_b · Rz(90°) · T(6, 4, -30): the base's frame turned a
    // quarter about its z (+X) has x along +Z and y along -Y, so the
    // rail's edge middle goes to (50, 0, 5) + 6·Z - 4·Y - 30·X =
    // (20, -4, 11) with the rail's +Y along +Z and its +Z along -Y.
    let placed = rig.placement();
    assert_near(placed.apply_point([20.0, 6.0, 4.0]), [20.0, -4.0, 11.0]);
    assert_near(placed.apply_vector([1.0, 0.0, 0.0]), [1.0, 0.0, 0.0]);
    assert_near(placed.apply_vector([0.0, 1.0, 0.0]), [0.0, 0.0, 1.0]);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), [0.0, -1.0, 0.0]);
    assert_near(placed.apply_point([0.0; 3]), [0.0, 0.0, 5.0]);
    // The model's own composition says the same.
    let expected = mitcad_model::internal::joints::shifted_alignment(
        std::f64::consts::FRAC_PI_2,
        [6.0, 4.0, -30.0],
        false,
    );
    let frame_b = Transform::translation([50.0, 0.0, 5.0]).after(&Transform {
        linear: [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]],
        translation: [0.0; 3],
    });
    let frame_a = frame_b.after(&expected);
    assert_near(frame_a.translation, [20.0, -4.0, 11.0]);
}

#[test]
fn the_offsets_survive_the_file_an_edit_and_a_change_of_the_rail() {
    let mut rig = rig();
    let joint = uid(&rig.joint(json!({"x_offset": 6, "y_offset": 4})));
    let text = rig.doc.to_json();
    assert!(
        text.contains("\"x_offset\"") && text.contains("\"y_offset\""),
        "{text}"
    );

    // Saved and opened again: the same definition and placement.
    let copy = rig.reopened();
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.rail), rig.doc.placement(rig.rail));
    assert_flush_on_top_and_front(&copy.placement(rig.rail).unwrap());

    // Edit Joint: the definition as loaded with a new X Offset, as an
    // expression; Y Offset kept.
    let mut def = rig.def(joint);
    def["x_offset"] = json!("3 mm * 3");
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let def = rig.def(joint);
    assert_eq!(rig.value(&def, "x_offset"), 9.0);
    assert_eq!(rig.value(&def, "y_offset"), 4.0);
    // The rail's edge middle (20, 6, 4) at (50, 0, 5) + 9·Y + 4·Z.
    assert_near(
        rig.placement().apply_point([20.0, 6.0, 4.0]),
        [50.0, 9.0, 9.0],
    );

    // Back to 6 mm, then the rail made longer (its edge 60 long): the
    // offsets stay, so the rail still lies on the top face with the
    // fronts flush, its middle where the edge's was.
    let mut def = rig.def(joint);
    def["x_offset"] = json!(6);
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    rig.doc.kernel().edge_curves.borrow_mut().insert(
        rig.rail_edge.clone(),
        CurveGeometry::Line {
            start: [0.0, 6.0, 4.0],
            end: [60.0, 6.0, 4.0],
        },
    );
    let mut extrude = query(
        &rig.doc,
        json!({"query": "feature", "uid": rig.rail_extrude.to_string()}),
    )["def"]
        .clone();
    extrude["extent"]["distance"] = json!(6);
    command(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": rig.rail_extrude.to_string(), "def": extrude}),
    );
    assert_eq!(rig.doc.status(joint), Some(&FeatureStatus::Ok));
    let def = rig.def(joint);
    assert_eq!(rig.value(&def, "x_offset"), 6.0);
    assert_eq!(rig.value(&def, "y_offset"), 4.0);
    let placed = rig.placement();
    assert_flush_on_top_and_front(&placed);
    assert_near(placed.apply_point([30.0, 6.0, 4.0]), [50.0, 6.0, 9.0]);
}

#[test]
fn a_joint_saved_without_them_opens_with_both_zero() {
    let mut rig = rig();
    let joint = uid(&rig.joint(json!({"offset": -30, "angle": "90 deg"})));
    let before = rig.placement();
    let text = rig.doc.to_json();
    // A design of a version before them: the joint has neither field.
    assert!(
        !text.contains("x_offset") && !text.contains("y_offset"),
        "{text}"
    );
    let copy = rig.reopened();
    assert_eq!(copy.to_json(), text);
    assert_eq!(copy.placement(rig.rail).unwrap(), before);
    let def = query(&copy, json!({"query": "feature", "uid": joint.to_string()}))["def"].clone();
    assert!(
        def.get("x_offset").is_none() && def.get("y_offset").is_none(),
        "{def}"
    );
    // Placed as Offset and Angle alone place it: Rz(90°) · Tz(-30).
    assert_near(before.apply_point([20.0, 6.0, 4.0]), [20.0, 0.0, 5.0]);
}
