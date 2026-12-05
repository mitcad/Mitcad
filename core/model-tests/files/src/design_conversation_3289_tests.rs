// SPDX-License-Identifier: MIT
//! The conversation saved with a single-file design (mitcad#3289): Save
//! Conversation to Model sets it, the single file writes it last and
//! opening keeps it beside the design; later saves keep it, undo leaves
//! it, a save in a project leaves it out and the document lets it go; a
//! design in a project saves it in a single-file copy outside the project;
//! a file without one reads and saves as before, and one that cannot be
//! read is left out with a warning.

use serde_json::{Value, json};

use mitcad_model::Project;
use mitcad_model::file::{FileFormat, conversation};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::{Document, test_support::block};
use mitcad_model_api::DocumentApi;

/// A snapshot as the chat logic makes it, with more entries than the chat
/// panel shows.
fn snapshot(messages: usize) -> Value {
    let entries: Vec<Value> = (0..messages)
        .map(|index| {
            json!({"v": 1, "role": if index % 2 == 0 { "user" } else { "assistant" },
                   "time": "2026-12-04T12:00:00Z", "agent": "claude",
                   "text": format!("message {index}")})
        })
        .collect();
    json!({"format": conversation::FORMAT, "version": 1,
           "saved": "2026-12-04T12:30:00Z", "entries": entries})
}

fn file_text(path: &std::path::Path) -> String {
    std::fs::read_to_string(path).unwrap()
}

#[test]
fn a_saved_conversation_is_written_last_kept_and_read_back() {
    let dir = unique_temp_dir("design-conversation");
    let path = dir.join("block.mitcad");
    let mut b = block();
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    let without = file_text(&path);
    assert!(!conversation::has_conversation(&without));

    let saved = snapshot(1200);
    b.doc.set_design_conversation(Some(saved.clone())).unwrap();
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    let text = file_text(&path);
    assert!(conversation::has_conversation(&text));
    // Last of all: taking it out gives the file as it is without it.
    assert!(text.rfind("\"conversation\"").unwrap() > text.find("\"statistics\"").unwrap_or(0));
    assert_eq!(
        conversation::without_conversation(&text).as_deref(),
        Some(without.as_str())
    );
    assert_eq!(conversation::conversation_of(&text), Some(saved.clone()));

    // Opened elsewhere: every entry, no warning, no unknown field.
    let opened = Document::load_design(&path, MockKernel::default()).unwrap();
    assert_eq!(opened.design_conversation(), Some(saved.clone()));
    assert!(
        opened.load_warnings().is_empty(),
        "{:?}",
        opened.load_warnings()
    );
    assert!(opened.unknown_fields().fields.is_empty());
    assert_eq!(
        opened.design_conversation().unwrap()["entries"]
            .as_array()
            .unwrap()
            .len(),
        1200
    );
    // A later save of the single file keeps it; undo leaves it.
    b.doc
        .command(&json!({"cmd": "set_design_summary", "title": "Block"}).to_string())
        .unwrap();
    b.doc.command(&json!({"cmd": "undo"}).to_string()).unwrap();
    assert_eq!(b.doc.design_conversation(), Some(saved.clone()));
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    assert_eq!(
        conversation::conversation_of(&file_text(&path)),
        Some(saved)
    );
    // Set to none: the file as it was without it.
    b.doc.set_design_conversation(None).unwrap();
    b.doc.save_file(&path, FileFormat::Single).unwrap();
    assert!(!conversation::has_conversation(&file_text(&path)));
    remove_temp(&dir);
}

#[test]
fn a_design_in_a_project_never_writes_it() {
    let dir = unique_temp_dir("design-conversation-project");
    let outside = dir.join("outside");
    let project = dir.join("project");
    std::fs::create_dir_all(&outside).unwrap();
    std::fs::create_dir_all(&project).unwrap();
    Project::init(&project).unwrap();
    let local = outside.join("block.mitcad");
    let b = block();
    b.doc.set_design_conversation(Some(snapshot(3))).unwrap();
    b.doc.save_file(&local, FileFormat::Single).unwrap();
    assert!(conversation::has_conversation(&file_text(&local)));

    // Save As into the project: its file has none, and the document lets
    // it go; the standalone file keeps its own.
    let inside = project.join("block.mitcad");
    b.doc.save_file(&inside, FileFormat::Auto).unwrap();
    assert!(!conversation::has_conversation(&file_text(&inside)));
    assert_eq!(b.doc.design_conversation(), None);
    assert!(!conversation::has_conversation(&b.doc.to_json()));
    assert!(conversation::has_conversation(&file_text(&local)));
    let reopened = Document::load_design(&local, MockKernel::default()).unwrap();
    assert_eq!(reopened.design_conversation(), Some(snapshot(3)));

    // A design in the project saves its conversation in a single-file
    // copy outside the project; the document and its file stay as they
    // are, and a copy into the project is refused.
    let opened = Document::load_design(&inside, MockKernel::default()).unwrap();
    let copy = outside.join("block with conversation.mitcad");
    opened
        .save_copy_with_conversation(&inside, &copy, &snapshot(5))
        .unwrap();
    assert_eq!(
        conversation::conversation_of(&file_text(&copy)),
        Some(snapshot(5))
    );
    assert_eq!(opened.design_conversation(), None);
    assert!(!conversation::has_conversation(&file_text(&inside)));
    assert!(
        opened
            .save_copy_with_conversation(&inside, &project.join("copy.mitcad"), &snapshot(5))
            .is_err()
    );
    assert!(!project.join("copy.mitcad").exists());
    let copied = Document::load_design(&copy, MockKernel::default()).unwrap();
    assert_eq!(copied.design_conversation(), Some(snapshot(5)));
    remove_temp(&dir);
}

#[test]
fn a_file_without_one_reads_as_before_and_a_bad_one_is_left_out() {
    let b = block();
    let text = b.doc.to_json();
    let old = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(old.design_conversation(), None);
    assert_eq!(old.to_json(), text);

    let mut value: Value = serde_json::from_str(&text).unwrap();
    value["conversation"] = json!({"format": "mitcad-conversation", "version": 9, "entries": []});
    let doc = Document::from_json(&value.to_string(), MockKernel::default()).unwrap();
    assert_eq!(doc.design_conversation(), None);
    assert_eq!(doc.load_warnings().len(), 1, "{:?}", doc.load_warnings());
    assert!(
        doc.load_warnings()[0].starts_with("the conversation saved with the design is left out: ")
    );
    assert!(doc.unknown_fields().fields.is_empty());
    // A snapshot of the wrong form is refused, the design keeps none.
    assert!(
        doc.set_design_conversation(Some(json!({"entries": []})))
            .is_err()
    );
    assert_eq!(doc.design_conversation(), None);
}
