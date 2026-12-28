// SPDX-License-Identifier: MIT
//! The `equal_parts` of a bill of materials' rows (mitcad#7323), with the
//! mock kernel and the library of valves in memory
//! (`support/src/valves.rs`): every equal library part of the design with
//! its part number, whatever row it is in, so that a project's part
//! numbering gives them one number. The application's side is its unit test
//! `project_bom`, the two together the UI test
//! `tools/ui-library-part-numbers-test.sh`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::query;
use mitcad_model_tests_support::valves::{design, design_with_seals, insert, own, run};

const VIEWS: [&str; 3] = ["list", "structured", "parts"];

fn rows(doc: &Document<MockKernel>, view: &str, identical: bool) -> Vec<Value> {
    query(
        doc,
        json!({"query": "parts_list", "view": view, "group_identical": identical,
               "equal_parts": true}),
    )["rows"]
        .as_array()
        .unwrap()
        .clone()
}

fn valves(doc: &Document<MockKernel>, view: &str, identical: bool) -> Vec<Value> {
    rows(doc, view, identical)
        .into_iter()
        .filter(|row| row["designation"] == "Valve 20")
        .collect()
}

/// A row's equal parts: each one's owner and part number.
fn equal(row: &Value) -> Vec<(String, String)> {
    row["equal_parts"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|part| {
            assert_eq!(part["edit"]["key"], "Part number", "{part}");
            let text = |key: &str| part[key].as_str().unwrap().to_owned();
            (text("owner"), text("part_number"))
        })
        .collect()
}

/// Gives every equal part without a number the first number its equals
/// have, else the next of `P-1`, `P-2`…, as saving the design does.
fn number_all(doc: &mut Document<MockKernel>, next: &mut u32) {
    // Equal parts of several rows are in each of them: numbered once.
    let mut seen: Vec<Value> = Vec::new();
    for row in rows(doc, "list", false) {
        let parts = row["equal_parts"].as_array().cloned().unwrap_or_default();
        let Some(first) = parts.first().map(|part| part["owner"].clone()) else {
            continue;
        };
        if seen.contains(&first) {
            continue;
        }
        seen.push(first);
        let missing = |part: &&Value| part["part_number"] == "";
        if !parts.iter().any(|part| missing(&part)) {
            continue;
        }
        let number = match parts.iter().find(|part| !missing(part)) {
            Some(part) => part["part_number"].clone(),
            None => {
                *next += 1;
                json!(format!("P-{next}"))
            }
        };
        for part in parts.iter().filter(missing) {
            run(
                doc,
                json!({"cmd": "set_property", "owner": part["owner"], "set": part["edit"]["set"],
                       "key": part["edit"]["key"], "value": number}),
            );
        }
    }
}

#[test]
fn a_valve_inserted_after_the_first_was_numbered_takes_its_number() {
    let mut doc = design();
    let (first, _) = insert(&mut doc, 0.0, json!({}));
    for view in VIEWS {
        assert!(equal(&valves(&doc, view, false)[0]).is_empty(), "{view}");
    }
    own(&mut doc, first, "Part number", "P-0001");
    let (second, _) = insert(&mut doc, 100.0, json!({}));
    let both = |numbers: [&str; 2]| {
        vec![
            (first.to_string(), numbers[0].to_owned()),
            (second.to_string(), numbers[1].to_owned()),
        ]
    };
    for view in VIEWS {
        let listed = valves(&doc, view, false);
        assert_eq!(listed.len(), 2, "a number of its own, {view}");
        for row in &listed {
            assert_eq!(equal(row), both(["P-0001", ""]), "{view}");
        }
    }

    own(&mut doc, second, "Part number", "P-0001");
    for view in VIEWS {
        for identical in [false, true] {
            let listed = valves(&doc, view, identical);
            assert_eq!(listed.len(), 1, "{view}, {identical}");
            assert_eq!(listed[0]["quantity"], 2, "{view}, {identical}");
            assert_eq!(listed[0]["part_number"], "P-0001", "{view}, {identical}");
            assert_eq!(listed[0]["owners"], 2, "{view}, {identical}");
            assert_eq!(equal(&listed[0]), both(["P-0001", "P-0001"]), "{view}");
        }
    }
    // Only when it is asked for.
    let plain = query(&doc, json!({"query": "parts_list"}));
    assert!(plain["rows"][0].get("equal_parts").is_none(), "{plain}");
}

#[test]
fn what_makes_another_part_leaves_it_out() {
    let mut doc = design();
    let (first, _) = insert(&mut doc, 0.0, json!({}));
    let (second, _) = insert(&mut doc, 100.0, json!({}));
    let (third, _) = insert(&mut doc, 200.0, json!({}));
    insert(&mut doc, 300.0, json!({"parameters": {"D": "25 mm"}}));
    own(&mut doc, second, "Part number", "BV-1");
    own(&mut doc, third, "Supplier", "Acme");
    let wanted = vec![
        (first.to_string(), String::new()),
        (second.to_string(), "BV-1".to_owned()),
    ];
    for view in VIEWS {
        let listed = rows(&doc, view, false);
        let of = |owner: String| {
            let row = listed.iter().find(|row| row["owner"] == json!(owner));
            equal(row.unwrap_or_else(|| panic!("no row of {owner}, {view}")))
        };
        assert_eq!(of(first.to_string()), wanted, "{view}");
        assert_eq!(of(second.to_string()), wanted, "{view}");
        assert!(of(third.to_string()).is_empty(), "another supplier, {view}");
        let larger = listed
            .iter()
            .find(|row| row["designation"] == "Valve 25")
            .unwrap();
        assert!(equal(larger).is_empty(), "another size, {view}");
    }
}

#[test]
fn what_equal_valves_hold_is_numbered_alike() {
    let mut doc = design_with_seals();
    let mut next = 0;
    insert(&mut doc, 0.0, json!({}));
    insert(&mut doc, 100.0, json!({}));
    // The valve, its Base and Lid and each body of its Seals.
    number_all(&mut doc, &mut next);
    assert_eq!(next, 5);
    insert(&mut doc, 200.0, json!({}));
    number_all(&mut doc, &mut next);
    assert_eq!(next, 5, "the third takes the numbers of its equals");
    let mut numbers = Vec::new();
    for row in rows(&doc, "list", false) {
        let parts = equal(&row);
        assert_eq!(parts.len(), 3, "{row}");
        assert!(parts.iter().all(|part| part.1 == parts[0].1), "{row}");
        if !numbers.contains(&parts[0].1) {
            numbers.push(parts[0].1.clone());
        }
    }
    numbers.sort_unstable();
    assert_eq!(numbers, ["P-1", "P-2", "P-3", "P-4", "P-5"]);
    for view in VIEWS {
        let listed = valves(&doc, view, false);
        assert_eq!(listed.len(), 1, "{view}");
        assert_eq!(listed[0]["quantity"], 3, "{view}");
    }
}
