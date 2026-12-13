// SPDX-License-Identifier: MIT
//! Joints drawn in the view by their eyes (mitcad#4351, GitHub
//! mitcad/Mitcad#1497): `set_joint_shown` turns a joint's or an as-built
//! joint's own eye on and off, `set_folder_visible` with `joints` its
//! component's Joints folder; each one undo step of display state that the
//! design keeps, off until the user turns it on.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::test_support::{extrude, num};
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

fn display(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["display"].clone()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A 10 x 10 x 5 block in the active component: its sketch and body.
fn block_in(doc: &mut Document<MockKernel>) -> (FeatureUid, BodyUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (sketch, BodyUid::new(uid, 0))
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

/// A plate (`Plate:1`), a pin (`Pin:1`) and an arm (`Arm:1`) in the root:
/// the pin's bottom joined to the plate's top by a rigid joint, the arm to
/// the plate by an as-built joint at the arm's top; the plate's sketch, the
/// joint and the as-built joint.
fn joined() -> (Document<MockKernel>, FeatureUid, FeatureUid, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let (plate_sketch, plate_body) = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Pin"), Transform::translation([100.0, 0.0, 0.0]), true)
        .unwrap();
    let (_, pin_body) = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Arm"), Transform::translation([0.0, 100.0, 0.0]), true)
        .unwrap();
    let (_, arm_body) = block_in(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let top = face(&doc, plate_body, "end");
    let bottom = face(&doc, pin_body, "start");
    let arm_top = face(&doc, arm_body, "end");
    let joint = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": "Pin:1", "geometry": {"body": pin_body, "face": bottom}},
               "b": {"occurrence": "Plate:1", "geometry": {"body": plate_body, "face": top}}}),
    );
    assert_eq!(joint["error"], Value::Null, "{joint}");
    let as_built = command(
        &mut doc,
        json!({"cmd": "add_as_built_joint", "kind": "revolute", "a": "Arm:1", "b": "Plate:1",
               "origin": {"occurrence": "Arm:1", "geometry": {"body": arm_body, "face": arm_top}}}),
    );
    assert_eq!(as_built["error"], Value::Null, "{as_built}");
    let uid = |v: &Value| v["uid"].as_str().unwrap().parse::<FeatureUid>().unwrap();
    (doc, plate_sketch, uid(&joint), uid(&as_built))
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    opened
}

#[test]
fn joints_are_not_drawn_until_their_eyes_are_turned_on() {
    let (doc, _, joint, as_built) = joined();
    assert!(!doc.joint_drawn(joint));
    assert!(!doc.joint_drawn(as_built));
    assert!(!doc.folder_shown(ComponentUid::ROOT, mitcad_model::Folder::Joints));
    let shown = display(&doc);
    assert_eq!(shown.get("joints"), None, "{shown}");
    assert_eq!(shown.get("folders"), None, "{shown}");
    // A design saved before the eyes came (no `shown_joints`, no
    // `joints_shown`) opens with no joint drawn.
    let opened = reopened(&doc);
    assert!(!opened.joint_drawn(joint) && !opened.joint_drawn(as_built));
}

#[test]
fn a_joints_eye_is_one_undo_step_kept_in_the_design() {
    let (mut doc, _, joint, as_built) = joined();
    let name = doc.state().entry(joint).unwrap().name.clone();
    command(
        &mut doc,
        json!({"cmd": "set_joint_shown", "joint": joint, "shown": true}),
    );
    assert!(doc.joint_drawn(joint));
    assert!(!doc.joint_drawn(as_built));
    assert_eq!(display(&doc)["joints"], json!([joint]));
    assert_eq!(undo_label(&doc), json!(format!("Show {name}")));
    // Again: nothing changes, no second step.
    let steps = doc.undo_depth();
    command(
        &mut doc,
        json!({"cmd": "set_joint_shown", "joint": joint, "shown": true}),
    );
    assert_eq!(doc.undo_depth(), steps);

    // Kept when saved and opened again.
    let opened = reopened(&doc);
    assert!(opened.joint_drawn(joint));
    assert_eq!(display(&opened)["joints"], json!([joint]));

    // The as-built joint's eye too; then undone step by step.
    command(
        &mut doc,
        json!({"cmd": "set_joint_shown", "joint": as_built, "shown": true}),
    );
    assert_eq!(display(&doc)["joints"], json!([joint, as_built]));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(doc.joint_drawn(joint) && !doc.joint_drawn(as_built));
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!doc.joint_drawn(joint));
    assert_eq!(display(&doc).get("joints"), None);
    command(&mut doc, json!({"cmd": "redo"}));
    assert!(doc.joint_drawn(joint));

    // Hidden again by its eye.
    command(
        &mut doc,
        json!({"cmd": "set_joint_shown", "joint": joint, "shown": false}),
    );
    assert!(!doc.joint_drawn(joint));
    assert_eq!(undo_label(&doc), json!(format!("Hide {name}")));
}

#[test]
fn the_joints_folders_eye_draws_every_joint_of_its_component() {
    let (mut doc, _, joint, as_built) = joined();
    command(
        &mut doc,
        json!({"cmd": "set_folder_visible", "folder": "joints", "visible": true}),
    );
    assert!(doc.joint_drawn(joint) && doc.joint_drawn(as_built));
    assert_eq!(undo_label(&doc), json!("Show Joints"));
    assert_eq!(display(&doc)["folders"]["C0"]["joints"], json!(true));
    // The joints' own eyes stay as they were.
    assert_eq!(display(&doc).get("joints"), None);

    // Kept when saved and opened again.
    let opened = reopened(&doc);
    assert!(opened.folder_shown(ComponentUid::ROOT, mitcad_model::Folder::Joints));
    assert!(opened.joint_drawn(joint) && opened.joint_drawn(as_built));

    // Undone: none drawn, the folder's entry gone.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(!doc.joint_drawn(joint) && !doc.joint_drawn(as_built));
    assert_eq!(display(&doc).get("folders"), None);
    command(&mut doc, json!({"cmd": "redo"}));

    // Hidden by its eye: a joint whose own eye is on stays drawn.
    command(
        &mut doc,
        json!({"cmd": "set_joint_shown", "joint": joint, "shown": true}),
    );
    command(
        &mut doc,
        json!({"cmd": "set_folder_visible", "folder": "joints", "visible": false}),
    );
    assert_eq!(undo_label(&doc), json!("Hide Joints"));
    assert!(doc.joint_drawn(joint) && !doc.joint_drawn(as_built));
    // The other folders' eyes are left as they were.
    assert!(doc.folder_shown(ComponentUid::ROOT, mitcad_model::Folder::Origins));
    assert!(doc.folder_shown(ComponentUid::ROOT, mitcad_model::Folder::Bodies));
}

#[test]
fn only_joints_and_as_built_joints_have_the_eye() {
    let (mut doc, sketch, joint, _) = joined();
    let error = doc
        .command(&json!({"cmd": "set_joint_shown", "joint": sketch, "shown": true}).to_string())
        .unwrap_err()
        .to_string();
    assert!(
        error.contains("is not a joint whose frames can be shown"),
        "{error}"
    );
    let error = doc
        .command(&json!({"cmd": "set_joint_shown", "joint": "F99", "shown": true}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("does not exist"), "{error}");
    // A deleted joint's eye is dropped from the document's answer.
    command(
        &mut doc,
        json!({"cmd": "set_joint_shown", "joint": joint, "shown": true}),
    );
    command(&mut doc, json!({"cmd": "delete_feature", "uid": joint}));
    assert!(!doc.joint_drawn(joint));
    assert_eq!(display(&doc).get("joints"), None);
}
