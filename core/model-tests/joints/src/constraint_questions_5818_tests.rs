// SPDX-License-Identifier: MIT
//! Asking before keeping a change that moves components off assembly
//! constraints that hold now (mitcad#5818, GitHub mitcad/Mitcad#1828).
//!
//! The frame of `constraint_moved_off_3727_tests.rs`: two profiles lined
//! up on a plane by Constraint1 and held 500 mm apart by Constraint2. While
//! the window asks (`set_constraint_questions`), a change whose result
//! moves a row off that holds now is refused before anything is kept, and
//! `constraint_question` names each set, row, type and moved component;
//! `break_constraints` with the same change keeps it as one undo step with
//! the sets' usual warnings, and undo restores the rows. The same check sees
//! a Move edited, a parameter edit a Move follows, Capture Position, a
//! nested placement and a member a rigid group takes along. Nothing is
//! asked for a move along a free direction, one of both sides together, a
//! copy, a pose, a row already moved off or put back, or without the
//! window asking (scripts, reopening); the Mode refuses first, and
//! Continue does not get past it.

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

/// The refusal of a command, which must be refused.
fn refused(doc: &mut Document<MockKernel>, command: &Value) -> String {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => panic!("{text} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

/// The same change, confirmed: the user's Continue.
fn confirmed(command: &Value) -> Value {
    json!({"cmd": "break_constraints", "command": command})
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

struct Frame {
    doc: Document<MockKernel>,
    frame: OccurrenceUid,
    first: OccurrenceUid,
    second: OccurrenceUid,
    /// Constraint1 (lined up) and Constraint2 (500 mm apart).
    sets: [String; 2],
}

/// A row aligning a plane of the second profile with the same plane of
/// the first.
fn row(plane: &str, offset: f64) -> Value {
    json!({"type": "align", "flip": true, "offset": offset,
           "a": {"occurrence": "Second:1", "geometry": plane},
           "b": {"occurrence": "First:1", "geometry": plane}})
}

/// The frame of mitcad#3727 with both sets satisfied, and the window
/// asking.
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
    run(&mut doc, move_of(second, json!([100.0, -50.0, 0.0])));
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
    let asked = run(
        &mut doc,
        json!({"cmd": "set_constraint_questions", "ask": true}),
    );
    // A command's answer also carries the command report's own fields
    // (`error`, `recomputed`): only the question's fields are compared.
    assert_eq!(asked["ask"], true, "{asked}");
    assert_eq!(asked["breaks"], json!([]), "{asked}");
    let f = Frame {
        doc,
        frame,
        first,
        second,
        sets: [sets[0].clone(), sets[1].clone()],
    };
    assert_at(
        at(&f.doc, f.second),
        [500.0, 0.0, 0.0],
        "the second profile",
    );
    f
}

/// A Move in the frame of `occurrence` by `by` (numbers or expressions).
fn move_of(occurrence: OccurrenceUid, by: Value) -> Value {
    json!({"cmd": "add_feature", "component": "Frame",
           "def": {"type": "move_occurrence", "occurrences": [occurrence.to_string()],
                   "transform": {"type": "translate_xyz",
                                 "x": by[0], "y": by[1], "z": by[2]}}})
}

/// The set of the `joints` query by its uid.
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

fn assert_healthy(doc: &Document<MockKernel>, uid: &str, when: &str) {
    let set = set_json(doc, uid);
    assert_eq!(set["status"], "ok", "{when}: {set}");
    assert_eq!(set["solved"], true, "{when}: {set}");
    for row in set["rows"].as_array().unwrap() {
        assert_eq!(row["holds"], true, "{when}: {set}");
        assert_eq!(row["moved_off_by"], Value::Null, "{when}: {set}");
    }
}

/// The set's only row moved off by `by` (its uid), with its warning.
fn assert_moved_off(doc: &Document<MockKernel>, uid: &str, by: &Value, when: &str) {
    let set = set_json(doc, uid);
    assert_eq!(set["status"], "warning", "{when}: {set}");
    assert_eq!(set["rows"][0]["holds"], false, "{when}: {set}");
    assert_eq!(set["rows"][0]["moved_off_by"], *by, "{when}: {set}");
}

/// The rows asked about, as `constraint_question` gives them: per row its
/// set's name, its number, its type and the occurrences moved.
fn asked(doc: &Document<MockKernel>) -> Vec<(String, u64, String, Vec<String>)> {
    let answer = query(doc, json!({"query": "constraint_question"}));
    assert_eq!(answer["ask"], true, "{answer}");
    answer["breaks"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| {
            (
                b["set_name"].as_str().unwrap().to_owned(),
                b["row"].as_u64().unwrap(),
                b["type"].as_str().unwrap().to_owned(),
                b["occurrences"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|o| o.as_str().unwrap().to_owned())
                    .collect(),
            )
        })
        .collect()
}

fn named(set: &str, row: u64, occurrence: &str) -> (String, u64, String, Vec<String>) {
    (
        set.to_owned(),
        row,
        "align".to_owned(),
        vec![occurrence.to_owned()],
    )
}

/// The refusal says what is wrong in words: no names, no coordinates.
fn assert_in_words(why: &str) {
    assert!(
        why.contains("assembly constraint")
            && (why.contains("holds now") || why.contains("hold now")),
        "{why}"
    );
    for word in ["First", "Second", "Frame", "Constraint", "145", "200", "F1"] {
        assert!(!why.contains(word), "{why}");
    }
}

/// Nothing changed: the profiles where they were, both sets holding, the
/// same undo depth and timeline.
fn assert_unchanged(f: &Frame, depth: usize, features: usize, when: &str) {
    assert_eq!(f.doc.undo_depth(), depth, "{when}");
    assert_eq!(f.doc.features().count(), features, "{when}");
    assert_at(at(&f.doc, f.second), [500.0, 0.0, 0.0], when);
    assert_at(at(&f.doc, f.first), [0.0; 3], when);
    for set in &f.sets {
        assert_healthy(&f.doc, set, when);
    }
}

#[test]
fn the_example_names_both_sets_before_anything_is_kept() {
    let mut f = frame();
    let depth = f.doc.undo_depth();
    let features = f.doc.features().count();
    let command = move_of(f.second, json!([145.0, -200.0, 0.0]));
    let why = refused(&mut f.doc, &command);
    assert_in_words(&why);
    assert!(why.contains("2 rows"), "{why}");
    assert_eq!(
        asked(&f.doc),
        vec![
            named("Constraint1", 1, "Second:1"),
            named("Constraint2", 1, "Second:1"),
        ]
    );
    let answer = query(&f.doc, json!({"query": "constraint_question"}));
    let first = &answer["breaks"][0];
    assert_eq!(first["set"], f.sets[0].as_str(), "{answer}");
    assert_eq!(first["component_name"], "Frame", "{answer}");
    assert_eq!(first["by_name"], "Move2", "{answer}");
    assert_eq!(first["paths"], json!([f.second.to_string()]), "{answer}");
    let message = answer["message"].as_str().unwrap();
    assert!(
        message.contains("2 rows of assembly constraints"),
        "{message}"
    );
    // Cancel: nothing kept, nothing changed.
    assert_unchanged(&f, depth, features, "asked, not confirmed");

    // Continue: kept as one undo step with the sets' warnings.
    let kept = run(&mut f.doc, confirmed(&command));
    assert_eq!(kept["name"], "Move2", "{kept}");
    assert_eq!(f.doc.undo_depth(), depth + 1);
    assert_at(
        at(&f.doc, f.second),
        [645.0, -200.0, 0.0],
        "the moved profile",
    );
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &kept["uid"], "after Continue");
    }
    // The question's rows were the refused command's only.
    assert_eq!(asked(&f.doc), Vec::new());

    // Undo restores both rows.
    f.doc.undo();
    assert_unchanged(&f, depth, features, "after undo");
    // Redo brings the Move back without asking.
    f.doc.redo();
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &kept["uid"], "after redo");
    }
}

#[test]
fn a_captured_position_that_moves_one_row_off_names_that_row() {
    let mut f = frame();
    let depth = f.doc.undo_depth();
    let features = f.doc.features().count();
    let command = json!({"cmd": "add_feature", "component": "Frame",
                         "def": {"type": "capture_position",
                                 "positions": [{"occurrence": f.second.to_string(),
                                                "transform": [[1.0, 0.0, 0.0, 520.0],
                                                              [0.0, 1.0, 0.0, 0.0],
                                                              [0.0, 0.0, 1.0, 0.0]]}]}});
    let why = refused(&mut f.doc, &command);
    assert_in_words(&why);
    assert!(!why.contains("rows"), "one row: {why}");
    assert_eq!(asked(&f.doc), vec![named("Constraint2", 1, "Second:1")]);
    assert_unchanged(&f, depth, features, "asked");
    let kept = run(&mut f.doc, confirmed(&command));
    assert_healthy(&f.doc, &f.sets[0], "after Continue");
    assert_moved_off(&f.doc, &f.sets[1], &kept["uid"], "after Continue");
}

#[test]
fn an_edited_move_and_a_parameter_edit_it_follows_are_asked_about() {
    let mut f = frame();
    run(
        &mut f.doc,
        json!({"cmd": "add_parameter", "name": "reach", "expression": "0 mm"}),
    );
    // Along z, a direction both rows leave free, by a parameter along x
    // that is 0: kept without a question.
    let added = run(&mut f.doc, move_of(f.second, json!(["reach", 0.0, 30.0])));
    let uid = added["uid"].clone();
    assert_eq!(added["error"], Value::Null, "{added}");
    for set in &f.sets {
        assert_healthy(&f.doc, set, "moved along z");
    }
    let depth = f.doc.undo_depth();

    // The parameter edit moves the profile along x: the spacing no longer
    // holds; the lined-up planes do.
    let edit = json!({"cmd": "set_parameter", "name": "reach", "expression": "20 mm"});
    let why = refused(&mut f.doc, &edit);
    assert_in_words(&why);
    assert_eq!(asked(&f.doc), vec![named("Constraint2", 1, "Second:1")]);
    assert_eq!(f.doc.undo_depth(), depth);
    assert_at(at(&f.doc, f.second), [500.0, 0.0, 30.0], "asked");

    // The Move's own edit across both rows names both sets.
    let edited = json!({"cmd": "edit_feature", "uid": uid,
                        "def": {"type": "move_occurrence",
                                "occurrences": [f.second.to_string()],
                                "transform": {"type": "translate_xyz",
                                              "x": 145.0, "y": -200.0, "z": 0.0}}});
    refused(&mut f.doc, &edited);
    let rows = asked(&f.doc);
    assert_eq!(
        rows,
        vec![
            named("Constraint1", 1, "Second:1"),
            named("Constraint2", 1, "Second:1"),
        ]
    );
    assert_eq!(f.doc.undo_depth(), depth);

    // The parameter edit confirmed: one undo step.
    run(&mut f.doc, confirmed(&edit));
    assert_eq!(f.doc.undo_depth(), depth + 1);
    assert_at(at(&f.doc, f.second), [520.0, 0.0, 30.0], "confirmed");
    assert_moved_off(&f.doc, &f.sets[1], &uid, "confirmed");
    assert_healthy(&f.doc, &f.sets[0], "confirmed");
    f.doc.undo();
    for set in &f.sets {
        assert_healthy(&f.doc, set, "after undo");
    }
}

#[test]
fn a_nested_placement_names_the_set_it_moves_off() {
    let mut f = frame();
    // Rows of the root on the profiles through the frame.
    let through = json!({"type": "align", "flip": true, "offset": 0.0,
                         "a": {"occurrence": "Frame:1/Second:1", "geometry": "xy"},
                         "b": {"occurrence": "Frame:1/First:1", "geometry": "xy"}});
    let root = run(
        &mut f.doc,
        json!({"cmd": "add_constraint_set", "component": "C0", "rows": [through]}),
    );
    assert_eq!(root["solved"], true, "{root}");
    let root_name = root["name"].as_str().unwrap().to_owned();
    // A move of the frame moves both sides of every row: not asked.
    let depth = f.doc.undo_depth();
    run(
        &mut f.doc,
        json!({"cmd": "add_feature", "component": "C0",
               "def": {"type": "move_occurrence", "occurrences": [f.frame.to_string()],
                       "transform": {"type": "translate_xyz", "x": 300, "y": 40, "z": 90}}}),
    );
    assert_eq!(f.doc.undo_depth(), depth + 1);
    // Lifting the second profile in the frame moves the root's row off,
    // through the frame; the frame's own sets keep holding.
    let lift = move_of(f.second, json!([0.0, 0.0, 25.0]));
    let why = refused(&mut f.doc, &lift);
    assert_in_words(&why);
    assert_eq!(
        asked(&f.doc),
        vec![named(&root_name, 1, "Frame:1/Second:1")]
    );
    assert_eq!(f.doc.undo_depth(), depth + 1);
    let kept = run(&mut f.doc, confirmed(&lift));
    let root_uid = root["uid"].as_str().unwrap();
    assert_moved_off(&f.doc, root_uid, &kept["uid"], "lifted");
    for set in &f.sets {
        assert_healthy(&f.doc, set, "lifted");
    }
}

#[test]
fn a_member_a_rigid_group_takes_along_is_asked_about() {
    let mut f = frame();
    let (_, third) = f
        .doc
        .create_component(
            Some("Third"),
            Transform::translation([500.0, 100.0, 0.0]),
            false,
        )
        .unwrap();
    let group = run(
        &mut f.doc,
        json!({"cmd": "add_rigid_group", "component": "Frame",
               "occurrences": [f.second.to_string(), third.to_string()]}),
    );
    assert_eq!(group["error"], Value::Null, "{group}");
    for set in &f.sets {
        assert_healthy(&f.doc, set, "grouped");
    }
    let depth = f.doc.undo_depth();
    // A Move of the third component takes the second profile along across
    // the lined-up planes; the spacing along x still holds.
    let command = move_of(third, json!([0.0, 30.0, 0.0]));
    let why = refused(&mut f.doc, &command);
    assert_in_words(&why);
    assert_eq!(asked(&f.doc), vec![named("Constraint1", 1, "Second:1")]);
    assert_eq!(f.doc.undo_depth(), depth);
    assert_at(at(&f.doc, f.second), [500.0, 0.0, 0.0], "asked");
    let kept = run(&mut f.doc, confirmed(&command));
    assert_moved_off(&f.doc, &f.sets[0], &kept["uid"], "confirmed");
    assert_healthy(&f.doc, &f.sets[1], "confirmed");
}

#[test]
fn nothing_is_asked_where_no_row_that_holds_is_moved_off() {
    let mut f = frame();
    let second = f.second;
    // Kept as one undo step each, nothing asked.
    let kept = |doc: &mut Document<MockKernel>, command: Value, what: &str| {
        let depth = doc.undo_depth();
        let answer = run(doc, command);
        assert_eq!(doc.undo_depth(), depth + 1, "{what}: {answer}");
        assert_eq!(asked(doc), Vec::new(), "{what}");
        answer
    };
    // Along a direction both rows leave free.
    kept(
        &mut f.doc,
        move_of(second, json!([0.0, 0.0, 30.0])),
        "along z",
    );
    // A copy across the constrained directions, and a Move of the copy.
    let copy = kept(
        &mut f.doc,
        json!({"cmd": "copy_occurrence", "occurrence": second.to_string(),
               "transform": {"translation": [145.0, -200.0, 0.0]}}),
        "a copy",
    );
    let copy_uid: OccurrenceUid = copy["occurrence"].as_str().unwrap().parse().unwrap();
    kept(
        &mut f.doc,
        move_of(copy_uid, json!([0.0, 80.0, 0.0])),
        "the copy moved",
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "copies");
    }
    // A pose keeps nothing and is never asked about. Second, which the
    // rows hold, is not posed at all: the pose's own refusal, not the
    // question (the pose commands take its path from the root).
    let posed = f.doc.undo_depth();
    let second_path = format!("{}/{}", f.frame, second);
    let why = refused(
        &mut f.doc,
        &json!({"cmd": "pose_occurrence", "occurrence": second_path,
                "by": {"translation": [145.0, -200.0, 0.0]}}),
    );
    assert!(why.contains("is not posed"), "{why}");
    assert_eq!(asked(&f.doc), Vec::new(), "a pose of a held component");
    // Frame, which no row holds and which carries both sides, is posed
    // and taken back without a question or an undo step.
    let frame_path = f.frame.to_string();
    run(
        &mut f.doc,
        json!({"cmd": "pose_occurrence", "occurrence": frame_path,
               "by": {"translation": [145.0, -200.0, 0.0]}}),
    );
    assert_eq!(f.doc.undo_depth(), posed, "a pose");
    assert_eq!(asked(&f.doc), Vec::new(), "a pose");
    run(
        &mut f.doc,
        json!({"cmd": "reset_assembly_pose", "occurrence": frame_path}),
    );
    assert_eq!(f.doc.undo_depth(), posed, "a pose taken back");
    // A row already moved off: the next move off it asks nothing.
    let off = move_of(second, json!([145.0, -200.0, 0.0]));
    refused(&mut f.doc, &off);
    run(&mut f.doc, confirmed(&off));
    kept(
        &mut f.doc,
        move_of(second, json!([10.0, 10.0, 0.0])),
        "already off",
    );
    // One that puts both rows back.
    kept(
        &mut f.doc,
        move_of(second, json!([-155.0, 190.0, 0.0])),
        "put back",
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "put back");
    }
}

#[test]
fn without_the_window_asking_the_change_is_kept_as_before() {
    let mut f = frame();
    run(
        &mut f.doc,
        json!({"cmd": "set_constraint_questions", "ask": false}),
    );
    let moved = run(&mut f.doc, move_of(f.second, json!([145.0, -200.0, 0.0])));
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &moved["uid"], "not asking");
    }
    let answer = query(&f.doc, json!({"query": "constraint_question"}));
    assert_eq!(answer, json!({"ask": false, "breaks": []}), "{answer}");
    // A design opened again asks nothing until the window says so.
    f.doc.undo();
    let text = f.doc.to_json();
    let mut reopened = Document::from_json(&text, MockKernel::default()).unwrap();
    reopened.recompute();
    assert!(!reopened.constraint_questions());
    let moved = run(
        &mut reopened,
        move_of(f.second, json!([145.0, -200.0, 0.0])),
    );
    for set in &f.sets {
        assert_moved_off(&reopened, set, &moved["uid"], "reopened");
    }
}

#[test]
fn the_mode_refuses_first_and_continue_does_not_get_past_it() {
    let mut f = frame();
    run(
        &mut f.doc,
        json!({"cmd": "set_movement_level", "level": "joints"}),
    );
    let depth = f.doc.undo_depth();
    let features = f.doc.features().count();
    let command = move_of(f.second, json!([145.0, -200.0, 0.0]));
    let why = refused(&mut f.doc, &command);
    assert!(why.contains("The Mode is Joints"), "{why}");
    assert_eq!(asked(&f.doc), Vec::new());
    let why = refused(&mut f.doc, &confirmed(&command));
    assert!(why.contains("The Mode is Joints"), "{why}");
    assert_unchanged(&f, depth, features, "refused by the Mode");
    // Back at Full the question is asked again.
    run(
        &mut f.doc,
        json!({"cmd": "set_movement_level", "level": "full"}),
    );
    refused(&mut f.doc, &command);
    assert_eq!(asked(&f.doc).len(), 2);
}

#[test]
fn break_constraints_takes_one_command_of_another_kind() {
    let mut f = frame();
    let command = move_of(f.second, json!([145.0, -200.0, 0.0]));
    let why = refused(
        &mut f.doc,
        &json!({"cmd": "break_constraints", "command": [command.clone()]}),
    );
    assert!(why.contains("one command"), "{why}");
    let why = refused(
        &mut f.doc,
        &json!({"cmd": "break_constraints", "command": confirmed(&command)}),
    );
    assert!(why.contains("not another"), "{why}");
}

#[test]
fn a_move_kept_before_is_not_asked_about_when_the_marker_or_suppression_brings_it_back() {
    let mut f = frame();
    let command = move_of(f.second, json!([145.0, -200.0, 0.0]));
    refused(&mut f.doc, &command);
    let kept = run(&mut f.doc, confirmed(&command));
    let uid = kept["uid"].clone();
    let end = f.doc.features().count();
    // The marker before the Move: the rows hold; rolled forward past it
    // again: kept with no question, the rows moved off as before.
    run(
        &mut f.doc,
        json!({"cmd": "set_marker", "position": end - 1}),
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "the marker before the Move");
    }
    run(&mut f.doc, json!({"cmd": "set_marker", "position": end}));
    assert_eq!(asked(&f.doc), Vec::new(), "the marker rolled forward");
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &uid, "the marker rolled forward");
    }
    // Suppressed and back: no question either.
    run(
        &mut f.doc,
        json!({"cmd": "suppress_feature", "uid": uid, "suppressed": true}),
    );
    for set in &f.sets {
        assert_healthy(&f.doc, set, "the Move suppressed");
    }
    run(
        &mut f.doc,
        json!({"cmd": "suppress_feature", "uid": uid, "suppressed": false}),
    );
    assert_eq!(asked(&f.doc), Vec::new(), "the Move back");
    for set in &f.sets {
        assert_moved_off(&f.doc, set, &uid, "the Move back");
    }
}
