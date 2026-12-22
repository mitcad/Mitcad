// SPDX-License-Identifier: MIT
//! A sketch's brief definition (mitcad#5495): the `feature` query with
//! `brief` answers a sketch with what it lies on and where (its plane and
//! placement) and none of what it draws, the rest of the answer as without
//! it; any other feature's answer is the same either way. The application's
//! selection card and timeline tooltip read it, so that a dense drawing's
//! tens of thousands of items are not written out for them.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(
        &doc.query(&query.to_string())
            .unwrap_or_else(|e| panic!("{query}: {e}")),
    )
    .unwrap()
}

/// A rectangle's sketch on XZ, lifted and moved on its plane, and an
/// extrude of it.
fn placed_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 30, "height": 20}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": "F1", "region": R}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F1", "plane": "xz"}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.redefine_plane", "sketch": "F1", "offset": 5, "x": 10}),
    );
    doc
}

#[test]
fn a_brief_sketch_definition_keeps_its_plane_and_placement_without_its_items() {
    let doc = placed_block();
    let full = query(&doc, json!({"query": "feature", "uid": "F1"}));
    let brief = query(
        &doc,
        json!({"query": "feature", "uid": "F1", "brief": true}),
    );

    // The full definition has the rectangle's items.
    let full_def = &full["def"];
    assert!(
        full_def["entities"]
            .as_array()
            .is_some_and(|items| items.len() >= 8),
        "{full_def}"
    );
    assert!(full_def["constraints"].is_array(), "{full_def}");

    // The brief one what the sketch lies on and where, as the full one has
    // them, and nothing it draws.
    let brief_def = &brief["def"];
    assert_eq!(brief_def["type"], "sketch", "{brief_def}");
    assert_eq!(brief_def["plane"], full_def["plane"], "{brief_def}");
    assert_eq!(brief_def["plane"], "xz", "{brief_def}");
    assert!(brief_def["placement"].is_object(), "{brief_def}");
    assert_eq!(brief_def["placement"], full_def["placement"]);
    for list in [
        "entities",
        "constraints",
        "dimensions",
        "projections",
        "texts",
        "steps",
    ] {
        assert!(brief_def.get(list).is_none(), "{list} in {brief_def}");
    }

    // The rest of the answer is the same.
    let mut rest_full = full.clone();
    let mut rest_brief = brief.clone();
    rest_full.as_object_mut().unwrap().remove("def");
    rest_brief.as_object_mut().unwrap().remove("def");
    assert_eq!(rest_brief, rest_full);
}

#[test]
fn a_brief_definition_of_another_feature_is_the_whole_definition() {
    let doc = placed_block();
    let full = query(&doc, json!({"query": "feature", "uid": "F2"}));
    let brief = query(
        &doc,
        json!({"query": "feature", "uid": "F2", "brief": true}),
    );
    assert_eq!(full["def"]["type"], "extrude", "{full}");
    assert_eq!(brief, full);
    // `brief: false` is the default.
    let not_brief = query(
        &doc,
        json!({"query": "feature", "uid": "F1", "brief": false}),
    );
    assert_eq!(
        not_brief,
        query(&doc, json!({"query": "feature", "uid": "F1"}))
    );
}
