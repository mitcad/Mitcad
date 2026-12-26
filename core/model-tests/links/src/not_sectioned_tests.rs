// SPDX-License-Identifier: MIT
//! Library components not sectioned in drawings (mitcad#3135, ISO
//! 128-44), with the mock kernel and a resolver in memory: the library's
//! `not_sectioned` recorded on an inserted part and kept without the
//! library; a section draws such a part whole while it cuts the others,
//! and a sheet's choice sections it again.

use mitcad_model_commands::prelude::*;
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};

use serde_json::{Value, json};

use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryPart};
use mitcad_model_api::DocumentApi;

const URL: &str = "https://example.org/bearings.git";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// A library of blocks (`ball`, `ring`); the components in `whole` are
/// not sectioned.
#[derive(Default)]
struct Parts {
    whole: Mutex<BTreeSet<String>>,
}

impl LinkResolver for Parts {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: mitcad_model::test_support::block().doc.to_json(),
            store: MemoryStore::new(),
            rev: "1111111111111111111111111111111111111111".to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-bearings".to_owned(),
            url: URL.to_owned(),
            library_name: "Test bearings".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: format!("parts/{}.mitcad", request.component),
            name: request.component.clone(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: self.whole.lock().unwrap().contains(&request.component),
            parts: Vec::new(),
        })
    }
}

fn insert(doc: &mut Document<MockKernel>, component: &str) -> ComponentUid {
    let part = LibraryPart {
        library: "test-bearings".to_owned(),
        url: URL.to_owned(),
        rev: "v1.0.0".to_owned(),
        component: component.to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    };
    let options = InsertOptions {
        link: true,
        ..InsertOptions::default()
    };
    doc.insert_library_component(&part, &options).unwrap().0
}

fn body(doc: &Document<MockKernel>, component: ComponentUid) -> BodyUid {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    bodies[0]
}

fn recorded(doc: &Document<MockKernel>, component: ComponentUid) -> bool {
    doc.assembly()
        .component(component)
        .unwrap()
        .library
        .as_ref()
        .unwrap()
        .not_sectioned
}

/// The bodies the kernel was told to leave whole, of every projection.
fn uncut(doc: &Document<MockKernel>) -> Vec<Vec<usize>> {
    doc.kernel().projected_uncut.borrow().clone()
}

#[test]
fn a_library_part_not_sectioned_is_drawn_whole_unless_the_sheet_cuts_it() {
    let parts = Arc::new(Parts::default());
    parts.whole.lock().unwrap().insert("ball".to_owned());
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(parts.clone()));
    let ring = insert(&mut doc, "ring");
    let ball = insert(&mut doc, "ball");
    assert!(recorded(&doc, ball));
    assert!(!recorded(&doc, ring));
    assert!(doc.not_sectioned_by_library(body(&doc, ball), &[]));
    assert!(!doc.not_sectioned_by_library(body(&doc, ring), &[]));

    // Kept without the library.
    let saved = doc.to_json();
    assert_eq!(
        saved.matches("\"not_sectioned\": true").count(),
        1,
        "{saved}"
    );
    let elsewhere = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert!(recorded(&elsewhere, ball));

    // A section through both blocks (60 x 40 x 20 from the origin, the
    // front view's x 0..60 on the sheet's 120..180): the ring cut, the
    // ball whole.
    doc.kernel().cuts_sections.set(true);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "section", "parent": 1,
               "line": [[150, 130], [150, 170]], "at": [320, 150]}),
    );
    query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    let ball_at = |doc: &Document<MockKernel>| {
        let first = doc.assembly().occurrences_of(ball).next().unwrap().uid;
        format!("O{}", first.0)
    };
    // One of the section's two bodies left whole: the ball.
    let given = uncut(&doc);
    assert!(given.iter().any(|u| u.len() == 1), "{given:?}");
    assert!(given.iter().all(|u| u.len() <= 1), "{given:?}");

    // The sheet sections it again.
    doc.kernel().projected_uncut.borrow_mut().clear();
    let occurrence = ball_at(&doc);
    let result = command(
        &mut doc,
        json!({"cmd": "edit_drawing_hatch", "drawing": "D1", "view": 2,
               "occurrence": occurrence, "sectioned": true}),
    );
    assert_eq!(result["hatch"]["sectioned"], true, "{result}");
    query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    let given = uncut(&doc);
    assert!(
        !given.is_empty() && given.iter().all(Vec::is_empty),
        "{given:?}"
    );
}
