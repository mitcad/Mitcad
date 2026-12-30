// SPDX-License-Identifier: MIT
//! 2D drafting: constraint marks kept between views (mitcad#5132) through
//! `drafting_view`: the annotational constraints' tile has a token of its
//! own (`constraints-<n>`), the same until they change; a view naming it
//! in `known` gets the token alone, as for a chunk; the marks stay as they
//! were.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn view(doc: &Document<MockKernel>, known: &[Value]) -> Value {
    query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-100, -100], [100, 100]], "pixel": 0.1, "known": known}),
    )
}

/// The annotational constraints' tile's token among the answer's chunks.
fn constraints_token(answer: &Value) -> String {
    answer["chunks"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .find(|t| t.starts_with("constraints-"))
        .unwrap_or_else(|| panic!("no constraints' tile in {}", answer["chunks"]))
        .to_owned()
}

fn has_tile(answer: &Value, token: &str) -> bool {
    answer["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .any(|t| t["token"] == token)
}

#[test]
fn the_annotational_constraints_tile_is_sent_again_only_when_they_change() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]},
            {"type": "LINE", "start": [0, 50], "end": [10, 50]}
        ]}),
    );
    let a = r["handles"][0].clone();
    let b = r["handles"][1].clone();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
               "refs": [{"entity": a}], "form": "annotational"}),
    );
    let first = view(&doc, &[]);
    let token = constraints_token(&first);
    assert!(has_tile(&first, &token), "{first}");
    assert_eq!(first["constraints"]["groups"], 1, "{first}");

    // Every token held: no tile comes back, the constraints' one too.
    let known: Vec<Value> = first["chunks"].as_array().unwrap().clone();
    let again = view(&doc, &known);
    assert_eq!(constraints_token(&again), token);
    assert!(again["tiles"].as_array().unwrap().is_empty(), "{again}");
    assert_eq!(again["constraints"], first["constraints"]);

    // Another group's constraint leaves the token as it is.
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "horizontal",
               "refs": [{"entity": b}]}),
    );
    // So does a dynamic one: it is no dimension of the drawing.
    command(
        &mut doc,
        json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
               "refs": [{"entity": b}], "form": "dynamic"}),
    );
    let other = view(&doc, &known);
    assert_eq!(constraints_token(&other), token);
    assert!(!has_tile(&other, &token), "{other}");
    assert_eq!(other["constraints"]["groups"], 2, "{other}");

    // Its expression changes what it measures: a new token, and its tile.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_constraint", "drawing": "D1", "constraint": "d1",
               "expression": "25"}),
    );
    let changed = view(&doc, &known);
    let now = constraints_token(&changed);
    assert_ne!(now, token);
    assert!(has_tile(&changed, &now), "{changed}");
}
