// SPDX-License-Identifier: MIT
//! Purchased items of designs inserted without options, of designs nested
//! in an inserted design, and on a drawing's parts list (mitcad#2941), with
//! the mock kernel: the case of `purchased_items_tests` (four magnets per
//! cell, two cells, and two hinge pins as long as the case is wide less
//! 2 mm) written to a file, linked and copied without options; a frame
//! design that places the case twice and has screws of its own, itself
//! linked and copied into another design; and a drawing's parts list of
//! the case placed twice. Each lists the rows, their quantities and their
//! lengths, and two placements double them.

use std::collections::BTreeMap;
use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;

use super::purchased_items_tests::{case, command, query};

/// The parts list's purchased rows of a view (`list`, `parts`): (the
/// row's designation, its component's name) → quantity. Each is listed in
/// one row.
pub(super) fn rows(doc: &Document<MockKernel>, view: &str) -> BTreeMap<(String, String), u64> {
    let list = query(doc, json!({"query": "parts_list", "view": view}))["rows"].clone();
    let mut rows = BTreeMap::new();
    for r in list.as_array().unwrap() {
        if r["purchased"] != true {
            continue;
        }
        let uid: ComponentUid = r["component"].as_str().unwrap().parse().unwrap();
        let key = (
            r["designation"].as_str().unwrap().to_owned(),
            doc.assembly().name(uid),
        );
        let before = rows.insert(key, r["quantity"].as_u64().unwrap());
        assert!(before.is_none(), "{view}: a second row of {r} in {list}");
    }
    rows
}

pub(super) fn row(designation: &str, component: &str) -> (String, String) {
    (designation.to_owned(), component.to_owned())
}

pub(super) fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// `file` inserted from `dir` as `name`, linked or copied: its component.
pub(super) fn insert(
    doc: &mut Document<MockKernel>,
    dir: &Path,
    file: &str,
    name: &str,
    link: bool,
) -> ComponentUid {
    let answer = command(
        doc,
        json!({"cmd": "insert_component", "path": file, "base": base(dir), "name": name,
               "link": link}),
    )
    .unwrap_or_else(|e| panic!("{file}: {e}"));
    answer["component"].as_str().unwrap().parse().unwrap()
}

/// A component placed once more where its first occurrence is.
pub(super) fn place_again(doc: &mut Document<MockKernel>, component: ComponentUid) {
    let first = doc.assembly().occurrences_of(component).next().unwrap().uid;
    command(doc, json!({"cmd": "copy_occurrence", "occurrence": first})).unwrap();
}

#[test]
fn a_design_linked_or_copied_without_options_lists_its_items() {
    let dir = mitcad_model::testing::unique_temp_dir("2941-inserted");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());

    // Linked: its items as its own parameters give them, of its component.
    let linked = insert(&mut doc, &dir, "case.mitcad", "Case", true);
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 2, "{listed:?}");
    assert_eq!(listed[&row("Magnet 6x2", "Case")], 8);
    assert_eq!(listed[&row("Hinge pin, 98 mm", "Case")], 2);
    let items = query(
        &doc,
        json!({"query": "purchased_items", "component": linked.to_string()}),
    );
    assert_eq!(items["component"], json!(linked));
    let magnet = &items["items"][0];
    assert_eq!(magnet["designation"], "Magnet 6x2");
    assert_eq!(magnet["quantity"], "8");
    assert_eq!(magnet["value"], json!({"quantity": 8, "length": null}));
    let pin = &items["items"][1];
    assert_eq!(pin["designation"], "Hinge pin");
    assert_eq!(pin["length"], "98 mm");
    assert_eq!(pin["value"], json!({"quantity": 2, "length": 98.0}));
    assert_eq!(pin["supplier"], "Filament shop");
    assert_eq!(pin["part_number"], "PIN-175");

    // Copied: the same rows, of the copy.
    insert(&mut doc, &dir, "case.mitcad", "Copy", false);
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 4, "{listed:?}");
    assert_eq!(listed[&row("Magnet 6x2", "Copy")], 8);
    assert_eq!(listed[&row("Hinge pin, 98 mm", "Copy")], 2);

    // Each placed twice: twice as many, in every view.
    for component in ["Case", "Copy"] {
        let uid = doc
            .assembly()
            .components
            .iter()
            .find(|c| c.name == component)
            .unwrap()
            .uid;
        place_again(&mut doc, uid);
    }
    for view in ["list", "parts"] {
        let listed = rows(&doc, view);
        for component in ["Case", "Copy"] {
            assert_eq!(
                listed[&row("Magnet 6x2", component)],
                16,
                "{view}: {listed:?}"
            );
            assert_eq!(
                listed[&row("Hinge pin, 98 mm", component)],
                4,
                "{view}: {listed:?}"
            );
        }
    }

    // Saved and opened again: the rows the components keep.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["components"][0]["purchased"];
    assert_eq!(kept[0], json!({"designation": "Magnet 6x2", "quantity": 8}));
    assert_eq!(kept[1]["length"], 98.0);
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(rows(&reopened, "list"), rows(&doc, "list"));

    // The file's design changes: the linked case follows when its file is
    // read again; the copy keeps what it was copied with.
    let mut wider = case();
    for (name, expression) in [("Width", "150 mm"), ("Cells", "3")] {
        command(
            &mut wider,
            json!({"cmd": "set_parameter", "name": name, "expression": expression}),
        )
        .unwrap();
    }
    std::fs::write(dir.join("case.mitcad"), wider.to_json()).unwrap();
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": "Case", "base": base(&dir)}),
    )
    .unwrap();
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 4, "{listed:?}");
    assert_eq!(listed[&row("Magnet 6x2", "Case")], 24);
    assert_eq!(listed[&row("Hinge pin, 148 mm", "Case")], 4);
    assert_eq!(listed[&row("Magnet 6x2", "Copy")], 16);
    assert_eq!(listed[&row("Hinge pin, 98 mm", "Copy")], 4);
    mitcad_model::testing::remove_temp(&dir);
}

/// The frame: the case linked from `case.mitcad` in `dir` and placed
/// twice, and four screws of its own.
pub(super) fn frame(dir: &Path) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let case = insert(&mut doc, dir, "case.mitcad", "Case", true);
    place_again(&mut doc, case);
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Frame screw M4x10",
               "quantity": "4", "part_number": "M4X10"}),
    )
    .unwrap();
    doc
}

#[test]
fn items_of_a_design_inside_an_inserted_design_count_every_placement() {
    let dir = mitcad_model::testing::unique_temp_dir("2941-nested");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    let frame = frame(&dir);
    // The frame itself: its screws once, the case's items twice.
    let listed = rows(&frame, "list");
    assert_eq!(listed[&row("Frame screw M4x10", "Root")], 4, "{listed:?}");
    assert_eq!(listed[&row("Magnet 6x2", "Case")], 16, "{listed:?}");
    std::fs::write(dir.join("frame.mitcad"), frame.to_json()).unwrap();

    // Linked with its components: the frame's screws of the linked
    // component, the case's items of the component made for the case.
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, &dir, "frame.mitcad", "Frame", true);
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert_eq!(listed[&row("Frame screw M4x10", "Frame")], 4);
    assert_eq!(listed[&row("Magnet 6x2", "Case")], 16);
    assert_eq!(listed[&row("Hinge pin, 98 mm", "Case")], 4);
    let items = query(
        &doc,
        json!({"query": "purchased_items", "component": "Case"}),
    );
    assert_eq!(items["items"][0]["value"]["quantity"], 8);

    // The frame placed twice: the case is placed four times.
    place_again(&mut doc, linked);
    for view in ["list", "parts"] {
        let listed = rows(&doc, view);
        assert_eq!(
            listed[&row("Frame screw M4x10", "Frame")],
            8,
            "{view}: {listed:?}"
        );
        assert_eq!(listed[&row("Magnet 6x2", "Case")], 32, "{view}: {listed:?}");
        assert_eq!(
            listed[&row("Hinge pin, 98 mm", "Case")],
            8,
            "{view}: {listed:?}"
        );
    }

    // Copied: its components come along with their items.
    let mut copied = Document::new(MockKernel::default());
    let copy = insert(&mut copied, &dir, "frame.mitcad", "Frame", false);
    let case_copy = copied
        .assembly()
        .children(copy)
        .next()
        .map(|o| o.component)
        .unwrap();
    let case_name = copied.assembly().name(case_copy);
    let listed = rows(&copied, "list");
    assert_eq!(listed.len(), 3, "{listed:?}");
    assert_eq!(listed[&row("Frame screw M4x10", "Frame")], 4);
    assert_eq!(listed[&row("Magnet 6x2", &case_name)], 16);
    assert_eq!(listed[&row("Hinge pin, 98 mm", &case_name)], 4);
    place_again(&mut copied, copy);
    let listed = rows(&copied, "list");
    assert_eq!(listed[&row("Frame screw M4x10", "Frame")], 8);
    assert_eq!(listed[&row("Magnet 6x2", &case_name)], 32);
    assert_eq!(listed[&row("Hinge pin, 98 mm", &case_name)], 8);
    mitcad_model::testing::remove_temp(&dir);
}

/// The case linked from `dir` and placed `placements` times, then a
/// drawing of the design from the top with a parts list showing the item,
/// quantity, name and part number: the list's label and the sheet's
/// texts.
fn drawn(dir: &Path, placements: usize) -> (Value, Vec<String>) {
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, dir, "case.mitcad", "Case", true);
    // Each further placement 50 mm along Y, clear of the others (the case
    // is 20 mm deep).
    let first = doc.assembly().occurrences_of(linked).next().unwrap().uid;
    for k in 1..placements {
        command(
            &mut doc,
            json!({"cmd": "copy_occurrence", "occurrence": first,
                   "transform": {"translation": [0, 50 * k, 0]}}),
        )
        .unwrap();
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"})).unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    )
    .unwrap();
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280],
               "table": {"columns": ["item", "quantity", "name", "part_number"]}}),
    )
    .unwrap()["annotation"]
        .as_u64()
        .unwrap();
    let sheet = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    let label = sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == list)
        .unwrap()["label"]
        .clone();
    let texts = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect();
    (label, texts)
}

#[test]
fn a_drawing_parts_list_lists_the_items_of_what_its_view_shows() {
    let dir = mitcad_model::testing::unique_temp_dir("2941-drawing");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    // The case and its items, sorted by name and numbered together: the
    // pin with its length and part number.
    let (label, texts) = drawn(&dir, 1);
    assert_eq!(label, "1 Case x1; 2 Hinge pin, 98 mm x2; 3 Magnet 6x2 x8");
    assert!(texts.iter().any(|t| t == "PIN-175"), "{texts:?}");

    // Placed twice: twice as many.
    let (label, _) = drawn(&dir, 2);
    assert_eq!(label, "1 Case x2; 2 Hinge pin, 98 mm x4; 3 Magnet 6x2 x16");
    mitcad_model::testing::remove_temp(&dir);
}
