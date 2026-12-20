// SPDX-License-Identifier: MIT
//! The modify commands of the transform group (mitcad#4741) through
//! `drafting_command_line`: a selection given as handles, then points,
//! values and options; each command one undo step named by the command,
//! undone whole.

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

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design with one drawing, D1, and a line from 0,0 to 100,0 and a
/// circle at 50,20 in its model space; their handles.
fn drawing() -> (Document<MockKernel>, Value, Value) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "CIRCLE", "center": [50, 20], "radius": 10}
        ]}),
    );
    let handles = added["handles"].as_array().unwrap().clone();
    (doc, handles[0].clone(), handles[1].clone())
}

fn input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    input(doc, json!({"input": "text", "text": text}))
}

fn select(doc: &mut Document<MockKernel>, handles: &[&Value]) -> Value {
    input(doc, json!({"input": "selection", "handles": handles}))
}

fn enter(doc: &mut Document<MockKernel>) -> Value {
    input(doc, json!({"input": "enter"}))
}

/// The model space's entities in draw order.
fn entities(doc: &Document<MockKernel>) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]]}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

fn entity(doc: &Document<MockKernel>, handle: &Value) -> Value {
    entities(doc)
        .into_iter()
        .find(|e| e["handle"] == *handle)
        .unwrap_or_else(|| panic!("no entity {handle}"))
}

fn near(v: &Value, want: [f64; 2]) -> bool {
    (v[0].as_f64().unwrap() - want[0]).abs() < 1e-9
        && (v[1].as_f64().unwrap() - want[1]).abs() < 1e-9
}

fn ended(r: &Value) {
    assert_eq!(r["ended"], "finished", "{r}");
}

#[test]
fn move_is_one_undo_step_and_undone_whole() {
    let (mut doc, line, circle) = drawing();
    let r = typed(&mut doc, "m");
    assert_eq!(r["command"], "move", "{r}");
    assert_eq!(r["prompt"]["ask"], "selection", "{r}");
    let r = select(&mut doc, &[&line, &circle]);
    assert_eq!(r["prompt"]["prompt"], "Base point", "{r}");
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "10,5");
    ended(&r);
    assert_eq!(r["undo"], "Move in the model space of Drawing1", "{r}");
    assert_eq!(undo_label(&doc), "Move in the model space of Drawing1");
    let l = entity(&doc, &line);
    assert!(
        near(&l["start"], [10.0, 5.0]) && near(&l["end"], [110.0, 5.0]),
        "{l}"
    );
    assert!(near(&entity(&doc, &circle)["center"], [60.0, 25.0]));
    // The index follows: the line is picked at its new place.
    let picked = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [60, 5], "tolerance": 0.5}),
    );
    assert_eq!(picked["entity"]["handle"], line, "{picked}");

    command(&mut doc, json!({"cmd": "undo"}));
    let l = entity(&doc, &line);
    assert!(
        near(&l["start"], [0.0, 0.0]) && near(&l["end"], [100.0, 0.0]),
        "{l}"
    );
}

#[test]
fn copy_rotate_and_scale_keep_or_change_the_selection() {
    let (mut doc, line, _) = drawing();
    typed(&mut doc, "co");
    select(&mut doc, &[&line]);
    typed(&mut doc, "0,0");
    typed(&mut doc, "0,10");
    typed(&mut doc, "0,20");
    let r = enter(&mut doc);
    ended(&r);
    assert_eq!(r["undo"], "Copy in the model space of Drawing1", "{r}");
    assert_eq!(entities(&doc).len(), 4);

    typed(&mut doc, "ro");
    select(&mut doc, &[&line]);
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "90");
    ended(&r);
    let l = entity(&doc, &line);
    assert!(near(&l["end"], [0.0, 100.0]), "{l}");

    typed(&mut doc, "sc");
    select(&mut doc, &[&line]);
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "0.5");
    ended(&r);
    assert_eq!(r["undo"], "Scale in the model space of Drawing1", "{r}");
    let l = entity(&doc, &line);
    assert!(near(&l["end"], [0.0, 50.0]), "{l}");
}

#[test]
fn mirror_keeps_the_source_unless_asked() {
    let (mut doc, _, circle) = drawing();
    typed(&mut doc, "mi");
    select(&mut doc, &[&circle]);
    typed(&mut doc, "0,0");
    typed(&mut doc, "100,0");
    let r = enter(&mut doc);
    ended(&r);
    let all = entities(&doc);
    assert_eq!(all.len(), 3);
    assert!(near(&all[2]["center"], [50.0, -20.0]), "{}", all[2]);
    assert!(near(&entity(&doc, &circle)["center"], [50.0, 20.0]));
}

#[test]
fn erase_stretch_and_array_are_one_undo_step_each() {
    let (mut doc, line, circle) = drawing();
    typed(&mut doc, "s");
    typed(&mut doc, "90,-5");
    typed(&mut doc, "110,5");
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "20,0");
    ended(&r);
    assert_eq!(r["undo"], "Stretch in the model space of Drawing1", "{r}");
    let l = entity(&doc, &line);
    assert!(
        near(&l["start"], [0.0, 0.0]) && near(&l["end"], [120.0, 0.0]),
        "{l}"
    );

    typed(&mut doc, "ar");
    select(&mut doc, &[&circle]);
    typed(&mut doc, "rectangular");
    typed(&mut doc, "3");
    typed(&mut doc, "4");
    typed(&mut doc, "30");
    let r = typed(&mut doc, "25");
    ended(&r);
    assert_eq!(r["undo"], "Array in the model space of Drawing1", "{r}");
    assert_eq!(entities(&doc).len(), 13);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entities(&doc).len(), 2, "one undo takes the whole array");

    typed(&mut doc, "e");
    let r = select(&mut doc, &[&circle]);
    ended(&r);
    assert_eq!(r["undo"], "Erase in the model space of Drawing1", "{r}");
    assert_eq!(entities(&doc).len(), 1);
}

#[test]
fn draw_order_puts_the_selection_under_an_entity() {
    let (mut doc, line, circle) = drawing();
    typed(&mut doc, "dr");
    let r = select(&mut doc, &[&circle]);
    assert_eq!(r["prompt"]["ask"], "choice", "{r}");
    let r = input(&mut doc, json!({"input": "option", "id": "under"}));
    assert_eq!(r["prompt"]["prompt"], "Entity to go under", "{r}");
    assert_eq!(r["prompt"]["ask"], "entity", "{r}");
    let r = input(
        &mut doc,
        json!({"input": "pick", "handle": line, "at": [50.0, 0.0]}),
    );
    ended(&r);
    assert_eq!(
        r["undo"], "Draw Order in the model space of Drawing1",
        "{r}"
    );
    let order: Vec<Value> = entities(&doc).iter().map(|e| e["handle"].clone()).collect();
    assert_eq!(order, [circle, line]);
}

#[test]
fn the_commands_list_names_the_modify_commands() {
    let (doc, _, _) = drawing();
    let listed = query(&doc, json!({"query": "drafting_commands"}));
    let text = listed.to_string();
    for name in [
        "Erase",
        "Move",
        "Copy",
        "Rotate",
        "Scale",
        "Mirror",
        "Stretch",
        "Align",
        "Array",
        "Draw Order",
    ] {
        assert!(text.contains(&format!("\"{name}\"")), "{name}: {listed}");
    }
}
