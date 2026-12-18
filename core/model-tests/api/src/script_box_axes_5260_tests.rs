// SPDX-License-Identifier: MIT
//! A script's `"min"` and `"max"` box corners with a coordinate left as
//! null (mitcad#5260): that coordinate is not checked, the others are, so
//! a test can check where a body lies across a curve without the extent
//! along it (a sketch text's, which its font's advances decide).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::ScriptApi;

/// A 60 x 40 rectangle on XY extruded 20 (Body1): the mock kernel's body
/// is its box, from (0, 0, 0) to (60, 40, 20).
fn block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 60, "height": 40},
            {"cmd": "add_feature", "def": {"type": "extrude",
                "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
                "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    )
    .unwrap();
    doc
}

fn run(doc: &mut Document<MockKernel>, script: Value) -> Result<String, String> {
    doc.run_script(&script.to_string())
        .map_err(|e| e.to_string())
}

#[test]
fn a_null_coordinate_of_a_box_corner_is_not_checked() {
    let mut doc = block();
    run(
        &mut doc,
        json!([
            {"expect": {"body": "Body1", "min": [0, 0, 0], "max": [60, 40, 20]}},
            {"expect": {"body": "Body1", "min": [null, 0, null], "max": [60, null, 20]}},
            {"expect": {"body": "Body1", "max": [null, null, null]}},
        ]),
    )
    .unwrap();

    // A coordinate given is still checked, and the failure writes the
    // unchecked ones as `any`.
    let error = run(
        &mut doc,
        json!([{"expect": {"body": "Body1", "max": [null, 41, null]}}]),
    )
    .unwrap_err();
    assert_eq!(
        error,
        "steps[0]: expected Body1 to have bounding box max [any, 41.0, any], \
         got [60.0, 40.0, 20.0]"
    );
}
