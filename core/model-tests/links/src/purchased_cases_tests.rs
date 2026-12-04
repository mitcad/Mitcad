// SPDX-License-Identifier: MIT
//! Purchased items in the cases mitcad#2941 left (mitcad#2950), with the
//! mock kernel and the case of `purchased_items_tests` (four magnets per
//! cell, two cells, two hinge pins as long as the case is wide less 2 mm):
//! a kit design that places the case and has screws of its own, inserted
//! from a library with options (one derived part) and saved from a copy as
//! a design of its own that replaces it with a link; the case converted to
//! features; an occurrence of the linked case shown by its envelope in a
//! component made for it; and links saved before their components kept
//! the rows, taking them when the design is opened.

use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;

use super::purchased_inserted_tests::{base, frame, insert, place_again, row, rows};
use super::purchased_items_tests::{case, command, query};

const V1: &str = "2950295029502950295029502950295029502950";

/// One design in a library in memory, named by `designation`.
struct Library {
    text: String,
    designation: &'static str,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-kits".to_owned(),
            url: "https://example.org/kits.git".to_owned(),
            library_name: "Test kits".to_owned(),
            component: request.component.clone(),
            authors: vec!["Kit makers".to_owned()],
            path: "kits/kit.mitcad".to_owned(),
            name: "Kit".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: self.designation.to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// The library part `component` of [`Library`], as `insert_component`
/// names it.
fn library(component: &str) -> Value {
    json!({"id": "test-kits", "url": "https://example.org/kits.git", "rev": V1,
           "component": component})
}

/// The kit: `Screws` (4, the option of the row Standard), the case copied
/// from `case.mitcad` in `dir` and placed `cases` times, and `Screws`
/// screws of its own.
fn kit(dir: &Path, cases: usize) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Screws", "expression": "4", "unit": ""}),
    )
    .unwrap();
    let case = insert(&mut doc, dir, "case.mitcad", "Case", false);
    for _ in 1..cases {
        place_again(&mut doc, case);
    }
    // A feature of its root: the kit is no stand-in for its one case
    // (mitcad#2429), the case a component of its own in it.
    doc.add_sketch(SketchPlane::Xy).unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Screws"],
            "default": "Standard",
            "rows": [{"name": "Standard", "values": {"Screws": "4"}}]}}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Kit screw", "quantity": "Screws",
               "part_number": "M3X8"}),
    )
    .unwrap();
    doc
}

fn component(doc: &Document<MockKernel>, name: &str) -> ComponentUid {
    doc.assembly()
        .components
        .iter()
        .find(|c| c.name == name)
        .unwrap_or_else(|| panic!("no component {name}"))
        .uid
}

#[test]
fn a_design_inserted_with_options_lists_the_items_of_the_designs_inside_it() {
    let dir = mitcad_model::testing::unique_temp_dir("2950-options");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: kit(&dir, 2).to_json(),
        designation: "Kit {Screws}",
    })));
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library("kit"), "name": "Kit",
               "parameters": {"Screws": "6"}}),
    )
    .unwrap();
    let kit: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    // One derived part: its own screws as its options give them, and the
    // items of the case placed twice in it, all of its component.
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert_eq!(listed[&row("Kit screw", "Kit")], 6);
    assert_eq!(listed[&row("Magnet 6x2", "Kit")], 16);
    assert_eq!(listed[&row("Hinge pin, 98 mm", "Kit")], 4);
    let items = query(
        &doc,
        json!({"query": "purchased_items", "component": kit.to_string()}),
    );
    assert_eq!(items["items"][0]["quantity"], "Screws");
    assert_eq!(items["items"][0]["value"]["quantity"], 6);
    assert_eq!(items["items"][1]["designation"], "Magnet 6x2");
    assert_eq!(items["items"][1]["quantity"], "16");
    assert_eq!(
        items["items"][2]["value"],
        json!({"quantity": 4, "length": 98.0})
    );

    // An option changes its own; placed twice, everything doubles.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": kit,
               "parameters": {"Screws": "10"}}),
    )
    .unwrap();
    place_again(&mut doc, kit);
    for view in ["list", "parts"] {
        let listed = rows(&doc, view);
        assert_eq!(listed[&row("Kit screw", "Kit")], 20, "{view}: {listed:?}");
        assert_eq!(listed[&row("Magnet 6x2", "Kit")], 32, "{view}: {listed:?}");
        assert_eq!(
            listed[&row("Hinge pin, 98 mm", "Kit")],
            8,
            "{view}: {listed:?}"
        );
    }
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_component_saved_as_a_design_and_replaced_by_a_link_keeps_its_items() {
    let dir = mitcad_model::testing::unique_temp_dir("2950-save");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    std::fs::write(dir.join("kit.mitcad"), kit(&dir, 1).to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    // The kit copied and placed twice: its screws of the kit, the case's
    // items of the case copied with it.
    let copied = insert(&mut doc, &dir, "kit.mitcad", "Kit", false);
    place_again(&mut doc, copied);
    let before = rows(&doc, "list");
    assert_eq!(before[&row("Kit screw", "Kit")], 8, "{before:?}");
    assert_eq!(before[&row("Magnet 6x2", "Case")], 16, "{before:?}");
    assert_eq!(before[&row("Hinge pin, 98 mm", "Case")], 4, "{before:?}");

    let path = dir.join("saved-kit.mitcad");
    command(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": "Kit", "path": path,
               "replace": true, "base": base(&dir)}),
    )
    .unwrap();
    // The saved design has the kit's screws as its own items, with their
    // values; the case inside it keeps its rows.
    let text = std::fs::read_to_string(&path).unwrap();
    let mut saved = Document::from_json(&text, MockKernel::default()).unwrap();
    saved.recompute();
    let own = query(&saved, json!({"query": "purchased_items"}));
    assert_eq!(own["items"].as_array().unwrap().len(), 1, "{own}");
    assert_eq!(own["items"][0]["designation"], "Kit screw");
    assert_eq!(own["items"][0]["quantity"], "4");
    assert_eq!(own["items"][0]["part_number"], "M3X8");
    let inside = rows(&saved, "list");
    assert_eq!(inside[&row("Magnet 6x2", "Case")], 8, "{inside:?}");

    // Linked as one base feature now: the linked kit lists every item of
    // the design, at once, twice as it is placed twice.
    let kit = component(&doc, "Kit");
    assert!(doc.assembly().component(kit).unwrap().link.is_some());
    let after = rows(&doc, "list");
    assert_eq!(after.len(), 3, "{after:?}");
    assert_eq!(after[&row("Kit screw", "Kit")], 8);
    assert_eq!(after[&row("Magnet 6x2", "Kit")], 16);
    assert_eq!(after[&row("Hinge pin, 98 mm", "Kit")], 4);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_part_converted_to_features_keeps_its_items() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: case().to_json(),
        designation: "Case {Width} {Cells}",
    })));
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library("case"), "name": "Case",
               "parameters": {"Width": "150 mm", "Cells": "3", "Magnets": "1"}}),
    )
    .unwrap();
    let case: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    let options = rows(&doc, "list");
    assert_eq!(options[&row("Magnet 6x2", "Case")], 12, "{options:?}");

    command(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": case}),
    )
    .unwrap();
    // Its rows as the part's values gave them, of its component.
    let listed = rows(&doc, "list");
    assert_eq!(listed, options);
    assert_eq!(listed[&row("Hinge pin, 148 mm", "Case")], 2);
    let items = query(
        &doc,
        json!({"query": "purchased_items", "component": case.to_string()}),
    );
    assert_eq!(items["items"][0]["quantity"], "12");
    assert_eq!(items["items"][1]["length"], "148 mm");
    assert_eq!(items["items"][1]["part_number"], "PIN-175");

    // No longer linked: the derived part that linked it is gone.
    assert!(doc.assembly().component(case).unwrap().link.is_none());

    // Kept with the design, and twice as many placed twice.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(rows(&reopened, "list"), listed);
    place_again(&mut doc, case);
    let listed = rows(&doc, "list");
    assert_eq!(listed[&row("Magnet 6x2", "Case")], 24);
    assert_eq!(listed[&row("Hinge pin, 148 mm", "Case")], 4);
}

#[test]
fn a_component_made_for_occurrences_shown_by_their_envelope_lists_the_items() {
    let dir = mitcad_model::testing::unique_temp_dir("2950-envelope");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, &dir, "case.mitcad", "Case", true);
    place_again(&mut doc, linked);
    let second = doc.assembly().occurrences_of(linked).nth(1).unwrap().uid;
    let shown = command(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": second.to_string(), "detail": 4,
               "base": base(&dir)}),
    )
    .unwrap();
    assert_eq!(shown["changed"], json!(true), "{shown}");
    // The occurrence in a component of its own: each lists the case's
    // items once.
    let twin = component(&doc, "Case Envelope");
    assert_eq!(shown["component"], json!(twin));
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 4, "{listed:?}");
    for name in ["Case", "Case Envelope"] {
        assert_eq!(listed[&row("Magnet 6x2", name)], 8, "{listed:?}");
        assert_eq!(listed[&row("Hinge pin, 98 mm", name)], 2, "{listed:?}");
    }

    // The other occurrence shown by its envelope too: still the case's
    // items twice, whichever component holds them.
    let first = doc.assembly().occurrences_of(linked).next().unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "set_link_envelope", "occurrence": first.to_string(), "detail": 4,
               "base": base(&dir)}),
    )
    .unwrap();
    let listed = rows(&doc, "list");
    let total = |designation: &str| -> u64 {
        listed
            .iter()
            .filter(|((d, _), _)| d == designation)
            .map(|(_, n)| n)
            .sum()
    };
    assert_eq!(total("Magnet 6x2"), 16, "{listed:?}");
    assert_eq!(total("Hinge pin, 98 mm"), 4, "{listed:?}");
    mitcad_model::testing::remove_temp(&dir);
}

/// A design file as one saved before its components kept the purchased
/// items of their designs: without their `purchased`.
fn saved_before(doc: &Document<MockKernel>) -> String {
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mut had = false;
    for c in file["components"].as_array_mut().unwrap() {
        had |= c.as_object_mut().unwrap().remove("purchased").is_some();
    }
    assert!(had, "no component kept rows");
    file.to_string()
}

/// `update_links` as opening the design runs it: its messages.
fn opened(doc: &mut Document<MockKernel>, dir: &Path) -> Vec<String> {
    let answer = command(doc, json!({"cmd": "update_links", "base": base(dir)})).unwrap();
    answer["messages"]
        .as_array()
        .unwrap()
        .iter()
        .map(|m| m.as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn links_saved_before_their_rows_take_them_when_the_design_opens() {
    let dir = mitcad_model::testing::unique_temp_dir("2950-before");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    std::fs::write(dir.join("frame.mitcad"), frame(&dir).to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    insert(&mut doc, &dir, "case.mitcad", "Lone case", true);
    insert(&mut doc, &dir, "frame.mitcad", "Frame", true);
    let wanted = rows(&doc, "list");
    assert_eq!(wanted.len(), 5, "{wanted:?}");
    assert_eq!(wanted[&row("Magnet 6x2", "Lone case")], 8, "{wanted:?}");
    assert_eq!(wanted[&row("Frame screw M4x10", "Frame")], 4, "{wanted:?}");

    // Saved before: nothing listed until the design is opened; then the
    // unchanged files give the rows, the case's of the linked case, the
    // frame's of the frame and its case's of the component made for it.
    let mut old = Document::from_json(&saved_before(&doc), MockKernel::default()).unwrap();
    old.recompute();
    assert!(rows(&old, "list").is_empty());
    let messages = opened(&mut old, &dir);
    for name in ["Lone case", "Frame"] {
        assert!(
            messages
                .iter()
                .any(|m| m.starts_with(name) && m.contains("takes the purchased items")),
            "{name}: {messages:?}"
        );
    }
    assert!(
        !messages.iter().any(|m| m.contains("is updated from")),
        "{messages:?}"
    );
    assert_eq!(rows(&old, "list"), wanted);

    // Opened again: nothing more to take.
    let messages = opened(&mut old, &dir);
    assert!(
        !messages.iter().any(|m| m.contains("purchased")),
        "{messages:?}"
    );
    assert_eq!(rows(&old, "list"), wanted);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_library_part_placed_before_its_rows_takes_them_when_the_design_opens() {
    let library_of = || {
        Arc::new(Library {
            text: case().to_json(),
            designation: "Case {Cells}",
        })
    };
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library_of()));
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": library("case"), "name": "Case"}),
    )
    .unwrap();
    let placed: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    let wanted = rows(&doc, "list");
    assert_eq!(wanted[&row("Magnet 6x2", &doc.assembly().name(placed))], 8);

    let mut old = Document::from_json(&saved_before(&doc), MockKernel::default()).unwrap();
    old.set_link_resolver(Some(library_of()));
    old.recompute();
    assert!(rows(&old, "list").is_empty());
    let dir = mitcad_model::testing::unique_temp_dir("2950-library");
    let messages = opened(&mut old, &dir);
    assert!(
        messages
            .iter()
            .any(|m| m.starts_with("Case") && m.contains("takes the purchased items of")),
        "{messages:?}"
    );
    assert_eq!(rows(&old, "list"), wanted);
    mitcad_model::testing::remove_temp(&dir);
}
