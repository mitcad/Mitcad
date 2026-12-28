// SPDX-License-Identifier: MIT
//! A nest's lengths as expressions of the design's parameters (mitcad#7222)
//! on the mock kernel: worked out, listed in Where Used, following a
//! parameter's change and its new name, refusing to have it deleted, saved
//! and read again; what puts the layout out of date with its parts, whose
//! own thickness the job has when none is given; Cancel; the share of each
//! sheet the parts cover.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::testing::temp::{remove_temp, unique_temp_dir};
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;

use crate::v_carve_5836_tests::{command, query};

fn parameter(doc: &mut Document<MockKernel>, name: &str, value: f64) {
    command(
        doc,
        json!({"cmd": "add_parameter", "name": name, "value": value}),
    );
}

fn set(doc: &mut Document<MockKernel>, name: &str, value: f64) {
    command(
        doc,
        json!({"cmd": "set_parameter", "name": name, "value": value}),
    );
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn nest(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "cam_nests"}))["nests"][0].clone()
}

/// Two boards 300 x 200, `board` (18) thick, nested on 1000 x 500 sheets
/// whose sizes, spacing and edge clearance are parameters; the job's
/// thickness the parts' own. The answer of the nesting.
fn nested() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_faces.set(true);
    parameter(&mut doc, "board", 18.0);
    parameter(&mut doc, "stock", 1000.0);
    parameter(&mut doc, "room", 8.0);
    let body = command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": 300, "width": 200, "height": "board", "operation": "new_body"}}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0";
    let answer = command(
        &mut doc,
        json!({"cmd": "nest_parts", "parts": [{"body": body, "count": 2, "grain": "length"}],
               "stocks": [{"kind": "rectangle", "width": "stock", "height": "stock / 2"}],
               "spacing": "room", "edge": "room + 2"}),
    );
    (doc, answer)
}

#[test]
fn a_nest_s_lengths_are_worked_out_and_follow_their_parameters() {
    let (mut doc, answer) = nested();
    assert_eq!(answer["thickness"], 18.0);
    let used = answer["used"].as_array().unwrap();
    assert_eq!(used.len(), 1, "{answer}");
    assert!((used[0].as_f64().unwrap() - 0.24).abs() < 1e-9, "{answer}");
    let first = nest(&doc);
    assert_eq!(
        first["lengths"],
        json!({"stocks": [[1000.0, 500.0]], "spacing": 8.0, "edge": 10.0, "thickness": null})
    );
    assert_eq!(first["spacing"], "room");
    assert_eq!(first["out_of_date"], json!([]));

    for name in ["stock", "room"] {
        let uses = query(&doc, json!({"query": "parameter_uses", "name": name}));
        assert_eq!(uses["uses"][0]["text"], "the nest Nest 1", "{uses}");
        let error = refused(&mut doc, json!({"cmd": "delete_parameter", "name": name}));
        assert!(
            error.contains(&format!("parameter {name} is used by the nest Nest 1")),
            "{error}"
        );
    }

    // A changed value moves nothing; the nest and its sheets' setups say
    // that they are out of date.
    set(&mut doc, "room", 12.0);
    let changed = nest(&doc);
    let why = json!(["A length the components were nested with has changed."]);
    assert_eq!(changed["layout"], first["layout"]);
    assert_eq!(changed["lengths"]["edge"], 14.0);
    assert_eq!(changed["out_of_date"], why);
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    assert_eq!(setups[0]["nest"]["out_of_date"], why, "{setups}");
    // Nested again with what it has.
    command(&mut doc, json!({"cmd": "nest_parts", "nest": 1}));
    let again = nest(&doc);
    assert_eq!(again["out_of_date"], json!([]));
    assert_ne!(again["layout"], first["layout"]);
    let setups = query(&doc, json!({"query": "cam_setups"}))["setups"].clone();
    assert!(setups[0]["nest"].get("out_of_date").is_none(), "{setups}");

    // The new name is followed, and nothing else changes.
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "room", "new_name": "cutter"}),
    );
    let renamed = nest(&doc);
    assert_eq!(renamed["spacing"], "cutter");
    assert_eq!(renamed["edge"], "cutter + 2");
    assert_eq!(renamed["layout"], again["layout"]);
    assert_eq!(renamed["out_of_date"], json!([]));

    // Saved and read again.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    command(&mut opened, json!({"cmd": "recompute"}));
    assert_eq!(nest(&opened), renamed);
}

#[test]
fn a_thickness_left_out_is_the_parts_own_when_they_change_too() {
    let (mut doc, _) = nested();
    set(&mut doc, "board", 15.0);
    assert_eq!(
        nest(&doc)["out_of_date"],
        json!(["A component has another size than when it was nested."])
    );
    let again = command(&mut doc, json!({"cmd": "nest_parts", "nest": 1}));
    assert_eq!(again["thickness"], 15.0, "{again}");
    assert_eq!(again["copies"], 2, "{again}");
    assert_eq!(nest(&doc)["out_of_date"], json!([]));
}

#[test]
fn lengths_that_are_none_are_refused_and_plain_numbers_keep_the_file_as_it_was() {
    let (mut doc, _) = nested();
    let before = doc.to_json();
    for (fields, words) in [
        (json!({"spacing": "0 - room"}), "must not be negative"),
        (json!({"thickness": "board - 18"}), "more than zero"),
        (json!({"edge": "no_such_name"}), "no_such_name"),
    ] {
        let mut asked = json!({"cmd": "nest_parts", "nest": 1});
        for (key, value) in fields.as_object().unwrap() {
            asked[key] = value.clone();
        }
        let error = refused(&mut doc, asked);
        assert!(error.contains(words), "{error}");
    }
    assert_eq!(doc.to_json(), before);
    // Numbers cannot change by themselves: nothing more is written.
    command(
        &mut doc,
        json!({"cmd": "nest_parts", "nest": 1, "spacing": 6, "edge": 10,
               "stocks": [{"kind": "rectangle", "width": 1000, "height": 500}]}),
    );
    assert!(nest(&doc)["layout"].get("lengths").is_none());
}

#[test]
fn a_canceled_nesting_changes_nothing() {
    let (mut doc, _) = nested();
    let before = doc.to_json();
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(monitor));
    let error = refused(&mut doc, json!({"cmd": "nest_parts", "nest": 1}));
    assert!(error.contains("canceled"), "{error}");
    doc.set_monitor(None);
    assert_eq!(doc.to_json(), before);
}

/// The job's PDF of a nest of an inch design gives every size in inches; the
/// lengths kept are the same millimetres.
#[test]
fn the_pdf_of_an_inch_design_is_in_inches() {
    let (mut doc, _) = nested();
    // With its unit written, a number in an expression stays the same length.
    command(
        &mut doc,
        json!({"cmd": "nest_parts", "nest": 1, "edge": "room + 2 mm"}),
    );
    let before = nest(&doc);
    assert_eq!(before["lengths"]["edge"], 10.0);
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    assert_eq!(nest(&doc)["layout"], before["layout"]);
    assert_eq!(nest(&doc)["lengths"], before["lengths"]);
    assert_eq!(nest(&doc)["out_of_date"], json!([]));
    let dir = unique_temp_dir("nest-pdf-7222");
    let path = dir.join("job.pdf");
    command(
        &mut doc,
        json!({"cmd": "export_nest_pdf", "nest": 1, "path": path.display().to_string()}),
    );
    let pdf = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
    remove_temp(&dir);
    // 1000 x 500 mm of 18 mm stock, and a board of 300 x 200.
    assert!(pdf.contains("39.37 "), "the stock's width");
    assert!(pdf.contains("19.685 in, 0.709 in thick"), "the stock");
    assert!(pdf.contains("11.811 "), "a board's length");
    assert!(pdf.contains("7.874 "), "a board's width");
    assert!(!pdf.contains(" mm thick"));
}

/// A bare number in an expression is in the design's unit, as in every
/// expression: `room + 2` is 2 in more after a change to inches. The layout
/// stays, and the nest says that a length has changed.
#[test]
fn a_bare_number_in_an_expression_follows_the_design_s_unit() {
    let (mut doc, _) = nested();
    let before = nest(&doc);
    command(&mut doc, json!({"cmd": "set_units", "length": "in"}));
    let after = nest(&doc);
    let edge = after["lengths"]["edge"].as_f64().unwrap();
    assert!((edge - (8.0 + 2.0 * 25.4)).abs() < 1e-9, "{after}");
    assert_eq!(after["lengths"]["spacing"], 8.0);
    assert_eq!(after["layout"], before["layout"]);
    assert_eq!(
        after["out_of_date"],
        json!(["A length the components were nested with has changed."])
    );
}
