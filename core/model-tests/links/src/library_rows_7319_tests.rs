// SPDX-License-Identifier: MIT
//! Equal library parts that keep their components are one row of the bill
//! of materials (mitcad#7319), with the mock kernel and a library in memory
//! (`support/src/valves.rs`): inserted one by one, each a component with a
//! joint of its own, in the list of every component, the structured and the
//! parts-only view, which the window's CSV and PDF are made of. The joint's
//! position and a dimension that the designation does not name leave the
//! row one; another size, another version and what the user gave a part make
//! a row of its own. A drawing's table and balloons:
//! `drawing/src/library_balloons_7319_tests.rs`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{V2, query};
use mitcad_model_tests_support::valves::{close, design, insert, insert_version, own, run};

const VIEWS: [&str; 3] = ["list", "structured", "parts"];

fn listed(doc: &Document<MockKernel>, view: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "parts_list", "view": view, "order": true}),
    )["rows"]
        .as_array()
        .unwrap()
        .clone()
}

/// The valves' rows of a view: their designation, part number and quantity.
fn valves(doc: &Document<MockKernel>, view: &str) -> Vec<(String, String, u64)> {
    let text = |row: &Value, key: &str| row[key].as_str().unwrap_or_default().to_owned();
    listed(doc, view)
        .iter()
        .filter(|row| text(row, "designation").starts_with("Valve"))
        .map(|row| {
            (
                text(row, "designation"),
                text(row, "part_number"),
                row["quantity"].as_u64().unwrap(),
            )
        })
        .collect()
}

#[track_caller]
fn assert_rows(doc: &Document<MockKernel>, wanted: &[(&str, &str, u64)], what: &str) {
    let wanted: Vec<(String, String, u64)> = wanted
        .iter()
        .map(|(name, number, count)| ((*name).to_owned(), (*number).to_owned(), *count))
        .collect();
    for view in VIEWS {
        assert_eq!(valves(doc, view), wanted, "{what}, {view}");
    }
}

/// Where the Lid's corner 10 mm along its x is, seen from the valve.
fn tip(doc: &Document<MockKernel>, valve: OccurrenceUid, x: f64) -> [f64; 3] {
    let a = doc.assembly();
    let component = a.occurrence(valve).unwrap().component;
    let lid = a
        .children(component)
        .find(|o| a.occurrence_name(o.uid).starts_with("Lid"))
        .unwrap()
        .uid;
    let at = doc
        .path_transform(&[valve, lid])
        .apply_point([10.0, 0.0, 0.0]);
    [at[0] - x, at[1], at[2]].map(|v| (v * 1e6).round() / 1e6)
}

#[test]
fn two_valves_inserted_one_by_one_are_one_row_whatever_their_joints_position() {
    let mut doc = design();
    let (first, open) = insert(&mut doc, 0.0, json!({}));
    let (second, closed) = insert(&mut doc, 100.0, json!({}));
    assert_ne!(first, second, "each has a joint of its own");
    close(&mut doc, second, closed);
    // The joint of each is its own: only the second turned.
    assert_eq!(tip(&doc, open, 0.0), [10.0, 0.0, 10.0]);
    assert_eq!(tip(&doc, closed, 100.0), [0.0, 10.0, 10.0]);
    assert_rows(&doc, &[("Valve 20", "", 2)], "open and closed");

    // A third with a part number of the user's.
    let (third, _) = insert(&mut doc, 200.0, json!({}));
    assert_rows(&doc, &[("Valve 20", "", 3)], "three");
    own(&mut doc, third, "Part number", "BV-1");
    assert_rows(
        &doc,
        &[("Valve 20", "", 2), ("Valve 20", "BV-1", 1)],
        "one numbered",
    );
    // What they hold is counted with them in the list of every component.
    let mut counts: Vec<u64> = listed(&doc, "list")
        .iter()
        .map(|row| row["quantity"].as_u64().unwrap())
        .collect();
    counts.sort_unstable();
    assert_eq!(counts, [1, 1, 1, 2, 2, 2]);

    // A copy joins the row of the one it is a copy of.
    run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": closed.to_string()}),
    );
    assert_rows(
        &doc,
        &[("Valve 20", "", 3), ("Valve 20", "BV-1", 1)],
        "one copied",
    );
}

#[test]
fn the_designation_tells_which_sizes_and_dimensions_are_one_row() {
    let mut doc = design();
    insert(&mut doc, 0.0, json!({}));
    // A longer handle, which the designation does not name.
    insert(&mut doc, 100.0, json!({"parameters": {"Handle": "80 mm"}}));
    assert_rows(&doc, &[("Valve 20", "", 2)], "a typed dimension");
    // Another size, which it does.
    insert(&mut doc, 200.0, json!({"parameters": {"D": "25 mm"}}));
    assert_rows(
        &doc,
        &[("Valve 20", "", 2), ("Valve 25", "", 1)],
        "another size",
    );
    // Another version of the library.
    insert_version(&mut doc, V2, 300.0, json!({}));
    assert_rows(
        &doc,
        &[
            ("Valve 20", "", 2),
            ("Valve 25", "", 1),
            ("Valve 20", "", 1),
        ],
        "another version",
    );
}

#[test]
fn what_the_user_gives_a_valve_makes_it_a_row_of_its_own() {
    let mut doc = design();
    let (first, _) = insert(&mut doc, 0.0, json!({}));
    let (second, _) = insert(&mut doc, 100.0, json!({}));
    let counts = |doc: &Document<MockKernel>| {
        VIEWS.map(|view| {
            valves(doc, view)
                .iter()
                .map(|(_, _, count)| *count)
                .collect::<Vec<u64>>()
        })
    };
    let one = || VIEWS.map(|_| vec![2_u64]);
    let two = || VIEWS.map(|_| vec![1_u64, 1]);
    assert_eq!(counts(&doc), one());
    for key in ["Part number", "Supplier", "Description"] {
        own(&mut doc, second, key, "Our own");
        assert_eq!(counts(&doc), two(), "{key}");
        // The same given to both: one part again.
        own(&mut doc, first, key, "Our own");
        assert_eq!(counts(&doc), one(), "{key} of both");
    }
    // A material, also the one that a body without any is weighed as.
    run(
        &mut doc,
        json!({"cmd": "set_component_material", "component": second.to_string(),
               "material": "steel"}),
    );
    assert_eq!(counts(&doc), two(), "a material");
    doc.undo().unwrap();
    assert_eq!(counts(&doc), one());
}

#[test]
fn what_equal_valves_hold_is_counted_together_where_it_is_listed() {
    let mut doc = design();
    let (first, _) = insert(&mut doc, 0.0, json!({}));
    let (second, _) = insert(&mut doc, 100.0, json!({}));
    for valve in [first, second] {
        run(
            &mut doc,
            json!({"cmd": "set_property", "owner": valve.to_string(), "set": "Bill of Materials",
                   "key": "BOM Structure", "value": "Normal"}),
        );
    }
    let rows = |view: &str| -> Vec<(String, u64, u64)> {
        listed(&doc, view)
            .iter()
            .map(|row| {
                let needed = row["order_parts"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .map(|part| part["quantity"].as_u64().unwrap())
                    .sum();
                (
                    row["item"].as_str().unwrap().to_owned(),
                    row["quantity"].as_u64().unwrap(),
                    needed,
                )
            })
            .collect()
    };
    let row = |item: &str, quantity, needed| (item.to_owned(), quantity, needed);
    // Below the one row: what one valve holds, needed twice in all.
    assert_eq!(
        rows("structured"),
        [row("1", 2, 2), row("1.1", 1, 2), row("1.2", 1, 2)]
    );
    assert_eq!(rows("parts"), [row("1", 2, 2), row("2", 2, 2)]);
}
