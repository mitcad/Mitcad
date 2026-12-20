// SPDX-License-Identifier: MIT
//! A dimension style's own variables in 2D drafting (mitcad#5031) through
//! the JSON commands: `drafting_edit_dim_style` sets DIMTXT and a
//! tolerance of a style as one undo step, its dimension drawn again with
//! them while one with an override of DIMTXT keeps its own; undo puts the
//! style back; Dimension Style on `drafting_command_line` sets a variable
//! of the current style by its option Variable, the variable's DXF name
//! and its value; `drafting_dim_styles` lists the styles with their
//! variables.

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

/// The `Standard` style's variables.
fn standard(doc: &Document<MockKernel>) -> Value {
    let styles = query(
        doc,
        json!({"query": "drafting_dim_styles", "drawing": "D1"}),
    );
    assert_eq!(styles["current"], "Standard", "{styles}");
    styles["styles"]
        .as_array()
        .unwrap()
        .iter()
        .find(|s| s["name"] == "Standard")
        .unwrap_or_else(|| panic!("{styles}"))["variables"]
        .clone()
}

/// The model space's dimensions by handle, in draw order.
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

/// The texts the model space's view draws, with their heights.
fn drawn_texts(doc: &Document<MockKernel>) -> Vec<(String, f64)> {
    let view = query(
        doc,
        json!({"query": "drafting_view", "drawing": "D1",
               "window": [[-20, -20], [80, 60]], "pixel": 0.05}),
    );
    let mut out = Vec::new();
    collect_texts(&view, &mut out);
    out
}

/// Every text run (an object with a `text` and a `height`) under a JSON
/// value.
fn collect_texts(v: &Value, out: &mut Vec<(String, f64)>) {
    match v {
        Value::Object(map) => {
            if let (Some(text), Some(height)) = (
                map.get("text").and_then(Value::as_str),
                map.get("height").and_then(Value::as_f64),
            ) {
                out.push((text.to_owned(), height));
                return;
            }
            map.values().for_each(|x| collect_texts(x, out));
        }
        Value::Array(list) => list.iter().for_each(|x| collect_texts(x, out)),
        _ => {}
    }
}

/// Whether a text is drawn whose words contain `part`.
fn drawn(doc: &Document<MockKernel>, part: &str) -> bool {
    drawn_texts(doc).iter().any(|(t, _)| t.contains(part))
}

fn number(v: &Value) -> f64 {
    v.as_f64().unwrap_or_else(|| panic!("no number: {v}"))
}

#[test]
fn a_dimension_style_s_variables_are_set_and_undone() {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [40, 0]}
        ]}),
    );
    // Two linear dimensions of 40, the second with DIMTXT 5 of its own.
    for (from, to, at) in [("0,0", "40,0", "20,10"), ("0,0", "40,0", "20,30")] {
        typed(&mut doc, "dli");
        typed(&mut doc, from);
        typed(&mut doc, to);
        let r = typed(&mut doc, at);
        assert_eq!(r["ended"], "finished", "{r}");
    }
    let all = dimensions(&doc);
    assert_eq!(all.len(), 2, "{all:?}");
    let own = all[1]["handle"].clone();
    typed(&mut doc, "dov");
    typed(&mut doc, "DIMTXT");
    typed(&mut doc, "5");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": [own]}}),
    );
    let before = standard(&doc);
    assert_eq!(before["DIMTOL"], 0, "{before}");
    assert!(drawn_texts(&doc).iter().any(|(t, _)| t.starts_with("40")));

    // DIMTXT and a tolerance of ±0.1 set on Standard as one undo step.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_edit_dim_style", "drawing": "D1", "style": "standard",
               "set": {"DIMTXT": 3.5, "DIMTOL": 1, "DIMTP": 0.1, "DIMTM": 0.1}}),
    );
    assert_eq!(r["name"], "Standard", "{r}");
    assert!(
        (number(&r["variables"]["DIMTXT"]) - 3.5).abs() < 1e-12,
        "{r}"
    );
    let after = standard(&doc);
    assert_eq!(after["DIMTOL"], 1, "{after}");
    assert!((number(&after["DIMTP"]) - 0.1).abs() < 1e-12, "{after}");
    // The dimensions are drawn with the tolerance now: the one with its
    // own DIMTXT at 5, the other at the style's 3.5.
    let toleranced: Vec<(String, f64)> = drawn_texts(&doc)
        .into_iter()
        .filter(|(t, _)| t.contains("±0.1"))
        .collect();
    assert_eq!(toleranced.len(), 2, "the tolerance drawn: {toleranced:?}");
    let low = toleranced.iter().map(|x| x.1).fold(f64::MAX, f64::min);
    let high = toleranced.iter().map(|x| x.1).fold(f64::MIN, f64::max);
    assert!(
        (high / low - 5.0 / 3.5).abs() < 1e-6,
        "heights {toleranced:?}"
    );

    // Undo puts the style back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(standard(&doc), before);
    assert!(!drawn(&doc, "±"));
    assert!(drawn(&doc, "40"));

    // Refused whole: an unknown variable, a value it cannot take.
    for set in [
        json!({"DIMNOTHING": 1}),
        json!({"DIMTXT": 2, "DIMDEC": "many"}),
        json!({"DIMTXT": 0}),
    ] {
        let refused = doc.command(
            &json!({"cmd": "drafting_edit_dim_style", "drawing": "D1", "set": set}).to_string(),
        );
        assert!(refused.is_err(), "{set}");
    }
    assert_eq!(standard(&doc), before);

    // Dimension Style on the command line: Variable, then DIMDEC of the
    // current style.
    let r = typed(&mut doc, "d");
    assert_eq!(
        r["prompt"]["prompt"], "Dimension style to make current",
        "{r}"
    );
    assert_eq!(
        r["prompt"]["options"],
        json!([{"id": "save", "name": "Save"}, {"id": "variable", "name": "Variable"}]),
        "{r}"
    );
    let r = typed(&mut doc, "Variable");
    assert_eq!(r["prompt"]["prompt"], "Dimension variable to set", "{r}");
    let r = typed(&mut doc, "DIMDEC");
    assert_eq!(r["prompt"]["prompt"], "Its value", "{r}");
    let r = typed(&mut doc, "3");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(standard(&doc)["DIMDEC"], 3);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(standard(&doc), before);
}
