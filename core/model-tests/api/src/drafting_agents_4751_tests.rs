// SPDX-License-Identifier: MIT
//! 2D drafting for agents (mitcad#4751): a line drawn through the command
//! line as a person types it and read back by `drafting_query`, and the
//! query's filters and pages (`types`, `layer`, `offset`, `limit`, with
//! `total`), which an agent reads a large space by.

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
    let text = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&text).unwrap()
}

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// `drafting_query` over the whole model space of D1, with `more` fields.
fn window(doc: &Document<MockKernel>, more: Value) -> Value {
    let mut q = json!({"query": "drafting_query", "drawing": "D1",
                       "window": [[-1000, -1000], [1000, 1000]]});
    for (key, value) in more.as_object().unwrap() {
        q[key] = value.clone();
    }
    query(doc, q)
}

#[test]
fn a_line_typed_on_the_command_line_is_read_back() {
    let mut doc = drawing();
    for text in ["line", "10,20", "@40,0"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": text}}),
        );
    }
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    let answer = window(&doc, json!({"types": ["line"]}));
    let entities = answer["entities"].as_array().unwrap();
    assert_eq!(entities.len(), 1, "{answer}");
    assert_eq!(entities[0]["type"], "LINE");
    assert_eq!(entities[0]["start"], json!([10.0, 20.0]));
    assert_eq!(entities[0]["end"], json!([50.0, 20.0]));
    assert_eq!(answer["total"], 1);
    assert_eq!(answer["offset"], 0);
    // Picked back near its middle.
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [30, 20.1], "tolerance": 0.5}),
    );
    assert_eq!(
        picked["entity"]["handle"], entities[0]["handle"],
        "{picked}"
    );
}

#[test]
fn the_window_query_filters_and_pages_in_draw_order() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]},
            {"type": "CIRCLE", "center": [5, 5], "radius": 2},
            {"type": "LINE", "layer": "Walls", "start": [0, 10], "end": [10, 10]},
            {"type": "LINE", "start": [0, 20], "end": [10, 20]},
            {"type": "CIRCLE", "layer": "Walls", "center": [20, 5], "radius": 1}
        ]}),
    );
    let handles = added["handles"].as_array().unwrap().clone();

    // Without a filter or a page: every entity, no count.
    let all = window(&doc, json!({}));
    assert_eq!(all["entities"].as_array().unwrap().len(), 5);
    assert!(all.get("total").is_none(), "{all}");

    // A page: the second and third of five, in draw order.
    let page = window(&doc, json!({"offset": 1, "limit": 2}));
    let got: Vec<&Value> = page["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| &e["handle"])
        .collect();
    assert_eq!(got, [&handles[1], &handles[2]], "{page}");
    assert_eq!(page["total"], 5);
    assert_eq!(page["offset"], 1);
    // Past the end: none, the offset at the total.
    let past = window(&doc, json!({"offset": 9}));
    assert_eq!(past["entities"], json!([]));
    assert_eq!(past["offset"], 5);
    assert_eq!(past["total"], 5);

    // By type, without case.
    let lines = window(&doc, json!({"types": ["Line"]}));
    assert_eq!(lines["total"], 3, "{lines}");
    // By layer, by name; with a type too.
    let walls = window(&doc, json!({"layer": "walls"}));
    assert_eq!(walls["total"], 2, "{walls}");
    let wall_circles = window(&doc, json!({"layer": "Walls", "types": ["CIRCLE"]}));
    assert_eq!(wall_circles["total"], 1);
    assert_eq!(wall_circles["entities"][0]["handle"], handles[4]);
    // A layer the drawing lacks is refused in words.
    let refused = doc
        .query(
            &json!({"query": "drafting_query", "drawing": "D1",
                    "window": [[0, 0], [1, 1]], "layer": "Roof"})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("no layer Roof"), "{refused}");
}
