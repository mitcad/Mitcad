// SPDX-License-Identifier: MIT
//! A board's grain direction and its direction down onto the print bed turn
//! with its shape where a command takes the board into the coordinates of
//! another component (mitcad#7678), on the mock kernel: Discard History with
//! Flatten and Save Component as Design with Replace, of a rack that holds
//! the board's component placed a quarter turn; Move Features into an
//! existing component placed a quarter turn; and the copy of a board that
//! Save Component as Design freezes, which the component's own Move turns.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, PrintOrientation};
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn new_design() -> Doc {
    let kernel = MockKernel::default();
    kernel.data_holds_bounds.set(true);
    Document::new(kernel)
}

/// A quarter turn about Z: X goes to Y, and Y to -X.
fn quarter_turn() -> Transform {
    Transform {
        linear: [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]],
        translation: [100.0, 0.0, 0.0],
    }
}

/// A board 40 × 10 × 5 along the active component's X, Y and Z, its grain
/// across it (Y) and one of its ends (+X) down on the bed.
fn board(doc: &mut Doc) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(40.0), &num(10.0))
        .unwrap()
        .region;
    let made = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    let board = BodyUid::new(made.uid, 0);
    run(
        doc,
        json!({"cmd": "set_body_grain", "uid": board, "along": [0, 1, 0]}),
    );
    run(
        doc,
        json!({"cmd": "set_print_orientation", "uid": board, "down": [1, 0, 0]}),
    );
    board
}

/// `Rack` with `Shelf` placed in it a quarter turn, a board in `Shelf`.
fn rack() -> Doc {
    let mut doc = new_design();
    doc.create_component(Some("Rack"), Transform::IDENTITY, true)
        .unwrap();
    doc.create_component(Some("Shelf"), quarter_turn(), true)
        .unwrap();
    board(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc
}

/// The design's only body has these directions, the grain across it and the
/// direction down along it.
#[track_caller]
fn assert_directions(doc: &Doc, grain: [f64; 3], down: [f64; 3]) {
    let bodies = doc.bodies();
    assert_eq!(bodies.len(), 1);
    let body = bodies[0].uid;
    let bounds = doc.body_shape(body).unwrap().bounds.unwrap();
    let size: [f64; 3] = std::array::from_fn(|i| bounds.max[i] - bounds.min[i]);
    let Some(PrintOrientation::Down(is_down)) = doc.print_orientation(body) else {
        panic!("no direction down");
    };
    let is_grain = doc.body_own_grain(body).expect("a grain");
    for (is, expected, long) in [(is_grain, grain, 10.0), (is_down, down, 40.0)] {
        let near = (0..3).all(|i| (is[i] - expected[i]).abs() < 1e-9);
        assert!(near, "{is:?} is not {expected:?}");
        let along: f64 = (0..3).map(|i| size[i] * is[i].abs()).sum();
        assert!((along - long).abs() < 1e-6, "{is:?} runs along {along} mm");
    }
}

#[test]
fn a_flattened_board_keeps_its_directions_along_its_edges() {
    let mut doc = rack();
    run(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Rack", "flatten": true}),
    );
    assert_directions(&doc, [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
}

#[test]
fn a_replaced_component_s_board_keeps_its_directions_along_its_edges() {
    let dir = unique_temp_dir("7678-replaced");
    let mut doc = rack();
    let saved = run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Rack",
               "path": dir.join("Rack.mitcad"), "base": dir, "replace": true}),
    );
    assert_eq!(saved["replaced"], true, "{saved}");
    assert_directions(&doc, [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    remove_temp(&dir);
}

#[test]
fn moved_features_make_a_board_with_its_directions_along_its_edges() {
    let mut doc = new_design();
    let (bin, occurrence) = doc
        .create_component(Some("Bin"), quarter_turn(), false)
        .unwrap();
    let board = board(&mut doc);
    run(
        &mut doc,
        json!({"cmd": "move_to_component", "bodies": [board],
               "destination": {"kind": "existing", "component": bin,
                               "occurrence": occurrence}}),
    );
    assert_eq!(doc.body_component(board), Some(bin));
    // The turn back: X goes to -Y, and Y to X.
    assert_directions(&doc, [1.0, 0.0, 0.0], [0.0, -1.0, 0.0]);
    doc.undo();
    assert_directions(&doc, [0.0, 1.0, 0.0], [1.0, 0.0, 0.0]);
}

#[test]
fn a_frozen_board_is_turned_once_by_the_move_after_it() {
    let dir = unique_temp_dir("7678-frozen");
    let mut doc = new_design();
    let board = board(&mut doc);
    // The component's board is the root's until the component is saved.
    let component = doc.components_from_bodies(&[board]).unwrap()[0].1;
    doc.activate_component(component).unwrap();
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {
            "type": "move", "bodies": [board],
            "transform": {"type": "rotate", "axis": "z", "angle": "90 deg"}}}),
    );
    assert_directions(&doc, [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    let path = dir.join("Board.mitcad");
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": component,
               "path": path, "base": dir}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    opened.recompute();
    assert_directions(&opened, [-1.0, 0.0, 0.0], [0.0, 1.0, 0.0]);
    remove_temp(&dir);
}
