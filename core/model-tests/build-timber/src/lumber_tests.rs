// SPDX-License-Identifier: MIT
//! Lumber of nominal inch sizes (mitcad#3210): a 2x4 placed and framed in
//! a metric and an inch design is cut at its dressed section, 1-1/2 x
//! 3-1/2 in (38.1 x 88.9 mm), and the cut list names its nominal section
//! `2x4` beside it; a metric member keeps its sizes and has no name.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_tests_support::test_library::{all_ok, command, design, part, place, query};

const INCH: f64 = 25.4;

fn near(value: &Value, wanted: f64) -> bool {
    value.as_f64().is_some_and(|v| (v - wanted).abs() < 1e-9)
}

/// The timber rows of the design's cut list.
fn timber_rows(doc: &Document<MockKernel>) -> Vec<Value> {
    let list = query(doc, json!({"query": "build_cut_list"}));
    assert_eq!(list["timber"], true, "{list}");
    list["rows"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|r| r["kind"] == "timber")
        .cloned()
        .collect()
}

/// A design in the length unit given.
fn design_in(units: &str) -> Document<MockKernel> {
    let mut doc = design();
    command(&mut doc, json!({"cmd": "set_units", "length": units})).unwrap();
    doc
}

/// A row of the 2x4: its dressed section and its nominal section by name.
fn assert_2x4(row: &Value) {
    assert!(near(&row["section"]["width"], 3.5 * INCH), "{row}");
    assert!(near(&row["section"]["height"], 1.5 * INCH), "{row}");
    assert_eq!(row["nominal"]["name"], "2x4", "{row}");
    assert!(near(&row["nominal"]["width"], 4.0 * INCH), "{row}");
    assert!(near(&row["nominal"]["height"], 2.0 * INCH), "{row}");
}

#[test]
fn a_2x4_is_cut_at_its_dressed_section_and_listed_by_its_nominal_name() {
    for units in ["mm", "in"] {
        let mut doc = design_in(units);
        // An 8 ft 2x4 and a metric 48x98 member beside it.
        place(
            &mut doc,
            json!({"part": part("lumber2x4"), "at": {"point": [0, 0, 0]}, "length": 96.0 * INCH}),
        );
        place(
            &mut doc,
            json!({"part": part("rows98"), "at": {"point": [500, 0, 0]}, "length": 96.0 * INCH}),
        );
        all_ok(&doc);
        let rows = timber_rows(&doc);
        assert_eq!(rows.len(), 2, "{units}: {rows:?}");
        let lumber = rows
            .iter()
            .find(|r| r["nominal"]["name"] == "2x4")
            .unwrap_or_else(|| panic!("{units}: no 2x4 in {rows:?}"));
        assert_2x4(lumber);
        assert!(near(&lumber["length"], 96.0 * INCH), "{units}: {lumber}");
        // Its mass: the density times the dressed section, not the nominal.
        let volume = 3.5 * 1.5 * 96.0 * INCH.powi(3) / 1e9;
        assert!(
            (lumber["mass"].as_f64().unwrap() - 450.0 * volume).abs() < 1e-9,
            "{units}: {lumber}"
        );
        // The metric member keeps its sizes; its nominal has no name.
        let metric = rows.iter().find(|r| r["nominal"]["name"] != "2x4").unwrap();
        assert_eq!(metric["section"], json!({"width": 98.0, "height": 48.0}));
        assert_eq!(metric["nominal"], json!({"width": 100.0, "height": 50.0}));
    }
}

#[test]
fn a_wall_is_framed_with_2x4s() {
    for units in ["mm", "in"] {
        let mut doc = design_in(units);
        // A wall 4 ft long and 8 ft high, studs at 16 in.
        command(
            &mut doc,
            json!({"cmd": "build_frame", "kind": "wall", "part": part("lumber2x4"),
                   "start": [0, 0, 0], "end": [48.0 * INCH, 0, 0], "height": 96.0 * INCH,
                   "spacing": 16.0 * INCH}),
        )
        .unwrap_or_else(|e| panic!("{units}: build_frame: {e}"));
        all_ok(&doc);
        let rows = timber_rows(&doc);
        assert!(!rows.is_empty(), "{units}: no members");
        for row in &rows {
            assert_2x4(row);
        }
        let members: u64 = rows.iter().map(|r| r["quantity"].as_u64().unwrap()).sum();
        assert!(members >= 6, "{units}: two plates and four studs: {rows:?}");
    }
}
