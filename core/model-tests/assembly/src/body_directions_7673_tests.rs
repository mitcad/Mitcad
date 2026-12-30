// SPDX-License-Identifier: MIT
//! A body's grain direction and its direction down onto the print bed
//! follow the body through the features that move it (mitcad#7673), on the
//! mock kernel, whose bodies keep their boxes through a move.
//!
//! A board turned by a Move/Copy and an Align has both along the same edges
//! after each, also when one of them is suppressed, edited, deleted or
//! after the timeline marker, and when its history is discarded; a
//! direction set after a move is as set. A design saved before that shows
//! the directions it showed, and they follow the board from the next edit.
//! A pasted board turned in the Move/Copy that Paste opens keeps its grain.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, PrintOrientation};
use mitcad_model_api::DocumentApi;

/// The design file's list of the directions kept as before the moves.
const LISTED: &str = "directions_before_moves";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A design with a board 40 × 10 × 5 along X, Y and Z.
fn board() -> (Document<MockKernel>, BodyUid) {
    let kernel = MockKernel::default();
    kernel.data_holds_bounds.set(true);
    let mut doc = Document::new(kernel);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (doc, BodyUid::new(uid, 0))
}

fn add(doc: &mut Document<MockKernel>, feature: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(feature), None).unwrap().uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    uid
}

/// A Move/Copy of the body about the Z axis.
fn turn_about_z(body: BodyUid, angle: &str) -> Value {
    json!({"type": "move", "bodies": [body.to_string()],
           "transform": {"type": "rotate", "axis": "z", "angle": angle}})
}

fn set_grain(doc: &mut Document<MockKernel>, body: BodyUid, along: [f64; 3]) {
    command(
        doc,
        json!({"cmd": "set_body_grain", "uid": body.to_string(), "along": along}),
    );
}

/// How long the body is along a direction, which runs along an axis.
fn length_along(doc: &Document<MockKernel>, body: BodyUid, direction: [f64; 3]) -> f64 {
    let bounds = doc.body_shape(body).unwrap().bounds.unwrap();
    let axis = (0..3)
        .find(|i| (direction[*i].abs() - 1.0).abs() < 1e-9)
        .unwrap_or_else(|| panic!("{direction:?} runs along no axis"));
    (bounds.max[axis] - bounds.min[axis]).round()
}

#[track_caller]
fn assert_near(is: [f64; 3], expected: [f64; 3]) {
    let near = (0..3).all(|i| (is[i] - expected[i]).abs() < 1e-9);
    assert!(near, "{is:?} is not {expected:?}");
}

#[track_caller]
fn assert_grain(doc: &Document<MockKernel>, body: BodyUid, expected: [f64; 3]) {
    assert_near(doc.body_own_grain(body).expect("a grain"), expected);
}

#[track_caller]
fn assert_down(doc: &Document<MockKernel>, body: BodyUid, expected: [f64; 3]) {
    let Some(PrintOrientation::Down(down)) = doc.print_orientation(body) else {
        panic!("no direction down");
    };
    assert_near(down, expected);
}

#[test]
fn a_boards_directions_follow_it_through_its_moves() {
    let (mut doc, board) = board();
    // The grain across the board, and one of its ends down.
    set_grain(&mut doc, board, [0.0, 1.0, 0.0]);
    command(
        &mut doc,
        json!({"cmd": "set_print_orientation", "uid": board.to_string(), "down": [1, 0, 0]}),
    );
    let turned = add(&mut doc, turn_about_z(board, "90 deg"));
    assert_grain(&doc, board, [-1.0, 0.0, 0.0]);
    assert_down(&doc, board, [0.0, 1.0, 0.0]);
    let aligned = add(
        &mut doc,
        json!({"type": "align", "bodies": [board.to_string()],
               "from": {"type": "axis", "axis": "y"}, "to": {"type": "axis", "axis": "z"}}),
    );
    assert_grain(&doc, board, [-1.0, 0.0, 0.0]);
    assert_down(&doc, board, [0.0, 0.0, 1.0]);
    assert_eq!(length_along(&doc, board, [-1.0, 0.0, 0.0]), 10.0);
    assert_eq!(length_along(&doc, board, [0.0, 0.0, 1.0]), 40.0);
    // The first ones again without the moves.
    doc.set_suppressed_many(&[turned, aligned], true).unwrap();
    assert_grain(&doc, board, [0.0, 1.0, 0.0]);
    assert_down(&doc, board, [1.0, 0.0, 0.0]);
    doc.undo();

    // Set after the moves, along the board: as set, and on that edge when a
    // move goes.
    set_grain(&mut doc, board, [0.0, 0.0, 1.0]);
    assert_grain(&doc, board, [0.0, 0.0, 1.0]);
    doc.set_suppressed(aligned, true).unwrap();
    assert_grain(&doc, board, [0.0, 1.0, 0.0]);
    assert_eq!(length_along(&doc, board, [0.0, 1.0, 0.0]), 40.0);
    assert_down(&doc, board, [0.0, 1.0, 0.0]);

    // The move edited, before the marker again and after it.
    doc.edit_feature(turned, &def(turn_about_z(board, "180 deg")))
        .unwrap();
    assert_down(&doc, board, [-1.0, 0.0, 0.0]);
    let end = doc.features().count();
    doc.set_marker(end - 2).unwrap();
    assert_down(&doc, board, [1.0, 0.0, 0.0]);
    doc.set_marker(end).unwrap();
    assert_down(&doc, board, [-1.0, 0.0, 0.0]);

    // Without its history the board lies as it did, and so do they.
    command(&mut doc, json!({"cmd": "discard_history"}));
    let frozen = doc.bodies()[0].uid;
    assert_ne!(frozen, board);
    assert_down(&doc, frozen, [-1.0, 0.0, 0.0]);
    assert_eq!(length_along(&doc, frozen, [-1.0, 0.0, 0.0]), 40.0);
    doc.undo();

    doc.delete_feature(turned, false).unwrap();
    assert_down(&doc, board, [1.0, 0.0, 0.0]);
}

#[test]
fn a_design_saved_before_keeps_its_directions_until_the_next_move() {
    let (mut doc, board) = board();
    set_grain(&mut doc, board, [0.0, 1.0, 0.0]);
    let turned = add(&mut doc, turn_about_z(board, "90 deg"));
    // The file says that the grain follows the board.
    let saved = doc.to_json();
    let mut file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file[LISTED], json!({board.to_string(): ["grain"]}));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_grain(&opened, board, [-1.0, 0.0, 0.0]);

    // Saved before mitcad#7673, the grain was shown as it was set, whatever
    // turned the board, and is so until something is edited.
    file.as_object_mut().unwrap().remove(LISTED);
    let mut older = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    older.recompute();
    assert_grain(&older, board, [0.0, 1.0, 0.0]);
    let again: Value = serde_json::from_str(&older.to_json()).unwrap();
    assert_eq!(again.get(LISTED), None);
    // The next move turns it from there; undone, it is as it was.
    add(&mut older, turn_about_z(board, "90 deg"));
    assert_grain(&older, board, [-1.0, 0.0, 0.0]);
    older.set_suppressed(turned, true).unwrap();
    assert_grain(&older, board, [0.0, 1.0, 0.0]);
    older.undo();
    older.undo();
    assert_grain(&older, board, [0.0, 1.0, 0.0]);
}

#[test]
fn a_pasted_board_turned_where_it_is_placed_keeps_its_grain() {
    let (source, copied) = board();
    let answer = source
        .query(
            &json!({"query": "copy_bodies", "bodies": [{"body": copied.to_string()}]}).to_string(),
        )
        .unwrap();
    let copied: Value = serde_json::from_str(&answer).unwrap();

    let kernel = MockKernel::default();
    kernel.data_holds_bounds.set(true);
    let mut doc = Document::new(kernel);
    let pasted = command(
        &mut doc,
        json!({"cmd": "paste_bodies", "bodies": copied["bodies"]}),
    );
    let pasted: BodyUid = pasted["bodies"][0].as_str().unwrap().parse().unwrap();
    // Across the board, as the design copied from may give it.
    set_grain(&mut doc, pasted, [0.0, 1.0, 0.0]);
    // What Paste opens: a free Move/Copy on the pasted body.
    add(
        &mut doc,
        json!({"type": "move", "bodies": [pasted.to_string()],
               "transform": {"type": "free_values", "x": 100, "y": 0, "z": 0, "x_angle": 0,
                             "y_angle": 0, "z_angle": "90 deg", "pivot": [20, 5, 2.5]}}),
    );
    let grain = doc.body_own_grain(pasted).expect("a grain");
    assert_eq!(length_along(&doc, pasted, grain), 10.0, "{grain:?}");
    assert_near(grain, [-1.0, 0.0, 0.0]);
}
