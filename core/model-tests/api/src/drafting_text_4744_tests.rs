// SPDX-License-Identifier: MIT
//! Texts, multileaders, tables and text styles of 2D drafting
//! (mitcad#4744): the command line's Text, Multiline Text, Multileader,
//! Table, Text Style and Edit Text each one undo step;
//! `drafting_add_text_style`, `drafting_edit_text_style` and the query
//! `drafting_text_styles`.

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
        .expect_err(&command.to_string())
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

fn enter(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    )
}

/// The model space's entities.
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

#[test]
fn text_styles_are_added_edited_and_listed() {
    let mut doc = drawing();
    let list = query(
        &doc,
        json!({"query": "drafting_text_styles", "drawing": "D1"}),
    );
    assert_eq!(list["styles"][0]["name"], "Standard", "{list}");
    assert_eq!(list["current"], "Standard");

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add_text_style", "drawing": "D1", "name": "Notes", "current": true}),
    );
    assert_eq!(r["name"], "Notes");
    assert_eq!(undo_label(&doc), "Add text style Notes to Drawing1");
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_text_style", "drawing": "D1", "style": "notes",
               "font": "DejaVu Sans", "height": 3.5, "width_factor": 0.8,
               "oblique": 0.2617993877991494}),
    );
    assert_eq!(undo_label(&doc), "Edit text style Notes of Drawing1");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_text_style", "drawing": "D1", "style": "Notes", "width_factor": 0}),
    );
    assert!(e.contains("width factor"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_edit_text_style", "drawing": "D1", "style": "Standard", "name": "Other"}),
    );
    assert!(e.contains("keeps its name"), "{e}");
    let e = refused(
        &mut doc,
        json!({"cmd": "drafting_add_text_style", "drawing": "D1", "name": "NOTES"}),
    );
    assert!(e.contains("already"), "{e}");

    let list = query(
        &doc,
        json!({"query": "drafting_text_styles", "drawing": "D1"}),
    );
    assert_eq!(list["current"], "Notes", "{list}");
    let notes = &list["styles"][1];
    assert_eq!(notes["font"], "DejaVu Sans", "{list}");
    assert_eq!(notes["font_kind"], "named");
    assert_eq!(notes["height"], 3.5);
    assert_eq!(notes["width_factor"], 0.8);

    // A text written now takes the style's height and width factor.
    typed(&mut doc, "dt");
    typed(&mut doc, "0,0");
    let r = typed(&mut doc, "0");
    assert_eq!(r["prompt"]["prompt"], "Text", "{r}");
    typed(&mut doc, "Hello");
    enter(&mut doc);
    let e = entities(&doc);
    let text = e.iter().find(|e| e["type"] == "TEXT").unwrap();
    assert_eq!(text["text"], "Hello", "{text}");
    assert_eq!(text["height"], 3.5, "{text}");
    assert_eq!(text["width_factor"], 0.8, "{text}");
}

#[test]
fn texts_multileaders_and_tables_are_one_undo_step_each() {
    let mut doc = drawing();
    typed(&mut doc, "t");
    // Its box drawn upwards: the text at the top left all the same.
    typed(&mut doc, "0,40");
    typed(&mut doc, "40,50");
    typed(&mut doc, "First line\nsecond");
    let r = enter(&mut doc);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(
        undo_label(&doc),
        "Multiline Text in the model space of Drawing1"
    );

    typed(&mut doc, "mld");
    typed(&mut doc, "0,0");
    typed(&mut doc, "10,10");
    let r = typed(&mut doc, "Weld here");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(
        undo_label(&doc),
        "Multileader in the model space of Drawing1"
    );

    typed(&mut doc, "tb");
    typed(&mut doc, "50,50");
    typed(&mut doc, "2");
    typed(&mut doc, "1");
    typed(&mut doc, "A");
    let r = typed(&mut doc, "B");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(undo_label(&doc), "Table in the model space of Drawing1");

    let kinds = |e: &[Value]| -> Vec<String> {
        e.iter()
            .map(|e| e["type"].as_str().unwrap().to_owned())
            .collect()
    };
    let e = entities(&doc);
    assert_eq!(kinds(&e), ["MTEXT", "MULTILEADER", "ACAD_TABLE"], "{e:?}");
    assert_eq!(e[0]["text"], "First line\\Psecond");
    assert_eq!(e[0]["at"], json!([0.0, 50.0]));
    // One undo takes back the whole table, one more the multileader.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kinds(&entities(&doc)), ["MTEXT", "MULTILEADER"]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(kinds(&entities(&doc)), ["MTEXT"]);

    // Edit Text changes the multiline text, one undo step.
    typed(&mut doc, "ed");
    command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": [e[0]["handle"]]}}),
    );
    let r = typed(&mut doc, "Changed");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(entities(&doc)[0]["text"], "Changed");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entities(&doc)[0]["text"], "First line\\Psecond");
}
