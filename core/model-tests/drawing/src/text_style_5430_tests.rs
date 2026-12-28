// SPDX-License-Identifier: MIT
//! Bold, Italic and Underline on drawing texts, and Custom Table
//! (mitcad#5430, GitHub mitcad/Mitcad#1721), on the mock kernel.
//!
//! A Text on the sheet and a title block field's label and value take a
//! style (`style`, `label_style`): kept in the file only when not Normal,
//! drawn bold or italic on the sheet (the drawing query's text items) and
//! underlined by a thin line, and so in the PDF, the SVG and the DXF.
//! The reporter's 2 x 2 table is built with Custom Table: placed, a row
//! and a column added and removed, widths and heights set, the numbers'
//! cells right-aligned and one cell bold, each edit one undo step, kept in
//! the file and exported.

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
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": 0}),
    )["sheets"][0]
        .clone()
}

fn entry(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The items of the group `A<id>`.
fn items(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}").as_str())
        .and_then(|g| g["items"].as_array().cloned())
        .unwrap_or_else(|| panic!("nothing drawn for {id}"))
}

fn texts(items: &[Value]) -> Vec<Value> {
    items
        .iter()
        .filter(|i| i.get("text").is_some())
        .cloned()
        .collect()
}

fn lines(items: &[Value]) -> usize {
    items.iter().filter(|i| i.get("line").is_some()).count()
}

fn undo_label(doc: &Document<MockKernel>) -> String {
    query(doc, json!({"query": "document"}))["undo"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// A saved design's text without its layout's spaces and line breaks.
fn without_spaces(saved: &str) -> String {
    saved.chars().filter(|c| !c.is_whitespace()).collect()
}

fn added(result: &Value) -> u64 {
    result["annotation"]
        .as_u64()
        .unwrap_or_else(|| panic!("{result}"))
}

/// A folder of the test's own beside the test program.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn exported(doc: &mut Document<MockKernel>, dir: &std::path::Path, file: &str) -> Vec<u8> {
    let path = dir.join(file);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
    );
    std::fs::read(&path).unwrap()
}

#[test]
fn a_texts_and_a_title_block_fields_styles_are_drawn_kept_and_exported() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": "iso"}),
    );
    let plain = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
               "text": "PLAIN NOTE", "at": [20, 250]}),
    ));
    let styled = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
               "text": "GENERAL NOTES", "at": [20, 240],
               "style": {"bold": true, "underline": true}}),
    ));
    // Unchanged: a text without a style draws its text alone, regular.
    let drawn = items(&doc, plain);
    assert_eq!(lines(&drawn), 0);
    assert!(drawn[0].get("bold").is_none() && drawn[0].get("italic").is_none());
    assert!(entry(&doc, plain).get("style").is_none());
    // Bold, its underline a thin line as wide as its bold text.
    let drawn = items(&doc, styled);
    assert_eq!(lines(&drawn), 1, "{drawn:?}");
    let text = &texts(&drawn)[0];
    assert_eq!(text["bold"], true);
    assert!(text.get("italic").is_none());
    let line = &drawn.iter().find(|i| i.get("line").is_some()).unwrap()["line"];
    let length = line[1][0].as_f64().unwrap() - line[0][0].as_f64().unwrap();
    assert!((length - text["width"].as_f64().unwrap()).abs() < 1e-9);
    assert_eq!(
        entry(&doc, styled)["style"],
        json!({"bold": true, "underline": true})
    );

    // Italic alone, one step; null sets it back to Normal.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": styled,
               "style": {"italic": true}}),
    );
    assert_eq!(undo_label(&doc), format!("Edit note {styled} of Drawing1"));
    let drawn = items(&doc, styled);
    assert_eq!(lines(&drawn), 0);
    assert_eq!(texts(&drawn)[0]["italic"], true);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(texts(&items(&doc, styled))[0]["bold"], true);
    command(&mut doc, json!({"cmd": "redo"}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": styled,
               "style": null}),
    );
    assert!(entry(&doc, styled).get("style").is_none());
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": styled,
               "style": {"bold": true, "italic": true, "underline": true}}),
    );

    // A title block field's label bold and its value italic and
    // underlined.
    let mut layout = sheet(&doc)["title_block_layout"].clone();
    layout["fields"].as_array_mut().unwrap().push(json!({
        "label": "CHECKED", "text": "QA DEPT", "at": [0, 30], "size": [50, 6],
        "label_style": {"bold": true}, "style": {"italic": true, "underline": true}}));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "title_block": layout}),
    );
    let fields = sheet(&doc)["title_block_layout"]["fields"].clone();
    let field = fields
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["label"] == "CHECKED")
        .unwrap()
        .clone();
    assert_eq!(field["label_style"], json!({"bold": true}));
    assert_eq!(field["style"], json!({"italic": true, "underline": true}));
    let block: Vec<Value> = sheet(&doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "title-block")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .collect();
    let label = block.iter().find(|i| i["text"] == "CHECKED").unwrap();
    assert_eq!(label["bold"], true);
    let value = block.iter().find(|i| i["text"] == "QA DEPT").unwrap();
    assert_eq!(value["italic"], true);
    assert!(value.get("bold").is_none());
    // The other fields as before: regular.
    assert!(
        block
            .iter()
            .filter(|i| i.get("text").is_some() && i["text"] != "CHECKED" && i["text"] != "QA DEPT")
            .all(|i| i.get("bold").is_none() && i.get("italic").is_none())
    );

    // Saved and read again; a Normal text has no style in the file.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let compact = without_spaces(&saved);
    assert!(
        compact.contains(r#""label_style":{"bold":true}"#),
        "the label's style kept"
    );
    assert!(compact.contains(r#""style":{"italic":true,"underline":true}"#));
    assert!(compact.contains(r#""style":{"bold":true,"italic":true,"underline":true}"#));
    assert!(
        compact.contains(r#""text":"PLAINNOTE","at":[20.0,250.0]}"#),
        "a Normal text as before: {saved}"
    );

    // Refused: a style on a line.
    let line = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "line",
               "points": [[10, 10], [60, 10]]}),
    ));
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": line,
                   "style": {"bold": true}}),
        )
        .contains("style of its own")
    );

    // Exported: bold italic in the PDF's and the SVG's own way, a text
    // style of its face in the DXF; the underlines as lines.
    let dir = own_folder("text-styles-5430");
    let pdf = String::from_utf8_lossy(&exported(&mut doc, &dir, "sheet.pdf")).into_owned();
    assert!(
        pdf.contains("/BaseFont /Helvetica-BoldOblique"),
        "the styled text"
    );
    assert!(
        pdf.contains("/BaseFont /Helvetica-Bold "),
        "the field's label"
    );
    assert!(
        pdf.contains("/BaseFont /Helvetica-Oblique"),
        "the field's value"
    );
    let svg = String::from_utf8(exported(&mut doc, &dir, "sheet.svg")).unwrap();
    let svg_text = |word: &str| {
        svg.lines()
            .find(|l| l.contains(&format!(">{word}</text>")))
            .unwrap_or_else(|| panic!("no {word}"))
            .to_owned()
    };
    assert!(svg_text("GENERAL NOTES").contains(r#"font-weight="bold""#));
    assert!(svg_text("GENERAL NOTES").contains(r#"font-style="italic""#));
    assert!(!svg_text("PLAIN NOTE").contains("font-weight"));
    let dxf = String::from_utf8(exported(&mut doc, &dir, "sheet.dxf")).unwrap();
    assert!(dxf.contains("\n  2\nBoldItalic\n") && dxf.contains("\n  3\narialbi.ttf\n"));
    assert!(dxf.contains("\n  2\nBold\n") && dxf.contains("\n  2\nItalic\n"));
    let back = mitcad_dxf::read_str(&dxf).unwrap();
    assert!(back.entities.iter().any(|e| matches!(
        &e.geometry,
        mitcad_dxf::Geometry::Text(t) if t.content == "GENERAL NOTES"
    )));
    std::fs::remove_dir_all(&dir).ok();
}

/// The cells' texts as the drawing query draws them: text, anchor and
/// whether bold.
fn cell_texts(doc: &Document<MockKernel>, id: u64) -> Vec<(String, String, bool)> {
    texts(&items(doc, id))
        .iter()
        .map(|t| {
            (
                t["text"].as_str().unwrap().to_owned(),
                t["anchor"].as_str().unwrap().to_owned(),
                t["bold"] == true,
            )
        })
        .collect()
}

fn grid(doc: &Document<MockKernel>, id: u64) -> (Vec<f64>, Vec<f64>) {
    let g = entry(doc, id)["grid"].clone();
    let numbers = |v: &Value| -> Vec<f64> {
        v.as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect()
    };
    (numbers(&g["x"]), numbers(&g["y"]))
}

fn table_edit(doc: &mut Document<MockKernel>, id: u64, edit: Value) -> Value {
    command(
        doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "custom_table_edit": edit}),
    )
}

#[test]
fn the_reporters_two_by_two_table_is_built_with_custom_table() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_drawing", "size": "A3", "template": "iso"}),
    );
    let id = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
               "type": "custom_table", "at": [30, 150]}),
    ));
    assert_eq!(undo_label(&doc), format!("Add table {id} to Drawing1"));
    let shown = entry(&doc, id);
    assert_eq!(shown["type"], "custom_table");
    assert_eq!(shown["columns"], json!(["0", "1"]));
    // 2 x 2 cells of 40 by 8 mm from its upper left corner.
    assert_eq!(
        grid(&doc, id),
        (vec![30.0, 70.0, 110.0], vec![150.0, 142.0, 134.0])
    );
    // Its border and its inner lines, thin, and no text yet.
    let drawn = items(&doc, id);
    assert_eq!(drawn[0]["pen"], "thin");
    assert_eq!(lines(&drawn), 2);
    assert!(texts(&drawn).is_empty());

    // A row and a column added, then removed, each one step.
    table_edit(&mut doc, id, json!({"insert_row": 2}));
    assert_eq!(
        undo_label(&doc),
        format!("Add a row to table {id} of Drawing1")
    );
    table_edit(&mut doc, id, json!({"insert_column": 0}));
    assert_eq!(
        undo_label(&doc),
        format!("Add a column to table {id} of Drawing1")
    );
    let (x, y) = grid(&doc, id);
    assert_eq!((x.len(), y.len()), (4, 4));
    assert_eq!(lines(&items(&doc, id)), 4);
    table_edit(&mut doc, id, json!({"remove_column": 0}));
    assert_eq!(
        undo_label(&doc),
        format!("Remove a column of table {id} of Drawing1")
    );
    table_edit(&mut doc, id, json!({"remove_row": 2}));
    assert_eq!(
        grid(&doc, id),
        (vec![30.0, 70.0, 110.0], vec![150.0, 142.0, 134.0])
    );

    // Widths and heights; the numbers' column right-aligned; the texts;
    // one cell bold.
    table_edit(
        &mut doc,
        id,
        json!({"columns": [{"index": 0, "width": 50}, {"index": 1, "width": 25,
                                                       "align": "right"}],
               "rows": [{"index": 0, "height": 10}]}),
    );
    assert_eq!(
        grid(&doc, id),
        (vec![30.0, 80.0, 105.0], vec![150.0, 140.0, 132.0])
    );
    table_edit(
        &mut doc,
        id,
        json!({"cells": [{"row": 0, "column": 0, "text": "LENGTH", "style": {"bold": true}},
                         {"row": 0, "column": 1, "text": "120"},
                         {"row": 1, "column": 0, "text": "WIDTH"},
                         {"row": 1, "column": 1, "text": "45.5"}]}),
    );
    assert_eq!(undo_label(&doc), format!("Edit table {id} of Drawing1"));
    assert_eq!(
        cell_texts(&doc, id),
        [
            ("LENGTH".to_owned(), "start".to_owned(), true),
            ("120".to_owned(), "end".to_owned(), false),
            ("WIDTH".to_owned(), "start".to_owned(), false),
            ("45.5".to_owned(), "end".to_owned(), false),
        ]
    );
    // A cell's own alignment over its column's, and back.
    table_edit(
        &mut doc,
        id,
        json!({"cells": [{"row": 1, "column": 1, "align": "center"}]}),
    );
    assert_eq!(cell_texts(&doc, id)[3].1, "middle");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(cell_texts(&doc, id)[3].1, "end");
    assert_eq!(entry(&doc, id)["label"], "LENGTH / 120 / WIDTH / 45.5");

    // Moved by a drag as a note is.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
               "move": [10, -5]}),
    );
    assert_eq!(undo_label(&doc), format!("Move table {id} of Drawing1"));
    assert_eq!(grid(&doc, id).0[0], 40.0);

    // Refused in words: a text of its own, two changes of rows and columns
    // at once, the last row, a cell it has not; a table's edit on a text.
    let words = |doc: &mut Document<MockKernel>, edit: Value| {
        refused(
            doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "custom_table_edit": edit}),
        )
    };
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "text": "X"}),
        )
        .contains("no text or style of its own")
    );
    assert!(
        words(&mut doc, json!({"insert_row": 0, "insert_column": 0}))
            .contains("one row or one column")
    );
    assert!(
        words(
            &mut doc,
            json!({"cells": [{"row": 5, "column": 0, "text": "X"}]})
        )
        .contains("no such cell")
    );
    assert!(words(&mut doc, json!({"columns": [{"index": 0, "width": 0}]})).contains("width"));
    table_edit(&mut doc, id, json!({"remove_row": 1}));
    assert!(words(&mut doc, json!({"remove_row": 0})).contains("one row at least"));
    command(&mut doc, json!({"cmd": "undo"}));
    let note = added(&command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
               "text": "NOTE", "at": [20, 250]}),
    ));
    assert!(
        refused(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": note,
                   "custom_table_edit": {"insert_row": 0}}),
        )
        .contains("only a custom table")
    );

    // Saved and read again as it is.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    let compact = without_spaces(&saved);
    assert!(
        compact.contains(r#""text":"LENGTH","style":{"bold":true}"#),
        "{saved}"
    );
    assert!(compact.contains(r#""align":"right""#));

    // Exported with its texts and lines: the DXF's texts, the bold one in
    // its style.
    let dir = own_folder("custom-table-5430");
    let dxf = String::from_utf8(exported(&mut doc, &dir, "sheet.dxf")).unwrap();
    let back = mitcad_dxf::read_str(&dxf).unwrap();
    for word in ["LENGTH", "120", "WIDTH", "45.5"] {
        assert!(
            back.entities.iter().any(|e| matches!(
                &e.geometry,
                mitcad_dxf::Geometry::Text(t) if t.content == word
            )),
            "{word}"
        );
    }
    assert!(dxf.contains("\n  7\nBold\n"), "the bold cell's style");
    let pdf = String::from_utf8_lossy(&exported(&mut doc, &dir, "sheet.pdf")).into_owned();
    assert!(pdf.contains("(LENGTH) Tj") && pdf.contains("/Helvetica-Bold"));
    std::fs::remove_dir_all(&dir).ok();
}
