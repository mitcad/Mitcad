// SPDX-License-Identifier: MIT
//! A constraint set whose rows already hold is not solved (mitcad#4315).
//!
//! The case of the report, small: nothing is grounded. A frame sits on a
//! base by Constraint1, an arm on the base by Constraint2. A captured
//! position moves the arm off Constraint2 (its row then says so), and a
//! Move lifts the frame 0.5 µm, which Constraint1 still holds within its
//! tolerance but no longer exactly. An idler with a nut inside is
//! flexible, the nut free in it. Constraint3 puts the nut's xy plane on
//! the frame's, where it already lies (0.5 µm off, within the tolerance):
//! nothing moves at all, not the frame, the base, the arm, the idler nor
//! the nut, and Constraint2 still says the captured position moved it
//! off. Solved, the rows would have been made to hold exactly, moving the
//! occurrences that much (in the reported design the solve slid a frame's
//! profiles 19 µm along what its rows leave free). Constraint4, a row on
//! the nut that does not hold, is still solved: the nut moves inside the
//! idler onto the frame, the frame and the base stay.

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

/// A row aligning plane `plane` of the occurrence path `a` with the same
/// plane of `b`, the same way round.
fn row(a: &str, b: &str, plane: &str) -> Value {
    json!({"type": "align", "flip": true, "offset": 0.0,
           "a": {"occurrence": a, "geometry": plane},
           "b": {"occurrence": b, "geometry": plane}})
}

fn add_set(doc: &mut Document<MockKernel>, rows: Vec<Value>) -> Value {
    let set = run(
        doc,
        json!({"cmd": "add_constraint_set", "component": "Assembly", "rows": rows}),
    );
    assert_eq!(set["solved"], true, "{set}");
    set
}

fn path(occurrences: &[OccurrenceUid]) -> String {
    occurrences
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("/")
}

fn largest_difference(a: &Transform, b: &Transform) -> f64 {
    let mut d: f64 = 0.0;
    for i in 0..3 {
        d = d.max((a.translation[i] - b.translation[i]).abs());
        for k in 0..3 {
            d = d.max((a.linear[i][k] - b.linear[i][k]).abs());
        }
    }
    d
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

#[test]
fn a_set_that_holds_moves_nothing_and_one_that_does_not_moves_the_part_inside() {
    let mut doc = Document::new(MockKernel::default());
    let (assembly, _) = doc
        .create_component(Some("Assembly"), Transform::IDENTITY, true)
        .unwrap();
    let (_, base) = doc
        .create_component(Some("Base"), Transform::IDENTITY, false)
        .unwrap();
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, false)
        .unwrap();
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::translation([0.0, 0.0, 40.0]), false)
        .unwrap();
    let (idler_component, idler) = doc
        .create_component(
            Some("Idler"),
            Transform::translation([50.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let (_, nut) = doc
        .create_component(Some("Nut"), Transform::IDENTITY, false)
        .unwrap();
    assert_eq!(
        doc.assembly().occurrence(nut).unwrap().parent,
        idler_component
    );
    doc.activate_component(assembly).unwrap();
    let (base_p, frame_p, arm_p) = (path(&[base]), path(&[frame]), path(&[arm]));
    let nut_p = path(&[idler, nut]);

    // Constraint1: the frame on the base; Constraint2: the arm against it.
    add_set(&mut doc, vec![row(&frame_p, &base_p, "xy")]);
    let second = add_set(&mut doc, vec![row(&arm_p, &base_p, "yz")]);
    // A captured position moves the arm 5 mm along x: Constraint2's row
    // no longer holds and says so.
    let captured = run(
        &mut doc,
        json!({"cmd": "add_feature", "component": "Assembly",
               "def": {"type": "capture_position",
                       "positions": [{"occurrence": arm.to_string(),
                                      "transform": [[1.0, 0.0, 0.0, 5.0],
                                                    [0.0, 1.0, 0.0, 0.0],
                                                    [0.0, 0.0, 1.0, 40.0]]}]}}),
    );
    assert_eq!(captured["error"], Value::Null, "{captured}");
    let set = set_json(&doc, &second["uid"]);
    assert_eq!(set["rows"][0]["moved_off_by"], captured["uid"], "{set}");
    // A Move lifts the frame 0.5 µm: Constraint1 still holds, not exactly.
    let lift = run(
        &mut doc,
        json!({"cmd": "add_feature", "component": "Assembly",
               "def": {"type": "move_occurrence", "occurrences": [frame.to_string()],
                       "transform": {"type": "translate_xyz", "x": 0.0, "y": 0.0, "z": 5e-7}}}),
    );
    assert_eq!(lift["error"], Value::Null, "{lift}");
    let lifted = doc.placement(frame).unwrap().translation;
    assert!(
        (lifted[2] - 5e-7).abs() < 1e-12 && lifted[0] == 0.0 && lifted[1] == 0.0,
        "the lifted frame: {lifted:?}"
    );
    doc.set_occurrence_flexible(idler, true).unwrap();

    let before: Vec<(&str, Transform)> = vec![
        ("the base", doc.path_transform(&[base])),
        ("the frame", doc.path_transform(&[frame])),
        ("the arm", doc.path_transform(&[arm])),
        ("the idler", doc.path_transform(&[idler])),
        ("the nut", doc.path_transform(&[idler, nut])),
    ];
    let paths = [
        vec![base],
        vec![frame],
        vec![arm],
        vec![idler],
        vec![idler, nut],
    ];

    // Constraint3: the nut's xy plane on the frame's, where it lies.
    let third = add_set(&mut doc, vec![row(&nut_p, &frame_p, "xy")]);
    for ((what, was), p) in before.iter().zip(&paths) {
        let now = doc.path_transform(p);
        let moved = largest_difference(&now, was);
        assert!(
            moved < 1e-12,
            "{what} moved by {moved:e}: {:?}, not {:?}",
            now.translation,
            was.translation
        );
    }
    let set = set_json(&doc, &third["uid"]);
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
    // The captured position keeps its effect.
    let set = set_json(&doc, &second["uid"]);
    assert_eq!(set["rows"][0]["holds"], false, "{set}");
    assert_eq!(set["rows"][0]["moved_off_by"], captured["uid"], "{set}");

    // Constraint4: the nut's yz plane on the frame's, 50 mm off: solved,
    // the nut moves inside the idler, the rest stays.
    let fourth = add_set(&mut doc, vec![row(&nut_p, &frame_p, "yz")]);
    let set = set_json(&doc, &fourth["uid"]);
    assert_eq!(set["rows"][0]["holds"], true, "{set}");
    assert_at(
        doc.path_transform(&[idler, nut]).apply_point([0.0; 3]),
        [0.0, 0.0, 0.0],
        "the nut",
    );
    assert_at(
        doc.path_transform(&[idler]).apply_point([0.0; 3]),
        [50.0, 0.0, 0.0],
        "the idler",
    );
    assert_at(
        doc.path_transform(&[frame]).apply_point([0.0; 3]),
        [0.0, 0.0, 0.0],
        "the frame",
    );
    assert_at(
        doc.path_transform(&[base]).apply_point([0.0; 3]),
        [0.0, 0.0, 0.0],
        "the base",
    );
    assert_at(
        doc.path_transform(&[arm]).apply_point([0.0; 3]),
        [5.0, 0.0, 40.0],
        "the arm",
    );
}
