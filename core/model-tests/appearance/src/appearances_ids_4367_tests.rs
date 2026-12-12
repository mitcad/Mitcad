// SPDX-License-Identifier: MIT
//! The `appearances` query with `ids` (mitcad#4367): only those
//! appearances, each as the whole list gives it and in the list's order
//! (the library's, then the document's). The application's refresh asks
//! for the ones its bodies and faces use instead of the whole library at
//! every step of a sketch drag.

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

fn listed(doc: &Document<MockKernel>, query: Value) -> Vec<Value> {
    let answer: Value = serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap();
    answer
        .as_array()
        .unwrap_or_else(|| panic!("{query} gave no list: {answer}"))
        .clone()
}

fn ids(list: &[Value]) -> Vec<&str> {
    list.iter().map(|a| a["id"].as_str().unwrap()).collect()
}

/// A block (F2.b0) with an appearance of the document's.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 20, "height": 20},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "create_appearance", "id": "my_red", "name": "My Red", "based_on": "paint_red"},
            {"cmd": "set_body_appearance", "uid": "F2.b0", "appearance": "my_red"},
        ]),
    );
    doc
}

#[test]
fn only_the_named_appearances_are_listed_as_the_whole_list_gives_them() {
    let doc = design();
    let all = listed(&doc, json!({"query": "appearances"}));
    assert!(all.len() > 10, "the library is listed whole without ids");
    // Asked in another order than the list's, with an id that names none.
    let some = listed(
        &doc,
        json!({"query": "appearances", "ids": ["my_red", "no_such_look", "wood_walnut", "steel_satin"]}),
    );
    assert_eq!(
        ids(&some),
        ["steel_satin", "wood_walnut", "my_red"],
        "the library's first, in its order, then the document's; an unknown id left out"
    );
    for appearance in &some {
        let whole = all
            .iter()
            .find(|a| a["id"] == appearance["id"])
            .unwrap_or_else(|| panic!("{} is not in the whole list", appearance["id"]));
        assert_eq!(
            appearance, whole,
            "listed as the whole list lists it (bodies, faces, texture)"
        );
    }
    assert_eq!(
        some[2]["bodies"],
        json!(["F2.b0"]),
        "the document's look names its body"
    );
}

#[test]
fn an_empty_list_of_ids_lists_none() {
    let doc = design();
    assert!(listed(&doc, json!({"query": "appearances", "ids": []})).is_empty());
}
