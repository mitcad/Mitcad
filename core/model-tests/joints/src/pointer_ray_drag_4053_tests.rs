// SPDX-License-Identifier: MIT
//! Drags toward the pointer's ray (mitcad#4053), with the mock kernel:
//! `joint_drag` and `drag_occurrence` with a `ray` instead of a `target`
//! put the grabbed point where the joints let it lie nearest the ray, so
//! that it stays under the pointer where they let it.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin. The
//! plate (Plate:1) is grounded at the origin, its top at z = 5; the box
//! (Box:1) moves on it with a planar joint (Joint1), the pin (Pin:1)
//! slides along x on it (Joint2: x from `tx` to `tx + 10`), the knob
//! (Knob:1) turns about z through (5, 5) on it (Joint3); the wall (Wall:1,
//! grounded) stands on the plate from x = 20 to 30. Each starts on the
//! plate's top over x and y from 0 to 10.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let text = query.to_string();
    match doc.query(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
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
    boxed: OccurrenceUid,
    pin: OccurrenceUid,
    knob: OccurrenceUid,
    pin_joint: FeatureUid,
    knob_joint: FeatureUid,
}

/// The rig, the pin's slide limited to `limit` mm either way when given.
fn rig(limit: Option<f64>) -> Rig {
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
    let (boxed, box_body) = part(&mut doc, "Box", [100.0, 0.0, 0.0]);
    let (pin, pin_body) = part(&mut doc, "Pin", [0.0, 100.0, 0.0]);
    let (knob, knob_body) = part(&mut doc, "Knob", [0.0, 200.0, 0.0]);
    let (wall, _) = part(&mut doc, "Wall", [20.0, 0.0, 5.0]);
    doc.set_occurrence_grounded(plate, true).unwrap();
    doc.set_occurrence_grounded(wall, true).unwrap();
    let top = json!({"occurrence": "Plate:1",
                     "geometry": {"body": plate_body, "face": face(&doc, plate_body, "end")}});
    let bottom = |doc: &Document<MockKernel>, o: &str, body: BodyUid| json!({"occurrence": o, "geometry": {"body": body, "face": face(doc, body, "start")}});
    let box_bottom = bottom(&doc, "Box:1", box_body);
    let pin_bottom = bottom(&doc, "Pin:1", pin_body);
    let knob_bottom = bottom(&doc, "Knob:1", knob_body);
    let uid = |v: &Value| v["uid"].as_str().unwrap().parse().unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "planar", "flip": true,
               "a": box_bottom, "b": top}),
    );
    let mut slider = json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
                            "a": pin_bottom, "b": top, "position": {"tx": 0}});
    if let Some(limit) = limit {
        slider["limits"] = json!({"tx": {"min": format!("{} mm", -limit),
                                         "max": format!("{limit} mm")}});
    }
    let pin_joint = uid(&command(&mut doc, slider));
    let knob_joint = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "flip": true,
               "a": knob_bottom, "b": top, "position": {"rz": 0}}),
    ));
    Rig {
        doc,
        boxed,
        pin,
        knob,
        pin_joint,
        knob_joint,
    }
}

impl Rig {
    fn run(&mut self, cmd: Value) -> Value {
        command(&mut self.doc, cmd)
    }

    /// Where a point of an occurrence's block (its own coordinates) is.
    fn at(&self, occurrence: OccurrenceUid, local: [f64; 3]) -> [f64; 3] {
        self.doc.placement(occurrence).unwrap().apply_point(local)
    }
}

/// The middle of a block's top, in its own coordinates.
const TOP: [f64; 3] = [5.0, 5.0, 5.0];

fn point(value: &Value) -> [f64; 3] {
    std::array::from_fn(|i| value[i].as_f64().unwrap())
}

fn add(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] + b[i])
}

fn sub(a: [f64; 3], b: [f64; 3]) -> [f64; 3] {
    std::array::from_fn(|i| a[i] - b[i])
}

fn scaled(a: [f64; 3], k: f64) -> [f64; 3] {
    a.map(|v| v * k)
}

fn dot(a: [f64; 3], b: [f64; 3]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn distance(a: [f64; 3], b: [f64; 3]) -> f64 {
    dot(sub(a, b), sub(a, b)).sqrt()
}

/// How far `p` is from the line through `origin` along the unit vector
/// `direction`.
fn off_ray(p: [f64; 3], origin: [f64; 3], direction: [f64; 3]) -> f64 {
    let w = sub(p, origin);
    distance(w, scaled(direction, dot(w, direction)))
}

/// The ray of a pointer above the plate looking down at 60 degrees to its
/// top (from the side of x and y, 30 degrees round from x), through
/// `through`.
fn tilted_ray(through: [f64; 3]) -> ([f64; 3], [f64; 3]) {
    let (sin30, cos30) = 30f64.to_radians().sin_cos();
    let (sin60, cos60) = 60f64.to_radians().sin_cos();
    let direction = [cos60 * cos30, cos60 * sin30, -sin60];
    (sub(through, scaled(direction, 80.0)), direction)
}

/// Where the line through `g` along x comes nearest the ray: how far along
/// x from `g`.
fn nearest_along_x(g: [f64; 3], origin: [f64; 3], direction: [f64; 3]) -> f64 {
    let w0 = sub(g, origin);
    let b = direction[0];
    (b * dot(direction, w0) - w0[0]) / (1.0 - b * b)
}

#[test]
fn a_planar_joint_seen_at_60_degrees_keeps_the_grabbed_point_on_the_ray() {
    let mut rig = rig(None);
    let grab = rig.at(rig.boxed, TOP);
    assert!(
        (grab[2] - 10.0).abs() < 1e-9,
        "on the plate's top: {grab:?}"
    );
    // The ray crosses the plane the grabbed point moves in (parallel to
    // the plate's top, through the point) 30 along x and 20 along y.
    let crossing = add(grab, [30.0, 20.0, 0.0]);
    let (origin, direction) = tilted_ray(crossing);
    let ray = json!({"origin": origin, "direction": direction});
    let preview = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Box:1", "point": grab, "ray": ray}),
    );
    assert!(preview.get("contact").is_none(), "{preview}");
    let reached = point(&preview["reached"]);
    assert!(distance(reached, crossing) < 1e-6, "{preview}");
    assert!(off_ray(reached, origin, direction) < 1e-6, "{preview}");
    // The box's placement in the answer puts the grabbed point there too.
    let moved = &preview["placements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "Box:1")
        .unwrap()["transform"];
    let shown: [f64; 3] = std::array::from_fn(|r| {
        (0..3)
            .map(|c| moved[r][c].as_f64().unwrap() * TOP[c])
            .sum::<f64>()
            + moved[r][3].as_f64().unwrap()
    });
    assert!(distance(shown, crossing) < 1e-6, "{shown:?} {preview}");

    // The release keeps it there, as one undo step.
    rig.run(
        json!({"cmd": "drag_occurrence", "occurrence": "Box:1", "point": grab,
                   "from": reached, "ray": ray}),
    );
    let kept = rig.at(rig.boxed, TOP);
    assert!(distance(kept, crossing) < 1e-6, "{kept:?}");
    assert!(off_ray(kept, origin, direction) < 1e-6, "{kept:?}");
    assert_eq!(rig.doc.undo_label(), Some("Drag Box:1"));
    rig.doc.undo();
    assert!(distance(rig.at(rig.boxed, TOP), grab) < 1e-9);
}

#[test]
fn a_ray_along_the_plane_moves_the_point_across_it_only() {
    let rig = rig(None);
    let grab = rig.at(rig.boxed, TOP);
    // Level with the plate's top, 5 above the grabbed point, along x: no
    // point of the plane comes nearer than 5; the point goes across the
    // ray (to y = 25) and stays where it was along it.
    let origin = add(grab, [-50.0, 20.0, 5.0]);
    let preview = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Box:1", "point": grab,
               "ray": {"origin": origin, "direction": [1, 0, 0]}}),
    );
    let reached = point(&preview["reached"]);
    assert!(
        distance(reached, add(grab, [0.0, 20.0, 0.0])) < 1e-6,
        "{preview}"
    );
}

#[test]
fn a_slider_goes_to_the_point_of_its_line_nearest_the_ray() {
    let mut rig = rig(None);
    let grab = rig.at(rig.pin, TOP);
    let direction = [2.0 / 3.0, 1.0 / 3.0, -2.0 / 3.0];
    let origin = add(grab, [15.0, -7.0, 12.0]);
    let along = nearest_along_x(grab, origin, direction);
    let nearest = add(grab, [along, 0.0, 0.0]);
    let ray = json!({"origin": origin, "direction": direction});
    let preview = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Pin:1", "point": grab, "ray": ray}),
    );
    let reached = point(&preview["reached"]);
    assert!(distance(reached, nearest) < 1e-6, "{nearest:?} {preview}");
    // The ray does not meet the slide's line (they pass 2 / sqrt(5) mm
    // apart): the point stays off it by that much.
    let apart = 2.0 / 5f64.sqrt();
    assert!(
        (off_ray(reached, origin, direction) - apart).abs() < 1e-6,
        "{preview}"
    );
    let tx = preview["values"][rig.pin_joint.to_string()]["tx"]
        .as_f64()
        .unwrap();
    assert!((tx.abs() - along.abs()).abs() < 1e-6, "{tx} {along}");

    rig.run(
        json!({"cmd": "drag_occurrence", "occurrence": "Pin:1", "point": grab,
                   "ray": ray}),
    );
    assert!(distance(rig.at(rig.pin, TOP), nearest) < 1e-6);
    assert!((rig.doc.joint_value(rig.pin_joint, Motion::Tx).abs() - along.abs()).abs() < 1e-6);
}

#[test]
fn a_turn_goes_to_the_angle_whose_point_lies_nearest_the_ray() {
    let rig = rig(None);
    // The knob's side at x = 10, half way up it, turning about (5, 5); a
    // ray straight down 8 from the axis at 0.5 rad.
    let grab = rig.at(rig.knob, [10.0, 5.0, 2.5]);
    assert!(distance(grab, [10.0, 5.0, 7.5]) < 1e-9, "{grab:?}");
    let (sin, cos) = 0.5f64.sin_cos();
    let origin = [5.0 + 8.0 * cos, 5.0 + 8.0 * sin, 50.0];
    let preview = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Knob:1", "point": grab,
               "ray": {"origin": origin, "direction": [0, 0, -1]}}),
    );
    let reached = point(&preview["reached"]);
    let expected = [5.0 + 5.0 * cos, 5.0 + 5.0 * sin, 7.5];
    assert!(distance(reached, expected) < 1e-6, "{preview}");
    let rz = preview["values"][rig.knob_joint.to_string()]["rz"]
        .as_f64()
        .unwrap();
    assert!((rz.abs() - 0.5).abs() < 1e-6, "{preview}");
}

#[test]
fn a_contact_still_stops_a_drag_toward_the_ray() {
    let mut rig = rig(None);
    rig.run(json!({"cmd": "add_contact_set", "occurrences": ["Pin:1", "Wall:1"]}));
    let grab = rig.at(rig.pin, TOP);
    // Toward a ray whose nearest point of the slide is 25 along: the pin
    // stops where it touches the wall (10 along), and says so.
    let (origin, direction) = tilted_ray(add(grab, [25.0, 0.0, 0.0]));
    let along = nearest_along_x(grab, origin, direction);
    assert!((along - 25.0).abs() < 1e-9, "{along}");
    let ray = json!({"origin": origin, "direction": direction});
    let preview = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Pin:1", "point": grab, "ray": ray}),
    );
    assert_eq!(preview["contact"]["set"], "Contact1", "{preview}");
    let reached = point(&preview["reached"]);
    assert!((reached[0] - grab[0] - 10.0).abs() < 0.05, "{preview}");

    // Released so, from where the preview ended: the pin stays at the wall.
    let released = rig.run(json!({"cmd": "drag_occurrence", "occurrence": "Pin:1",
                                  "point": grab, "from": reached, "ray": ray}));
    assert_eq!(released["contact"]["set"], "Contact1", "{released}");
    let x = rig.doc.placement(rig.pin).unwrap().translation[0];
    assert!((x - 10.0).abs() < 0.05, "{x}");
}

#[test]
fn a_limit_still_stops_a_drag_toward_the_ray() {
    let mut rig = rig(Some(6.0));
    let grab = rig.at(rig.pin, TOP);
    let (origin, direction) = tilted_ray(add(grab, [25.0, 0.0, 0.0]));
    let ray = json!({"origin": origin, "direction": direction});
    let preview = query(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Pin:1", "point": grab, "ray": ray}),
    );
    let reached = point(&preview["reached"]);
    assert!(
        distance(reached, add(grab, [6.0, 0.0, 0.0])) < 1e-6,
        "{preview}"
    );
    rig.run(
        json!({"cmd": "drag_occurrence", "occurrence": "Pin:1", "point": grab,
                   "ray": ray}),
    );
    assert!((rig.doc.joint_value(rig.pin_joint, Motion::Tx).abs() - 6.0).abs() < 1e-6);
}

#[test]
fn a_ray_without_a_direction_or_with_a_target_is_refused() {
    let mut rig = rig(None);
    let refused = |doc: &Document<MockKernel>, q: Value| doc.query(&q.to_string()).unwrap_err();
    let error = refused(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Box:1",
               "ray": {"origin": [0, 0, 50], "direction": [0, 0, 0]}}),
    );
    assert!(
        error
            .to_string()
            .contains("the ray must be finite and have a direction"),
        "{error}"
    );
    let error = refused(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Box:1", "target": [1, 2, 3],
               "ray": {"origin": [0, 0, 50], "direction": [0, 0, -1]}}),
    );
    assert!(error.to_string().contains("not both"), "{error}");
    let error = refused(
        &rig.doc,
        json!({"query": "joint_drag", "occurrence": "Box:1"}),
    );
    assert!(error.to_string().contains("give target or ray"), "{error}");
    // The release refuses as the preview does, and nothing changes.
    let before = rig.doc.placement(rig.boxed).unwrap();
    let command = json!({"cmd": "drag_occurrence", "occurrence": "Box:1",
                         "ray": {"origin": [0, 0, 50], "direction": [0, 0, 0]}});
    assert!(rig.doc.command(&command.to_string()).is_err());
    assert_eq!(rig.doc.placement(rig.boxed).unwrap(), before);
    // The model's own call says the same.
    let error = rig
        .doc
        .joint_drag_toward(
            &[rig.boxed],
            None,
            None,
            mitcad_model::joints::DragTarget::Ray {
                origin: [0.0, 0.0, 50.0],
                direction: [0.0, f64::NAN, -1.0],
            },
        )
        .unwrap_err();
    assert!(matches!(error, ModelError::Invalid(_)), "{error}");
    // A target point still drags as before.
    let dragged = rig
        .doc
        .joint_drag_from(&[rig.boxed], None, None, [3.0, 4.0, 0.0])
        .unwrap();
    assert!(dragged.reached.is_some());
    rig.run(json!({"cmd": "drag_occurrence", "occurrence": "Box:1", "target": [3, 4, 0]}));
    assert_eq!(rig.doc.undo_label(), Some("Drag Box:1"));
    // The box's origin over the target, on the plate's top.
    let at = rig.at(rig.boxed, [0.0; 3]);
    assert!(distance(at, [3.0, 4.0, 5.0]) < 1e-6, "{at:?}");
}
