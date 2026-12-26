// SPDX-License-Identifier: MIT
//! Paste New of a linked component whose design has purchased items
//! (mitcad#6740), with the mock kernel and the case of
//! `purchased_items_tests` (four magnets per cell and two hinge pins as
//! long as the case is wide less 2 mm): the copy, made as the case's
//! bodies, lists the same items, for the case linked from a file and for
//! one from a library with options, whose rows are the ones its options
//! gave when it was copied.

use serde_json::json;

use mitcad_model::Document;
use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;

use super::purchased_inserted_tests::{insert, place_again, row, rows};
use super::purchased_items_tests::{case, command, query, with_case_of_options};

/// Pastes the first occurrence of `component` as new: the copy, one base
/// feature that links nothing, and its name.
fn paste_new(doc: &mut Document<MockKernel>, component: ComponentUid) -> (ComponentUid, String) {
    let occurrence = doc.assembly().occurrences_of(component).next().unwrap().uid;
    let answer = command(doc, json!({"cmd": "paste_new", "occurrence": occurrence})).unwrap();
    let copy: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    assert_ne!(copy, component);
    let features: Vec<_> = doc
        .features()
        .filter(|f| f.component == copy)
        .map(|f| f.def.type_name())
        .collect();
    assert_eq!(features, ["base"]);
    assert!(doc.assembly().component(copy).unwrap().link.is_none());
    (copy, doc.assembly().name(copy))
}

#[test]
fn a_linked_component_pasted_as_new_keeps_its_purchased_items() {
    let dir = mitcad_model::testing::unique_temp_dir("6740-pasted-items");
    std::fs::write(dir.join("case.mitcad"), case().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, &dir, "case.mitcad", "Case", true);
    assert_eq!(rows(&doc, "list").len(), 2);

    let (copy, name) = paste_new(&mut doc, linked);
    for view in ["list", "parts"] {
        let listed = rows(&doc, view);
        assert_eq!(listed.len(), 4, "{view}: {listed:?}");
        for component in ["Case", name.as_str()] {
            assert_eq!(
                listed[&row("Magnet 6x2", component)],
                8,
                "{view}: {listed:?}"
            );
            assert_eq!(
                listed[&row("Hinge pin, 98 mm", component)],
                2,
                "{view}: {listed:?}"
            );
        }
    }
    // With all they had: the supplier and the part number too.
    let items = |component: ComponentUid| {
        query(
            &doc,
            json!({"query": "purchased_items", "component": component.to_string()}),
        )["items"]
            .clone()
    };
    assert_eq!(items(copy), items(linked));
    assert_eq!(items(copy)[1]["part_number"], "PIN-175");

    // Per placement of the copy, as for the original.
    place_again(&mut doc, copy);
    let listed = rows(&doc, "list");
    assert_eq!(listed[&row("Magnet 6x2", &name)], 16, "{listed:?}");
    assert_eq!(listed[&row("Magnet 6x2", "Case")], 8, "{listed:?}");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_component_with_options_pasted_as_new_keeps_the_items_of_its_options() {
    let (mut doc, case) = with_case_of_options();
    let original = doc.assembly().name(case);
    let (_, name) = paste_new(&mut doc, case);
    let listed = rows(&doc, "list");
    assert_eq!(listed.len(), 4, "{listed:?}");
    for component in [&original, &name] {
        assert_eq!(listed[&row("Magnet 6x2", component)], 12, "{listed:?}");
        assert_eq!(
            listed[&row("Hinge pin, 148 mm", component)],
            2,
            "{listed:?}"
        );
    }

    // The original's options change its own items only.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": case,
               "parameters": {"Cells": "4"}}),
    )
    .unwrap();
    let listed = rows(&doc, "list");
    // (Its name may follow its options: `Case {Width} {Cells}`.)
    let original = doc.assembly().name(case);
    assert_eq!(listed[&row("Magnet 6x2", &original)], 16, "{listed:?}");
    assert_eq!(listed[&row("Magnet 6x2", &name)], 12, "{listed:?}");
}
