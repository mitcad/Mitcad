// SPDX-License-Identifier: MIT
//! One step of an explode view on a drawing view (mitcad#7285) on the mock
//! kernel: what is in place, what the step adds and where, and what comes
//! later; a component moved in two steps, a turn; the views from it; the
//! step kept while others come and go; a design without one as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
}

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

fn view(doc: &Document<MockKernel>, id: u32) -> Value {
    let sheet = sheet(doc);
    let views = sheet["views"].as_array().unwrap();
    views.iter().find(|v| v["id"] == id).unwrap().clone()
}

/// A component of one box, `size` from its corner, placed at `at`.
fn block(doc: &mut Document<MockKernel>, name: &str, at: [f64; 3], size: [f64; 3]) {
    command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": {"translation": at}}),
    );
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!([
            {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0], "width": size[0],
             "height": size[1]},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": sketch, "region": R}],
              "extent": {"type": "distance", "distance": size[2]}, "operation": "new_body"}},
            {"cmd": "activate_component", "component": "C0"},
        ]),
    );
}

/// A plate that no step moves, a pin on it, a lid over the pin and a knob
/// on the lid; an explode view that moves the knob twice (up first, aside
/// third), and a drawing with a front view (x across, z up) at 1:1. The
/// instructions' order is the other way: 1 the pin, 2 the knob from aside,
/// 3 the lid, 4 the knob from above.
fn assembly() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, "Plate", [0.0; 3], [100.0, 20.0, 10.0]);
    block(&mut doc, "Pin", [10.0, 5.0, 10.0], [10.0, 10.0, 20.0]);
    block(&mut doc, "Lid", [0.0, 0.0, 30.0], [100.0, 20.0, 5.0]);
    block(&mut doc, "Knob", [45.0, 5.0, 35.0], [10.0, 10.0, 10.0]);
    command(
        &mut doc,
        json!({"cmd": "add_explode_view", "steps": [
            {"occurrences": ["Knob:1"], "distance": 50, "direction": "z"},
            {"occurrences": ["Lid:1"], "distance": 40, "direction": "z"},
            {"occurrences": ["Knob:1"], "distance": 80, "direction": "x"},
            {"occurrences": ["Pin:1"], "distance": 60, "direction": "z"}]}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

fn front(doc: &mut Document<MockKernel>, step: u32) {
    command(
        doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:1", "explode": "Explode1", "explode_step": step}),
    );
}

/// The ends of the lines the view 1 draws with a pen, in the design's x and
/// z.
fn ends(doc: &Document<MockKernel>, pen: &str) -> Vec<[f64; 2]> {
    let sheet = sheet(doc);
    let place: [f64; 2] = serde_json::from_value(sheet["views"][0]["place"].clone()).unwrap();
    let id = &sheet["views"][0]["group"];
    let mut out = Vec::new();
    for group in sheet["groups"].as_array().unwrap() {
        if &group["id"] != id {
            continue;
        }
        for item in group["items"].as_array().unwrap() {
            let points = item.get("line").or_else(|| item.get("polyline"));
            if let Some(points) = points.filter(|_| item["pen"] == pen) {
                let points: Vec<[f64; 2]> = serde_json::from_value(points.clone()).unwrap();
                out.extend(points.iter().map(|p| [p[0] - place[0], p[1] - place[1]]));
            }
        }
    }
    out
}

fn has(points: &[[f64; 2]], at: [f64; 2]) -> bool {
    points
        .iter()
        .any(|p| (p[0] - at[0]).abs() < 1e-6 && (p[1] - at[1]).abs() < 1e-6)
}

/// The box round points, `[x, z]` low and high.
fn around(points: &[[f64; 2]]) -> [[f64; 2]; 2] {
    let mut out = [[f64::MAX; 2], [f64::MIN; 2]];
    for p in points {
        for k in 0..2 {
            out[0][k] = out[0][k].min(p[k]);
            out[1][k] = out[1][k].max(p[k]);
        }
    }
    out
}

fn assert_box(points: &[[f64; 2]], low: [f64; 2], high: [f64; 2]) {
    let b = around(points);
    let near = |a: [f64; 2], b: [f64; 2]| (0..2).all(|k| (a[k] - b[k]).abs() < 1e-6);
    assert!(
        near(b[0], low) && near(b[1], high),
        "{b:?} is not {low:?} to {high:?}"
    );
}

#[test]
fn each_step_shows_what_is_in_place_and_what_it_adds() {
    let mut doc = assembly();
    front(&mut doc, 1);
    assert_eq!(view(&doc, 1)["explode_step"], 1);

    // The pin over its place, in wide lines; the plate alone in thin ones.
    let (new, old) = (ends(&doc, "thick"), ends(&doc, "thin"));
    assert_box(&new, [10.0, 70.0], [20.0, 90.0]);
    assert!(has(&old, [0.0, 0.0]) && has(&old, [100.0, 10.0]), "{old:?}");
    // Neither the lid nor the knob, which come later.
    assert!(around(&old)[1][1] < 25.0, "{old:?}");
    // Its trail from its place up to it, the arrowhead's tip at its place.
    let trail = ends(&doc, "phantom");
    assert!(
        has(&trail, [15.0, 20.0]) && has(&trail, [15.0, 80.0]),
        "{trail:?}"
    );
    assert!(has(&old, [15.0, 20.0]), "{old:?}");

    // The knob comes from aside, over the pin that is in place now.
    let step = |doc: &mut Document<MockKernel>, n: u32| {
        command(
            doc,
            json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "explode_step": n}),
        );
        (ends(doc, "thick"), ends(doc, "thin"))
    };
    let (new, old) = step(&mut doc, 2);
    assert_box(&new, [125.0, 85.0], [135.0, 95.0]);
    assert!(
        has(&old, [10.0, 30.0]) && has(&old, [20.0, 30.0]),
        "{old:?}"
    );
    assert!(!has(&old, [0.0, 75.0]), "the lid comes later: {old:?}");
    let trail = ends(&doc, "phantom");
    assert!(
        has(&trail, [50.0, 90.0]) && has(&trail, [130.0, 90.0]),
        "{trail:?}"
    );

    // The lid under the knob, which waits where its last step leaves it.
    let (new, old) = step(&mut doc, 3);
    assert_box(&new, [0.0, 70.0], [100.0, 75.0]);
    assert!(
        has(&old, [45.0, 95.0]) && has(&old, [55.0, 85.0]),
        "{old:?}"
    );

    // The knob goes down to its place on the lid.
    let (new, old) = step(&mut doc, 4);
    assert_box(&new, [45.0, 85.0], [55.0, 95.0]);
    assert!(
        has(&old, [0.0, 35.0]) && has(&old, [100.0, 35.0]),
        "{old:?}"
    );

    // Every step done again: no arrowheads, everything in wide lines.
    let (new, old) = step(&mut doc, 0);
    assert!(old.is_empty(), "{old:?}");
    assert!(
        has(&new, [10.0, 90.0]) && has(&new, [135.0, 95.0]),
        "{new:?}"
    );
    assert_eq!(view(&doc, 1)["explode_step"], Value::Null);
    let trails = ends(&doc, "phantom");
    assert!(
        has(&trails, [130.0, 90.0]) && has(&trails, [15.0, 80.0]),
        "the trails of every step: {trails:?}"
    );
    // The view stays shaded, as the step chosen first made it.
    assert_eq!(view(&doc, 1)["style"]["shaded"], true);
}

#[test]
fn a_turn_is_shown_as_the_explode_view_shows_it() {
    let mut doc = assembly();
    command(
        &mut doc,
        json!({"cmd": "edit_explode_view", "name": "Explode1", "steps": [
            {"occurrences": ["Pin:1"], "angle": 90, "axis": "y"}]}),
    );
    front(&mut doc, 1);
    // About its middle, 15 across and 20 up: it lies.
    assert_box(&ends(&doc, "thick"), [5.0, 15.0], [25.0, 25.0]);
    // What no step moves is there from the start.
    assert!(has(&ends(&doc, "thin"), [0.0, 35.0]));
}

#[test]
fn a_view_follows_its_step_and_the_views_from_it_follow_the_view() {
    let mut doc = assembly();
    front(&mut doc, 3);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "right"}),
    );
    assert_eq!(view(&doc, 2)["explode_step"], 3);
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "explode_step": 1}),
    );
    assert!(error.contains("base view"), "{error}");

    // The pin's step taken out and the lid's moved to the end: the view
    // shows the lid still, the first thing put in place now.
    let edit = |fields: Value| {
        let mut out = json!({"cmd": "edit_explode_view", "name": "Explode1"});
        for (k, v) in fields.as_object().unwrap() {
            out[k] = v.clone();
        }
        out
    };
    command(&mut doc, edit(json!({"remove_step": 3})));
    assert_eq!(view(&doc, 1)["explode_step"], 2);
    command(&mut doc, edit(json!({"move_step": 1, "to": 2})));
    assert_eq!(view(&doc, 1)["explode_step"], 1);
    command(
        &mut doc,
        edit(json!({"step": 2, "set": {"name": "Close it", "distance": 60}})),
    );
    assert_box(&ends(&doc, "thick"), [0.0, 90.0], [100.0, 95.0]);

    // Its step removed: assembled, and it says so.
    command(&mut doc, edit(json!({"remove_step": 2})));
    let gone = view(&doc, 1);
    assert_eq!(gone["explode_step"], Value::Null);
    assert!(
        gone["warnings"][0]
            .as_str()
            .unwrap()
            .contains("the step is gone"),
        "{gone}"
    );
    assert!(ends(&doc, "phantom").is_empty());
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(view(&doc, 1)["explode_step"], 1);
}

#[test]
fn a_number_that_is_no_step_is_refused_in_words() {
    let mut doc = assembly();
    let add = |fields: Value| {
        let mut out = json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base"});
        for (k, v) in fields.as_object().unwrap() {
            out[k] = v.clone();
        }
        out
    };
    let error = refused(
        &mut doc,
        add(json!({"explode": "Explode1", "explode_step": 5})),
    );
    assert!(error.contains("its steps are 1 to 4"), "{error}");
    let error = refused(&mut doc, add(json!({"explode_step": 1})));
    assert!(
        error.contains("a step is one of an explode view"),
        "{error}"
    );
}

#[test]
fn a_design_without_a_step_is_written_as_before() {
    let mut doc = assembly();
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:1", "explode": "Explode1"}),
    );
    let saved = doc.to_json();
    assert!(!saved.contains("explode_step_id"));
    // With one, read back as it was; the steps keep their identities.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1, "explode_step": 2}),
    );
    let saved = doc.to_json();
    let mut read = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(read.to_json(), saved);
    // Read from its text it has no bodies yet: the recompute makes them, as
    // on opening.
    read.recompute();
    assert_eq!(view(&read, 1)["explode_step"], 2);
    assert_box(&ends(&read, "thick"), [125.0, 85.0], [135.0, 95.0]);
}
