// SPDX-License-Identifier: MIT
//! Layers, line types, line weights, colors and the Properties palette of
//! 2D drafting (mitcad#4743): the layer commands one undo step each and
//! their refusals, isolate, unisolate and layer previous, a layer frozen
//! in one model space viewport only, line types loaded from the library,
//! the line display, a selection's properties and geometry set and
//! matched, entities on a locked layer refused, and what `drafting_layers`
//! and `drafting_properties` answer.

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

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn layers(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drafting_layers", "drawing": "D1"}))
}

/// A layer of the `drafting_layers` answer by name.
fn layer(answer: &Value, name: &str) -> Value {
    answer["layers"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["name"] == name)
        .unwrap_or_else(|| panic!("no layer {name}: {answer}"))
        .clone()
}

fn properties(doc: &Document<MockKernel>, sheet: Option<usize>, handles: &[&Value]) -> Value {
    let mut q = json!({"query": "drafting_properties", "drawing": "D1", "handles": handles});
    if let Some(si) = sheet {
        q["sheet"] = json!(si);
    }
    query(doc, q)
}

/// Adds entities to the model space: their handles.
fn add(doc: &mut Document<MockKernel>, entities: Value) -> Vec<Value> {
    let added = command(
        doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": entities}),
    );
    added["handles"].as_array().unwrap().clone()
}

#[test]
fn a_new_drawing_lists_layer_0_and_its_line_types() {
    let doc = drawing();
    let answer = layers(&doc);
    assert_eq!(answer["current"], "0", "{answer}");
    let zero = layer(&answer, "0");
    assert_eq!(zero["color"], 7);
    assert_eq!(zero["color_name"], "White");
    assert_eq!(zero["rgb"], "#ffffff");
    assert_eq!(zero["linetype"], "Continuous");
    assert_eq!(zero["lineweight"], -3);
    assert_eq!(zero["on"], true);
    assert_eq!(zero["current"], true);
    let linetypes: Vec<&str> = answer["linetypes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| l["name"].as_str().unwrap())
        .collect();
    assert!(linetypes.contains(&"DASHED"), "{linetypes:?}");
    assert!(!answer["library"].as_array().unwrap().is_empty());
    assert_eq!(answer["lineweights"].as_array().unwrap().len(), 25);
    assert_eq!(answer["isolated"], false);
}

#[test]
fn a_layer_is_added_and_edited_one_undo_step_each() {
    let mut doc = drawing();
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls", "current": true}),
    );
    assert_eq!(added["name"], "Walls");
    assert_eq!(added["drawing"], "D1");
    assert_eq!(undo_label(&doc), "Add layer Walls to Drawing1");
    assert_eq!(layers(&doc)["current"], "Walls");
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "walls",
               "color": 1, "linetype": "DASHED", "lineweight": 35, "locked": true,
               "plot": false, "description": "Outer walls"}),
    );
    assert_eq!(
        undo_label(&doc),
        "Edit layer Walls of Drawing1",
        "its own name"
    );
    let walls = layer(&layers(&doc), "Walls");
    assert_eq!(walls["color"], 1);
    assert_eq!(walls["rgb"], "#ff0000");
    assert_eq!(walls["linetype"], "DASHED");
    assert_eq!(walls["lineweight"], 35);
    assert_eq!(walls["lineweight_name"], "0.35 mm");
    assert_eq!(walls["locked"], true);
    assert_eq!(walls["plot"], false);
    assert_eq!(walls["description"], "Outer walls");
    // A true color, a rename.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls",
               "color": "#336699", "name": "Outer"}),
    );
    let outer = layer(&layers(&doc), "Outer");
    assert_eq!(outer["color"], "#336699");
    assert_eq!(outer["color_name"], "#336699");
    // A layer without a name gets the next free one.
    let next = command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1"}),
    );
    assert_eq!(next["name"], "Layer1");
    assert_eq!(undo_label(&doc), "Add a layer to Drawing1");
}

#[test]
fn layer_edits_are_refused_in_words() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    let cases = [
        (
            json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "WALLS"}),
            "already",
        ),
        (
            json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "a*b"}),
            "cannot have",
        ),
        (
            json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "0", "name": "Base"}),
            "keeps its name",
        ),
        (
            json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "0", "frozen": true}),
            "current layer cannot be frozen",
        ),
        (
            json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Nope", "on": false}),
            "no layer Nope",
        ),
        (
            json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls",
                   "linetype": "NO_SUCH"}),
            "load it first",
        ),
        (
            json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls", "color": 256}),
            "indexed or a true color",
        ),
        (
            json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls",
                   "lineweight": 33}),
            "not a line weight",
        ),
    ];
    let label = undo_label(&doc);
    for (cmd, words) in cases {
        let error = refusal(&mut doc, cmd.clone());
        assert!(error.contains(words), "{cmd}: {error}");
    }
    assert_eq!(undo_label(&doc), label, "nothing changed");
    // A frozen layer is not made current.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls", "frozen": true}),
    );
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_current_layer", "drawing": "D1", "layer": "Walls"}),
    );
    assert!(error.contains("thaw it first"), "{error}");
}

#[test]
fn an_entity_by_layer_is_drawn_in_its_layer_s_properties() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Walls",
               "color": 3, "linetype": "CENTER", "lineweight": 50}),
    );
    let h = add(
        &mut doc,
        json!([{"type": "LINE", "layer": "Walls", "start": [0, 0], "end": [30, 40]}]),
    );
    let answer = properties(&doc, None, &[&h[0]]);
    assert_eq!(answer["count"], 1, "{answer}");
    assert_eq!(answer["type"], "LINE");
    assert_eq!(answer["layer"], "Walls");
    assert_eq!(answer["color"], 256, "by layer");
    assert_eq!(answer["color_name"], "ByLayer");
    assert_eq!(answer["linetype"], "ByLayer");
    assert_eq!(answer["lineweight_name"], "ByLayer");
    assert_eq!(answer["drawn"]["rgb"], "#00ff00");
    assert_eq!(answer["drawn"]["linetype"], "CENTER");
    assert_eq!(answer["drawn"]["lineweight_name"], "0.50 mm");
    let length = answer["geometry"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["key"] == "length")
        .unwrap()
        .clone();
    assert_eq!(length["value"], 50.0);
    assert_eq!(length["editable"], true);
    assert_eq!(length["kind"], "length");
}

#[test]
fn a_selection_s_layer_and_line_type_are_changed_in_the_properties_palette() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Hidden"}),
    );
    let h = add(
        &mut doc,
        json!([{"type": "LINE", "start": [0, 0], "end": [10, 0]},
               {"type": "CIRCLE", "center": [0, 0], "radius": 5, "color": 1}]),
    );
    let both = properties(&doc, None, &[&h[0], &h[1]]);
    assert_eq!(both["count"], 2);
    assert_eq!(both["type"], Value::Null, "two types");
    assert_eq!(both["layer"], "0");
    assert_eq!(both["color"], Value::Null, "varies");
    assert!(both.get("geometry").is_none(), "only for one entity");
    command(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h[0], h[1]],
               "layer": "Hidden", "linetype": "DASHED", "lineweight": 25}),
    );
    assert_eq!(
        undo_label(&doc),
        "Change the properties of 2 entities of the model space of Drawing1"
    );
    let both = properties(&doc, None, &[&h[0], &h[1]]);
    assert_eq!(both["layer"], "Hidden");
    assert_eq!(both["linetype"], "DASHED");
    assert_eq!(both["lineweight"], 25);
    assert_eq!(both["color"], Value::Null, "what it does not set stays");
    // Back to by layer.
    command(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h[0]],
               "linetype": "ByLayer", "color": 256}),
    );
    let one = properties(&doc, None, &[&h[0]]);
    assert_eq!(one["linetype"], "ByLayer");
    assert_eq!(one["color_name"], "ByLayer");
    // A circle's own geometry.
    command(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h[1]],
               "geometry": {"diameter": "30", "center": "5,6"}}),
    );
    let circle = properties(&doc, None, &[&h[1]]);
    let value = |key: &str| {
        circle["geometry"]
            .as_array()
            .unwrap()
            .iter()
            .find(|g| g["key"] == key)
            .unwrap()["value"]
            .clone()
    };
    assert_eq!(value("radius"), 15.0);
    assert_eq!(value("center"), json!([5.0, 6.0]));
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h[0], h[1]],
               "geometry": {"radius": "3"}}),
    );
    assert!(error.contains("one kind"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h[0]],
               "geometry": {"radius": "3"}}),
    );
    assert!(error.contains("no value"), "{error}");
}

#[test]
fn entities_on_a_locked_layer_are_not_edited() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Frame"}),
    );
    let h = add(
        &mut doc,
        json!([{"type": "LINE", "layer": "Frame", "start": [0, 0], "end": [10, 0]}]),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Frame", "locked": true}),
    );
    assert_eq!(properties(&doc, None, &[&h[0]])["locked"], true);
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "handles": [h[0]], "color": 2}),
    );
    assert!(error.contains("locked layer Frame"), "{error}");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_match_layer", "drawing": "D1", "handles": [h[0]], "layer": "0"}),
    );
    assert!(error.contains("locked"), "{error}");
}

#[test]
fn match_properties_and_layer_match_copy_onto_a_selection() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Doors"}),
    );
    let h = add(
        &mut doc,
        json!([{"type": "LINE", "layer": "Doors", "color": 4, "linetype_scale": 2,
                "start": [0, 0], "end": [10, 0]},
               {"type": "LINE", "start": [0, 5], "end": [10, 5]},
               {"type": "LINE", "start": [0, 9], "end": [10, 9]}]),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_match_properties", "drawing": "D1", "source": h[0],
               "handles": [h[1]], "properties": ["color"]}),
    );
    let one = properties(&doc, None, &[&h[1]]);
    assert_eq!(one["color"], 4);
    assert_eq!(one["layer"], "0", "only what it was told");
    command(
        &mut doc,
        json!({"cmd": "drafting_match_properties", "drawing": "D1", "source": h[0],
               "handles": [h[1]]}),
    );
    let one = properties(&doc, None, &[&h[1]]);
    assert_eq!(one["layer"], "Doors");
    assert_eq!(one["linetype_scale"], 2.0);
    assert_eq!(
        undo_label(&doc),
        "Match the properties of an entity of the model space of Drawing1"
    );
    // Layer Match: onto another entity's layer.
    command(
        &mut doc,
        json!({"cmd": "drafting_match_layer", "drawing": "D1", "handles": [h[2]],
               "entity": h[0]}),
    );
    assert_eq!(properties(&doc, None, &[&h[2]])["layer"], "Doors");
    // The layer of a selection made current.
    command(
        &mut doc,
        json!({"cmd": "drafting_current_layer", "drawing": "D1", "entity": h[2]}),
    );
    assert_eq!(layers(&doc)["current"], "Doors");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_current_layer", "drawing": "D1"}),
    );
    assert!(error.contains("a layer or an entity"), "{error}");
}

#[test]
fn isolate_unisolate_and_layer_previous() {
    let mut doc = drawing();
    for name in ["Walls", "Doors", "Grid"] {
        command(
            &mut doc,
            json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": name}),
        );
    }
    let h = add(
        &mut doc,
        json!([{"type": "LINE", "layer": "Doors", "start": [0, 0], "end": [10, 0]}]),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_isolate_layers", "drawing": "D1", "layers": ["Walls"],
               "handles": [h[0]]}),
    );
    assert_eq!(undo_label(&doc), "Isolate layers of Drawing1");
    let answer = layers(&doc);
    assert_eq!(answer["isolated"], true);
    assert_eq!(layer(&answer, "Walls")["on"], true);
    assert_eq!(layer(&answer, "Doors")["on"], true, "the entity's layer");
    assert_eq!(layer(&answer, "Grid")["on"], false);
    assert_eq!(layer(&answer, "0")["on"], false);
    assert_eq!(answer["current"], "Walls");
    command(
        &mut doc,
        json!({"cmd": "drafting_unisolate_layers", "drawing": "D1"}),
    );
    let answer = layers(&doc);
    assert_eq!(answer["isolated"], false);
    assert_eq!(layer(&answer, "Grid")["on"], true);
    assert_eq!(answer["current"], "0");
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_unisolate_layers", "drawing": "D1"}),
    );
    assert!(error.contains("No layers are isolated"), "{error}");
    // Layer Previous: the color before the last change of states.
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_layer", "drawing": "D1", "layer": "Grid", "color": 8}),
    );
    assert_eq!(layer(&layers(&doc), "Grid")["color"], 8);
    command(
        &mut doc,
        json!({"cmd": "drafting_layer_previous", "drawing": "D1"}),
    );
    assert_eq!(undo_label(&doc), "Layer Previous in Drawing1");
    assert_eq!(layer(&layers(&doc), "Grid")["color"], 7);
}

#[test]
fn isolation_is_saved_with_the_drawing() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_isolate_layers", "drawing": "D1", "layers": ["Walls"]}),
    );
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(layers(&loaded)["isolated"], true);
    assert_eq!(layers(&loaded)["previous"], 0, "this session's only");
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn a_layer_is_frozen_in_one_model_space_viewport_only() {
    let mut doc = drawing();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "Walls"}),
    );
    add(
        &mut doc,
        json!([{"type": "LINE", "layer": "Walls", "start": [0, 0], "end": [100, 0]},
               {"type": "LINE", "start": [0, 20], "end": [100, 20]}]),
    );
    let subject = json!({"type": "model_space",
                         "window": {"min": [-5.0, -5.0], "max": [105.0, 25.0]},
                         "scale": 0.5});
    let mut views = Vec::new();
    for at in [[100, 100], [100, 200]] {
        let added = command(
            &mut doc,
            json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base",
                   "subject": subject, "at": at}),
        );
        views.push(added["view"].as_u64().unwrap());
    }
    let walls = layer(&layers(&doc), "Walls")["handle"].clone();
    let frozen = command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": views[0],
               "freeze": ["Walls"]}),
    );
    assert_eq!(frozen["frozen_layers"], json!([walls]));
    assert_eq!(
        undo_label(&doc),
        format!("Change the layers of view {} of Drawing1", views[0])
    );
    let in_view = |doc: &Document<MockKernel>, view: u64| {
        let answer = query(
            doc,
            json!({"query": "drafting_layers", "drawing": "D1", "view": view}),
        );
        layer(&answer, "Walls")["viewport_frozen"].clone()
    };
    assert_eq!(in_view(&doc, views[0]), true);
    assert_eq!(in_view(&doc, views[1]), false);
    // Frozen in the drawing it stays thawed: the layer itself is.
    assert_eq!(layer(&layers(&doc), "Walls")["frozen"], false);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let saved: Vec<Value> = file["drawings"][0]["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v["subject"]["frozen_layers"].clone())
        .collect();
    assert_eq!(saved, [json!([walls]), Value::Null]);
    // Thawed again.
    command(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": views[0],
               "thaw": ["walls"]}),
    );
    assert_eq!(in_view(&doc, views[0]), false);
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_viewport_layers", "drawing": "D1", "view": 999,
               "freeze": ["Walls"]}),
    );
    assert!(error.contains("no view 999"), "{error}");
}

#[test]
fn line_types_are_loaded_and_the_line_display_set() {
    let mut doc = drawing();
    let library = layers(&doc)["library"].as_array().unwrap().clone();
    let name = library[0].as_str().unwrap().to_owned();
    let loaded = command(
        &mut doc,
        json!({"cmd": "drafting_load_linetype", "drawing": "D1", "names": [name]}),
    );
    assert_eq!(loaded["linetypes"].as_array().unwrap().len(), 1);
    let answer = layers(&doc);
    assert!(
        !answer["library"].as_array().unwrap().contains(&json!(name)),
        "loaded: no longer in the library's list"
    );
    assert!(
        answer["linetypes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|l| l["name"] == name.as_str())
    );
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_load_linetype", "drawing": "D1", "names": ["NO_SUCH"]}),
    );
    assert!(error.contains("library has no NO_SUCH"), "{error}");
    command(
        &mut doc,
        json!({"cmd": "drafting_line_display", "drawing": "D1", "ltscale": 2.5,
               "celtscale": 0.5, "lineweights_shown": true}),
    );
    let answer = layers(&doc);
    assert_eq!(answer["ltscale"], 2.5);
    assert_eq!(answer["celtscale"], 0.5);
    assert_eq!(answer["lineweights_shown"], true);
    let error = refusal(
        &mut doc,
        json!({"cmd": "drafting_line_display", "drawing": "D1", "ltscale": 0}),
    );
    assert!(error.contains("more than 0"), "{error}");
}

#[test]
fn a_sheet_s_entities_have_properties_too() {
    let mut doc = drawing();
    let added = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [10, 10], "end": [50, 10]}]}),
    );
    let h = added["handles"][0].clone();
    let answer = properties(&doc, Some(0), &[&h]);
    assert_eq!(answer["count"], 1, "{answer}");
    // A handle not in the space (a view's annotation number) is left out.
    let answer = properties(&doc, Some(0), &[&h, &json!("FFFFF")]);
    assert_eq!(answer["count"], 1, "{answer}");
    assert_eq!(answer["handles"], json!([h]));
    command(
        &mut doc,
        json!({"cmd": "drafting_set_properties", "drawing": "D1", "sheet": 0,
               "handles": [h], "linetype": "PHANTOM"}),
    );
    assert_eq!(properties(&doc, Some(0), &[&h])["linetype"], "PHANTOM");
    assert_eq!(
        undo_label(&doc),
        "Change the properties of an entity of the paper space of Sheet1 of Drawing1"
    );
}
