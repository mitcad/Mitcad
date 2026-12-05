// SPDX-License-Identifier: MIT
//! A chat conversation saved with a single-file design (mitcad#3289) never
//! goes to MitCad Cloud: a design copied into a cloud project's folder with
//! one is saved and uploaded without it, and the folder's file matches the
//! version uploaded.

use serde_json::{Value, json};

use mitcad_model::file::conversation;

use super::{file_id, open_gearbox, save_upload, sign_in};
use crate::fake::{FakeService, seeded};

#[test]
fn a_design_with_a_saved_conversation_is_uploaded_without_it() {
    let fake = FakeService::start(seeded());
    sign_in(&fake);
    let root = open_gearbox(&fake, "conversation");
    let full = root.join("housing.mitcad");
    let mut design: Value =
        serde_json::from_slice(&std::fs::read(&full).expect("design")).expect("JSON");
    design["conversation"] = json!({
        "format": conversation::FORMAT, "version": 1, "saved": "2026-12-04T12:30:00Z",
        "entries": [{"v": 1, "role": "user", "text": "a housing with four bolt holes"}]});
    std::fs::write(&full, serde_json::to_string_pretty(&design).expect("text")).expect("write");

    let answer = save_upload(&root, "housing.mitcad");
    assert_eq!(
        answer["uploaded"]["sent"],
        json!(["housing.mitcad"]),
        "{answer}"
    );
    let local = std::fs::read_to_string(&full).expect("design");
    assert!(!conversation::has_conversation(&local));
    let id = file_id(&fake, "housing.mitcad");
    let world = fake.world();
    let newest = world.versions[&id].last().expect("a version");
    let uploaded = world
        .blobs
        .iter()
        .find(|((_, sha), _)| *sha == newest.content.0)
        .map(|(_, bytes)| String::from_utf8_lossy(bytes).into_owned())
        .expect("the uploaded design");
    assert!(!conversation::has_conversation(&uploaded));
    assert!(!uploaded.contains("four bolt holes"));
    assert_eq!(uploaded, local);
}

#[test]
fn a_saved_history_that_holds_a_conversation_is_not_moved() {
    let saved = |text: &str| crate::workcopy::Saved {
        content: text.as_bytes().to_vec(),
        breps: Vec::new(),
        message: String::new(),
    };
    let clean = "{\"format\": \"mitcad\", \"version\": 2}";
    let holding = "{\"format\": \"mitcad\", \"version\": 2, \"conversation\": {}}";
    let history = vec![
        ("lamp.mitcad".to_owned(), vec![saved(clean)]),
        // Not a design: its text is no conversation of one.
        ("notes.json".to_owned(), vec![saved(holding)]),
    ];
    assert!(crate::workcopy::refuse_conversations(&history).is_ok());
    let history = vec![("lamp.mitcad".to_owned(), vec![saved(clean), saved(holding)])];
    let refused = crate::workcopy::refuse_conversations(&history).expect_err("refused");
    assert!(refused.message.contains("chat conversation"), "{refused:?}");
}
