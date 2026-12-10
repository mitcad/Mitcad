// SPDX-License-Identifier: MIT
//! A constraint set after a Move that moved an earlier set's row off
//! (mitcad#4006): the Move keeps its effect also through the later set's
//! solve. A frame (not grounded) sits on a plate by Constraint1, a Move
//! lifts it 5 mm (Constraint1 no longer holds and says so), and
//! Constraint2 puts a nut 20 mm away against the frame. The nut moves onto
//! the frame; the frame stays where the Move put it instead of being
//! pulled back onto the plate (and the nut with it) by the solve.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

/// A row aligning plane `plane` of `a` with the same plane of `b`, the
/// same way round.
fn row(a: &str, b: &str, plane: &str) -> Value {
    json!({"type": "align", "flip": true, "offset": 0.0,
           "a": {"occurrence": a, "geometry": plane},
           "b": {"occurrence": b, "geometry": plane}})
}

fn set_json(doc: &Document<MockKernel>, uid: &Value) -> Value {
    let joints = query(doc, json!({"query": "joints"}));
    joints["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| &s["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no constraint set {uid}: {joints}"))
}

#[test]
fn a_later_set_leaves_rows_a_move_moved_off_where_the_move_put_them() {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap();
    let (_, plate) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, false)
        .unwrap();
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, false)
        .unwrap();
    let (_, nut) = doc
        .create_component(Some("Nut"), Transform::translation([20.0, 0.0, 5.0]), false)
        .unwrap();
    assert!(doc.set_occurrence_grounded(plate, true).is_ok());
    // Constraint1: the frame's xy plane on the plate's; it holds.
    let first = run(
        &mut doc,
        json!({"cmd": "add_constraint_set", "component": "Assembly",
               "rows": [row("Frame:1", "Plate:1", "xy")]}),
    );
    assert_eq!(first["solved"], true, "{first}");
    // The Move lifts the frame 5 mm: Constraint1 no longer holds.
    let lift = run(
        &mut doc,
        json!({"cmd": "add_feature", "component": "Assembly",
               "def": {"type": "move_occurrence", "occurrences": [frame.to_string()],
                       "transform": {"type": "translate_xyz", "x": 0.0, "y": 0.0, "z": 5.0}}}),
    );
    assert_at(at(&doc, frame), [0.0, 0.0, 5.0], "the lifted frame");
    let set = set_json(&doc, &first["uid"]);
    assert_eq!(set["rows"][0]["moved_off_by"], lift["uid"], "{set}");
    // Constraint2: the nut's yz plane on the frame's; the nut is 20 mm off.
    let second = run(
        &mut doc,
        json!({"cmd": "add_constraint_set", "component": "Assembly",
               "rows": [row("Nut:1", "Frame:1", "yz")]}),
    );
    assert_eq!(second["solved"], true, "{second}");
    assert_at(
        at(&doc, frame),
        [0.0, 0.0, 5.0],
        "the frame after Constraint2",
    );
    assert_at(at(&doc, nut), [0.0, 0.0, 5.0], "the nut");
    assert_at(at(&doc, plate), [0.0; 3], "the plate");
    // Constraint1 still says that the Move moved its row off.
    let set = set_json(&doc, &first["uid"]);
    assert_eq!(set["rows"][0]["holds"], false, "{set}");
    assert_eq!(set["rows"][0]["moved_off_by"], lift["uid"], "{set}");
    let set = set_json(&doc, &second["uid"]);
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
}
