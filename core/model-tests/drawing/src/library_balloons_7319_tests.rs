// SPDX-License-Identifier: MIT
//! A drawing's Bill of Materials and its balloons with equal library parts
//! that keep their components (mitcad#7319), with the mock kernel and the
//! library of valves in memory: two valves inserted one by one are one row
//! with the quantity 2 at every level, grouped or not, and the balloon of
//! each has its number; given a part number of its own, one is another row
//! and its balloon has that row's number.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::query;
use mitcad_model_tests_support::valves::{close, design, insert, own, run};

fn label(doc: &Document<MockKernel>, annotation: &Value) -> Value {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
    sheet["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *annotation)
        .unwrap_or_else(|| panic!("no annotation {annotation}"))["label"]
        .clone()
}

/// A balloon on the Lid of a placed valve; its id.
fn balloon(doc: &mut Document<MockKernel>, valve: OccurrenceUid) -> Value {
    let a = doc.assembly();
    let component = a.occurrence(valve).unwrap().component;
    let lid = a
        .children(component)
        .find(|o| a.occurrence_name(o.uid).starts_with("Lid"))
        .unwrap();
    let path = format!("{valve}/{}", lid.uid);
    let body = doc.component_bodies(lid.component)[0];
    let edge = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .find_map(|e| e.name)
        .unwrap();
    run(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "picks": [{"body": body.to_string(), "occurrence": path, "edge": edge}]}),
    )["annotation"]
        .clone()
}

#[test]
fn the_balloons_of_two_valves_inserted_one_by_one_name_one_row() {
    let mut doc = design();
    let (_, open) = insert(&mut doc, 0.0, json!({}));
    let (second, closed) = insert(&mut doc, 60.0, json!({}));
    close(&mut doc, second, closed);
    run(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    run(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let list = run(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280]}),
    )["annotation"]
        .clone();
    let balloons = [balloon(&mut doc, open), balloon(&mut doc, closed)];
    let numbers = |doc: &Document<MockKernel>| balloons.each_ref().map(|b| label(doc, b));
    for (levels, grouped) in [
        ("top", false),
        ("parts", false),
        ("top", true),
        ("parts", true),
    ] {
        run(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
                   "table": {"levels": levels, "group_identical": grouped}}),
        );
        assert_eq!(label(&doc, &list), "1 Valve 20 x2", "{levels}, {grouped}");
        assert_eq!(numbers(&doc), ["1", "1"], "{levels}, {grouped}");
    }

    run(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "table": {"levels": "top", "group_identical": false}}),
    );
    own(&mut doc, second, "Part number", "BV-1");
    assert_eq!(label(&doc, &list), "1 Valve 20 x1; 2 Valve 20 x1");
    assert_eq!(numbers(&doc), ["1", "2"]);
}
