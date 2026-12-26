// SPDX-License-Identifier: MIT
//! One member along a sketch line given another size, with the mock kernel
//! (mitcad#6784): `build_edit` cancelled while the corner it is in keeps
//! its new section leaves nothing of the edit in the design, and Redo
//! offers the step the user had undone before it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::test_support::cancelled_leaves_redo;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{all_ok, command, design, part, place};

/// Two members along the lines of a corner, mitered there; the first one.
fn corner() -> (Document<MockKernel>, Value) {
    let mut doc = design();
    let added = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [500, 0]},
            {"id": "p3", "type": "point", "at": [500, 400]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]}}),
    )
    .unwrap_or_else(|e| panic!("sketch: {e}"));
    let placed = place(
        &mut doc,
        json!({"part": part("p20-rows"),
               "lines": {"curves": [{"sketch": added["uid"]}], "corners": "mitre"}}),
    );
    all_ok(&doc);
    let member = placed["members"][0].clone();
    assert!(member.is_string(), "{placed}");
    (doc, member)
}

#[test]
fn a_members_edit_cancelled_while_its_joints_are_kept_anew_leaves_redo() {
    let (mut doc, member) = corner();
    let edit = json!({"cmd": "build_edit", "component": member, "config": "20x40"});
    // Both the member and the joint at its corner change, in one step.
    let depth = doc.undo_depth();
    command(&mut doc, edit.clone()).unwrap_or_else(|e| panic!("build_edit: {e}"));
    all_ok(&doc);
    assert_eq!(doc.undo_depth(), depth + 1);
    cancelled_leaves_redo(1, || corner().0, |doc| command(doc, edit.clone()));
}
