// SPDX-License-Identifier: MIT
//! The preview a design file carries for file managers (mitcad#1539): the
//! application's Save writes the 3D view's picture into the file's
//! `preview`, which opening keeps beside the design like the statistics;
//! a save that changes nothing keeps the one the file has, undo leaves
//! it, other saves write it as it is; a file without one reads as before,
//! and one that cannot be read is left out with a warning. The command
//! line tool's saves (mitcad#5009, `save_file_drawing_preview`) draw one
//! with the model's software renderer when the design has none, keep one
//! it has, and save a design with no body to draw without one, with a
//! warning.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::file::{DesignPreview, FileFormat, SaveStamp};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, test_support::block};
use mitcad_model_api::DocumentApi;

/// A PNG file's signature and header chunk, as large as the picture
/// says: all the preview reads of it.
fn png(width: u32, height: u32) -> Vec<u8> {
    let mut bytes = b"\x89PNG\r\n\x1a\n".to_vec();
    bytes.extend_from_slice(&13u32.to_be_bytes());
    bytes.extend_from_slice(b"IHDR");
    bytes.extend_from_slice(&width.to_be_bytes());
    bytes.extend_from_slice(&height.to_be_bytes());
    bytes.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    bytes
}

fn preview(width: u32, height: u32) -> DesignPreview {
    DesignPreview::from_png(&png(width, height)).unwrap()
}

fn stamp(time: &str) -> SaveStamp {
    SaveStamp {
        time: time.to_owned(),
        by: "anna".to_owned(),
        with: "MitCad 9.8.7".to_owned(),
    }
}

fn file_text(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) {
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
}

#[test]
fn a_save_given_a_preview_writes_it_and_opening_keeps_it() {
    let dir = unique_temp_dir("design-preview");
    let path = dir.join("block.mitcad");
    let mut b = block();
    let first = preview(256, 192);
    b.doc
        .save_file_previewed(
            &path,
            FileFormat::Single,
            &stamp("2026-11-12T09:00:00Z"),
            Some(first.clone()),
        )
        .unwrap();
    let text = file_text(&path);
    let value: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(value["preview"]["format"], "png");
    assert_eq!(value["preview"]["width"], 256);
    assert_eq!(value["preview"]["height"], 192);
    assert!(
        value["preview"]["data"]
            .as_str()
            .unwrap()
            .starts_with("iVBORw0KGgo")
    );
    // The last field, after the definition and the statistics.
    assert!(text.find("\"preview\"").unwrap() > text.find("\"statistics\"").unwrap());
    assert_eq!(b.doc.design_preview(), Some(first.clone()));

    // Opened: the file's preview, no warning, no unknown field. Saved
    // again with nothing changed and another view: the same bytes, the
    // preview as it was.
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(opened.design_preview(), Some(first.clone()));
    assert!(
        opened.load_warnings().is_empty(),
        "{:?}",
        opened.load_warnings()
    );
    assert!(opened.unknown_fields().fields.is_empty());
    let before = std::fs::read(&path).unwrap();
    opened
        .save_file_previewed(
            &path,
            FileFormat::Single,
            &stamp("2026-11-12T10:00:00Z"),
            Some(preview(128, 128)),
        )
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(opened.design_preview(), Some(first.clone()));

    // A change saved with another view: the new preview.
    command(
        &mut b.doc,
        json!({"cmd": "set_design_summary", "title": "Block"}),
    );
    let second = preview(200, 150);
    b.doc
        .save_file_previewed(
            &path,
            FileFormat::Single,
            &stamp("2026-11-12T11:00:00Z"),
            Some(second.clone()),
        )
        .unwrap();
    let value: Value = serde_json::from_str(&file_text(&path)).unwrap();
    assert_eq!(value["preview"]["width"], 200);
    assert_eq!(
        Document::load_design(&path, MockKernel::default())
            .unwrap()
            .design_preview(),
        Some(second.clone())
    );
    // Undo leaves it: no part of the design.
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_eq!(b.doc.design_preview(), Some(second.clone()));
    // A save without a picture (no 3D view) and a plain save (autosave,
    // the command line tool) write the one the design has.
    b.doc
        .save_file_stamped(&path, FileFormat::Single, &stamp("2026-11-12T12:00:00Z"))
        .unwrap();
    let value: Value = serde_json::from_str(&file_text(&path)).unwrap();
    assert_eq!(value["preview"]["width"], 200);
    let other = dir.join("copy.mitcad");
    b.doc.save_file(&other, FileFormat::Single).unwrap();
    assert_eq!(
        Document::load_design(&other, MockKernel::default())
            .unwrap()
            .design_preview(),
        Some(second)
    );
    remove_temp(&dir);
}

#[test]
fn a_file_without_a_preview_reads_and_saves_as_before() {
    let dir = unique_temp_dir("design-preview-old");
    let path = dir.join("old.mitcad");
    let b = block();
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    let text = file_text(&path);
    assert!(!text.contains("\"preview\""));
    let old = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(old.design_preview(), None);
    assert!(old.load_warnings().is_empty(), "{:?}", old.load_warnings());
    // Saved again without a picture: still none, the text as before.
    old.save_file(&path, FileFormat::Single).unwrap();
    assert_eq!(file_text(&path), text);
    remove_temp(&dir);
}

#[test]
fn a_preview_that_cannot_be_read_is_left_out_with_a_warning() {
    let mut value: Value = serde_json::from_str(&block().doc.to_json()).unwrap();
    value["preview"] = json!({"format": "png", "data": "not base64"});
    let doc = Document::from_json(&value.to_string(), MockKernel::default()).unwrap();
    assert_eq!(doc.design_preview(), None);
    assert_eq!(doc.load_warnings().len(), 1, "{:?}", doc.load_warnings());
    assert!(doc.load_warnings()[0].starts_with("the design's preview is left out: "));
    assert!(doc.unknown_fields().fields.is_empty());
    assert!(!doc.to_json().contains("\"preview\""));

    // Null, as a hand-edited file may have it: none, no warning.
    value["preview"] = Value::Null;
    let doc = Document::from_json(&value.to_string(), MockKernel::default()).unwrap();
    assert_eq!(doc.design_preview(), None);
    assert!(doc.load_warnings().is_empty());
}

/// The drawn preview's checks: a PNG of at most 256 pixels a side, as the
/// file stores it.
fn assert_drawn(drawn: &DesignPreview, path: &std::path::Path) {
    assert!(drawn.png().starts_with(b"\x89PNG\r\n\x1a\n"));
    assert!(
        drawn.width() > 0 && drawn.width() <= 256,
        "{}",
        drawn.width()
    );
    assert!(
        drawn.height() > 0 && drawn.height() <= 256,
        "{}",
        drawn.height()
    );
    let value: Value = serde_json::from_str(&file_text(path)).unwrap();
    assert_eq!(value["preview"]["format"], "png");
    assert_eq!(value["preview"]["width"], drawn.width());
    assert_eq!(value["preview"]["height"], drawn.height());
}

#[test]
fn a_command_line_save_draws_a_preview_where_the_design_has_none() {
    let dir = unique_temp_dir("design-preview-drawn");
    // A design built here (a script's `run --save`, an import): drawn.
    let path = dir.join("built.mitcad");
    let mut b = block();
    assert_eq!(b.doc.design_preview(), None);
    let saved = b
        .doc
        .save_file_drawing_preview(&path, FileFormat::Single)
        .unwrap();
    assert_eq!(saved.warning, None);
    assert_eq!(saved.text, file_text(&path));
    let drawn = b.doc.design_preview().expect("a preview was drawn");
    assert_drawn(&drawn, &path);
    // Opened again: the drawn preview, no warning.
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(opened.design_preview(), Some(drawn.clone()));
    assert!(
        opened.load_warnings().is_empty(),
        "{:?}",
        opened.load_warnings()
    );

    // A file a plain save wrote without one, read and saved again without
    // computing it first (`convert`): it is computed and gets one.
    let plain = dir.join("plain.mitcad");
    block().doc.save_file(&plain, FileFormat::Single).unwrap();
    assert!(!file_text(&plain).contains("\"preview\""));
    let mut read = Document::load_design(&plain, MockKernel::default()).unwrap();
    assert_eq!(read.design_preview(), None);
    let converted = dir.join("converted.mitcad");
    let saved = read
        .save_file_drawing_preview(&converted, FileFormat::Single)
        .unwrap();
    assert_eq!(saved.warning, None);
    assert_drawn(&read.design_preview().unwrap(), &converted);
    remove_temp(&dir);
}

#[test]
fn a_command_line_save_keeps_the_preview_the_design_has() {
    let dir = unique_temp_dir("design-preview-kept");
    let path = dir.join("app.mitcad");
    let app = preview(200, 150);
    block()
        .doc
        .save_file_previewed(
            &path,
            FileFormat::Single,
            &stamp("2026-12-15T09:00:00Z"),
            Some(app.clone()),
        )
        .unwrap();
    // The application's picture shows the view the user chose: kept,
    // also by a save over the same file and by one after a change.
    let mut opened = Document::load_design(&path, MockKernel::default()).unwrap();
    let copy = dir.join("copy.mitcad");
    let saved = opened
        .save_file_drawing_preview(&copy, FileFormat::Single)
        .unwrap();
    assert_eq!(saved.warning, None);
    assert_eq!(opened.design_preview(), Some(app.clone()));
    let value: Value = serde_json::from_str(&file_text(&copy)).unwrap();
    assert_eq!(value["preview"]["width"], 200);
    assert_eq!(value["preview"]["height"], 150);
    command(
        &mut opened,
        json!({"cmd": "set_design_summary", "title": "Block"}),
    );
    opened
        .save_file_drawing_preview(&path, FileFormat::Single)
        .unwrap();
    assert_eq!(
        Document::load_design(&path, MockKernel::default())
            .unwrap()
            .design_preview(),
        Some(app)
    );
    remove_temp(&dir);
}

#[test]
fn a_command_line_save_with_no_body_to_draw_says_so_and_saves_without_one() {
    let dir = unique_temp_dir("design-preview-none");
    // No body at all.
    let path = dir.join("empty.mitcad");
    let mut empty = Document::new(MockKernel::default());
    let saved = empty
        .save_file_drawing_preview(&path, FileFormat::Single)
        .unwrap();
    let warning = saved.warning.expect("a warning");
    assert_eq!(
        warning,
        "the design is saved without a preview: the design shows no bodies to draw"
    );
    assert!(!file_text(&path).contains("\"preview\""));
    assert_eq!(empty.design_preview(), None);

    // Its only body hidden: nothing the design shows.
    let hidden = dir.join("hidden.mitcad");
    let mut b = block();
    command(
        &mut b.doc,
        json!({"cmd": "set_body_visible", "uid": b.body.to_string(), "visible": false}),
    );
    let saved = b
        .doc
        .save_file_drawing_preview(&hidden, FileFormat::Single)
        .unwrap();
    assert_eq!(saved.warning.as_deref(), Some(warning.as_str()));
    assert!(!file_text(&hidden).contains("\"preview\""));
    assert_eq!(b.doc.design_preview(), None);
    remove_temp(&dir);
}
