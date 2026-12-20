// SPDX-License-Identifier: MIT
//! The Properties palette of 2D drafting in the model space (mitcad#5217):
//! `drafting_properties` and `drafting_set_properties` on the space's
//! selection (`selected`, no `sheet`), the types summed, a mixed
//! selection's common rows and one kind's own rows (a circle's radius
//! typed on two circles, a hatch's scale), a block reference's attribute
//! value and a dynamic property set through its rows, each one undo step,
//! transparencies typed as percents (an entity's and a layer's), a plot
//! style refused in a drawing of color-dependent plot styles, a locked
//! layer's entities refused, and a large selection's answer listing a
//! thousand handles at most.

use std::path::PathBuf;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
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

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": text}}),
    )
}

fn enter(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    )
}

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// Adds entities to the model space: their handles.
fn add(doc: &mut Document<MockKernel>, entities: Value) -> Vec<Value> {
    let added = command(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": entities}),
    );
    added["handles"].as_array().unwrap().clone()
}

/// Selects these entities of the model space, as a click or a window does.
fn select(doc: &mut Document<MockKernel>, handles: &[Value]) {
    command(
        doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "set", "handles": handles}),
    );
}

/// The model space selection's properties, as the Model tab asks.
fn selected(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "drafting_properties", "drawing": "D1", "selected": true}),
    )
}

/// Sets the model space selection's properties, as the Model tab does.
fn set(doc: &mut Document<MockKernel>, mut fields: Value) -> Value {
    fields["cmd"] = json!("drafting_set_properties");
    fields["drawing"] = json!("D1");
    fields["selected"] = json!(true);
    command(doc, fields)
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

#[test]
fn the_model_space_selection_shows_and_sets_its_properties() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let h = add(
        &mut doc,
        json!([{"type": "CIRCLE", "center": [0, 0], "radius": 5},
               {"type": "CIRCLE", "center": [20, 0], "radius": 7},
               {"type": "LINE", "start": [0, 0], "end": [10, 0]}]),
    );
    // Nothing selected: nothing to show.
    assert_eq!(selected(&doc)["count"], 0);

    // A mixed selection: its types summed, the common rows, no kind's.
    select(&mut doc, &h);
    let mixed = selected(&doc);
    assert_eq!(mixed["count"], 3, "{mixed}");
    assert_eq!(mixed["type"], Value::Null);
    assert_eq!(
        mixed["types"],
        json!([{"type": "CIRCLE", "name": "Circle", "count": 2}, {"type": "LINE", "name": "Line", "count": 1}])
    );
    assert!(mixed.get("rows").is_none(), "{mixed}");
    assert_eq!(mixed["layer"], "0");
    assert_eq!(mixed["transparency_name"], "ByLayer");
    assert_eq!(mixed["named_plot_styles"], false);
    assert!(mixed.get("plot_styles").is_none());
    set(&mut doc, json!({"layer": "Walls"}));
    assert_eq!(
        undo_label(&doc),
        "Change the properties of 3 entities of the model space of Drawing1"
    );
    assert_eq!(selected(&doc)["layer"], "Walls");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
               "geometry": {"radius": "3"}}),
    );
    assert!(error.contains("one kind"), "{error}");

    // Two circles: their rows, the radius none where they differ, typed
    // on both as one step.
    select(&mut doc, &h[..2]);
    let circles = selected(&doc);
    assert_eq!(circles["type"], "CIRCLE");
    let radius = row(&circles, "radius");
    assert_eq!(radius["value"], Value::Null, "{radius}");
    assert_eq!(radius["editable"], true);
    set(&mut doc, json!({"geometry": {"radius": "4"}}));
    assert_eq!(row(&selected(&doc), "radius")["value"], json!(4.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(row(&selected(&doc), "radius")["value"], Value::Null);
}

#[test]
fn transparencies_are_typed_as_percents_and_a_layer_has_its_own() {
    let mut doc = drawing();
    let h = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [10, 0]}]),
    );
    select(&mut doc, &h);
    set(&mut doc, json!({"transparency": "40"}));
    let answer = selected(&doc);
    assert_eq!(answer["transparency_name"], "40", "{answer}");
    set(&mut doc, json!({"transparency": "ByBlock"}));
    assert_eq!(selected(&doc)["transparency_name"], "ByBlock");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
               "transparency": "95"}),
    );
    assert!(error.contains("90"), "{error}");

    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "0", "transparency": 30}),
    );
    let layers = query(&doc, json!({"query": "drafting_layers", "drawing": "D1"}));
    assert_eq!(layers["layers"][0]["transparency"], 30, "{layers}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "0", "transparency": 95}),
    );
    assert!(error.contains("0 to 90"), "{error}");

    // A new drawing plots with color-dependent plot styles: its entities
    // have no plot style of their own.
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
               "plot_style": "Normal"}),
    );
    assert!(error.contains("color-dependent"), "{error}");
}

#[test]
fn a_hatch_s_scale_is_set_through_its_rows() {
    let mut doc = drawing();
    add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [100, 0]},
               {"type": "LINE", "start": [100, 0], "end": [100, 60]},
               {"type": "LINE", "start": [100, 60], "end": [0, 60]},
               {"type": "LINE", "start": [0, 60], "end": [0, 0]}]),
    );
    typed(&mut doc, "hatch");
    typed(&mut doc, "10,10");
    enter(&mut doc);
    let hatch = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [10, 30], "tolerance": 0.01}),
    )["entity"]["handle"]
        .clone();
    select(&mut doc, &[hatch]);
    let answer = selected(&doc);
    assert_eq!(answer["type"], "HATCH", "{answer}");
    assert_eq!(row(&answer, "pattern")["shown"], "ANSI31");
    assert!(
        row(&answer, "pattern")["choices"]
            .as_array()
            .unwrap()
            .contains(&json!("ANSI31"))
    );
    assert_eq!(row(&answer, "pattern_scale")["value"], json!(1.0));
    set(&mut doc, json!({"geometry": {"pattern_scale": "2"}}));
    assert_eq!(
        undo_label(&doc),
        "Change the properties of an entity of the model space of Drawing1"
    );
    assert_eq!(row(&selected(&doc), "pattern_scale")["value"], json!(2.0));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(row(&selected(&doc), "pattern_scale")["value"], json!(1.0));
}

#[test]
fn a_block_reference_s_attribute_value_is_set_through_its_row() {
    let mut doc = drawing();
    add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [10, 0]}]),
    );
    for text in ["ATT", "NUMBER", "Door number", "D1", "1,1", "2"] {
        typed(&mut doc, text);
    }
    let handles: Vec<Value> = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1", "window": [[-1, -1], [20, 5]]}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["handle"].clone())
        .collect();
    command(
        &mut doc,
        json!({"cmd": "drafting_define_block", "drawing": "D1", "name": "Door",
               "base": [0, 0], "handles": handles, "originals": "delete"}),
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_insert_block", "drawing": "D1", "block": "Door",
               "at": [50, 0], "values": {"NUMBER": "D7"}}),
    );
    select(&mut doc, &[r["handle"].clone()]);
    let answer = selected(&doc);
    assert_eq!(row(&answer, "name")["shown"], "Door", "{answer}");
    assert_eq!(row(&answer, "name")["editable"], false);
    assert_eq!(row(&answer, "attribute:NUMBER")["shown"], "D7");
    set(&mut doc, json!({"geometry": {"attribute:NUMBER": "D8"}}));
    assert_eq!(
        row(&selected(&doc), "attribute:NUMBER")["shown"],
        "D8",
        "as Edit Attributes sets it"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(row(&selected(&doc), "attribute:NUMBER")["shown"], "D7");
}

/// The synthetic door of mitcad#5191 (its reference has the handle 28).
fn door() -> Document<MockKernel> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../../tools/ui-scripts/drafting-dynamic-door.dxf");
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(), "name": "Door"}),
    );
    doc
}

#[test]
fn a_dynamic_property_is_set_through_its_row() {
    let mut doc = door();
    select(&mut doc, &[json!("28")]);
    let answer = selected(&doc);
    assert_eq!(answer["type"], "INSERT", "{answer}");
    let width = row(&answer, "dynamic:Width");
    assert_eq!(width["label"], "Door Size", "{width}");
    assert_eq!(width["value"], json!(30.0));
    assert_eq!(width["choices"].as_array().unwrap().len(), 4, "{width}");
    assert_eq!(
        row(&answer, "dynamic:Visibility State")["choices"],
        json!(["Open", "Closed"])
    );
    set(&mut doc, json!({"geometry": {"dynamic:Width": "36"}}));
    assert_eq!(
        row(&selected(&doc), "dynamic:Width")["value"],
        json!(36.0),
        "as Dynamic Value sets it"
    );
    set(
        &mut doc,
        json!({"geometry": {"dynamic:Visibility State": "Closed"}}),
    );
    assert_eq!(
        row(&selected(&doc), "dynamic:Visibility State")["shown"],
        "Closed"
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(
        row(&selected(&doc), "dynamic:Visibility State")["shown"],
        "Open"
    );
    assert_eq!(row(&selected(&doc), "dynamic:Width")["value"], json!(36.0));
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
               "geometry": {"dynamic:Width": "25"}}),
    );
    assert!(error.contains("not one of"), "{error}");
}

#[test]
fn a_locked_layer_s_entities_are_refused() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Frame"}),
    );
    let h = add(
        &mut doc,
        json!([{"type": "CIRCLE", "layer": "Frame", "center": [0, 0], "radius": 5}]),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Frame", "locked": true}),
    );
    // A locked layer's entities are never selected: named by handle.
    let answer = query(
        &doc,
        json!({"query": "drafting_properties", "drawing": "D1", "handles": h}),
    );
    assert_eq!(answer["locked"], true, "{answer}");
    assert_eq!(
        row(&answer, "radius")["editable"],
        true,
        "the model says it"
    );
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": h,
               "geometry": {"radius": "3"}}),
    );
    assert!(error.contains("locked layer Frame"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "set", "handles": h}),
    );
    assert!(error.contains("not locked"), "{error}");
    assert_eq!(selected(&doc)["count"], 0, "{}", selected(&doc));
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "selected": true,
               "geometry": {"radius": "3"}}),
    );
    assert!(error.contains("nothing is selected"), "{error}");
}

#[test]
fn a_large_selection_is_summed_and_lists_a_thousand_handles() {
    let mut doc = drawing();
    let circles: Vec<Value> = (0..3000)
        .map(|i| json!({"type": "CIRCLE", "center": [f64::from(i) * 3.0, 0.0], "radius": 1}))
        .collect();
    add(&mut doc, Value::Array(circles));
    command(
        &mut doc,
        json!({"cmd": "drafting_select", "drawing": "D1", "how": "all"}),
    );
    let answer = selected(&doc);
    assert_eq!(answer["count"], 3000);
    assert_eq!(answer["handles"].as_array().unwrap().len(), 1000);
    assert_eq!(
        answer["types"],
        json!([{"type": "CIRCLE", "name": "Circle", "count": 3000}])
    );
    assert_eq!(row(&answer, "radius")["value"], json!(1.0));
    let r = set(&mut doc, json!({"geometry": {"radius": "2"}}));
    assert_eq!(r["count"], 3000);
    assert_eq!(row(&selected(&doc), "radius")["value"], json!(2.0));
}
