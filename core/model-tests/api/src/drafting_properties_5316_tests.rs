// SPDX-License-Identifier: MIT
//! The Properties palette's rows of 2D drafting (mitcad#5316): a spline's
//! fit tolerance, a leader's, a multileader's, a table's, an image's, a
//! wipeout's and a viewport's rows read through `drafting_properties` and
//! set through `drafting_set_properties`, each set one undo step that
//! undo takes back; a wipeout's turn and clip written as DXF and read
//! back.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refusal(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(error) => error.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// Adds one entity to the model space, or to a sheet's paper space: its
/// handle.
fn add(doc: &mut Document<MockKernel>, sheet: Option<usize>, entity: Value) -> Value {
    let mut c = json!({"cmd": "drafting_add", "drawing": "D1", "entities": [entity]});
    if let Some(s) = sheet {
        c["sheet"] = json!(s);
    }
    command(doc, c)["handles"][0].clone()
}

/// An entity's properties.
fn properties(doc: &Document<MockKernel>, sheet: Option<usize>, h: &Value) -> Value {
    let mut q = json!({"query": "drafting_properties", "drawing": "D1", "handles": [h]});
    if let Some(s) = sheet {
        q["sheet"] = json!(s);
    }
    query(doc, q)
}

/// Sets rows of an entity, as the palette does.
fn set(doc: &mut Document<MockKernel>, sheet: Option<usize>, h: &Value, rows: Value) -> Value {
    let mut c = json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h],
                       "geometry": rows});
    if let Some(s) = sheet {
        c["sheet"] = json!(s);
    }
    command(doc, c)
}

/// A row of an answer by its key.
fn row(answer: &Value, key: &str) -> Value {
    answer["rows"]
        .as_array()
        .unwrap_or_else(|| panic!("no rows: {answer}"))
        .iter()
        .find(|r| r["key"] == key)
        .unwrap_or_else(|| panic!("no row {key}: {answer}"))
        .clone()
}

fn value(doc: &Document<MockKernel>, sheet: Option<usize>, h: &Value, key: &str) -> Value {
    row(&properties(doc, sheet, h), key)["value"].clone()
}

fn number(doc: &Document<MockKernel>, sheet: Option<usize>, h: &Value, key: &str) -> f64 {
    let v = value(doc, sheet, h, key);
    v.as_f64().unwrap_or_else(|| panic!("{key}: {v}"))
}

/// An entity of a drawing's model space as JSON, by its handle.
fn entity(doc: &Document<MockKernel>, drawing: &Value, h: &Value) -> Value {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["handle"] == *h)
        .unwrap_or_else(|| panic!("no entity {h}"))
        .clone()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9 * (1.0 + a.abs().max(b.abs()))
}

const MODEL_STEP: &str = "Change the properties of an entity of the model space of Drawing1";

/// Sets one row of an entity and checks the set is one undo step: shown
/// after, the undo step named, the value before again after undo.
fn one_step(
    doc: &mut Document<MockKernel>,
    sheet: Option<usize>,
    h: &Value,
    key: &str,
    typed: &str,
    after: Value,
) {
    let before = value(doc, sheet, h, key);
    assert_ne!(before, after, "{key}");
    set(doc, sheet, h, json!({ key: typed }));
    assert_eq!(value(doc, sheet, h, key), after, "{key}");
    let step = match sheet {
        None => MODEL_STEP.to_string(),
        Some(_) => "Change the properties of an entity of the paper space of Sheet1 of Drawing1"
            .to_string(),
    };
    assert_eq!(undo_label(doc), step.as_str(), "{key}");
    command(doc, json!({"cmd": "undo"}));
    assert_eq!(value(doc, sheet, h, key), before, "{key} undone");
}

#[test]
fn a_spline_s_fit_tolerance_is_set_as_one_undo_step() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        None,
        json!({"type": "SPLINE", "degree": 3, "knots": [0, 0, 0, 0, 1, 1, 1, 1],
               "control": [[0, 0], [10, 12], [20, -8], [30, 6]],
               "fit": [[0, 0], [10, 8], [20, -4], [30, 6]]}),
    );
    let answer = properties(&doc, None, &h);
    assert_eq!(row(&answer, "fit_tolerance")["label"], "Fit Tolerance");
    assert_eq!(row(&answer, "fit_tolerance")["editable"], true);
    one_step(&mut doc, None, &h, "fit_tolerance", "0.5", json!(0.5));
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h],
               "geometry": {"fit_tolerance": "-1"}}),
    );
    assert!(error.contains("0 or more"), "{error}");

    // Set, the spline is refitted: its control points worked out again.
    let was = entity(&doc, &json!("D1"), &h);
    assert_eq!(
        was["fit"],
        json!([[0.0, 0.0], [10.0, 8.0], [20.0, -4.0], [30.0, 6.0]])
    );
    set(&mut doc, None, &h, json!({"fit_tolerance": "0.5"}));
    let now = entity(&doc, &json!("D1"), &h);
    assert_ne!(now["control"], was["control"], "refitted: {now}");
    assert_eq!(now["fit"], was["fit"]);
    assert_eq!(now["fit_tolerance"], json!(0.5));
}

#[test]
fn a_leader_s_and_a_multileader_s_rows_are_set_as_one_undo_step_each() {
    let mut doc = drawing();
    let leader = add(
        &mut doc,
        None,
        json!({"type": "LEADER", "vertices": [[0, 0], [5, 5], [10, 5]], "style": "0"}),
    );
    one_step(&mut doc, None, &leader, "arrow", "No", json!("No"));
    one_step(&mut doc, None, &leader, "path", "Spline", json!("Spline"));

    let mleader = add(
        &mut doc,
        None,
        json!({"type": "MULTILEADER", "style": "0", "arrow_size": 2.5,
               "content": {"kind": "nothing"}}),
    );
    assert_eq!(
        row(&properties(&doc, None, &mleader), "leader_type")["shown"],
        "Straight"
    );
    one_step(
        &mut doc,
        None,
        &mleader,
        "leader_type",
        "Spline",
        json!("Spline"),
    );
    one_step(&mut doc, None, &mleader, "arrow_size", "4", json!(4.0));
    one_step(&mut doc, None, &mleader, "landing_gap", "2", json!(2.0));
    one_step(&mut doc, None, &mleader, "mleader_scale", "3", json!(3.0));
    one_step(&mut doc, None, &mleader, "dogleg", "No", json!("No"));
}

#[test]
fn a_table_s_cell_text_is_set_as_one_undo_step() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        None,
        json!({"type": "ACAD_TABLE", "at": [0, 50], "style": "0",
               "row_heights": [8, 8], "column_widths": [20, 20],
               "cells": [{"text": "Part"}, {"text": "Count"}, {"text": "Bolt"}, {"text": "4"}]}),
    );
    let answer = properties(&doc, None, &h);
    assert_eq!(row(&answer, "cell:3")["label"], "Cell B2");
    assert_eq!(row(&answer, "rows")["editable"], false);
    one_step(&mut doc, None, &h, "cell:3", "12", json!("12"));
    one_step(&mut doc, None, &h, "at", "10,40", json!([10.0, 40.0]));
}

#[test]
fn an_image_s_rows_are_set_as_one_undo_step_each() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        None,
        json!({"type": "IMAGE", "at": [0, 0], "u": [0.1, 0], "v": [0, 0.1],
               "size": [200, 100], "definition": "0", "clipping": true,
               "clip": [[-0.5, -0.5], [99.5, 49.5]]}),
    );
    assert!(near(number(&doc, None, &h, "width"), 20.0));
    one_step(&mut doc, None, &h, "fade", "30", json!(30.0));
    one_step(&mut doc, None, &h, "brightness", "70", json!(70.0));
    one_step(&mut doc, None, &h, "clipped", "No", json!("No"));
    one_step(&mut doc, None, &h, "at", "5,6", json!([5.0, 6.0]));
    set(&mut doc, None, &h, json!({"width": "40"}));
    assert!(near(number(&doc, None, &h, "width"), 40.0));
    assert!(near(number(&doc, None, &h, "height"), 20.0));
    assert_eq!(undo_label(&doc), MODEL_STEP);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(number(&doc, None, &h, "width"), 20.0));
}

#[test]
fn a_wipeout_s_place_turn_scale_and_clip_are_set_as_one_undo_step_each() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        None,
        json!({"type": "WIPEOUT", "boundary": [[0, 0], [10, 0], [10, 5], [0, 5]]}),
    );
    let answer = properties(&doc, None, &h);
    for key in ["at", "rotation", "scale", "clipped"] {
        assert_eq!(row(&answer, key)["editable"], true, "{key}");
    }
    assert_eq!(row(&answer, "at")["label"], "Position");
    assert_eq!(row(&answer, "clipped")["shown"], "Yes");
    assert!(near(number(&doc, None, &h, "scale"), 10.0));
    one_step(&mut doc, None, &h, "at", "5,5", json!([5.0, 5.0]));
    one_step(&mut doc, None, &h, "scale", "20", json!(20.0));
    one_step(&mut doc, None, &h, "clipped", "No", json!("No"));

    // Turned a quarter: its boundary turned with it, one undo step.
    set(&mut doc, None, &h, json!({"rotation": "90"}));
    assert!(near(
        number(&doc, None, &h, "rotation"),
        std::f64::consts::FRAC_PI_2
    ));
    assert_eq!(undo_label(&doc), MODEL_STEP);
    let turned = entity(&doc, &json!("D1"), &h);
    assert!(
        turned["frame"].is_object(),
        "a turned frame is kept: {turned}"
    );
    let corner = &turned["boundary"][1];
    assert!(
        corner[0].as_f64().unwrap().abs() < 1e-9 && near(corner[1].as_f64().unwrap(), 10.0),
        "the boundary turned with it: {turned}"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(near(number(&doc, None, &h, "rotation"), 0.0));
}

#[test]
fn a_wipeout_s_turn_and_clip_are_exported_as_dxf_and_opened_again() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        None,
        json!({"type": "WIPEOUT", "boundary": [[0, 0], [10, 0], [10, 5], [0, 5]]}),
    );
    set(
        &mut doc,
        None,
        &h,
        json!({"rotation": "30", "clipped": "No"}),
    );
    let dir = unique_temp_dir("drafting-properties-5316");
    let path = dir.join("wipeout.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let opened = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let drawing = opened["drawing"].clone();
    let handles: Vec<Value> = query(
        &doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] == "WIPEOUT")
        .map(|e| e["handle"].clone())
        .collect();
    assert_eq!(handles.len(), 1, "{handles:?}");
    let answer = query(
        &doc,
        json!({"query": "drafting_properties", "drawing": drawing, "handles": [handles[0]]}),
    );
    let turn = row(&answer, "rotation")["value"].as_f64().unwrap();
    assert!(near(turn, 30f64.to_radians()), "{turn}");
    assert_eq!(row(&answer, "clipped")["shown"], "No");
    assert!(near(row(&answer, "scale")["value"].as_f64().unwrap(), 10.0));
}

#[test]
fn a_viewport_s_rows_are_set_as_one_undo_step_each() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        Some(0),
        json!({"type": "VIEWPORT", "center": [100, 100], "width": 100, "height": 50,
               "id": 2, "view_center": [0, 0], "view_height": 100}),
    );
    assert!(near(number(&doc, Some(0), &h, "custom_scale"), 0.5));
    one_step(&mut doc, Some(0), &h, "custom_scale", "1", json!(1.0));
    one_step(&mut doc, Some(0), &h, "width", "120", json!(120.0));
    one_step(&mut doc, Some(0), &h, "display_locked", "Yes", json!("Yes"));
    set(&mut doc, Some(0), &h, json!({"display_locked": "Yes"}));
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "sheet": 0, "handles": [h],
               "geometry": {"custom_scale": "2"}}),
    );
    assert!(error.contains("locked"), "{error}");
}
