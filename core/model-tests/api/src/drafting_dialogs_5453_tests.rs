// SPDX-License-Identifier: MIT
//! The Quick Select and Image Adjust dialogs' model side (mitcad#5453):
//! the query `drafting_quick_select_choices` (types of the space or the
//! selection, a type's properties, a property's operators and values),
//! `drafting_select`'s filter `append` with include and exclude, and a
//! dash before a command's name on the command line (`-qselect`), which
//! runs its steps as the name alone does.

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
    serde_json::from_str(&doc.query(&query.to_string()).unwrap())
        .unwrap_or_else(|e| panic!("{query}: {e}"))
}

fn choices(doc: &Document<MockKernel>, mut fields: Value) -> Value {
    fields["query"] = json!("drafting_quick_select_choices");
    fields["drawing"] = json!("D1");
    query(doc, fields)
}

fn select(doc: &mut Document<MockKernel>, mut fields: Value) -> Value {
    fields["cmd"] = json!("drafting_select");
    fields["drawing"] = json!("D1");
    command(doc, fields)
}

fn selected(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drafting_selection", "drawing": "D1"}))["handles"]
        .as_array()
        .unwrap()
        .clone()
}

fn texts(value: &Value, key: &str) -> Vec<String> {
    value
        .as_array()
        .unwrap()
        .iter()
        .map(|v| {
            if key.is_empty() {
                v.as_str().unwrap().to_string()
            } else {
                v[key].as_str().unwrap().to_string()
            }
        })
        .collect()
}

/// D1: circles on Holes (the second of color 30) and on layer 0, a line on
/// layer 0; their handles in that order.
fn drawing() -> (Document<MockKernel>, Vec<Value>) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Holes"}),
    );
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "CIRCLE", "center": [0, 0], "radius": 5, "layer": "Holes"},
            {"type": "CIRCLE", "center": [30, 0], "radius": 5, "layer": "Holes", "color": 30},
            {"type": "CIRCLE", "center": [60, 0], "radius": 5, "layer": "0"},
            {"type": "LINE", "start": [0, 30], "end": [50, 30], "layer": "0"}
        ]}),
    );
    let handles = added["handles"].as_array().unwrap().clone();
    (doc, handles)
}

#[test]
fn the_choices_follow_the_type_and_the_property() {
    let (mut doc, h) = drawing();
    let before = query(&doc, json!({"query": "document"}))["undo_depth"].clone();
    // Every type: the space's types, the common properties, the layer's
    // operators and the drawing's layers.
    let every = choices(&doc, json!({}));
    assert_eq!(every["selected"], 0, "{every}");
    assert_eq!(every["type"], Value::Null, "{every}");
    assert_eq!(
        texts(&every["types"], "name"),
        ["Line", "Circle"],
        "{every}"
    );
    assert_eq!(every["property"], "layer", "{every}");
    assert_eq!(
        texts(&every["operators"], "id"),
        ["equals", "not_equal", "wildcard", "select_all"],
        "{every}"
    );
    assert_eq!(texts(&every["values"], ""), ["0", "Holes"], "{every}");
    // A circle's own radius: compared as a number, typed.
    let radius = choices(&doc, json!({"type": "circle", "property": "radius"}));
    assert_eq!(radius["type"], "CIRCLE", "{radius}");
    assert!(
        texts(&radius["properties"], "id").contains(&"radius".to_string()),
        "{radius}"
    );
    assert_eq!(radius["property"], "radius", "{radius}");
    assert!(
        texts(&radius["operators"], "id").contains(&"greater_than".to_string()),
        "{radius}"
    );
    assert!(texts(&radius["values"], "").is_empty(), "{radius}");
    // A property the type has not: its first instead.
    let unknown = choices(&doc, json!({"type": "LINE", "property": "radius"}));
    assert_eq!(unknown["property"], "layer", "{unknown}");
    // The colors offered: the standard ones and the circles' own.
    let colors = choices(&doc, json!({"type": "CIRCLE", "property": "color"}));
    let values = texts(&colors["values"], "");
    assert_eq!(&values[..3], ["ByLayer", "ByBlock", "Red"], "{colors}");
    assert_eq!(values.last().map(String::as_str), Some("Color 30"));
    // The selection's types only, with Current Selection.
    select(&mut doc, json!({"how": "set", "handles": [h[3]]}));
    let within = choices(&doc, json!({"scope": "selection"}));
    assert_eq!(within["selected"], 1, "{within}");
    assert_eq!(texts(&within["types"], "type"), ["LINE"], "{within}");
    // Asking changes nothing.
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo_depth"],
        before
    );
}

#[test]
fn append_adds_what_include_and_exclude_find() {
    let (mut doc, h) = drawing();
    select(&mut doc, json!({"how": "set", "handles": [h[3]]}));
    // Exclude, appended: the circles not on Holes join the line.
    let r = select(
        &mut doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "layer",
               "operator": "equals", "value": "Holes", "apply": "exclude",
               "append": true}}),
    );
    assert_eq!(r["found"], 1, "{r}");
    assert_eq!(selected(&doc), vec![h[3].clone(), h[2].clone()]);
    // Include, appended: the circles on Holes join them.
    let r = select(
        &mut doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "layer",
               "operator": "equals", "value": "Holes", "append": true}}),
    );
    assert_eq!(r["found"], 2, "{r}");
    assert_eq!(selected(&doc).len(), 4);
    // Without it: a new selection.
    select(
        &mut doc,
        json!({"how": "filter", "filter": {"type": "CIRCLE", "property": "color",
               "operator": "equals", "value": "Color 30"}}),
    );
    assert_eq!(selected(&doc), vec![h[1].clone()]);
}

#[test]
fn a_dash_before_a_name_runs_its_steps() {
    let (mut doc, _) = drawing();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "-qselect"}}),
    );
    assert_eq!(r["command"], "qselect", "{r}");
    assert_eq!(r["prompt"]["prompt"], "Apply to", "{r}");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "cancel"}}),
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "-IMAGEADJUST"}}),
    );
    assert_eq!(r["command"], "imageadjust", "{r}");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "cancel"}}),
    );
    // A dash alone, or two, is no command.
    for typed in ["-", "--qselect"] {
        let r = command(
            &mut doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": typed}}),
        );
        assert!(r["command"].is_null(), "{typed}: {r}");
    }
}
