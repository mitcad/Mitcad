// SPDX-License-Identifier: MIT
//! Callouts on threads in bodies scaled after them (mitcad#7249), with the
//! mock kernel: a tapped hole's and a Thread feature's give the size and the
//! length the thread has in the scaled body, as the `threads` query lists
//! them.

use serde_json::{Value, json};

use mitcad_model::test_support::block;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

#[track_caller]
fn add(doc: &mut Document<MockKernel>, def: &Value) {
    let command = json!({"cmd": "add_feature", "def": def});
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let uid = doc.features().last().expect("the feature").uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{def}");
}

fn scale(doc: &mut Document<MockKernel>, body: &str, factor: f64) {
    add(
        doc,
        &json!({"type": "scale", "bodies": [body],
                "point": {"type": "fixed", "point": [0, 0, 0]},
                "scale": {"type": "uniform", "factor": factor}}),
    );
}

/// The lines of a hole callout on `face` of `body`, as one text.
#[track_caller]
fn lines(doc: &mut Document<MockKernel>, body: &str, face: &str) -> String {
    let command = json!({"cmd": "add_annotation", "kind": "hole_callout",
                         "a": {"body": body, "face": face}});
    let added = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let added: Value = serde_json::from_str(&added).unwrap();
    let all = doc
        .query(&json!({"query": "annotations"}).to_string())
        .unwrap();
    let all: Value = serde_json::from_str(&all).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == added["name"])
        .unwrap_or_else(|| panic!("no annotation {added}"))["label"]["lines"]
        .to_string()
}

/// An M10 hole through a 60 × 40 × 20 block, its thread 5 long.
#[test]
fn a_tapped_holes_callout_gives_the_thread_of_the_scaled_body() {
    for (factor, size, depth) in [(1.6, "M16x2 - 6H", "↧ 8"), (1.0, "M10x1.5 - 6H", "↧ 5")] {
        let mut doc = block().doc;
        doc.kernel().measures_selections.set(true);
        add(
            &mut doc,
            &json!({"type": "hole",
                "placement": {"type": "face", "body": "F2.b0", "face": TOP,
                              "points": [[8, 20, 20]]},
                "diameter": 8.5, "extent": {"type": "through_all"},
                "thread": {"designation": "M10", "class": "6H", "length": 5}}),
        );
        if factor != 1.0 {
            scale(&mut doc, "F2.b0", factor);
        }
        let written = lines(&mut doc, "F2.b0", "F3:hole0.wall");
        assert!(
            written.contains(size) && written.contains(depth),
            "{factor}: {written}"
        );
    }
}

/// An M10 Thread feature 5 long on a round bar; scaled by 1.02, for a
/// material that shrinks, it is the M10 it was.
#[test]
fn a_thread_features_callout_gives_the_thread_of_the_scaled_body() {
    for (factor, wanted) in [(1.6, "M16x2 - 6g ↧ 8"), (1.02, "M10x1.5 - 6g ↧ 5.1")] {
        let mut doc = Document::new(MockKernel::default());
        doc.kernel().measures_selections.set(true);
        add(
            &mut doc,
            &json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10,
                    "height": 30, "operation": "new_body"}),
        );
        add(
            &mut doc,
            &json!({"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
                    "thread": {"designation": "M10", "class": "6g"}, "length": 5}),
        );
        scale(&mut doc, "F1.b0", factor);
        let written = lines(&mut doc, "F1.b0", "F1:side0");
        assert_eq!(written, json!([wanted]).to_string(), "{factor}");
    }
}

/// The bar joined to a block, which is the target, after its thread, and the
/// whole scaled (mitcad#7252).
#[test]
fn a_thread_features_callout_is_given_on_the_body_its_own_was_joined_to() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures_selections.set(true);
    add(
        &mut doc,
        &json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 10,
                "height": 30, "operation": "new_body"}),
    );
    add(
        &mut doc,
        &json!({"type": "thread", "faces": [{"body": "F1.b0", "face": "F1:side0"}],
                "thread": {"designation": "M10", "class": "6g"}, "length": 5}),
    );
    add(
        &mut doc,
        &json!({"type": "box", "plane": "xy", "corner": [-10, -10], "length": 20, "width": 20,
                "height": 5, "operation": "new_body"}),
    );
    add(
        &mut doc,
        &json!({"type": "combine", "target": "F3.b0", "tools": ["F1.b0"], "operation": "join"}),
    );
    scale(&mut doc, "F3.b0", 1.6);
    let written = lines(&mut doc, "F3.b0", "F1:side0");
    assert_eq!(written, json!(["M16x2 - 6g ↧ 8"]).to_string());
}
