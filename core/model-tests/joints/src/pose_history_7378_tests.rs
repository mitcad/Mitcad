// SPDX-License-Identifier: MIT
//! The history of the poses that drags gave (mitcad#7378, GitHub
//! mitcad/Mitcad#2013): a drag of a component that no joint holds is taken
//! back and made again as the application's Undo and Redo do it, in the
//! order it was made in among the design's own steps, and is still no step
//! of the design.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn document(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(&doc.query(r#"{"query": "document"}"#).unwrap()).unwrap()
}

/// Undo as the application runs it: the newest change, a drag's pose or the
/// design's step.
fn undo(doc: &mut Document<MockKernel>) -> Value {
    let pose = document(doc)["pose_undo"].is_u64();
    run(doc, json!({"cmd": if pose { "undo_pose" } else { "undo" }}))
}

fn redo(doc: &mut Document<MockKernel>) -> Value {
    let pose = document(doc)["pose_redo"].is_u64();
    run(doc, json!({"cmd": if pose { "redo_pose" } else { "redo" }}))
}

fn drag(doc: &mut Document<MockKernel>, occurrences: &[&str], by: Vec3) -> Value {
    run(
        doc,
        json!({"cmd": "pose_occurrences", "occurrences": occurrences, "by": {"translation": by}}),
    )
}

fn create(doc: &mut Document<MockKernel>, name: &str, at: Vec3) {
    run(
        doc,
        json!({"cmd": "create_component", "name": name, "activate": false,
               "transform": {"translation": at}}),
    );
}

/// Where the occurrence `name` is shown; None when there is none.
fn at(doc: &Document<MockKernel>, name: &str) -> Option<Vec3> {
    let path = doc.assembly().find_path(name)?;
    Some(doc.placement(*path.last()?)?.translation)
}

#[track_caller]
fn assert_at(doc: &Document<MockKernel>, name: &str, wanted: Vec3) {
    let found = at(doc, name).unwrap_or_else(|| panic!("no {name}"));
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{name}: {found:?}, not {wanted:?}"
    );
}

/// Arm at x 20 and Base at x -20, held by nothing, saved.
fn rig() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    create(&mut doc, "Arm", [20.0, 0.0, 0.0]);
    create(&mut doc, "Base", [-20.0, 0.0, 0.0]);
    doc.mark_saved();
    doc
}

#[test]
fn ten_drags_and_the_designs_steps_go_back_and_forth_in_the_order_they_were_made() {
    let mut doc = rig();
    let (depth, features) = (doc.undo_depth(), doc.features().count());
    // Ten drags, each a step further along y.
    let y = |drags: u32| f64::from(drags * (drags + 1) / 2);
    for i in 1..=10_u32 {
        let answer = drag(&mut doc, &["Arm:1"], [0.0, f64::from(i), 0.0]);
        assert!(answer["step"].is_u64(), "{answer}");
        assert_at(&doc, "Arm:1", [20.0, y(i), 0.0]);
    }
    for i in (0..10).rev() {
        assert_eq!(undo(&mut doc)["label"], "Pose Arm:1");
        assert_at(&doc, "Arm:1", [20.0, y(i), 0.0]);
    }
    // As before the first: not posed, its Assembly Pose off.
    let arm = *doc.assembly().find_path("Arm:1").unwrap().last().unwrap();
    let state = doc.assembly_pose(arm);
    assert!(!state.on && !state.posed, "{state:?}");
    assert_eq!(document(&doc).get("pose_undo"), None);
    for i in 1..=10 {
        redo(&mut doc);
        assert_at(&doc, "Arm:1", [20.0, y(i), 0.0]);
    }
    assert_eq!(document(&doc).get("pose_redo"), None);
    // None of it is the design's.
    assert_eq!(doc.undo_depth(), depth);
    assert_eq!(doc.features().count(), features);
    assert!(!doc.is_modified());

    // An edit and a drag after them: the newest goes first, both ways.
    create(&mut doc, "Cover", [0.0, 0.0, 30.0]);
    drag(&mut doc, &["Cover:1"], [5.0, 0.0, 0.0]);
    undo(&mut doc);
    assert_at(&doc, "Cover:1", [0.0, 0.0, 30.0]);
    undo(&mut doc);
    assert_eq!(at(&doc, "Cover:1"), None);
    assert_at(&doc, "Arm:1", [20.0, y(10), 0.0]);
    undo(&mut doc);
    assert_at(&doc, "Arm:1", [20.0, y(9), 0.0]);
    redo(&mut doc);
    assert_at(&doc, "Arm:1", [20.0, y(10), 0.0]);
    assert_eq!(at(&doc, "Cover:1"), None);
    redo(&mut doc);
    assert_at(&doc, "Cover:1", [0.0, 0.0, 30.0]);
    redo(&mut doc);
    assert_at(&doc, "Cover:1", [5.0, 0.0, 30.0]);

    // A new drag drops the drags to make again, not the design's step.
    undo(&mut doc);
    undo(&mut doc);
    drag(&mut doc, &["Base:1"], [0.0, 1.0, 0.0]);
    redo(&mut doc);
    assert_at(&doc, "Cover:1", [0.0, 0.0, 30.0]);
    let now = document(&doc);
    assert_eq!((now.get("pose_redo"), &now["redo"]), (None, &Value::Null));
    // A new edit drops both.
    undo(&mut doc);
    undo(&mut doc);
    assert_at(&doc, "Base:1", [-20.0, 0.0, 0.0]);
    create(&mut doc, "Lid", [0.0, 0.0, 0.0]);
    let now = document(&doc);
    assert_eq!((now.get("pose_redo"), &now["redo"]), (None, &Value::Null));
}

#[test]
fn a_drag_of_several_is_one_step_and_never_moves_what_was_posed_otherwise_since() {
    let mut doc = rig();
    drag(&mut doc, &["Arm:1"], [0.0, 10.0, 0.0]);
    // A posed and an unposed one together: each back to what it was.
    drag(&mut doc, &["Arm:1", "Base:1"], [0.0, 0.0, 5.0]);
    assert_eq!(undo(&mut doc)["label"], "Pose Arm:1, Base:1");
    assert_at(&doc, "Arm:1", [20.0, 10.0, 0.0]);
    assert_at(&doc, "Base:1", [-20.0, 0.0, 0.0]);
    let base = *doc.assembly().find_path("Base:1").unwrap().last().unwrap();
    assert!(!doc.assembly_pose(base).posed);
    redo(&mut doc);
    assert_at(&doc, "Arm:1", [20.0, 10.0, 5.0]);
    assert_at(&doc, "Base:1", [-20.0, 0.0, 5.0]);

    // Reset Pose of one: Undo puts the other back alone, and the first
    // one's earlier drag is passed over.
    run(
        &mut doc,
        json!({"cmd": "reset_assembly_pose", "occurrence": "Arm:1"}),
    );
    assert_eq!(undo(&mut doc)["label"], "Pose Base:1");
    assert_at(&doc, "Arm:1", [20.0, 0.0, 0.0]);
    assert_at(&doc, "Base:1", [-20.0, 0.0, 0.0]);
    assert_eq!(document(&doc).get("pose_undo"), None);

    // Released where it started: nothing is posed, no step.
    let answer = drag(&mut doc, &["Base:1"], [0.0, 0.0, 0.0]);
    assert_eq!(answer["step"], Value::Null);
    assert!(!doc.assembly_pose(base).posed);

    // The warning's button takes its drag back after an edit too: out of
    // turn, with nothing left of it for Undo or Redo.
    let step = drag(&mut doc, &["Base:1"], [0.0, 3.0, 0.0])["step"].clone();
    create(&mut doc, "Cover", [0.0, 0.0, 30.0]);
    let taken = run(&mut doc, json!({"cmd": "undo_pose", "step": step}));
    assert_eq!(taken["label"], "Pose Base:1");
    assert_at(&doc, "Base:1", [-20.0, 0.0, 0.0]);
    undo(&mut doc);
    assert_eq!(at(&doc, "Cover:1"), None);
    let now = document(&doc);
    assert_eq!((now.get("pose_undo"), now.get("pose_redo")), (None, None));

    // One of them refused: none is posed, no step.
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1", "grounded": true}),
    );
    let refused = json!({"cmd": "pose_occurrences", "occurrences": ["Arm:1", "Base:1"],
                         "by": {"translation": [0, 1, 0]}});
    assert!(doc.command(&refused.to_string()).is_err());
    assert_at(&doc, "Arm:1", [20.0, 0.0, 0.0]);
    assert_eq!(document(&doc).get("pose_undo"), None);
}

#[test]
fn a_component_deleted_and_brought_back_is_where_it_was_posed_and_its_drag_goes_back_next() {
    let mut doc = rig();
    drag(&mut doc, &["Arm:1"], [0.0, 10.0, 0.0]);
    run(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": "Arm:1"}),
    );
    assert_eq!(at(&doc, "Arm:1"), None);
    undo(&mut doc);
    assert_at(&doc, "Arm:1", [20.0, 10.0, 0.0]);
    assert_eq!(undo(&mut doc)["label"], "Pose Arm:1");
    assert_at(&doc, "Arm:1", [20.0, 0.0, 0.0]);
}
