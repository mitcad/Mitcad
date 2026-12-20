// SPDX-License-Identifier: MIT
//! Sketch interop of 2D drafting (mitcad#4754): `drafting_from_sketch`
//! copies a sketch's curves into a drawing (construction geometry on the
//! layer `construction`), a `sketch_fragment`'s `clip` pastes through the
//! command line's PasteClip, `drafting_to_sketch` pastes a drafting copy
//! into a sketch through its DXF import, leaving out what a sketch has no
//! place for, and `drafting_clip_outline` gives the Paste preview; each
//! command one undo step. A sketch's construction line, center line and
//! construction point copied into a drawing and back come back as they
//! were, a drawing's own entities on a layer named `construction` as
//! profile geometry (mitcad#5190).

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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn first(result: &Value, key: &str) -> String {
    result[key][0].as_str().unwrap().to_owned()
}

/// The entities of a drawing's model space in draw order (construction
/// lines too, by crossing).
fn entities(doc: &Document<MockKernel>, drawing: &str) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

fn near(v: &Value, x: f64, y: f64) -> bool {
    (v[0].as_f64().unwrap() - x).abs() < 1e-9 && (v[1].as_f64().unwrap() - y).abs() < 1e-9
}

/// Sketch1 (F1) with a line from (10, 10) to (40, 10), a circle of
/// diameter 20 about (50, 50) and a construction line from (0, 0) to
/// (0, 30), and the drawing D1. Returns the line and the circle.
fn design() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    let line = first(
        &command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [10, 10], "end": [40, 10]}),
        ),
        "made",
    );
    let circle = first(
        &command(
            &mut doc,
            json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [50, 50], "diameter": 20}),
        ),
        "curves",
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [0, 30],
               "construction": true}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    (doc, line, circle)
}

/// The name of the layer an entity of a drawing's model space is on.
fn layer_of(doc: &Document<MockKernel>, drawing: &str, entity: &Value) -> String {
    let properties = query(
        doc,
        json!({"query": "drafting_properties", "drawing": drawing,
               "handles": [entity["handle"]]}),
    );
    properties["layer"].as_str().unwrap().to_owned()
}

#[test]
fn a_whole_sketch_goes_into_a_drawing_with_its_construction_on_a_layer_of_its_own() {
    let (mut doc, _, _) = design();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F1"}),
    );
    assert_eq!(r["handles"].as_array().unwrap().len(), 3, "{r}");
    assert_eq!(r["left_out"], 0, "{r}");
    assert_eq!(
        undo_label(&doc),
        "Copy Sketch1 into the model space of Drawing1"
    );
    let all = entities(&doc, "D1");
    // The sketch's coordinates: the line where it is, the circle by its
    // radius; the points of the curves are not points of their own.
    let line = all
        .iter()
        .find(|e| e["type"] == "LINE" && near(&e["start"], 10.0, 10.0))
        .unwrap_or_else(|| panic!("the line: {all:?}"));
    assert!(near(&line["end"], 40.0, 10.0), "{line}");
    let circle = all.iter().find(|e| e["type"] == "CIRCLE").unwrap();
    assert!(near(&circle["center"], 50.0, 50.0), "{circle}");
    assert!((circle["radius"].as_f64().unwrap() - 10.0).abs() < 1e-9);
    assert!(all.iter().all(|e| e["type"] != "POINT"), "{all:?}");
    let construction = all
        .iter()
        .find(|e| e["type"] == "LINE" && near(&e["start"], 0.0, 0.0))
        .unwrap();
    assert_eq!(layer_of(&doc, "D1", construction), "construction");
    assert_eq!(layer_of(&doc, "D1", line), "0");

    // One undo step takes it all back (the drawing had no entities).
    command(&mut doc, json!({"cmd": "undo"}));
    let left = doc
        .query(
            &json!({"query": "drafting_query", "drawing": "D1",
                    "window": [[-1000, -1000], [1000, 1000]]})
            .to_string(),
        )
        .ok()
        .and_then(|answer| serde_json::from_str::<Value>(&answer).ok())
        .and_then(|answer| answer["entities"].as_array().map(Vec::len))
        .unwrap_or(0);
    assert_eq!(left, 0);
}

#[test]
fn items_of_a_sketch_go_where_their_base_point_is_put() {
    let (mut doc, line, _) = design();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F1",
               "items": [line], "at": [100, 100]}),
    );
    assert_eq!(r["handles"].as_array().unwrap().len(), 1, "{r}");
    let all = entities(&doc, "D1");
    assert!(near(&all[0]["start"], 100.0, 100.0), "{all:?}");
    assert!(near(&all[0]["end"], 130.0, 100.0), "{all:?}");

    // A sketch the design does not have: refused in words.
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F9"}),
    );
    assert!(error.contains("does not exist"), "{error}");
}

#[test]
fn a_sketch_copy_carries_a_clip_that_pasteclip_pastes() {
    let (mut doc, line, circle) = design();
    let copied = query(
        &doc,
        json!({"query": "sketch_fragment", "sketch": "F1", "items": [line, circle]}),
    );
    let clip = copied["clip"].clone();
    assert_eq!(clip["source"], "sketch", "{copied}");
    assert_eq!(clip["entities"].as_array().unwrap().len(), 2, "{clip}");
    // The fragment's base point: the line's start.
    assert!(near(&clip["base"], 10.0, 10.0), "{clip}");

    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "pasteclip"},
               "clipboard": clip}),
    );
    assert_eq!(r["command"], "paste_clip", "{r}");
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1",
               "input": {"input": "text", "text": "0,0"}}),
    );
    assert_eq!(r["ended"], "finished", "{r}");
    let all = entities(&doc, "D1");
    assert_eq!(all.len(), 2, "{all:?}");
    assert!(
        all.iter().any(|e| e["type"] == "LINE"
            && near(&e["start"], 0.0, 0.0)
            && near(&e["end"], 30.0, 0.0)),
        "{all:?}"
    );
    assert!(
        all.iter()
            .any(|e| e["type"] == "CIRCLE" && near(&e["center"], 40.0, 40.0)),
        "{all:?}"
    );

    // drafting_paste takes it too.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_paste", "drawing": "D1", "clip": copied["clip"]}),
    );
    assert_eq!(r["handles"].as_array().unwrap().len(), 2, "{r}");
}

#[test]
fn a_drafting_copy_pastes_into_a_sketch_without_what_a_sketch_cannot_hold() {
    let (mut doc, _, _) = design();
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [30, 0]},
            {"type": "CIRCLE", "center": [50, 0], "radius": 5},
            {"type": "XLINE", "base": [0, 0], "direction": [1, 0]}
        ]}),
    );
    let handles: Vec<Value> = entities(&doc, "D1")
        .iter()
        .map(|e| e["handle"].clone())
        .collect();
    let copied = query(
        &doc,
        json!({"query": "drafting_copy", "drawing": "D1", "handles": handles,
               "base": [0, 0]}),
    );
    let clip = copied["clip"].clone();

    // The preview's outline: the line and the circle, the construction
    // line left out.
    let outline = query(
        &doc,
        json!({"query": "drafting_clip_outline", "clip": clip}),
    );
    assert_eq!(outline["entities"], 2, "{outline}");
    assert_eq!(outline["left_out"], 1, "{outline}");
    assert_eq!(outline["outline"].as_array().unwrap().len(), 2);
    assert!(near(&outline["base"], 0.0, 0.0));

    let before = query(&doc, json!({"query": "sketch", "uid": "F1"}))["entities"]
        .as_array()
        .unwrap()
        .len();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_to_sketch", "sketch": "F1", "clip": clip, "at": [100, 20]}),
    );
    assert_eq!(r["curves"], 2, "{r}");
    assert_eq!(r["left_out"], 1, "{r}");
    assert!(!r["made"].as_array().unwrap().is_empty(), "{r}");
    assert_eq!(undo_label(&doc), "Paste into Sketch1");
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    let all = sketch["entities"].as_array().unwrap();
    assert!(all.len() > before, "{sketch}");
    // The circle moved by the base point's move, its radius kept.
    assert!(
        all.iter().any(|e| e["type"] == "circle"
            && near(&e["geometry"]["center"], 150.0, 20.0)
            && (e["geometry"]["radius"].as_f64().unwrap() - 5.0).abs() < 1e-9),
        "{sketch}"
    );

    // One undo step takes it back.
    command(&mut doc, json!({"cmd": "undo"}));
    let after = query(&doc, json!({"query": "sketch", "uid": "F1"}))["entities"]
        .as_array()
        .unwrap()
        .len();
    assert_eq!(after, before);

    // Nothing a sketch can hold: refused in words, nothing changed.
    let xline = entities(&doc, "D1")
        .into_iter()
        .find(|e| e["type"] == "XLINE")
        .unwrap()["handle"]
        .clone();
    let only = query(
        &doc,
        json!({"query": "drafting_copy", "drawing": "D1", "handles": [xline]}),
    );
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_to_sketch", "sketch": "F1", "clip": only["clip"]}),
    );
    assert!(error.contains("nothing a sketch can hold"), "{error}");
    // A drawing is no sketch.
    let error = refused(
        &mut doc,
        json!({"cmd": "drafting_to_sketch", "sketch": "F9", "clip": clip}),
    );
    assert!(!error.is_empty());
}

// --- Construction geometry there and back (mitcad#5190) --------------------

/// Sketch1 (F1) by its definition: a profile line from (0, 0) to (30, 0), a
/// construction line from (0, 10) to (30, 10), a center line from (-5, 20)
/// to (35, 20), a construction point at (50, 50) and a profile circle of
/// radius 5 about (80, 0); and the drawing D1.
fn construction_design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [30, 0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
            {"id": "p4", "type": "point", "at": [0, 10]},
            {"id": "p5", "type": "point", "at": [30, 10]},
            {"id": "c6", "type": "line", "start": "p4", "end": "p5", "construction": true},
            {"id": "p7", "type": "point", "at": [-5, 20]},
            {"id": "p8", "type": "point", "at": [35, 20]},
            {"id": "c9", "type": "line", "start": "p7", "end": "p8", "centerline": true},
            {"id": "p10", "type": "point", "at": [50, 50], "construction": true},
            {"id": "p11", "type": "point", "at": [80, 0]},
            {"id": "c12", "type": "circle", "center": "p11", "radius": 5}]}}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn flag(entity: &Value, key: &str) -> bool {
    entity[key].as_bool().unwrap_or(false)
}

/// The entity of `entities` that is a `kind` whose geometry's `key` (or
/// a point's `at`) lies at (x, y).
fn sketch_entity<'a>(entities: &'a [Value], kind: &str, key: &str, x: f64, y: f64) -> &'a Value {
    entities
        .iter()
        .find(|e| {
            e["type"] == kind
                && if kind == "point" {
                    near(&e["at"], x, y)
                } else {
                    near(&e["geometry"][key], x, y)
                }
        })
        .unwrap_or_else(|| panic!("no {kind} with {key} at ({x}, {y}): {entities:?}"))
}

#[test]
fn a_sketchs_construction_geometry_goes_into_a_drawing_and_back_as_construction() {
    let mut doc = construction_design();
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_from_sketch", "drawing": "D1", "sketch": "F1"}),
    );
    assert_eq!(r["handles"].as_array().unwrap().len(), 5, "{r}");
    // The drawing's own circle on a layer that happens to be named
    // `construction`: it means nothing to a sketch.
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "CIRCLE", "center": [200, 200], "radius": 3, "layer": "construction"}
        ]}),
    );
    let all = entities(&doc, "D1");
    assert_eq!(all.len(), 6, "{all:?}");
    let handles: Vec<Value> = all.iter().map(|e| e["handle"].clone()).collect();
    let copied = query(
        &doc,
        json!({"query": "drafting_copy", "drawing": "D1", "handles": handles, "base": [0, 0]}),
    );
    let clip = copied["clip"].clone();
    // The sketch's construction line, center line and construction point
    // carry the mark through the paste and the copy; nothing else does.
    let marks: Vec<String> = clip["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|e| e["xdata"].as_array())
        .flatten()
        .filter(|x| x["app"] == "MITCAD_SKETCH")
        .map(|x| x["groups"][0][1].as_str().unwrap().to_owned())
        .collect();
    let mut sorted = marks.clone();
    sorted.sort();
    assert_eq!(
        sorted,
        ["centerline", "construction", "construction"],
        "{clip}"
    );

    // The Paste preview shows the same split.
    let outline = query(
        &doc,
        json!({"query": "drafting_clip_outline", "clip": clip}),
    );
    assert_eq!(outline["entities"], 6, "{outline}");
    assert_eq!(outline["outline"].as_array().unwrap().len(), 3, "{outline}");
    assert_eq!(outline["points"].as_array().unwrap().len(), 0, "{outline}");
    assert_eq!(
        outline["construction"].as_array().unwrap().len(),
        2,
        "{outline}"
    );
    assert_eq!(
        outline["construction_points"].as_array().unwrap().len(),
        1,
        "{outline}"
    );
    assert!(
        near(&outline["construction_points"][0], 50.0, 50.0),
        "{outline}"
    );

    // Back into the sketch, 100 up.
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_to_sketch", "sketch": "F1", "clip": clip, "at": [0, 100]}),
    );
    assert_eq!(r["curves"], 5, "{r}");
    assert_eq!(r["construction"], 1, "{r}");
    assert_eq!(r["center_lines"], 1, "{r}");
    assert_eq!(r["construction_points"], 1, "{r}");
    let made: Vec<&str> = r["made"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(Value::as_str)
        .collect();
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    let pasted: Vec<Value> = sketch["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["id"].as_str().is_some_and(|id| made.contains(&id)))
        .cloned()
        .collect();

    // Each the same as the sketch's own: the profile line and circle
    // profile geometry, the construction line and point construction, the
    // center line a center line.
    let original = sketch["entities"].as_array().unwrap();
    for (y, construction) in [(0.0, false), (10.0, true)] {
        let before = sketch_entity(original, "line", "start", 0.0, y);
        let after = sketch_entity(&pasted, "line", "start", 0.0, y + 100.0);
        assert_eq!(flag(before, "construction"), construction, "{before}");
        assert_eq!(flag(after, "construction"), construction, "{after}");
        assert!(!flag(after, "centerline"), "{after}");
    }
    let center = sketch_entity(&pasted, "line", "start", -5.0, 120.0);
    assert!(flag(center, "centerline"), "{center}");
    assert!(!flag(center, "construction"), "{center}");
    let circle = sketch_entity(&pasted, "circle", "center", 80.0, 100.0);
    assert!(!flag(circle, "construction"), "{circle}");
    let point = sketch_entity(&pasted, "point", "at", 50.0, 150.0);
    assert!(flag(point, "construction"), "{point}");
    // The drawing's own circle on its layer `construction`: profile.
    let own = sketch_entity(&pasted, "circle", "center", 200.0, 300.0);
    assert!(!flag(own, "construction"), "{own}");
    assert_eq!(marks.len(), 3);
}

#[test]
fn a_drawings_own_entities_on_a_layer_named_construction_paste_as_profile_geometry() {
    let (mut doc, _, _) = design();
    command(
        &mut doc,
        json!({"cmd": "drafting_add_layer", "drawing": "D1", "name": "construction"}),
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [30, 0], "layer": "construction"},
            {"type": "POINT", "at": [50, 50], "layer": "construction"}
        ]}),
    );
    let handles: Vec<Value> = entities(&doc, "D1")
        .iter()
        .map(|e| e["handle"].clone())
        .collect();
    let copied = query(
        &doc,
        json!({"query": "drafting_copy", "drawing": "D1", "handles": handles, "base": [0, 0]}),
    );
    let outline = query(
        &doc,
        json!({"query": "drafting_clip_outline", "clip": copied["clip"]}),
    );
    assert_eq!(
        outline["construction"].as_array().unwrap().len(),
        0,
        "{outline}"
    );
    assert_eq!(
        outline["construction_points"].as_array().unwrap().len(),
        0,
        "{outline}"
    );
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_to_sketch", "sketch": "F1", "clip": copied["clip"], "at": [0, 200]}),
    );
    assert_eq!(r["curves"], 1, "{r}");
    assert_eq!(r["construction"], 0, "{r}");
    assert_eq!(r["construction_points"], 0, "{r}");
}
