// SPDX-License-Identifier: MIT
//! A whole sketch edit merged into one undo step keeps its work steps
//! (mitcad#4790): `merge_undo` with `sketch_steps: false` merges the undo
//! steps only, as Finish Sketch and Cancel Sketch do, and leaves a step
//! per tool; without the field (or with true) the steps recorded after its
//! depth become one, as a tool's several commands do (mitcad#1750).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The `sketch` query's steps of F1 as (id, kind).
fn steps(doc: &Document<MockKernel>) -> Vec<(Option<String>, Option<String>)> {
    let query = json!({"query": "sketch", "uid": "F1"});
    let sketch: Value = serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap();
    sketch["steps"]
        .as_array()
        .map(|steps| {
            steps
                .iter()
                .map(|step| {
                    (
                        step["id"].as_str().map(str::to_owned),
                        step["kind"].as_str().map(str::to_owned),
                    )
                })
                .collect()
        })
        .unwrap_or_default()
}

fn document_undo(doc: &Document<MockKernel>) -> Value {
    let query = json!({"query": "document"});
    let document: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    document["undo"].clone()
}

/// A new sketch and two tools in it (a rectangle, a circle): the depth
/// before the tools.
fn two_tools(doc: &mut Document<MockKernel>) -> usize {
    command(doc, json!({"cmd": "sketch.create"}));
    let depth = doc.undo_depth();
    command(
        doc,
        json!({"cmd": "sketch.rectangle", "sketch": "F1", "mode": "two_point",
               "a": [0, 0], "b": [20, 10]}),
    );
    command(
        doc,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [40, 0], "radius": 5}),
    );
    assert_eq!(doc.undo_depth(), depth + 2);
    depth
}

#[test]
fn a_sketch_edit_merged_without_its_steps_keeps_a_step_per_tool() {
    let mut d = Document::new(MockKernel::default());
    let depth = two_tools(&mut d);
    let recorded = steps(&d);
    assert_eq!(recorded.len(), 2, "{recorded:?}");
    let answer = command(
        &mut d,
        json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1",
               "sketch_steps": false}),
    );
    // One undo step under the edit's name, the two steps as recorded.
    assert_eq!(answer["undo_depth"], depth + 1);
    assert_eq!(document_undo(&d), "Edit Sketch1");
    let kept = steps(&d);
    assert_eq!(kept, recorded);
    assert_eq!(kept[0].1.as_deref(), Some("rectangle"));
    assert_eq!(kept[1].1.as_deref(), Some("circle"));
    // One undo takes the whole edit back, redo brings both steps back.
    let undone = command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(undone["label"], "Edit Sketch1");
    assert!(steps(&d).is_empty());
    command(&mut d, json!({"cmd": "redo"}));
    assert_eq!(steps(&d), recorded);
}

#[test]
fn a_merge_without_the_field_or_with_true_makes_one_step() {
    for field in [None, Some(true)] {
        let mut d = Document::new(MockKernel::default());
        let depth = two_tools(&mut d);
        let first = steps(&d)[0].clone();
        let mut merge = json!({"cmd": "merge_undo", "depth": depth, "label": "Rectangle"});
        if let Some(value) = field {
            merge["sketch_steps"] = json!(value);
        }
        command(&mut d, merge);
        let merged = steps(&d);
        assert_eq!(merged.len(), 1, "{field:?}: {merged:?}");
        // The first one's id and kind (mitcad#1750).
        assert_eq!(merged[0], first, "{field:?}");
        assert_eq!(d.undo_depth(), depth + 1);
    }
}
