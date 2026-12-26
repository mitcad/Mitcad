// SPDX-License-Identifier: MIT
//! Profile's Along sketch lines cancelled after its first step, and the
//! edit of such a frame, with the mock kernel (mitcad#6778): nothing of it
//! stays, though the monitor that cancelled it is still cancelled, and Redo
//! offers the step the user had undone before it, none of its own.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::test_support::cancelled_leaves_redo;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{all_ok, command, design, part};

/// A design with a sketch (F1) of two lines that meet in a corner.
fn lines() -> Document<MockKernel> {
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
    assert_eq!(added["uid"], "F1", "{added}");
    doc
}

fn place(doc: &mut Document<MockKernel>) -> Result<Value, String> {
    command(
        doc,
        json!({"cmd": "build_place", "part": part("p20-rows"),
               "lines": {"curves": [{"sketch": "F1"}], "corners": "mitre"}}),
    )
}

#[test]
fn a_placing_along_lines_that_is_cancelled_leaves_redo() {
    cancelled_leaves_redo(4, lines, place);
}

/// Both members in another size and their corner treated anew.
#[test]
fn an_edit_of_a_frame_along_lines_that_is_cancelled_leaves_redo() {
    let placed = || {
        let mut doc = lines();
        place(&mut doc).unwrap_or_else(|e| panic!("build_place: {e}"));
        all_ok(&doc);
        doc
    };
    cancelled_leaves_redo(4, placed, |doc| {
        let frame = doc
            .assembly()
            .components
            .iter()
            .find(|c| c.name == "Frame 1")
            .expect("the frame's own component")
            .uid;
        command(
            doc,
            json!({"cmd": "build_edit", "component": frame, "config": "20x40",
                   "corners": "butt"}),
        )
    });
}
