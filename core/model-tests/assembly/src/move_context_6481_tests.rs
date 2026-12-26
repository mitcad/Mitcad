// SPDX-License-Identifier: MIT
//! Where a move of bodies is seen (mitcad#6481): a `move`'s `context`, the
//! occurrence of its component the view shows it at when the component's
//! first one is hidden. A point picked in another component is taken
//! through it, with the mock kernel; the context follows its occurrence
//! into another component, does not keep it from being deleted, and Save
//! Component as Design freezes the picked geometry through it.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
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

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 x 10 box at the origin of the active component, its corner
/// (10, 0, 10) known to the mock kernel: the body and the vertex's name.
fn box_with_vertex(doc: &mut Document<MockKernel>) -> (BodyUid, String) {
    let uid = doc
        .add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                        "width": 10, "height": 10, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap()
        .uid;
    let vertex = format!("V{{{uid}:side0|{uid}:side1|{uid}:top}}")
        .parse::<mitcad_model::topo::VertexName>()
        .unwrap()
        .to_string();
    doc.kernel()
        .vertex_points
        .borrow_mut()
        .insert(vertex.clone(), [10.0, 0.0, 10.0]);
    (BodyUid::new(uid, 0), vertex)
}

/// Motor at the root's origin; Frame, active, placed 100 mm above it (the
/// first occurrence) and by `second`, each with a box.
struct Design {
    doc: Document<MockKernel>,
    motor: OccurrenceUid,
    motor_body: BodyUid,
    motor_vertex: String,
    frame: ComponentUid,
    second: OccurrenceUid,
    body: BodyUid,
    vertex: String,
}

fn design(second: Transform) -> Design {
    let mut doc = Document::new(MockKernel::default());
    let (_, motor) = doc
        .create_component(Some("Motor"), Transform::IDENTITY, true)
        .unwrap();
    let (motor_body, motor_vertex) = box_with_vertex(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (frame, first) = doc
        .create_component(Some("Frame"), shift(0.0, 0.0, 100.0), true)
        .unwrap();
    let (body, vertex) = box_with_vertex(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc.copy_occurrence(first, Some(second)).unwrap();
    doc.activate_component(frame).unwrap();
    Design {
        doc,
        motor,
        motor_body,
        motor_vertex,
        frame,
        second,
        body,
        vertex,
    }
}

/// Frame's box from its corner to Motor's, seen at `context`.
fn to_motor(d: &Design, context: Option<&str>) -> Value {
    let mut move_def = json!({"type": "move", "bodies": [d.body],
        "transform": {"type": "point_to_point",
            "from": {"body": d.body, "vertex": d.vertex},
            "to": {"body": d.motor_body, "vertex": d.motor_vertex},
            "to_occurrence": d.motor.to_string()}});
    if let Some(context) = context {
        move_def["context"] = json!(context);
    }
    move_def
}

fn add(doc: &mut Document<MockKernel>, move_def: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(move_def), None).unwrap().uid;
    assert_built(doc, uid);
    uid
}

fn assert_built(doc: &Document<MockKernel>, uid: FeatureUid) {
    let status = doc.status(uid).unwrap();
    assert!(matches!(status, FeatureStatus::Ok), "{status:?}");
}

/// The body's box starts at `min` in its component.
fn assert_starts(doc: &Document<MockKernel>, body: BodyUid, min: [f64; 3]) {
    let low = doc.body_shape(body).unwrap().bounds.unwrap().min;
    assert!(
        (0..3).all(|i| (low[i] - min[i]).abs() < 1e-9),
        "{low:?}, expected {min:?}"
    );
}

fn context_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["def"]["context"].clone()
}

#[test]
fn a_point_of_another_component_is_taken_through_the_occurrence_the_move_is_seen_at() {
    // Without a context, as every stored move: through the first
    // occurrence, 100 mm above Motor; nothing is written about it.
    let mut d = design(shift(0.0, 60.0, 0.0));
    let move_def = to_motor(&d, None);
    let uid = add(&mut d.doc, move_def);
    assert_starts(&d.doc, d.body, [0.0, 0.0, -100.0]);
    assert_eq!(context_of(&d.doc, uid), Value::Null);

    // Seen at the second, 60 mm beside Motor: the corner lands on Motor's
    // there.
    let mut d = design(shift(0.0, 60.0, 0.0));
    let second = d.second.to_string();
    let move_def = to_motor(&d, Some(&second));
    let uid = add(&mut d.doc, move_def);
    assert_starts(&d.doc, d.body, [0.0, -60.0, 0.0]);
    assert_eq!(context_of(&d.doc, uid), json!(second));

    // An occurrence of another component is not used.
    let mut d = design(shift(0.0, 60.0, 0.0));
    let motor = d.motor.to_string();
    let move_def = to_motor(&d, Some(&motor));
    add(&mut d.doc, move_def);
    assert_starts(&d.doc, d.body, [0.0, 0.0, -100.0]);
}

#[test]
fn the_context_follows_its_occurrence_and_does_not_keep_it() {
    let mut d = design(shift(0.0, 60.0, 0.0));
    let second = d.second.to_string();
    // A move that names no other component refers to no occurrence.
    let uid = add(
        &mut d.doc,
        json!({"type": "move", "bodies": [d.body], "context": second,
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 5}}),
    );
    d.doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, cell) = d
        .doc
        .create_component(Some("Cell"), shift(7.0, 0.0, 0.0), true)
        .unwrap();
    d.doc.activate_component(ComponentUid::ROOT).unwrap();
    command(
        &mut d.doc,
        json!({"cmd": "reparent_occurrence", "occurrence": second, "parent": cell.to_string()}),
    );
    assert_eq!(context_of(&d.doc, uid), json!(format!("{cell}/{second}")));
    assert_built(&d.doc, uid);
    d.doc.undo();
    assert_eq!(context_of(&d.doc, uid), json!(second));

    command(
        &mut d.doc,
        json!({"cmd": "delete_occurrence", "occurrence": second}),
    );
    assert_built(&d.doc, uid);
    assert_starts(&d.doc, d.body, [0.0, 0.0, 5.0]);
}

/// Frame's second occurrence turned a quarter: the root's X is Frame's -Y
/// there. The saved file has the axis as Frame saw it at that occurrence.
#[test]
fn save_as_design_freezes_an_axis_through_the_context() {
    let dir = mitcad_model::testing::unique_temp_dir("6481-context");
    let quarter = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], FRAC_PI_2).unwrap();
    let mut d = design(shift(0.0, 60.0, 0.0).after(&quarter));
    add(
        &mut d.doc,
        json!({"type": "move", "bodies": [d.body], "context": d.second.to_string(),
               "transform": {"type": "translate_along", "axis": "x", "axis_occurrence": "",
                             "distance": 10}}),
    );
    assert_starts(&d.doc, d.body, [0.0, -10.0, 0.0]);
    let path = dir.join("Frame.mitcad");
    command(
        &mut d.doc,
        json!({"cmd": "save_component_as_design", "component": d.frame,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    let bodies: Vec<BodyUid> = opened.instances().into_iter().map(|i| i.body).collect();
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    assert_starts(&opened, bodies[0], [0.0, -10.0, 0.0]);
    let _ = std::fs::remove_dir_all(&dir);
}
