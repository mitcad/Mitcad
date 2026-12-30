// SPDX-License-Identifier: MIT
//! The design's properties (mitcad#1088, File › Design Properties…): the
//! summary kept as the root's property set Summary, saved and read back,
//! one undo step; the statistics a stamped save writes, kept by a save
//! that changes nothing, and unknown creation of a file saved before them;
//! the totals of how long it was open and worked on (mitcad#6378).

use serde_json::{Value, json};

use mitcad_model::file::{FileFormat, SaveStamp};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, SessionTime, test_support::block};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn properties(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "design_properties"}))
}

/// The statistics as a file that never counted a session has them: without
/// the two totals, which are 0.
fn uncounted_statistics(doc: &Document<MockKernel>) -> Value {
    let mut statistics = properties(doc)["statistics"].clone();
    let fields = statistics.as_object_mut().unwrap();
    assert_eq!(fields.remove("open_seconds"), Some(json!(0)));
    assert_eq!(fields.remove("active_seconds"), Some(json!(0)));
    statistics
}

/// The root's Summary set as Property Sets… lists it: `Key = text
/// (source[, edited])`.
fn summary_rows(doc: &Document<MockKernel>) -> Vec<String> {
    let answer = query(doc, json!({"query": "property_sets", "component": "C0"}));
    answer["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|s| s["name"] == "Summary")
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .map(|p| {
            let edited = if p["edited"] == true { ", edited" } else { "" };
            format!(
                "{} = {} ({}{edited})",
                p["key"].as_str().unwrap(),
                p["text"].as_str().unwrap(),
                p["source"].as_str().unwrap()
            )
        })
        .collect()
}

fn stamp(time: &str, by: &str) -> SaveStamp {
    SaveStamp {
        time: time.to_owned(),
        by: by.to_owned(),
        with: "MitCad 9.8.7".to_owned(),
    }
}

fn file_value(path: &std::path::Path) -> Value {
    serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap()
}

#[test]
fn the_summary_is_kept_on_the_root_saved_and_read_back() {
    let mut doc = Document::new(MockKernel::default());
    // Nothing set: every field empty, nothing known of the statistics.
    let empty = properties(&doc);
    assert_eq!(empty["set"], "Summary");
    assert_eq!(
        empty["summary"],
        json!({"title": "", "subject": "", "author": "", "keywords": "", "comments": ""})
    );
    assert_eq!(
        empty["statistics"],
        json!({"created": null, "last_saved": null, "last_saved_by": null,
               "last_saved_with": null, "open_seconds": 0, "active_seconds": 0})
    );
    assert_eq!(
        empty["session_counted"],
        json!({"open_seconds": 0, "active_seconds": 0})
    );

    // Title, Author and multi-line Comments in one undo step.
    let set = command(
        &mut doc,
        json!({"cmd": "set_design_summary", "title": "Gearbox housing", "author": "A. Maker",
               "comments": "First line\nSecond line", "subject": ""}),
    );
    assert_eq!(set["changed"], 3);
    assert_eq!(set["summary"]["title"], "Gearbox housing");
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        "Design Properties"
    );
    assert_eq!(
        summary_rows(&doc),
        [
            "Title = Gearbox housing (user)",
            "Author = A. Maker (user)",
            "Comments = First line\nSecond line (user)"
        ]
    );
    // The same texts again change nothing and make no step.
    let again = command(
        &mut doc,
        json!({"cmd": "set_design_summary", "title": "Gearbox housing", "author": "A. Maker"}),
    );
    assert_eq!(again["changed"], 0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(properties(&doc)["summary"]["title"], "");
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(properties(&doc)["summary"]["author"], "A. Maker");

    // Saved and read back: the root's Summary set in the file.
    let text = doc.to_json();
    let file: Value = serde_json::from_str(&text).unwrap();
    let root = file["properties"]
        .as_array()
        .unwrap()
        .iter()
        .find(|o| o["owner"] == "C0")
        .unwrap()
        .clone();
    assert_eq!(root["sets"][0]["name"], "Summary");
    let back = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(properties(&back)["summary"], properties(&doc)["summary"]);
    assert_eq!(
        properties(&back)["summary"]["comments"],
        "First line\nSecond line"
    );

    // An empty text removes the property; an unknown field is refused.
    command(
        &mut doc,
        json!({"cmd": "set_design_summary", "author": "  "}),
    );
    assert_eq!(
        summary_rows(&doc),
        [
            "Title = Gearbox housing (user)",
            "Comments = First line\nSecond line (user)"
        ]
    );
    let error = doc
        .command(&json!({"cmd": "set_design_summary", "revision": "B"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("revision"), "{error}");
}

/// The Component name (mitcad#7917) is the root component's: set with the
/// summary in one step or not at all, and read as Rename leaves it.
#[test]
fn the_component_name_is_the_roots_and_set_with_the_summary() {
    let mut doc = Document::new(MockKernel::default());
    let named = |doc: &Document<MockKernel>| {
        (
            properties(doc)["component_name"].clone(),
            properties(doc)["summary"]["title"].clone(),
        )
    };
    let is = |name: &str, formula: Value, title: &str| {
        (
            json!({"name": name, "formula": formula, "file_name": null}),
            json!(title),
        )
    };
    // The default root name is none.
    assert_eq!(named(&doc), is("", Value::Null, ""));
    let set = command(
        &mut doc,
        json!({"cmd": "set_design_summary", "component_name": " Gearbox ", "title": "Housing"}),
    );
    assert_eq!(set["changed"], 2, "{set}");
    assert_eq!(set["component_name"]["name"], "Gearbox");
    assert_eq!(named(&doc), is("Gearbox", Value::Null, "Housing"));
    assert_eq!(doc.undo_depth(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(named(&doc), is("", Value::Null, ""));
    command(&mut doc, json!({"cmd": "redo"}));

    // A name another component has refuses the title with it.
    command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Shaft"}),
    );
    let depth = doc.undo_depth();
    doc.command(
        &json!({"cmd": "set_design_summary", "component_name": "Shaft", "title": "Other"})
            .to_string(),
    )
    .unwrap_err();
    assert_eq!(named(&doc), is("Gearbox", Value::Null, "Housing"));
    assert_eq!(doc.undo_depth(), depth);

    // Rename and its formula show here; a name typed takes the formula's
    // place, an empty one gives the default back.
    command(
        &mut doc,
        json!({"cmd": "rename_component", "component": "C0", "formula": "'Gear' & 'box 2'"}),
    );
    assert_eq!(
        named(&doc),
        is("Gearbox 2", json!("'Gear' & 'box 2'"), "Housing")
    );
    let set = command(
        &mut doc,
        json!({"cmd": "set_design_summary", "component_name": ""}),
    );
    assert_eq!(set["changed"], 1, "{set}");
    assert_eq!(named(&doc), is("", Value::Null, "Housing"));
    assert_eq!(doc.assembly().root_name, "Root");
}

#[test]
fn a_stamped_save_writes_the_statistics_and_keeps_them_while_nothing_changes() {
    let dir = unique_temp_dir("design-statistics");
    let path = dir.join("block.mitcad");
    let mut b = block();
    // A new design: created at its first save.
    b.doc
        .save_file_stamped(
            &path,
            FileFormat::Single,
            &stamp("2026-11-01T09:00:00Z", "anna"),
        )
        .unwrap();
    let written = file_value(&path)["statistics"].clone();
    assert_eq!(
        written,
        json!({"created": "2026-11-01T09:00:00Z", "last_saved": "2026-11-01T09:00:00Z",
               "last_saved_by": "anna", "last_saved_with": "MitCad 9.8.7"})
    );
    assert_eq!(
        uncounted_statistics(&b.doc),
        written,
        "the document shows what it wrote"
    );

    // Opened: the file's statistics. Saved again with no change: the same
    // bytes, the statistics as they were.
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(uncounted_statistics(&opened), written);
    let before = std::fs::read(&path).unwrap();
    opened
        .save_file_stamped(
            &path,
            FileFormat::Single,
            &stamp("2026-11-02T09:00:00Z", "bea"),
        )
        .unwrap();
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(uncounted_statistics(&opened), written);

    // A change saved: the last save's time, user and program; created kept.
    command(
        &mut b.doc,
        json!({"cmd": "set_design_summary", "title": "Block"}),
    );
    b.doc
        .save_file_stamped(
            &path,
            FileFormat::Single,
            &stamp("2026-11-03T10:30:00Z", "bea"),
        )
        .unwrap();
    assert_eq!(
        file_value(&path)["statistics"],
        json!({"created": "2026-11-01T09:00:00Z", "last_saved": "2026-11-03T10:30:00Z",
               "last_saved_by": "bea", "last_saved_with": "MitCad 9.8.7"})
    );
    // Undo leaves them: they are no part of the design.
    command(&mut b.doc, json!({"cmd": "undo"}));
    assert_eq!(
        properties(&b.doc)["statistics"]["last_saved"],
        "2026-11-03T10:30:00Z"
    );
    // A plain save (scripts, exports of a design) writes them as they are.
    let other = dir.join("copy.mitcad");
    b.doc.save_file(&other, FileFormat::Single).unwrap();
    assert_eq!(
        file_value(&other)["statistics"]["last_saved"],
        "2026-11-03T10:30:00Z"
    );
    remove_temp(&dir);
}

#[test]
fn a_file_saved_before_the_statistics_reads_with_created_unknown() {
    let dir = unique_temp_dir("design-statistics-old");
    let path = dir.join("old.mitcad");
    // A file without statistics, as earlier versions wrote it.
    let b = block();
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    assert!(file_value(&path).get("statistics").is_none());
    let mut old = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(properties(&old)["statistics"]["created"].is_null());

    // Saved with a change: the last save known, the creation still not.
    command(
        &mut old,
        json!({"cmd": "set_design_summary", "subject": "Spare part"}),
    );
    old.save_file_stamped(
        &path,
        FileFormat::Single,
        &stamp("2026-11-04T08:00:00Z", "anna"),
    )
    .unwrap();
    let written = file_value(&path)["statistics"].clone();
    assert!(written.get("created").is_none(), "{written}");
    assert_eq!(written["last_saved"], "2026-11-04T08:00:00Z");
    // Read back and saved again: still unknown.
    let mut again = Document::load_design(&path, MockKernel::default()).unwrap();
    assert!(properties(&again)["statistics"]["created"].is_null());
    command(
        &mut again,
        json!({"cmd": "set_design_summary", "subject": "Spare part, new"}),
    );
    again
        .save_file_stamped(
            &path,
            FileFormat::Single,
            &stamp("2026-11-05T08:00:00Z", "anna"),
        )
        .unwrap();
    assert!(file_value(&path)["statistics"].get("created").is_none());

    // An empty design's file (a project's New Design writes one) is a new
    // design: created when first saved with a change.
    let empty = dir.join("empty.mitcad");
    std::fs::write(&empty, mitcad_model::file::empty_design()).unwrap();
    let mut new = Document::load_design(&empty, MockKernel::default()).unwrap();
    command(
        &mut new,
        json!({"cmd": "set_design_summary", "title": "New"}),
    );
    new.save_file_stamped(
        &empty,
        FileFormat::Single,
        &stamp("2026-11-06T08:00:00Z", "anna"),
    )
    .unwrap();
    assert_eq!(
        file_value(&empty)["statistics"]["created"],
        "2026-11-06T08:00:00Z"
    );

    // Statistics that are not an object are refused.
    let mut broken = file_value(&path);
    broken["statistics"] = json!("yesterday");
    let error = Document::from_json(&broken.to_string(), MockKernel::default())
        .err()
        .expect("refused")
        .to_string();
    assert!(error.contains("statistics"), "{error}");
    remove_temp(&dir);
}

/// The totals the file at `path` holds: open and active seconds.
fn file_totals(path: &std::path::Path) -> (u64, u64) {
    let statistics = file_value(path)["statistics"].clone();
    let seconds = |key: &str| statistics[key].as_u64().unwrap_or(0);
    (seconds("open_seconds"), seconds("active_seconds"))
}

#[test]
fn the_time_of_each_session_is_added_to_the_totals_in_the_file() {
    let dir = unique_temp_dir("design-session-time");
    let path = dir.join("block.mitcad");
    let session = |open_seconds, active_seconds| SessionTime {
        open_seconds,
        active_seconds,
    };
    let save = |doc: &Document<MockKernel>, time: &str| {
        doc.save_file_stamped(&path, FileFormat::Single, &stamp(time, "anna"))
            .unwrap();
    };
    // A file as an earlier MitCad saved it: totals 0.
    let b = block();
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    assert!(file_value(&path).get("statistics").is_none());
    let mut first = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(properties(&first)["statistics"]["open_seconds"], 0);
    assert_eq!(properties(&first)["statistics"]["active_seconds"], 0);

    // Time alone is no change: the save writes no new stamp and no totals.
    let before = std::fs::read(&path).unwrap();
    first.set_session_time(session(120, 60));
    save(&first, "2026-11-01T09:00:00Z");
    assert_eq!(std::fs::read(&path).unwrap(), before);
    assert_eq!(first.counted_session_time(), SessionTime::default());

    // The first session, saved twice: each second once.
    command(
        &mut first,
        json!({"cmd": "set_design_summary", "title": "One"}),
    );
    first.set_session_time(session(600, 300));
    save(&first, "2026-11-01T09:10:00Z");
    assert_eq!(file_totals(&path), (600, 300));
    command(
        &mut first,
        json!({"cmd": "set_design_summary", "title": "Two"}),
    );
    first.set_session_time(session(720, 360));
    save(&first, "2026-11-01T09:12:00Z");
    assert_eq!(file_totals(&path), (720, 360));
    let shown = properties(&first);
    assert_eq!(shown["statistics"]["open_seconds"], 720);
    assert_eq!(shown["session_counted"]["active_seconds"], 360);

    // A save that fails keeps them uncounted.
    command(
        &mut first,
        json!({"cmd": "set_design_summary", "title": "Three"}),
    );
    first.set_session_time(session(800, 400));
    let nowhere = path.join("in-a-file.mitcad");
    assert!(
        first
            .save_file_stamped(
                &nowhere,
                FileFormat::Single,
                &stamp("2026-11-01T09:13:00Z", "anna"),
            )
            .is_err()
    );
    assert_eq!(first.counted_session_time(), session(720, 360));

    // Read again in the same session (Revert): it goes on.
    let mut again = Document::load_design(&path, MockKernel::default()).unwrap();
    again.continue_session(&first);
    command(
        &mut again,
        json!({"cmd": "set_design_summary", "title": "Four"}),
    );
    again.set_session_time(session(900, 450));
    save(&again, "2026-11-01T09:15:00Z");
    assert_eq!(file_totals(&path), (900, 450));

    // Reopened: the totals carried over; a second session adds to them.
    let mut second = Document::load_design(&path, MockKernel::default()).unwrap();
    let carried = properties(&second);
    assert_eq!(carried["statistics"]["open_seconds"], 900);
    assert_eq!(carried["statistics"]["active_seconds"], 450);
    assert_eq!(carried["session_counted"]["open_seconds"], 0);
    command(
        &mut second,
        json!({"cmd": "set_design_summary", "title": "Five"}),
    );
    second.set_session_time(session(60, 30));
    save(&second, "2026-11-02T09:00:00Z");
    assert_eq!(file_totals(&path), (960, 480));
    remove_temp(&dir);
}

#[test]
fn statistics_with_fields_of_another_version_open_unchanged() {
    // MitCad reads the statistics it knows and leaves the others: so an
    // earlier one opens a file with the totals, as this one opens a file
    // with a field of a later one.
    let mut b = block();
    command(
        &mut b.doc,
        json!({"cmd": "set_design_summary", "title": "Block"}),
    );
    let mut file: Value = serde_json::from_str(&b.doc.to_json()).unwrap();
    file["statistics"] = json!({"last_saved_by": "anna", "open_seconds": 90,
                                "active_seconds": 60, "a_later_total": 5});
    let doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    assert!(doc.unknown_fields().fields.is_empty());
    let shown = properties(&doc);
    assert_eq!(shown["summary"]["title"], "Block");
    assert_eq!(shown["statistics"]["open_seconds"], 90);
    assert_eq!(shown["statistics"]["active_seconds"], 60);
    assert_eq!(shown["statistics"]["last_saved_by"], "anna");
}
