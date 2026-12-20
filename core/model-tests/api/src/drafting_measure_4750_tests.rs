// SPDX-License-Identifier: MIT
//! Measure, inquiry and the clipboard of 2D drafting (mitcad#4750):
//! `drafting_command_line` runs Distance, Measure and List with their
//! `report` in the drawing's formats; CopyBase and PasteClip copy entities
//! from one drawing to another of the same design, and `clipboard` gives
//! the command line a clip from another design; the query `drafting_copy`
//! and the command `drafting_paste` do the same as JSON, one undo step.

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design with two drawings, D1 and D2, and two lines and a circle on
/// a layer of their own in D1's model space.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "layer": "Walls", "start": [10, 10], "end": [40, 50]},
            {"type": "LINE", "layer": "Walls", "start": [40, 50], "end": [40, 10]},
            {"type": "CIRCLE", "center": [100, 100], "radius": 12.5}
        ]}),
    );
    doc
}

fn input(doc: &mut Document<MockKernel>, drawing: &str, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": drawing, "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, drawing: &str, text: &str) -> Value {
    input(doc, drawing, json!({"input": "text", "text": text}))
}

/// The handles of D1's model space entities in draw order.
fn handles(doc: &Document<MockKernel>, drawing: &str) -> Vec<String> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]]}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["handle"].as_str().unwrap().to_owned())
        .collect()
}

/// The handle of the entity of D1's model space that `test` finds.
fn handle_where(doc: &Document<MockKernel>, test: impl Fn(&Value) -> bool) -> String {
    let found = entities(doc, "D1").into_iter().find(&test).unwrap();
    found["handle"].as_str().unwrap().to_owned()
}

/// The first line (10,10 to 40,50, 50 long), the second line and the
/// circle of [`design`].
fn three(doc: &Document<MockKernel>) -> [String; 3] {
    [
        handle_where(doc, |e| {
            e["type"] == "LINE" && e["start"] == json!([10.0, 10.0])
        }),
        handle_where(doc, |e| {
            e["type"] == "LINE" && e["start"] == json!([40.0, 50.0])
        }),
        handle_where(doc, |e| e["type"] == "CIRCLE"),
    ]
}

fn entities(doc: &Document<MockKernel>, drawing: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]]}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

fn row<'a>(report: &'a Value, key: &str) -> &'a Value {
    report["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["key"] == key)
        .unwrap_or_else(|| panic!("no {key}: {report}"))
}

#[test]
fn distance_and_measure_report_in_the_drawings_formats_and_change_nothing() {
    let mut doc = design();
    let before = undo_label(&doc);
    let r = typed(&mut doc, "D1", "di");
    assert_eq!(r["command"], "distance", "{r}");
    typed(&mut doc, "D1", "10,10");
    let r = typed(&mut doc, "D1", "40,50");
    assert_eq!(r["ended"], "finished", "{r}");
    let distance = row(&r["report"], "distance");
    assert_eq!(distance["shown"], "50.0000", "{r}");
    assert_eq!(distance["value"], 50.0);
    assert_eq!(distance["main"], true);
    assert!(r.get("undo").is_none(), "no undo step: {r}");
    assert_eq!(undo_label(&doc), before);

    // In a drawing set to two decimals: the report follows.
    command(
        &mut doc,
        json!({"cmd": "drafting_units", "drawing": "D1", "length_precision": 2}),
    );
    let [_, _, circle] = three(&doc);
    typed(&mut doc, "D1", "measure");
    typed(&mut doc, "D1", "radius");
    let r = input(
        &mut doc,
        "D1",
        json!({"input": "selection", "handles": [circle]}),
    );
    assert_eq!(row(&r["report"], "radius")["shown"], "12.50", "{r}");
    assert_eq!(row(&r["report"], "diameter")["shown"], "25.00", "{r}");
    assert_eq!(r["command"], "measure", "it goes on: {r}");
    let r = input(&mut doc, "D1", json!({"input": "cancel"}));
    assert_eq!(r["ended"], "cancelled", "{r}");
}

#[test]
fn list_reports_each_entitys_layer_and_values() {
    let mut doc = design();
    let ids = three(&doc);
    typed(&mut doc, "D1", "li");
    let r = input(
        &mut doc,
        "D1",
        json!({"input": "selection", "handles": [ids[0], ids[2]]}),
    );
    let groups = r["report"]["groups"].as_array().unwrap();
    assert_eq!(groups.len(), 2, "{r}");
    assert_eq!(groups[0]["title"], "Line on layer Walls");
    assert_eq!(groups[0]["handle"], ids[0].as_str());
    assert_eq!(row(&groups[0], "length")["shown"], "50.0000");
    assert_eq!(groups[1]["title"], "Circle on layer 0");
}

#[test]
fn copy_base_and_paste_clip_copy_entities_to_another_drawing() {
    let mut doc = design();
    let ids = three(&doc);
    typed(&mut doc, "D1", "copybase");
    typed(&mut doc, "D1", "10,10");
    let r = input(
        &mut doc,
        "D1",
        json!({"input": "selection", "handles": [ids[0], ids[1]]}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["clipboard"]["entities"].as_array().unwrap().len(), 2);
    assert_eq!(r["clipboard"]["base"], json!([10.0, 10.0]));

    let r = typed(&mut doc, "D2", "pasteclip");
    assert_eq!(r["prompt"]["prompt"], "Insertion point", "{r}");
    let r = typed(&mut doc, "D2", "0,0");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "PasteClip in the model space of Drawing2", "{r}");
    let pasted = entities(&doc, "D2");
    assert_eq!(pasted.len(), 2);
    assert!(
        pasted
            .iter()
            .any(|e| e["start"] == json!([0.0, 0.0]) && e["end"] == json!([30.0, 40.0])),
        "the first line moved by its base point: {pasted:?}"
    );
    // The layer came along.
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D2"}));
    assert!(
        layers.to_string().contains("\"Walls\""),
        "the layer copied: {layers}"
    );
    // D1 unchanged.
    assert_eq!(handles(&doc, "D1").len(), 3);
    assert_eq!(three(&doc), ids);
}

#[test]
fn drafting_copy_and_paste_move_a_clip_between_designs() {
    let doc = design();
    let ids = three(&doc);
    let copied = query(
        &doc,
        json!({"query": "drafting_copy", "drawing": "D1", "handles": [ids[2]]}),
    );
    // The lower left corner of the circle's extents.
    assert_eq!(copied["clip"]["base"], json!([87.5, 87.5]), "{copied}");
    assert_eq!(copied["left_out"], 0);

    let mut other = Document::new(MockKernel::default());
    command(&mut other, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut other,
        json!({"cmd": "drafting_paste", "drawing": "D1", "clip": copied["clip"],
               "at": [0, 0]}),
    );
    assert_eq!(r["handles"].as_array().unwrap().len(), 1, "{r}");
    assert_eq!(
        undo_label(&other),
        "Paste an entity into the model space of Drawing1"
    );
    let pasted = entities(&other, "D1");
    assert_eq!(pasted[0]["center"], json!([12.5, 12.5]));

    // Through the command line: the clip given with an input.
    let mut third = Document::new(MockKernel::default());
    command(&mut third, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut third,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "pasteclip"},
               "clipboard": copied["clip"]}),
    );
    assert_eq!(r["command"], "paste_clip", "{r}");
    typed(&mut third, "D1", "87.5,87.5");
    assert_eq!(entities(&third, "D1")[0]["center"], json!([100.0, 100.0]));

    // What is not a clip is refused in words.
    let error = refused(
        &mut third,
        json!({"cmd": "drafting_paste", "drawing": "D1", "clip": {"text": "no"}}),
    );
    assert!(error.contains("no drafting entities"), "{error}");
    let error = refused(
        &mut third,
        json!({"cmd": "drafting_paste", "drawing": "D1",
               "clip": {"version": 1, "base": [0, 0], "entities": []}}),
    );
    assert!(error.contains("no drafting entities"), "{error}");
}
