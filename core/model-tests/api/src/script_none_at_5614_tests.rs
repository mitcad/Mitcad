// SPDX-License-Identifier: MIT
//! A script's `"none"` and `"some"` look in the array at the key path
//! `"at"` of a query's answer (mitcad#5614): a library design checks that
//! the `timeline` query's `features` hold no construction plane shown.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::ScriptApi;

fn run(doc: &mut Document<MockKernel>, script: Value) -> Result<String, String> {
    doc.run_script(&script.to_string())
        .map_err(|e| e.to_string())
}

/// No construction plane shown, as a library design's test checks it.
fn no_plane_shown() -> Value {
    json!({"expect": {"query": {"query": "timeline"}, "at": "features",
                      "none": {"type": "construction_plane", "visible": true}}})
}

#[test]
fn none_and_some_look_in_the_array_at_the_key_path() {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!([
            {"cmd": "add_feature", "uid": "F1", "name": "Socket plane 0",
             "def": {"type": "construction_plane",
                     "definition": {"type": "offset", "plane": "xy", "distance": 5}}},
            {"expect": {"query": {"query": "timeline"}, "at": "features",
                        "some": {"type": "construction_plane", "visible": true}}},
        ]),
    )
    .unwrap();

    // Shown, the plane is found in the timeline's features.
    let error = run(&mut doc, json!([no_plane_shown()])).unwrap_err();
    assert!(
        error.starts_with("steps[0]: expected no element with"),
        "{error}"
    );
    assert!(error.ends_with(", got 1"), "{error}");

    // Hidden, it is not, and `some` finds it hidden.
    run(
        &mut doc,
        json!([
            {"cmd": "set_feature_visible", "uid": "F1", "visible": false},
            no_plane_shown(),
            {"expect": {"query": {"query": "timeline"}, "at": "features",
                        "some": {"type": "construction_plane", "visible": false}}},
        ]),
    )
    .unwrap();
}

#[test]
fn a_key_path_without_an_array_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    let error = run(
        &mut doc,
        json!([{"expect": {"query": {"query": "timeline"}, "at": "marker",
                           "none": {"visible": true}}}]),
    )
    .unwrap_err();
    assert!(
        error.starts_with("steps[0]: expected an array at marker in the answer to"),
        "{error}"
    );
    // `at` alone still keeps or compares a number.
    let error = run(
        &mut doc,
        json!([{"expect": {"query": {"query": "document"}, "at": "features"}}]),
    )
    .unwrap_err();
    assert_eq!(
        error,
        "steps[0]: expected \"keep\" or \"value_kept\" beside \"at\""
    );
}
