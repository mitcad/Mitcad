// SPDX-License-Identifier: MIT
//! The `placement_features` query (mitcad#3536): the Timeline features
//! that insert, move or join what is picked in the 3D view. Two
//! occurrences of one component each get their own Move/Copy and joint,
//! the sibling's stay out; the insertion that made the component and a
//! Move/Copy of its body apply to both; a joint matches on either side and
//! on a body of the root; a placement without an insertion feature gets its
//! other features and the Timeline entry of when it was made or copied
//! (mitcad#6671), its own alone; repeated nested subassemblies are told
//! apart by their full paths; several picks give the union in Timeline
//! order. Nothing in the design changes.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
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

fn uid(result: &Value) -> FeatureUid {
    result["uid"].as_str().unwrap().parse().unwrap()
}

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 x 5 block in the active component made by `operation`: its
/// extrude, body and top face.
fn block(doc: &mut Document<MockKernel>, operation: &str) -> (FeatureUid, BodyUid, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, operation, &[]), None)
        .unwrap()
        .uid;
    (uid, BodyUid::new(uid, 0), format!("{uid}:end({region})"))
}

/// A feature added to a component.
fn add(doc: &mut Document<MockKernel>, component: ComponentUid, def: Value) -> FeatureUid {
    uid(&command(
        doc,
        json!({"cmd": "add_feature", "component": component.to_string(), "def": def}),
    ))
}

fn move_occurrence(o: OccurrenceUid, x: f64) -> Value {
    json!({"type": "move_occurrence", "occurrences": [o],
           "transform": {"type": "translate_xyz", "x": x, "y": 0, "z": 0}})
}

/// A joint side on a fixed point of an occurrence.
fn point_side(path: &str) -> Value {
    json!({"occurrence": path, "geometry": {"point": [0.0, 0.0, 0.0]}})
}

fn joint(a: Value, b: Value) -> Value {
    json!({"type": "joint", "kind": "rigid", "a": a, "b": b})
}

/// `placement_features` of the picks, as uids.
fn marked(doc: &Document<MockKernel>, picks: Value) -> Vec<FeatureUid> {
    let answer = query(doc, json!({"query": "placement_features", "picks": picks}));
    answer["features"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|f| f.as_str().unwrap().parse().unwrap())
        .collect()
}

/// The Timeline entries `placement_features` answers for the picks: the
/// occurrences made or copied without a feature (mitcad#6671).
fn entries(doc: &Document<MockKernel>, picks: Value) -> Vec<OccurrenceUid> {
    let answer = query(doc, json!({"query": "placement_features", "picks": picks}));
    answer["entries"]
        .as_array()
        .unwrap_or_else(|| panic!("{answer}"))
        .iter()
        .map(|o| o.as_str().unwrap().parse().unwrap())
        .collect()
}

/// Plate (a body of the root); Block made by a new-component extrude and
/// placed twice (the second a copy without a Timeline feature); Base made
/// empty with a block of its own. Root features after them: a Move/Copy of
/// each Block occurrence, Joint1 (Block:1 to Base:1), Joint2 (Base:1 to
/// Block:2) and Joint3 (Plate's top to Base:1); last a Move/Copy of
/// Block's body in Block.
struct Design {
    doc: Document<MockKernel>,
    plate: BodyUid,
    insert: FeatureUid,
    block_body: BodyUid,
    block1: OccurrenceUid,
    block2: OccurrenceUid,
    base: OccurrenceUid,
    move1: FeatureUid,
    move2: FeatureUid,
    joint1: FeatureUid,
    joint2: FeatureUid,
    joint3: FeatureUid,
    body_move: FeatureUid,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let root = ComponentUid::ROOT;
    let (_, plate, plate_top) = block(&mut doc, "new_body");
    let (insert, block_body, _) = block(&mut doc, "new_component");
    let made = doc.assembly().created_by(insert).expect("Block made");
    let block1 = doc
        .assembly()
        .occurrences
        .iter()
        .find(|o| o.component == made)
        .expect("Block placed")
        .uid;
    doc.activate_component(root).unwrap();
    let (_, base) = doc
        .create_component(Some("Base"), shift(0.0, 50.0, 0.0), true)
        .unwrap();
    block(&mut doc, "new_body");
    doc.activate_component(root).unwrap();
    let block2 = doc
        .copy_occurrence(block1, Some(shift(30.0, 0.0, 0.0)))
        .unwrap();
    let move1 = add(&mut doc, root, move_occurrence(block1, 5.0));
    let move2 = add(&mut doc, root, move_occurrence(block2, 7.0));
    let joint1 = add(
        &mut doc,
        root,
        joint(
            point_side(&block1.to_string()),
            point_side(&base.to_string()),
        ),
    );
    let joint2 = add(
        &mut doc,
        root,
        joint(
            point_side(&base.to_string()),
            point_side(&block2.to_string()),
        ),
    );
    let joint3 = add(
        &mut doc,
        root,
        joint(
            json!({"geometry": {"body": plate, "face": plate_top}}),
            point_side(&base.to_string()),
        ),
    );
    let body_move = add(
        &mut doc,
        made,
        json!({"type": "move", "bodies": [block_body],
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 1}}),
    );
    Design {
        doc,
        plate,
        insert,
        block_body,
        block1,
        block2,
        base,
        move1,
        move2,
        joint1,
        joint2,
        joint3,
        body_move,
    }
}

#[test]
fn one_of_two_occurrences_marks_its_own_moves_and_joints_and_the_shared_insertion() {
    let d = design();
    let saved = d.doc.to_json();
    let depth = d.doc.undo_depth();
    assert_eq!(
        marked(&d.doc, json!([{"occurrence": d.block1.to_string()}])),
        [d.insert, d.move1, d.joint1]
    );
    // Block:2 is on Joint2's second side.
    assert_eq!(
        marked(&d.doc, json!([{"occurrence": d.block2.to_string()}])),
        [d.insert, d.move2, d.joint2]
    );
    // Its body picked: the occurrence's features and the body's Move/Copy,
    // which Block's definition applies to both copies.
    assert_eq!(
        marked(
            &d.doc,
            json!([{"occurrence": d.block2.to_string(), "body": d.block_body}])
        ),
        [d.insert, d.move2, d.joint2, d.body_move]
    );
    assert_eq!(
        marked(
            &d.doc,
            json!([{"occurrence": d.block1.to_string(), "body": d.block_body}])
        ),
        [d.insert, d.move1, d.joint1, d.body_move]
    );
    // Block:2's own Paste is its alone (mitcad#6671): Block:1 is the one
    // the extrude made, with the extrude for its mark and no entry.
    let block2 = json!([{"occurrence": d.block2.to_string()}]);
    assert_eq!(entries(&d.doc, block2), [d.block2]);
    let body = json!([{"occurrence": d.block2.to_string(), "body": d.block_body}]);
    assert_eq!(entries(&d.doc, body), [d.block2]);
    let block1 = json!([{"occurrence": d.block1.to_string()}]);
    assert!(entries(&d.doc, block1).is_empty());
    // Both picked: the union, each once.
    let both = json!([{"occurrence": d.block2.to_string()},
                      {"occurrence": d.base.to_string()},
                      {"occurrence": d.block1.to_string()},
                      {"occurrence": d.block2.to_string()}]);
    assert_eq!(entries(&d.doc, both), [d.base, d.block2]);
    // Nothing changed.
    assert_eq!(d.doc.to_json(), saved);
    assert_eq!(d.doc.undo_depth(), depth);
}

#[test]
fn a_placement_without_an_insertion_row_marks_its_joints_and_a_root_body_its_own() {
    let d = design();
    // Base was made empty: no insertion feature but its New Component
    // entry (mitcad#6671); its three joints.
    assert_eq!(
        entries(&d.doc, json!([{"occurrence": d.base.to_string()}])),
        [d.base]
    );
    assert_eq!(
        marked(&d.doc, json!([{"occurrence": d.base.to_string()}])),
        [d.joint1, d.joint2, d.joint3]
    );
    // Plate, a body of the root: the joint with a side on it.
    assert_eq!(
        marked(&d.doc, json!([{"occurrence": "", "body": d.plate}])),
        [d.joint3]
    );
    assert_eq!(marked(&d.doc, json!([{"body": d.plate}])), [d.joint3]);
    // Nothing picked, nothing marked.
    assert!(marked(&d.doc, json!([])).is_empty());
}

#[test]
fn several_picks_give_the_union_once_in_timeline_order() {
    let d = design();
    assert_eq!(
        marked(
            &d.doc,
            json!([{"occurrence": d.block2.to_string()},
                   {"occurrence": d.block1.to_string(), "body": d.block_body},
                   {"occurrence": d.block1.to_string()}])
        ),
        [d.insert, d.move1, d.move2, d.joint1, d.joint2, d.body_move]
    );
}

/// Sub placed twice in the root (Sub:1, and Sub:2 a copy), Pin placed once
/// in Sub with a block: Pin is at Sub:1/Pin:1 and Sub:2/Pin:1. A root
/// joint from Sub:1/Pin:1 to Sub:2, a Move/Copy of Pin:1 in Sub, and a
/// root as-built joint from Sub:2/Pin:1 to Sub:1.
struct Nested {
    doc: Document<MockKernel>,
    sub1: OccurrenceUid,
    sub2: OccurrenceUid,
    pin: OccurrenceUid,
    root_joint: FeatureUid,
    pin_move: FeatureUid,
    as_built: FeatureUid,
}

fn nested() -> Nested {
    let mut doc = Document::new(MockKernel::default());
    let root = ComponentUid::ROOT;
    let (sub, sub1) = doc
        .create_component(Some("Sub"), shift(0.0, 0.0, 0.0), true)
        .unwrap();
    let (_, pin) = doc
        .create_component(Some("Pin"), shift(2.0, 0.0, 0.0), true)
        .unwrap();
    block(&mut doc, "new_body");
    doc.activate_component(root).unwrap();
    let sub2 = doc
        .copy_occurrence(sub1, Some(shift(40.0, 0.0, 0.0)))
        .unwrap();
    let root_joint = add(
        &mut doc,
        root,
        joint(
            point_side(&format!("{sub1}/{pin}")),
            point_side(&sub2.to_string()),
        ),
    );
    let pin_move = add(&mut doc, sub, move_occurrence(pin, 3.0));
    let as_built = add(
        &mut doc,
        root,
        json!({"type": "as_built_joint", "kind": "rigid",
               "a": format!("{sub2}/{pin}"), "b": sub1.to_string()}),
    );
    Nested {
        doc,
        sub1,
        sub2,
        pin,
        root_joint,
        pin_move,
        as_built,
    }
}

#[test]
fn repeated_nested_subassemblies_are_told_apart_by_their_full_paths() {
    let n = nested();
    // Pin in Sub:1: the root joint names it by its full path; the Move/Copy
    // in Sub applies to both of Sub's copies.
    assert_eq!(
        marked(
            &n.doc,
            json!([{"occurrence": format!("{}/{}", n.sub1, n.pin)}])
        ),
        [n.root_joint, n.pin_move]
    );
    assert_eq!(
        marked(
            &n.doc,
            json!([{"occurrence": format!("{}/{}", n.sub2, n.pin)}])
        ),
        [n.pin_move, n.as_built]
    );
    // Pin's own entry through either Sub, not that of the Sub it is in
    // (mitcad#6671), and each Sub its own.
    for sub in [n.sub1, n.sub2] {
        assert_eq!(
            entries(&n.doc, json!([{"occurrence": format!("{sub}/{}", n.pin)}])),
            [n.pin]
        );
        assert_eq!(
            entries(&n.doc, json!([{"occurrence": sub.to_string()}])),
            [sub]
        );
    }
    // A Sub: the joints on it or on geometry inside it, not the Move/Copy
    // of the Pin inside it.
    assert_eq!(
        marked(&n.doc, json!([{"occurrence": n.sub1.to_string()}])),
        [n.root_joint, n.as_built]
    );
    assert_eq!(
        marked(&n.doc, json!([{"occurrence": n.sub2.to_string()}])),
        [n.root_joint, n.as_built]
    );
}
