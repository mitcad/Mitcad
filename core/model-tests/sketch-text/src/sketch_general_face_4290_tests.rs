// SPDX-License-Identifier: MIT
//! Sketches on general cones and cylinders (mitcad#4290) through the JSON
//! api with the mock kernel: faces whose straight lines meet in one point
//! (a loft from an arc to a point) or run side by side (an extruded open
//! curve), which the mock's `face_rulings` describes. The sketch is the
//! face's development: its lines' lengths on the face are their lengths in
//! the sketch; Extrude and Emboss raise its profiles on the face
//! (`face_emboss`), Split Face cuts the face with bands along its curves
//! (`ruled_bands`); faces that do not unroll flat are refused in words.
//! The kernel's own faces are the geometry tests'
//! (`geometry/tests/test_face_rulings.cpp`).

use serde_json::{Value, json};

use mitcad_model::kernel::{Curve3, FaceRulingKind, FaceRulings};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

fn status_ok(doc: &Document<MockKernel>, feature: &str) {
    let uid = feature.parse().unwrap();
    match doc.status(uid) {
        Some(FeatureStatus::Ok) => {}
        other => panic!("{feature}: {other:?}"),
    }
}

fn failure(doc: &Document<MockKernel>, feature: &str) -> String {
    match doc.status(feature.parse().unwrap()) {
        Some(FeatureStatus::Failed(message)) => message.agent_text().to_owned(),
        other => panic!("{feature} did not fail: {other:?}"),
    }
}

/// The kernel's specs that start with `prefix`.
fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

fn near(a: &Value, b: [f64; 3], tolerance: f64) -> bool {
    (0..3).all(|i| (a[i].as_f64().unwrap() - b[i]).abs() < tolerance)
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    [v[0] / length, v[1] / length, v[2] / length]
}

/// The face the tests sketch on: a side of the block that Sketch1 (F1, a
/// 60 x 40 rectangle) extruded 20 makes (F2.b0), which the mock describes
/// as made of straight lines as `rulings` says.
const FACE: &str = "F2:side(c1[c4,c2])";

fn block(rulings: FaceRulings) -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0],
               "width": 60, "height": 40}),
    );
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
               "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}}),
    );
    status_ok(&d, "F2");
    d.kernel()
        .face_rulings
        .borrow_mut()
        .insert(FACE.to_owned(), rulings);
    d
}

/// The apex of the general cone: off the axis of its circle, so the face is
/// no cone of revolution.
const APEX: [f64; 3] = [10.0, 0.0, 40.0];

/// A loft from a half circle of radius 20 about the origin in the XY plane,
/// through (0, 20, 0), to the point `APEX`: its lines all meet there.
fn general_cone() -> FaceRulings {
    // The face's normal at (0, 20, 0): across the circle's tangent (-1, 0,
    // 0) and the line to the apex, out of the material (+Y).
    FaceRulings {
        kind: FaceRulingKind::Cone { apex: APEX },
        across: Curve3::Conic {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 20.0,
            minor: 20.0,
            start: 0.0,
            end: std::f64::consts::PI,
            closed: false,
        },
        point: [0.0, 20.0, 0.0],
        normal: unit([0.0, 2.0, 1.0]),
    }
}

/// An open half ellipse (30 by 10 about the origin in the XY plane, through
/// (0, 10, 0)) extruded along +Z: its lines run side by side.
fn general_cylinder() -> FaceRulings {
    FaceRulings {
        kind: FaceRulingKind::Cylinder {
            direction: [0.0, 0.0, 1.0],
        },
        across: Curve3::Conic {
            center: [0.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 30.0,
            minor: 10.0,
            start: 0.0,
            end: std::f64::consts::PI,
            closed: false,
        },
        point: [0.0, 10.0, 0.0],
        normal: [0.0, 1.0, 0.0],
    }
}

/// A sketch (F3) on the face, its developed coordinates the face's.
fn sketch_on_face(d: &mut Document<MockKernel>) {
    let created = command(
        d,
        json!({"cmd": "sketch.create",
               "plane": {"face": FACE, "body": "F2.b0", "developed": {}}}),
    );
    assert_eq!(created["uid"], "F3");
    status_ok(d, "F3");
}

/// The curve ids of a `sketch.add_*` answer.
fn curves_of(added: &Value) -> Vec<String> {
    added["curves"]
        .as_array()
        .or_else(|| added["entities"].as_array())
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .filter(|e| e.starts_with('c'))
        .map(str::to_owned)
        .collect()
}

/// The length on the face of the sketch's curve `id`.
fn length_on_face(d: &Document<MockKernel>, id: &str) -> f64 {
    let answer = query(
        d,
        json!({"query": "sketch_surface", "sketch": "F3", "curves": true}),
    );
    answer["curves"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["id"] == id)
        .unwrap_or_else(|| panic!("no curve {id}: {answer}"))["length"]
        .as_f64()
        .unwrap()
}

#[test]
fn a_sketch_on_a_general_cone_keeps_lengths_and_takes_extrude_and_split_face() {
    let mut d = block(general_cone());
    sketch_on_face(&mut d);
    let s = query(&d, json!({"query": "sketch", "uid": "F3"}));
    let surface = &s["surface"];
    assert_eq!(surface["kind"], "general_cone", "{s}");
    assert_eq!(surface["lattice"]["count"], 49, "{s}");
    assert_eq!(
        surface["lattice"]["points"].as_array().unwrap().len(),
        49 * 49
    );
    // The origin on the face's middle line, the frame its tangent plane.
    assert!(near(&s["frame"]["origin"], [0.0, 20.0, 0.0], 1e-6), "{s}");
    assert!(
        near(&s["frame"]["normal"], unit([0.0, 2.0, 1.0]), 1e-6),
        "{s}"
    );

    // Along -y the sketch runs down the line to the apex: 10 mm along it.
    let toward = unit([APEX[0], APEX[1] - 20.0, APEX[2]]);
    let answer = query(
        &d,
        json!({"query": "sketch_surface", "sketch": "F3", "points": [[0, -10]]}),
    );
    let expected = [10.0 * toward[0], 20.0 + 10.0 * toward[1], 10.0 * toward[2]];
    assert!(near(&answer["points"][0]["at"], expected, 1e-6), "{answer}");

    // A slanted line and a rectangle: their lengths on the face are their
    // lengths in the sketch.
    let line = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [-5, -5], "end": [5, -20]}),
    );
    let line = curves_of(&line).remove(0);
    let rectangle = command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-4, -30],
               "width": 8, "height": 6}),
    );
    let region = rectangle["region"].as_str().unwrap().to_owned();
    status_ok(&d, "F3");
    let slanted = (10.0f64 * 10.0 + 15.0 * 15.0).sqrt();
    let got = length_on_face(&d, &line);
    assert!((got - slanted).abs() < 1e-6 * slanted, "{got} {slanted}");
    let mut sides: Vec<f64> = curves_of(&rectangle)
        .iter()
        .map(|c| length_on_face(&d, c))
        .collect();
    sides.sort_by(f64::total_cmp);
    for (got, want) in sides.iter().zip([6.0, 6.0, 8.0, 8.0]) {
        assert!((got - want).abs() < 1e-6, "{sides:?}");
    }

    // Extrude (F4) raises the rectangle 1.5 out of the face.
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F3", "region": region}],
               "extent": {"type": "distance", "distance": 1.5}, "operation": "join"}}),
    );
    status_ok(&d, "F4");
    let raised = specs(&d, "face_emboss F4 ");
    assert_eq!(raised.len(), 1, "{raised:?}");
    assert!(
        raised[0].starts_with(&format!(
            "face_emboss F4 face {FACE} offset 1.5 regions {region}: "
        )),
        "{raised:?}"
    );
    let shape = d.body_shape("F2.b0".parse().unwrap()).unwrap();
    assert!(
        shape.history.contains("face_emboss(F4)"),
        "{}",
        shape.history
    );

    // Split Face (F5) cuts the face along the line with a band.
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "split_face", "body": "F2.b0",
               "faces": [FACE], "tool": {"sketch": "F3", "curves": [line]}}}),
    );
    status_ok(&d, "F5");
    assert_eq!(
        specs(&d, "ruled_bands "),
        vec![format!("ruled_bands F5 {line}")]
    );
}

#[test]
fn a_sketch_on_a_general_cylinder_unrolls_across_its_lines() {
    let mut d = block(general_cylinder());
    sketch_on_face(&mut d);
    let s = query(&d, json!({"query": "sketch", "uid": "F3"}));
    assert_eq!(s["surface"]["kind"], "general_cylinder", "{s}");
    assert!(near(&s["frame"]["origin"], [0.0, 10.0, 0.0], 1e-6), "{s}");
    assert!(near(&s["frame"]["normal"], [0.0, 1.0, 0.0], 1e-6), "{s}");
    // y runs up the lines (+Z, the counted direction).
    assert!(near(&s["frame"]["y_axis"], [0.0, 0.0, 1.0], 1e-6), "{s}");
    let answer = query(
        &d,
        json!({"query": "sketch_surface", "sketch": "F3", "points": [[0, 7]]}),
    );
    assert!(
        near(&answer["points"][0]["at"], [0.0, 10.0, 7.0], 1e-6),
        "{answer}"
    );
    assert!(near(&answer["points"][0]["normal"], [0.0, 1.0, 0.0], 1e-6));

    // A line across the lines follows the ellipse at its length, a slanted
    // one too.
    let across = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [-12, 4], "end": [12, 4]}),
    );
    let across = curves_of(&across).remove(0);
    let slanted = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [-6, 6], "end": [10, 18]}),
    );
    let slanted = curves_of(&slanted).remove(0);
    status_ok(&d, "F3");
    let got = length_on_face(&d, &across);
    assert!((got - 24.0).abs() < 1e-6, "{got}");
    let got = length_on_face(&d, &slanted);
    assert!((got - 20.0).abs() < 1e-6, "{got}");
    // The line across lies at the height 4 on the face, on the ellipse.
    let answer = query(
        &d,
        json!({"query": "sketch_surface", "sketch": "F3", "points": [[-12, 4], [12, 4]]}),
    );
    for at in answer["points"].as_array().unwrap() {
        let p = &at["at"];
        let (x, y, z) = (
            p[0].as_f64().unwrap(),
            p[1].as_f64().unwrap(),
            p[2].as_f64().unwrap(),
        );
        assert!((z - 4.0).abs() < 1e-6, "{answer}");
        assert!(
            ((x / 30.0).powi(2) + (y / 10.0).powi(2) - 1.0).abs() < 1e-6,
            "{answer}"
        );
    }

    // Emboss (F4) sinks a rectangle 0.5 into the face.
    let rectangle = command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-3, 8],
               "width": 6, "height": 4}),
    );
    let region = rectangle["region"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "emboss",
               "profiles": [{"sketch": "F3", "region": region}],
               "depth": 0.5, "mode": "sink"}}),
    );
    status_ok(&d, "F4");
    let sunk = specs(&d, "face_emboss F4 ");
    assert_eq!(sunk.len(), 1, "{sunk:?}");
    assert!(
        sunk[0].starts_with(&format!(
            "face_emboss F4 face {FACE} offset -0.5 regions {region}: "
        )),
        "{sunk:?}"
    );
}

#[test]
fn faces_that_do_not_unroll_flat_are_refused_in_words() {
    let at = [30.0, 0.0, 10.0];
    let described = |kind| FaceRulings {
        kind,
        across: Curve3::Point(at),
        point: at,
        normal: [0.0, -1.0, 0.0],
    };
    // A sphere's face bends two ways.
    let mut d = block(described(FaceRulingKind::Bent));
    let created = command(
        &mut d,
        json!({"cmd": "sketch.create",
               "plane": {"face": FACE, "body": "F2.b0", "developed": {}}}),
    );
    let error = failure(&d, created["uid"].as_str().unwrap());
    assert!(
        error.contains("bends in two directions, so it cannot be unrolled flat"),
        "{error}"
    );
    // Straight lines that twist along them.
    let mut d = block(described(FaceRulingKind::Twisted));
    let created = command(
        &mut d,
        json!({"cmd": "sketch.create",
               "plane": {"face": FACE, "body": "F2.b0", "developed": {}}}),
    );
    let error = failure(&d, created["uid"].as_str().unwrap());
    assert!(error.contains("twists along them"), "{error}");
    // A flat face is a plane's.
    let mut d = block(described(FaceRulingKind::Plane));
    let created = command(
        &mut d,
        json!({"cmd": "sketch.create",
               "plane": {"face": FACE, "body": "F2.b0", "developed": {}}}),
    );
    let error = failure(&d, created["uid"].as_str().unwrap());
    assert!(error.contains("sketch on it as on a plane"), "{error}");

    // On a general cone: no offset along an axis for Emboss, no taper.
    let mut d = block(general_cone());
    sketch_on_face(&mut d);
    let rectangle = command(
        &mut d,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [-4, -20],
               "width": 8, "height": 6}),
    );
    let region = rectangle["region"].as_str().unwrap().to_owned();
    let moved = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "emboss",
               "profiles": [{"sketch": "F3", "region": region}],
               "depth": 0.5, "along_axis": 2}}),
    );
    let error = failure(&d, moved["uid"].as_str().unwrap());
    assert!(error.contains("embossed where it lies"), "{error}");
    let tapered = command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "emboss",
               "profiles": [{"sketch": "F3", "region": region}],
               "depth": 0.5, "taper_angle": 0.1}}),
    );
    let error = failure(&d, tapered["uid"].as_str().unwrap());
    assert!(error.contains("a taper of profiles"), "{error}");
}
