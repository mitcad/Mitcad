// SPDX-License-Identifier: MIT
//! Insert's block from a list or a file (mitcad#5810) through the JSON
//! commands: `drafting_file_blocks` lists the blocks of a DXF file and of
//! a design of two drawings (per drawing); `drafting_insert_block` with
//! `file` copies the block with the block it holds and its layer into the
//! drawing and places it in one undo step, the file unchanged and nothing
//! linked; a name the drawing has keeps the drawing's block and says so;
//! save and reopen keep what was copied; the command line's Insert takes
//! the same file at Block name; `drafting_blocks` marks the blocks Insert's
//! chooser offers; a command reading a file is of the file IO class.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model::{Document, FileFormat};
use mitcad_model_api::DocumentApi;
use mitcad_model_api::classes::{ApiClass, command_class_with};

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} ran: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// Adds one entity to a drawing's model space; its handle.
fn add(doc: &mut Document<MockKernel>, drawing: &str, entity: Value) -> Value {
    let r = command(
        doc,
        json!({"cmd": "drafting_add", "drawing": drawing, "entities": [entity]}),
    );
    r["handles"][0].clone()
}

/// Defines a block of entities, the entities removed.
fn define(doc: &mut Document<MockKernel>, drawing: &str, name: &str, handles: Vec<Value>) {
    command(
        doc,
        json!({"cmd": "drafting_define_block", "drawing": drawing, "name": name,
               "base": [0, 0], "handles": handles, "originals": "delete"}),
    );
}

/// A design of two drawings: Drawing1 (D1) with the blocks Inner (a
/// line), A (a line and a reference of Inner) and B (a circle), all on the
/// layer Parts; Drawing2 (D2) with the block C.
fn library() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Parts", "current": true}),
    );
    let hinge = add(
        &mut doc,
        "D1",
        json!({"type": "LINE", "start": [0, 0], "end": [0, 5]}),
    );
    define(&mut doc, "D1", "Inner", vec![hinge]);
    let leaf = add(
        &mut doc,
        "D1",
        json!({"type": "LINE", "start": [0, 0], "end": [10, 0]}),
    );
    let held = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Inner", "at": [10, 0]}),
    )["handle"]
        .clone();
    define(&mut doc, "D1", "A", vec![leaf, held]);
    let round = add(
        &mut doc,
        "D1",
        json!({"type": "CIRCLE", "center": [0, 0], "radius": 4}),
    );
    define(&mut doc, "D1", "B", vec![round]);
    let c = add(
        &mut doc,
        "D2",
        json!({"type": "LINE", "start": [0, 0], "end": [3, 0]}),
    );
    define(&mut doc, "D2", "C", vec![c]);
    doc
}

/// Writes the library's Drawing1 as `parts.dxf` and the whole design as
/// `library.mitcad` into `dir`.
fn write_files(dir: &Path) {
    let mut library = library();
    command(
        &mut library,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1",
               "path": dir.join("parts.dxf").to_str().unwrap()}),
    );
    library
        .save_file(&dir.join("library.mitcad"), FileFormat::Single)
        .unwrap();
}

/// A design with an empty Drawing1.
fn target() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// The names of D1's blocks, sorted.
fn blocks(doc: &Document<MockKernel>) -> Vec<String> {
    let mut names: Vec<String> =
        query(doc, json!({"query": "drafting_blocks", "drawing": "D1"}))["blocks"]
            .as_array()
            .unwrap()
            .iter()
            .map(|b| b["name"].as_str().unwrap().to_owned())
            .collect();
    names.sort();
    names
}

/// The topmost entity of D1's model space at a point.
fn picked(doc: &Document<MockKernel>, at: [f64; 2]) -> Value {
    query(
        doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": at, "tolerance": 0.01}),
    )["entity"]
        .clone()
}

fn names_of(list: &Value) -> Vec<String> {
    list.as_array()
        .unwrap()
        .iter()
        .map(|b| b["name"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_dxf_files_block_is_listed_inserted_with_what_it_needs_and_undone_in_one_step() {
    let dir = unique_temp_dir("drafting-blocks-5810-dxf");
    write_files(&dir);
    let dxf = dir.join("parts.dxf");
    let bytes = std::fs::read(&dxf).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = target();

    let listed = query(
        &doc,
        json!({"query": "drafting_file_blocks", "file": "parts.dxf", "base": base}),
    );
    assert_eq!(listed["design"], false, "{listed}");
    let drawings = listed["drawings"].as_array().unwrap();
    assert_eq!(drawings.len(), 1, "{listed}");
    assert!(drawings[0]["id"].is_null());
    assert_eq!(drawings[0]["name"], "parts");
    assert_eq!(names_of(&drawings[0]["blocks"]), ["A", "B", "Inner"]);
    let a = &drawings[0]["blocks"][0];
    assert_eq!(a["entities"], 2);
    assert_eq!(a["blocks"], json!(["Inner"]));

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "a",
               "at": [100, 0], "file": "parts.dxf", "base": base}),
    );
    assert_eq!(r["kept"], false, "{r}");
    assert!(r["note"].is_null(), "{r}");
    assert_eq!(blocks(&doc), ["A", "Inner"]);
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert!(layers.to_string().contains("\"Parts\""), "{layers}");
    assert_eq!(picked(&doc, [105.0, 0.0])["type"], "INSERT");
    assert_eq!(undo_label(&doc), "Insert the block a into the model space");
    let listed = query(&doc, json!({"query": "drafting_blocks", "drawing": "D1"}));
    for b in listed["blocks"].as_array().unwrap() {
        assert_eq!(b["xref"], false, "nothing linked: {b}");
        assert_eq!(b["insertable"], true, "{b}");
    }
    assert_eq!(std::fs::read(&dxf).unwrap(), bytes, "the file unchanged");

    // One undo step takes the reference and the copied definitions back.
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(blocks(&doc).is_empty());
    assert!(picked(&doc, [105.0, 0.0]).is_null());

    // A block the file lacks, or a drawing of a DXF file, is refused.
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Z",
               "at": [0, 0], "file": "parts.dxf", "base": base}),
    );
    assert!(why.contains("no block Z"), "{why}");
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "A",
               "at": [0, 0], "file_drawing": "D1"}),
    );
    assert!(why.contains("file_drawing goes with file"), "{why}");
}

#[test]
fn a_designs_blocks_are_listed_per_drawing_and_taken_from_either() {
    let dir = unique_temp_dir("drafting-blocks-5810-design");
    write_files(&dir);
    let design = dir.join("library.mitcad");
    let bytes = std::fs::read(&design).unwrap();
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = target();

    let listed = query(
        &doc,
        json!({"query": "drafting_file_blocks", "file": "library.mitcad", "base": base}),
    );
    assert_eq!(listed["design"], true, "{listed}");
    let drawings = listed["drawings"].as_array().unwrap();
    assert_eq!(drawings.len(), 2, "{listed}");
    assert_eq!(drawings[0]["id"], "D1");
    assert_eq!(drawings[1]["id"], "D2");
    assert_eq!(names_of(&drawings[0]["blocks"]), ["A", "B", "Inner"]);
    assert_eq!(names_of(&drawings[1]["blocks"]), ["C"]);

    // C is in one drawing only; B named with its drawing.
    command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "C",
               "at": [0, 0], "file": "library.mitcad", "base": base}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "B",
               "at": [50, 0], "file": "library.mitcad", "base": base,
               "file_drawing": "Drawing1"}),
    );
    assert_eq!(blocks(&doc), ["B", "C"]);
    let why = refused(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "B",
               "at": [0, 0], "file": "library.mitcad", "base": base, "file_drawing": "D9"}),
    );
    assert!(why.contains("no drawing D9"), "{why}");
    assert_eq!(
        std::fs::read(&design).unwrap(),
        bytes,
        "the design unchanged"
    );
}

#[test]
fn a_file_block_of_a_name_the_drawing_has_keeps_its_own_and_save_keeps_the_copies() {
    let dir = unique_temp_dir("drafting-blocks-5810-kept");
    write_files(&dir);
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = target();
    let own = add(
        &mut doc,
        "D1",
        json!({"type": "LINE", "start": [0, 0], "end": [1, 1]}),
    );
    define(&mut doc, "D1", "B", vec![own]);

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "B",
               "at": [20, 0], "file": "parts.dxf", "base": base}),
    );
    assert_eq!(r["kept"], true, "{r}");
    assert_eq!(
        r["note"],
        "The drawing has a block of that name already: its own block is placed."
    );
    let listed = query(&doc, json!({"query": "drafting_blocks", "drawing": "D1"}));
    assert_eq!(listed["blocks"][0]["entities"], 1, "the drawing's own B");
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert!(!layers.to_string().contains("\"Parts\""), "nothing copied");

    command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "A",
               "at": [100, 0], "file": "parts.dxf", "base": base}),
    );
    let saved = dir.join("target.mitcad");
    doc.save_file(&saved, FileFormat::Single).unwrap();
    let again = Document::load_design(&saved, MockKernel::default()).unwrap();
    assert_eq!(blocks(&again), ["A", "B", "Inner"]);
    assert_eq!(picked(&again, [105.0, 0.0])["type"], "INSERT");
}

/// One typed input at D1's command line, the design's folder given.
fn typed(doc: &mut Document<MockKernel>, base: &str, text: &str) -> Value {
    let input = if text.is_empty() {
        json!({"input": "enter"})
    } else {
        json!({"input": "text", "text": text})
    };
    let r = command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input, "base": base}),
    );
    assert!(
        r.get("message").is_none() || r.get("ended").is_some(),
        "{text}: {r}"
    );
    r
}

#[test]
fn the_command_lines_insert_takes_the_same_files_at_block_name() {
    let dir = unique_temp_dir("drafting-blocks-5810-line");
    write_files(&dir);
    let base = dir.to_str().unwrap().to_owned();
    let mut doc = target();

    typed(&mut doc, &base, "i");
    let r = typed(&mut doc, &base, "parts.dxf");
    assert_eq!(r["prompt"]["prompt"], "Block name in the file", "{r}");
    for text in ["B", "10,10", ""] {
        typed(&mut doc, &base, text);
    }
    let r = typed(&mut doc, &base, "");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Insert in the model space of Drawing1", "{r}");
    assert_eq!(blocks(&doc), ["B"]);

    // A design of two drawings: its drawing asked, then its block.
    typed(&mut doc, &base, "i");
    let r = typed(&mut doc, &base, "library.mitcad");
    assert_eq!(r["prompt"]["prompt"], "Drawing of the design", "{r}");
    let r = typed(&mut doc, &base, "D2");
    assert_eq!(r["prompt"]["default"], "C", "{r}");
    for text in ["", "40,40", ""] {
        typed(&mut doc, &base, text);
    }
    let r = typed(&mut doc, &base, "");
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(blocks(&doc), ["B", "C"]);

    // Undo takes back the reference and the copied block as one step.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(blocks(&doc), ["B"]);
}

#[test]
fn a_block_inserted_from_a_file_is_file_io() {
    assert_eq!(
        command_class_with(&json!({"cmd": "drafting_insert_block", "drawing": "D1",
                                   "block": "B", "at": [0, 0], "file": "parts.dxf"})),
        Some(ApiClass::FileIo)
    );
    assert_eq!(
        command_class_with(&json!({"cmd": "drafting_insert_block", "drawing": "D1",
                                   "block": "B", "at": [0, 0]})),
        Some(ApiClass::Model)
    );
}
