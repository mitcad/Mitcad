// SPDX-License-Identifier: MIT
//! Dimensions of 2D drafting (mitcad#4745) through the JSON commands:
//! Linear typed on `drafting_command_line` measures a line's ends as one
//! undo step, and follows the line when `drafting_modify` stretches it;
//! Dimension Override on the command line changes how its value is
//! written; the model space is drawn with it (`drafting_view`).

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

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    let r = command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    );
    assert!(r.get("message").is_none(), "{text}: {r}");
    r
}

/// The model space's dimensions.
fn dimensions(doc: &Document<MockKernel>) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "DIMENSION")
        .cloned()
        .collect()
}

#[test]
fn a_linear_dimension_measures_and_follows_its_line() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [40, 0]}
        ]}),
    );
    let line = added["handles"][0].clone();
    let r = typed(&mut doc, "dli");
    assert_eq!(r["command"], "dim_linear", "{r}");
    assert_eq!(
        r["prompt"]["prompt"], "First extension line origin or pick an object",
        "{r}"
    );
    typed(&mut doc, "0,0");
    typed(&mut doc, "40,0");
    let r = typed(&mut doc, "20,10");
    assert_eq!(r["ended"], "finished", "{r}");
    let all = dimensions(&doc);
    assert_eq!(all.len(), 1, "{all:?}");
    let d = &all[0];
    assert_eq!(d["kind"], "linear", "{d}");
    assert_eq!(d["measurement"], 40.0, "{d}");
    assert_eq!(d["links"].as_array().unwrap().len(), 2, "{d}");

    // The line stretched to 60: the dimension follows it.
    command(
        &mut doc,
        json!({"cmd": "drafting_modify", "drawing": "D1", "entities": [
            {"handle": line, "type": "LINE", "start": [0, 0], "end": [60, 0]}
        ]}),
    );
    let d = &dimensions(&doc)[0];
    assert_eq!(d["measurement"], 60.0, "{d}");
    assert_eq!(d["p14"], json!([60.0, 0.0]), "{d}");

    // Three decimals by an override.
    typed(&mut doc, "dov");
    typed(&mut doc, "DIMDEC");
    typed(&mut doc, "3");
    let handle = d["handle"].clone();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": [handle]}}),
    );
    assert_eq!(r["ended"], "finished", "{r}");

    // Drawn in the model space's view by the sheets' dimension drawing
    // (it has no block): the line, the dimension line and its two
    // extension lines at least.
    let view = query(
        &doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-10, -10], [70, 30]], "pixel": 0.1}),
    );
    let lines: usize = view["tiles"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|t| t["groups"].as_array().unwrap().iter())
        .map(|g| g.get("lines").and_then(Value::as_array).map_or(0, Vec::len))
        .sum();
    assert!(lines >= 4, "{view}");
}
