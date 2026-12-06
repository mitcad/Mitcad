// SPDX-License-Identifier: MIT
//! Casework (mitcad#2604, step 3) through the JSON api with the mock
//! kernel: a casework whose sizes do not hold its panels, or with a field
//! its type does not use, is refused in words and leaves nothing (no
//! component, parameter, feature or undo step), even when the refusal comes
//! after its component and parameters were made. What a casework plans
//! (its panels, their expressions and joints) is tested in
//! `core/model-api/src/casework.rs`; the panels and joints with OCCT, with
//! exact volumes and a size changed afterwards, in `cli.casework`
//! (`tools/cli/tests/casework.json`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The refusal of a command, which must leave the design as it was.
fn refused(value: Value) -> String {
    let mut doc = Document::new(MockKernel::default());
    let (features, components, depth) = (
        doc.features().count(),
        doc.assembly().components.len(),
        doc.undo_depth(),
    );
    let parameters = doc.parameters().len();
    let error = doc
        .command(&value.to_string())
        .expect_err("refused")
        .to_string();
    assert_eq!(doc.features().count(), features, "{error}");
    assert_eq!(doc.assembly().components.len(), components, "{error}");
    assert_eq!(doc.parameters().len(), parameters, "{error}");
    assert_eq!(doc.undo_depth(), depth, "{error}");
    error
}

#[test]
fn sizes_that_do_not_hold_the_panels_are_refused_and_leave_nothing() {
    for (value, words) in [
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 30, "depth": 300,
                   "height": 600}),
            "the cabinet must be wider than its two sides are thick",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 80, "shelves": 3}),
            "the cabinet is too low for its top, bottom and shelves",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 600, "joint_depth": 18}),
            "the joints must be shallower than the panels are thick",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 150, "shelf_joint": "pins", "shelves": 1}),
            "the cabinet is too low for rows of shelf pins",
        ),
        (
            json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 15,
                   "height": 80}),
            "the box must be deeper than its front and back are thick",
        ),
        (
            json!({"cmd": "add_casework", "type": "box", "width": 200, "depth": 120,
                   "height": 16, "lid": "sliding"}),
            "the sliding lid's groove meets the bottom: make the box higher",
        ),
        (
            json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                   "height": 150, "slide_clearance": -1}),
            "the room for the slides must not be negative",
        ),
        (
            json!({"cmd": "add_casework", "type": "drawer", "width": 400, "depth": 450,
                   "height": 150, "lid": "sliding"}),
            "a drawer does not use the field lid",
        ),
        // Four drawers in 100 mm: each box (100 - 36) / 4 - 10 = 6 high,
        // too low for its bottom in a groove (mitcad#2604, step 3).
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 100, "drawers": 4}),
            "the drawer is too low for its bottom",
        ),
        (
            json!({"cmd": "add_casework", "type": "cabinet", "width": 600, "depth": 300,
                   "height": 600, "drawers": 2, "door_gap": -1}),
            "the gap round the drawer fronts must not be negative",
        ),
    ] {
        let error = refused(value.clone());
        assert!(
            error.contains(words),
            "{value}: expected {words:?}, got {error:?}"
        );
    }
}

#[test]
fn a_casework_reads_its_type_and_sizes() {
    let error = refused(
        json!({"cmd": "add_casework", "type": "wardrobe", "width": 1,
                               "depth": 1, "height": 1}),
    );
    assert!(error.contains("unknown variant `wardrobe`"), "{error}");
    let error = refused(json!({"cmd": "add_casework", "type": "box", "width": 200,
                               "height": 80}));
    assert!(error.contains("missing field `depth`"), "{error}");
}
