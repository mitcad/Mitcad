// SPDX-License-Identifier: MIT
//! The length option of a part cut to length (mitcad#4462): a library
//! design written before its parts cut to length had their length as an
//! option (the parts library before 2.12.0: no configuration table at
//! all, or a closed table of sizes without the length) offers the length
//! its manifest's `build.length` declares, with the manifest's shortest
//! and longest; a design that has the option already, a table whose rows
//! set the length and a part not cut to length are left as they are.

use std::collections::{BTreeMap, BTreeSet};

use serde_json::{Value, json};

use super::*;

/// A design of the parameters `parameters` (name, expression, unit) and
/// the table `configurations` (none when null), as a library stores it.
fn design(parameters: &[(&str, &str, &str)], configurations: Value) -> DocState {
    let parameters: Vec<Value> = parameters
        .iter()
        .map(|(name, expression, unit)| {
            json!({"name": name, "expression": expression, "unit": unit, "comment": ""})
        })
        .collect();
    let mut file = json!({
        "format": "mitcad", "version": 2,
        "units": {"length": "mm", "angle": "deg"},
        "parameters": parameters, "features": [], "bodies": [],
    });
    if !configurations.is_null() {
        file["configurations"] = configurations;
    }
    crate::file::load_state(&file.to_string())
        .unwrap_or_else(|e| panic!("{e}"))
        .0
}

/// A rod cut to length as the parts library before 2.12.0 stored it: its
/// length L and no table.
fn rod() -> DocState {
    design(&[("D", "8 mm", "mm"), ("L", "1980 mm", "mm")], Value::Null)
}

/// The rod's `build` block (its manifest's).
fn rod_build() -> Value {
    json!({"role": "linear",
           "length": {"parameter": "L", "min": "20 mm", "max": "1980 mm", "stock": ["1980 mm"]}})
}

fn naming() -> Naming<'static> {
    Naming {
        pattern: "Spindle TR8x1.5 L={L}",
        standard: "",
        name: "Trapezoidal threaded spindle TR8x1.5 right-hand",
        fallback: "{name} {config}",
        rows: None,
        chosen: "",
    }
}

#[test]
fn a_rod_without_a_table_offers_its_length_within_the_manifests_limits() {
    let build = rod_build();
    let state = with_cut_length_option(&rod(), Some(&build)).expect("the length is offered");
    let table = &state.configurations;
    assert_eq!(table.options, ["L"]);
    assert!(!table.closed);
    assert!(table.open.is_empty());
    assert!(table.rows.is_empty());
    // The manifest's shortest and longest are the parameter's limits.
    let id = state.parameters.find("L").unwrap();
    let limits = state.parameters.get(id).unwrap().limits();
    assert_eq!(limits.min.as_deref(), Some("20 mm"));
    assert_eq!(limits.max.as_deref(), Some("1980 mm"));
    assert_eq!(state.parameters.value(id), Some(1980.0));
    // The choosers' options: L, a range of 20 to 1980 mm.
    let options = options_json(&state, &BTreeMap::new());
    assert_eq!(options[0]["name"], "L", "{options}");
    assert_eq!(options[0]["domain"]["kind"], "range", "{options}");
    assert_eq!(options[0]["domain"]["min"], json!(20.0), "{options}");
    assert_eq!(options[0]["domain"]["max"], json!(1980.0), "{options}");
}

#[test]
fn a_rod_configured_at_a_length_is_named_by_it() {
    let build = rod_build();
    let state = with_cut_length_option(&rod(), Some(&build)).unwrap();
    let values = vec![("L".to_owned(), PartValue::Number(360.0))];
    let pinned: BTreeSet<String> = ["L".to_owned()].into();
    let answer = configure_json(
        &state,
        "Spindle",
        None,
        &values,
        &pinned,
        &BTreeMap::new(),
        Some(&naming()),
    )
    .unwrap();
    assert_eq!(answer["designation"], "Spindle TR8x1.5 L=360", "{answer}");
    assert_eq!(answer["options"][0]["value"], json!(360.0), "{answer}");
    assert_eq!(answer["refused"], Value::Null, "{answer}");
    // Without the option the pattern's {L} is left as it is: what the
    // option mends.
    let plain = configure_json(
        &rod(),
        "Spindle",
        None,
        &values,
        &pinned,
        &BTreeMap::new(),
        Some(&naming()),
    )
    .unwrap();
    assert_eq!(plain["options"], json!([]), "{plain}");
}

#[test]
fn a_closed_table_of_sizes_takes_the_length_as_an_open_option() {
    let tube = design(
        &[
            ("L", "1000 mm", "mm"),
            ("B", "40 mm", "mm"),
            ("Size", "'40'", "Text"),
        ],
        json!({"options": ["Size"], "closed": true, "parameters": ["B"], "default": "40",
               "rows": [{"name": "20", "values": {"Size": "'20'", "B": "20 mm"}},
                        {"name": "40", "values": {"Size": "'40'", "B": "40 mm"}}]}),
    );
    let build = json!({"length": {"parameter": "L", "min": "10 mm", "max": "6000 mm"}});
    let state = with_cut_length_option(&tube, Some(&build)).expect("the length is offered");
    let table = &state.configurations;
    assert_eq!(table.options, ["Size", "L"]);
    assert!(table.closed);
    assert_eq!(table.open, ["L"]);
    assert_eq!(table.rows.len(), 2);
}

#[test]
fn a_design_offering_its_length_already_is_left_as_it_is() {
    let build = rod_build();
    // The parts library from 2.12.0 on: the length its option.
    let option = design(
        &[("L", "1980 mm", "mm")],
        json!({"options": ["L"], "default": "1980 mm",
               "rows": [{"name": "1980 mm", "values": {"L": "1980 mm"}}]}),
    );
    assert!(with_cut_length_option(&option, Some(&build)).is_none());
    // Rows that set the length (a rail's stock rows): chosen by its rows.
    let rows = design(
        &[("L", "600 mm", "mm"), ("Stock", "'600'", "Text")],
        json!({"options": ["Stock"], "closed": true, "parameters": ["L"], "default": "600",
               "rows": [{"name": "600", "values": {"Stock": "'600'", "L": "600 mm"}}]}),
    );
    assert!(with_cut_length_option(&rows, Some(&build)).is_none());
}

#[test]
fn a_part_not_cut_to_length_or_without_the_parameter_gets_no_option() {
    assert!(with_cut_length_option(&rod(), None).is_none());
    let build = json!({"role": "connector"});
    assert!(with_cut_length_option(&rod(), Some(&build)).is_none());
    // A length parameter the design does not have.
    let build = json!({"length": {"parameter": "Length", "min": "20 mm", "max": "1980 mm"}});
    assert!(with_cut_length_option(&rod(), Some(&build)).is_none());
    // A text parameter is no length.
    let text = design(&[("L", "'long'", "Text")], Value::Null);
    let build = json!({"length": {"parameter": "L"}});
    assert!(with_cut_length_option(&text, Some(&build)).is_none());
}

#[test]
fn limits_that_would_move_the_designs_own_length_are_left_out() {
    let long = design(&[("L", "3000 mm", "mm")], Value::Null);
    let build = rod_build();
    let state = with_cut_length_option(&long, Some(&build)).expect("the length is offered");
    assert_eq!(state.configurations.options, ["L"]);
    let id = state.parameters.find("L").unwrap();
    assert!(state.parameters.get(id).unwrap().limits().max.is_none());
    assert_eq!(state.parameters.value(id), Some(3000.0));
}

#[test]
fn the_manifests_length_is_read_with_its_defaults() {
    let read = CutLength::of(Some(&json!({"length": {"min": 20, "max": "1980 mm"}}))).unwrap();
    assert_eq!(read.parameter, "L");
    assert_eq!(read.min.as_deref(), Some("20 mm"));
    assert_eq!(read.max.as_deref(), Some("1980 mm"));
    assert!(CutLength::of(Some(&json!({"length": {}}))).is_none());
    assert!(CutLength::of(Some(&json!({"length": "1980 mm"}))).is_none());
}
