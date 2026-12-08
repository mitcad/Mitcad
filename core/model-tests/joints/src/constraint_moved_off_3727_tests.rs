// SPDX-License-Identifier: MIT
//! Constraint rows a later Move moves off (mitcad#3727, cloud report
//! #1361): two profiles in a frame, lined up on a plane by one constraint
//! set and held 500 mm apart by another, and a Move of one profile after
//! both. The Move keeps its effect; a row it moves off is marked with it
//! (`moved_off_by`) and warns on its set in words, the moved profile the
//! warning's place. A Move along a direction the rows leave free, or of
//! the frame that holds both, leaves the sets healthy, as do copies of a
//! profile; undo, suppressing the Move, moving it before the sets and
//! reopening the design follow.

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

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

/// The frame with its two profiles, the sets on them and the first move.
struct Frame {
    doc: Document<MockKernel>,
    frame: OccurrenceUid,
    first: OccurrenceUid,
    second: OccurrenceUid,
    /// The two constraint sets' uids: lined up, 500 mm apart.
    sets: [String; 2],
}

/// A row aligning a plane of the second profile with the same plane of
/// the first, the same way round.
fn row(plane: &str, offset: f64) -> Value {
    json!({"type": "align", "flip": true, "offset": offset,
           "a": {"occurrence": "Second:1", "geometry": plane},
           "b": {"occurrence": "First:1", "geometry": plane}})
}

/// As the report has it: the profiles under `Frame:1`, a first Move that
/// brings the second one to 500 mm along x, then Constraint1 (their xz
/// planes lined up) and Constraint2 (their yz planes 500 mm apart), both
/// satisfied where the profiles are.
fn frame() -> Frame {
    let mut doc = Document::new(MockKernel::default());
    let (_, frame) = doc
        .create_component(Some("Frame"), Transform::translation([0.0; 3]), true)
        .unwrap();
    let (_, first) = doc
        .create_component(Some("First"), Transform::translation([0.0; 3]), false)
        .unwrap();
    let (_, second) = doc
        .create_component(
            Some("Second"),
            Transform::translation([400.0, 50.0, 0.0]),
            false,
        )
        .unwrap();
    let first_move = move_second(&mut doc, second, [100.0, -50.0, 0.0]);
    assert_eq!(first_move["name"], "Move1", "{first_move}");
    let mut sets = Vec::new();
    for (rows, name) in [
        (json!([row("xz", 0.0)]), "Constraint1"),
        (json!([row("yz", 500.0)]), "Constraint2"),
    ] {
        let set = run(
            &mut doc,
            json!({"cmd": "add_constraint_set", "rows": rows, "component": "Frame"}),
        );
        assert_eq!(set["name"], name, "{set}");
        assert_eq!(set["solved"], true, "{set}");
        sets.push(set["uid"].as_str().unwrap().to_owned());
    }
    let frame = Frame {
        doc,
        frame,
        first,
        second,
        sets: [sets[0].clone(), sets[1].clone()],
    };
    assert_at(at(&frame.doc, first), [0.0; 3], "the first profile");
    assert_at(
        at(&frame.doc, second),
        [500.0, 0.0, 0.0],
        "the second profile",
    );
    for set in &frame.sets {
        assert_healthy(&frame.doc, set, "after the first Move");
    }
    frame
}

/// Adds a Move of the second profile in the frame by `by`.
fn move_second(doc: &mut Document<MockKernel>, second: OccurrenceUid, by: Vec3) -> Value {
    run(
        doc,
        json!({"cmd": "add_feature", "component": "Frame",
               "def": {"type": "move_occurrence", "occurrences": [second.to_string()],
                       "transform": {"type": "translate_xyz",
                                     "x": by[0], "y": by[1], "z": by[2]}}}),
    )
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

/// A constraint set of the `joints` query by its uid.
fn set_json(doc: &Document<MockKernel>, uid: &str) -> Value {
    let joints = query(doc, json!({"query": "joints"}));
    joints["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["uid"] == uid)
        .cloned()
        .unwrap_or_else(|| panic!("no constraint set {uid}: {joints}"))
}

/// The set holds at the marker and warns about nothing.
fn assert_healthy(doc: &Document<MockKernel>, uid: &str, when: &str) {
    let set = set_json(doc, uid);
    assert_eq!(set["status"], "ok", "{when}: {set}");
    assert_eq!(set["solved"], true, "{when}: {set}");
    for row in set["rows"].as_array().unwrap() {
        assert_eq!(row["holds"], true, "{when}: {set}");
        assert_eq!(row["moved_off_by"], Value::Null, "{when}: {set}");
    }
    assert_eq!(set["notices"], Value::Null, "{when}: {set}");
}

/// The set's only row does not hold at the marker, marked with `by`, and
/// its set warns once, in words naming `by` and the row, with the moved
/// occurrence (`path` of uids from the root) its place.
fn assert_moved_off(doc: &Document<MockKernel>, uid: &str, by: &Value, path: &str, when: &str) {
    let set = set_json(doc, uid);
    assert_eq!(set["status"], "warning", "{when}: {set}");
    assert_eq!(set["solved"], false, "{when}: {set}");
    let row = &set["rows"][0];
    assert_eq!(row["holds"], false, "{when}: {set}");
    assert_eq!(row["moved_off_by"], by["uid"], "{when}: {set}");
    let notices = set["notices"].as_array().unwrap();
    assert_eq!(notices.len(), 1, "{when}: {set}");
    let notice = &notices[0];
    assert_eq!(notice["level"], "warning", "{when}: {set}");
    let message = notice["message"].as_str().unwrap();
    let name = by["name"].as_str().unwrap();
    assert_eq!(
        message,
        format!(
            "row 1 (align) no longer holds: {name}, later in the timeline, moves a component it \
             constrains, and a constraint does not follow the moves after it"
        ),
        "{when}"
    );
    // No component names and no coordinates in what a person reads.
    for word in ["First", "Second", "Frame", "145", "200"] {
        assert!(!message.contains(word), "{when}: {message}");
    }
    assert_eq!(
        notice["places"],
        json!([{"kind": "occurrence", "path": path}]),
        "{when}: {set}"
    );
}

/// The path of uids of the second profile from the root.
fn second_path(f: &Frame) -> String {
    format!("{}/{}", f.frame, f.second)
}

#[test]
fn a_move_across_the_constrained_directions_marks_both_sets_and_keeps_its_effect() {
    let mut f = frame();
    let second_move = move_second(&mut f.doc, f.second, [145.0, -200.0, 0.0]);
    assert_eq!(second_move["name"], "Move2", "{second_move}");
    // The Move keeps its effect: nothing is moved back.
    assert_at(
        at(&f.doc, f.second),
        [645.0, -200.0, 0.0],
        "the moved profile",
    );
    assert_at(at(&f.doc, f.first), [0.0; 3], "the other profile");
    let path = second_path(&f);
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &second_move, &path, "after Move2");
    }
    // The Move itself is as healthy as before.
    let feature = query(
        &f.doc,
        json!({"query": "feature", "uid": second_move["uid"].clone()}),
    );
    assert_eq!(feature["status"], "ok", "{feature}");
}

#[test]
fn a_move_along_the_free_direction_leaves_the_sets_healthy() {
    let mut f = frame();
    // Neither row holds z: a move along it keeps both.
    move_second(&mut f.doc, f.second, [0.0, 0.0, 30.0]);
    assert_at(
        at(&f.doc, f.second),
        [500.0, 0.0, 30.0],
        "the moved profile",
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after a move along z");
    }
    // Along x the lined-up planes still hold, the spacing does not.
    let along_x = move_second(&mut f.doc, f.second, [20.0, 0.0, 0.0]);
    assert_healthy(&f.doc, &f.sets[0], "after a move along x");
    assert_moved_off(
        &f.doc,
        &f.sets[1],
        &along_x,
        &second_path(&f),
        "after a move along x",
    );
}

#[test]
fn a_later_move_that_puts_the_profile_back_clears_the_mark() {
    let mut f = frame();
    move_second(&mut f.doc, f.second, [145.0, -200.0, 0.0]);
    move_second(&mut f.doc, f.second, [-145.0, 200.0, 0.0]);
    for set in &f.sets {
        assert_healthy(&f.doc, set, "moved back");
    }
}

#[test]
fn undo_suppressing_and_moving_the_move_before_the_sets_follow() {
    let mut f = frame();
    let second_move = move_second(&mut f.doc, f.second, [145.0, -200.0, 0.0]);
    let path = second_path(&f);

    // Undo and redo.
    f.doc.undo();
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after undo");
    }
    f.doc.redo();
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &second_move, &path, "after redo");
    }

    // Suppressed and back.
    let uid = second_move["uid"].clone();
    run(
        &mut f.doc,
        json!({"cmd": "suppress_feature", "uid": uid, "suppressed": true}),
    );
    assert_at(at(&f.doc, f.second), [500.0, 0.0, 0.0], "Move2 suppressed");
    for set in &f.sets {
        assert_healthy(&f.doc, set, "Move2 suppressed");
    }
    run(
        &mut f.doc,
        json!({"cmd": "suppress_feature", "uid": uid, "suppressed": false}),
    );
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &second_move, &path, "Move2 back");
    }

    // Before the sets: they place the profiles where they hold again.
    let index = f
        .doc
        .features()
        .position(|e| e.uid.to_string() == f.sets[0])
        .unwrap();
    run(
        &mut f.doc,
        json!({"cmd": "reorder_feature", "uid": uid, "index": index}),
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "Move2 before the sets");
    }
}

#[test]
fn the_mark_comes_back_when_the_design_is_reopened() {
    let mut f = frame();
    let second_move = move_second(&mut f.doc, f.second, [145.0, -200.0, 0.0]);
    let text = f.doc.to_json();
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_at(
        at(&reopened, f.second),
        [645.0, -200.0, 0.0],
        "the reopened profile",
    );
    for set in &f.sets {
        assert_moved_off(&reopened, set, &second_move, &second_path(&f), "reopened");
    }
}

#[test]
fn copies_of_a_profile_leave_the_sets_healthy() {
    let mut f = frame();
    // A copy across the constrained directions is not constrained.
    let copy = run(
        &mut f.doc,
        json!({"cmd": "copy_occurrence", "occurrence": f.second.to_string(),
               "transform": {"translation": [145.0, -200.0, 0.0]}}),
    );
    let copy_uid = copy["occurrence"].as_str().unwrap().to_owned();
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after a copy");
    }
    // Nor is a Move of the copy.
    run(
        &mut f.doc,
        json!({"cmd": "add_feature", "component": "Frame",
               "def": {"type": "move_occurrence", "occurrences": [copy_uid],
                       "transform": {"type": "translate_xyz", "x": 0, "y": 80, "z": 0}}}),
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after a move of the copy");
    }
    assert_at(
        at(&f.doc, f.second),
        [500.0, 0.0, 0.0],
        "the constrained profile",
    );
}

#[test]
fn rows_through_the_frame_follow_its_placement() {
    let mut f = frame();
    // Rows of the root on the profiles through the frame.
    let through = |plane: &str, offset: f64| {
        json!({"type": "align", "flip": true, "offset": offset,
               "a": {"occurrence": "Frame:1/Second:1", "geometry": plane},
               "b": {"occurrence": "Frame:1/First:1", "geometry": plane}})
    };
    let root = run(
        &mut f.doc,
        json!({"cmd": "add_constraint_set", "component": "C0",
               "rows": [through("xy", 0.0)]}),
    );
    assert_eq!(root["solved"], true, "{root}");
    let root_set = root["uid"].as_str().unwrap().to_owned();
    // A move of the frame moves both profiles: every row still holds.
    let moved_frame = run(
        &mut f.doc,
        json!({"cmd": "add_feature", "component": "C0",
               "def": {"type": "move_occurrence", "occurrences": [f.frame.to_string()],
                       "transform": {"type": "translate_xyz", "x": 300, "y": 40, "z": 90}}}),
    );
    assert_eq!(moved_frame["error"], Value::Null, "{moved_frame}");
    assert_healthy(&f.doc, &root_set, "after a move of the frame");
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after a move of the frame");
    }
    // A move of the second profile in the frame across the root's row:
    // the root's set is marked with it, the frame's sets keep holding.
    let lifted = move_second(&mut f.doc, f.second, [0.0, 0.0, 25.0]);
    assert_moved_off(
        &f.doc,
        &root_set,
        &lifted,
        &second_path(&f),
        "after lifting the profile",
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after lifting the profile");
    }
}

#[test]
fn a_captured_position_later_marks_the_rows_it_moves_off() {
    let mut f = frame();
    let captured = run(
        &mut f.doc,
        json!({"cmd": "add_feature", "component": "Frame",
               "def": {"type": "capture_position",
                       "positions": [{"occurrence": f.second.to_string(),
                                      "transform": [[1.0, 0.0, 0.0, 520.0],
                                                    [0.0, 1.0, 0.0, 0.0],
                                                    [0.0, 0.0, 1.0, 0.0]]}]}}),
    );
    assert_eq!(captured["error"], Value::Null, "{captured}");
    assert_healthy(&f.doc, &f.sets[0], "after the captured position");
    assert_moved_off(
        &f.doc,
        &f.sets[1],
        &captured,
        &second_path(&f),
        "after the captured position",
    );
}
