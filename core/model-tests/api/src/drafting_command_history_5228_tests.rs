// SPDX-License-Identifier: MIT
//! The drafting command line's history, U, Undo and Redo typed, Line
//! Type, Match Properties, Units and the header variables (mitcad#5228)
//! through `drafting_command_line`: each response gives the lines it added
//! to the history and `drafting_commands` the session's; U, Undo and Redo
//! ask the caller's undo stack (`undo_request`) and change nothing
//! themselves; a variable typed by name, Match Properties, Units and Line
//! Type are one undo step each.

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

fn input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    )
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    input(doc, json!({"input": "text", "text": text}))
}

fn typed_all(doc: &mut Document<MockKernel>, texts: &[&str]) -> Value {
    let mut last = Value::Null;
    for text in texts {
        last = typed(doc, text);
    }
    last
}

/// The entity at a point of the model space.
fn entity_at(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": at, "tolerance": 0.5}),
    )["entity"]
        .clone()
}

fn layers(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drafting_layers", "drawing": "D1"}))
}

/// Drawing1 with a layer Walls, a line on it and a line on layer 0.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "layer": "Walls", "start": [0, 0], "end": [100, 0]},
            {"type": "LINE", "start": [0, 50], "end": [100, 50]}
        ]}),
    );
    doc
}

#[test]
fn u_undo_and_redo_typed_ask_the_undo_stack() {
    let mut doc = design();
    let r = typed_all(&mut doc, &["c", "20,20", "5"]);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(undo_label(&doc), "Circle in the model space of Drawing1");
    assert_eq!(entity_at(&doc, [25.0, 20.0])["type"], "CIRCLE");

    // U asks for one step and changes nothing itself.
    let r = typed(&mut doc, "u");
    assert_eq!(
        r["undo_request"],
        json!({"action": "undo", "steps": 1}),
        "{r}"
    );
    assert!(r.get("undo").is_none(), "{r}");
    assert_eq!(undo_label(&doc), "Circle in the model space of Drawing1");
    // The caller's undo stack does it.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(entity_at(&doc, [25.0, 20.0]).is_null());

    // Redo asks for the step taken back.
    let r = typed(&mut doc, "redo");
    assert_eq!(r["undo_request"], json!({"action": "redo"}), "{r}");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(entity_at(&doc, [25.0, 20.0])["type"], "CIRCLE");

    // Undo with a number: at most the steps the stack has.
    let r = typed_all(&mut doc, &["undo", "99"]);
    let steps = r["undo_request"]["steps"].as_u64().unwrap();
    assert!((1..99).contains(&steps), "{r}");
}

#[test]
fn a_variable_typed_by_name_is_one_undo_step() {
    let mut doc = design();
    assert_eq!(layers(&doc)["ltscale"], 1.0);
    let r = typed(&mut doc, "LTSCALE");
    assert_eq!(r["command"], "setvar", "{r}");
    assert_eq!(r["prompt"]["default"], "1", "{r}");
    let r = typed(&mut doc, "0");
    assert_eq!(
        r["message"], "LTSCALE is a number greater than zero.",
        "{r}"
    );
    let r = typed(&mut doc, "2.5");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(layers(&doc)["ltscale"], 2.5);
    assert_eq!(undo_label(&doc), "Variable in the model space of Drawing1");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(layers(&doc)["ltscale"], 1.0);

    // Set, then the current layer by name.
    typed_all(&mut doc, &["set", "clayer", "Walls"]);
    assert_eq!(layers(&doc)["current"], "Walls");
    // An unknown name is refused in words.
    let r = typed_all(&mut doc, &["set", "NOSUCHVAR"]);
    assert_eq!(
        r["message"], "“NOSUCHVAR” is no variable the drawing keeps.",
        "{r}"
    );
}

#[test]
fn match_properties_units_and_line_type_are_the_lines_commands() {
    let mut doc = design();
    // Match Properties: the line on Walls onto the one on layer 0.
    let walls = entity_at(&doc, [50.0, 0.0])["handle"].clone();
    let other = entity_at(&doc, [50.0, 50.0])["handle"].clone();
    typed(&mut doc, "ma");
    let r = input(
        &mut doc,
        json!({"input": "pick", "handle": walls, "at": [50, 0]}),
    );
    assert_eq!(r["prompt"]["prompt"], "Destination objects", "{r}");
    let r = input(&mut doc, json!({"input": "selection", "handles": [other]}));
    assert_eq!(
        r["message"], "The properties were copied onto 1 object.",
        "{r}"
    );
    input(&mut doc, json!({"input": "cancel"}));
    // An entity's layer by its handle, Walls'.
    assert_eq!(
        entity_at(&doc, [50.0, 50.0])["layer"],
        entity_at(&doc, [50.0, 0.0])["layer"]
    );
    assert_eq!(
        undo_label(&doc),
        "Match Properties in the model space of Drawing1"
    );

    // Units: the drawing's own as defaults, the insertion unit changed.
    let r = typed_all(&mut doc, &["un", "", "", "", "", "", "", "inches"]);
    assert_eq!(r["ended"], "finished", "{r}");
    let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert_eq!(drawing["drafting_units"]["unit"], "inches", "{drawing}");
    assert_eq!(undo_label(&doc), "Units in the model space of Drawing1");

    // Line Type: a library line type loaded.
    let names = |doc: &Document<MockKernel>| -> Vec<String> {
        layers(doc)["linetypes"]
            .as_array()
            .unwrap()
            .iter()
            .map(|l| l["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(!names(&doc).iter().any(|n| n == "HIDDEN"));
    let r = typed_all(&mut doc, &["lt", "load", "HIDDEN", ""]);
    assert_eq!(r["ended"], "finished", "{r}");
    assert!(names(&doc).iter().any(|n| n == "HIDDEN"));
    assert_eq!(undo_label(&doc), "Line Type in the model space of Drawing1");
}

#[test]
fn the_history_is_in_each_response_and_the_query() {
    let mut doc = design();
    let r = typed(&mut doc, "c");
    assert_eq!(r["history"], json!(["Command: c"]), "{r}");
    let r = typed(&mut doc, "20,20");
    assert_eq!(
        r["history"],
        json!(["Center point [3P/2P/Ttr]: 20,20"]),
        "{r}"
    );
    typed(&mut doc, "5");
    let r = typed(&mut doc, "nosuchcommand");
    assert_eq!(r["history"][0], "Command: nosuchcommand", "{r}");
    assert_eq!(r["history"][1], r["message"], "{r}");
    let commands = query(&doc, json!({"query": "drafting_commands"}));
    let history = commands["history"].as_array().unwrap();
    assert_eq!(history[0], "Command: c", "{commands}");
    assert_eq!(history[1], "Center point [3P/2P/Ttr]: 20,20");
    assert_eq!(history.last(), r["history"].as_array().unwrap().last());
}
