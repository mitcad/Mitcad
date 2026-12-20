// SPDX-License-Identifier: MIT
//! Rich multiline texts of 2D drafting (mitcad#5222): Multiline Text's
//! options through `drafting_command_line` (Justify, Line spacing,
//! Columns), its text asked for the editor's formatting (`rich`), Edit
//! Text keeping what the options set; the queries `drafting_mtext_format`
//! and `drafting_mtext_codes` turning a list, a stack and a column break
//! into the editor's paragraphs and back.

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

/// Multiline Text with its options, its text asked with `rich`; Edit Text
/// changes the text and keeps the columns and spacing.
#[test]
fn multiline_text_takes_its_options_and_edit_text_keeps_them() {
    let mut doc = drawing();
    typed(&mut doc, "t");
    for t in [
        "j", "tc", "l", "exactly", "1.5", "c", "static", "2", "3", "auto",
    ] {
        let r = typed(&mut doc, t);
        assert!(r.get("message").is_none(), "{t}: {r}");
    }
    typed(&mut doc, "0,50");
    let r = typed(&mut doc, "43,30");
    assert_eq!(r["prompt"]["prompt"], "Text", "{r}");
    assert_eq!(r["prompt"]["rich"], true, "{r}");
    typed(&mut doc, "\\pxi-3,l3,t3;1.^IOne\n2.^ITwo\n\\S1/2;");
    let r = enter(&mut doc);
    assert_eq!(r["ended"], "finished", "{r}");

    let e = entities(&doc);
    let m = &e[0];
    assert_eq!(m["type"], "MTEXT", "{m}");
    assert_eq!(m["attachment"], 2, "{m}");
    assert_eq!(m["at"], json!([21.5, 50.0]), "{m}");
    assert_eq!(m["spacing_style"], "exactly", "{m}");
    assert_eq!(m["line_spacing"], 1.5, "{m}");
    assert_eq!(m["columns"]["count"], 2, "{m}");
    assert_eq!(m["columns"]["width"], 20.0, "{m}");
    assert_eq!(m["columns"]["gutter"], 3.0, "{m}");

    // Edit Text: asked with `rich` and its codes as the default; the new
    // text keeps the options' fields.
    typed(&mut doc, "ed");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "selection", "handles": [m["handle"]]}}),
    );
    assert_eq!(r["prompt"]["rich"], true, "{r}");
    typed(&mut doc, "Changed\\NNext column");
    let m = &entities(&doc)[0];
    assert_eq!(m["text"], "Changed\\NNext column", "{m}");
    assert_eq!(m["columns"]["count"], 2, "{m}");
    assert_eq!(m["spacing_style"], "exactly", "{m}");
}

/// A list, a diagonal stack and a column break as the editor's
/// paragraphs, and those paragraphs as codes again; a paragraph the
/// editor made with a bold span.
#[test]
fn the_editor_s_paragraphs_and_back() {
    let doc = drawing();
    let r = query(
        &doc,
        json!({"query": "drafting_mtext_format",
               "text": "{\\pxi-3,l3,t3;1.^IOne\n2.^ITwo}\n\\S1#2;\\Nnext"}),
    );
    let ps = r["paragraphs"].as_array().unwrap();
    assert_eq!(ps.len(), 4, "{r}");
    assert_eq!(ps[0]["first"], -3.0, "{r}");
    assert_eq!(ps[0]["left"], 3.0, "{r}");
    assert_eq!(ps[0]["tabs"], json!([{"at": 3.0, "kind": "left"}]), "{r}");
    assert_eq!(ps[1]["spans"][0]["text"], "2.\tTwo", "{r}");
    assert_eq!(
        ps[2]["spans"][0]["stack"],
        json!({"top": "1", "bottom": "2", "kind": "diagonal"}),
        "{r}"
    );
    assert_eq!(ps[3]["column_break"], true, "{r}");

    let back = query(
        &doc,
        json!({"query": "drafting_mtext_codes", "paragraphs": r["paragraphs"]}),
    );
    assert_eq!(
        back["text"], "{\\pxi-3,l3,t3;1.^IOne}\\P{\\pxi-3,l3,t3;2.^ITwo}\\P\\S1#2;\\Nnext",
        "{back}"
    );

    let made = query(
        &doc,
        json!({"query": "drafting_mtext_codes", "paragraphs": [
            {"spans": [{"text": "Plain "}, {"text": "bold", "bold": true, "font": "Arial"}],
             "align": "center"}
        ]}),
    );
    assert_eq!(
        made["text"], "{\\pxqc;Plain {\\fArial|b1|i0;bold}}",
        "{made}"
    );
    let refused = doc
        .query(&json!({"query": "drafting_mtext_codes", "paragraphs": 3}).to_string())
        .expect_err("paragraphs are a list");
    assert!(!refused.to_string().is_empty());
}
