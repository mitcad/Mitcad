// SPDX-License-Identifier: MIT
//! A dimension's pick area (mitcad#5351) through the JSON queries and the
//! command line: `drafting_pick` finds a dimension on its own lines,
//! arrowheads and text, not in the box round its points, which covers the
//! side it measures; with `types` only the entities of those types; and
//! Angular, whose prompts name the types they take, takes a box's sides
//! that have dimensions already.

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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn input(doc: &mut Document<MockKernel>, input: Value) -> Value {
    let r = command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input}),
    );
    assert!(r.get("message").is_none(), "{input}: {r}");
    r
}

fn typed(doc: &mut Document<MockKernel>, text: &str) -> Value {
    input(doc, json!({"input": "text", "text": text}))
}

/// The entity `drafting_pick` gives at a point, with `types` when given.
fn picked(doc: &Document<MockKernel>, at: [f64; 2], tolerance: f64, types: &[&str]) -> Value {
    let mut q = json!({"query": "drafting_pick", "drawing": "D1", "at": at,
                       "tolerance": tolerance});
    if !types.is_empty() {
        q["types"] = json!(types);
    }
    query(doc, q)["entity"].clone()
}

/// A 40 x 20 rectangle at the origin, its right side dimensioned (the
/// dimension line at x 48) and its bottom (at y -8): the rectangle's,
/// the side's and the bottom's dimensions' handles.
fn dimensioned_box(doc: &mut Document<MockKernel>) -> (Value, Value, Value) {
    command(doc, json!({"cmd": "add_drawing", "size": "A3"}));
    typed(doc, "rec");
    typed(doc, "0,0");
    assert_eq!(typed(doc, "40,20")["ended"], "finished");
    let rect = picked(doc, [20.0, 20.0], 0.5, &[]);
    assert_eq!(rect["type"], "LWPOLYLINE", "{rect}");
    typed(doc, "dli");
    typed(doc, "40,0");
    typed(doc, "40,20");
    assert_eq!(typed(doc, "48,10")["ended"], "finished");
    let side = picked(doc, [48.0, 15.0], 0.5, &[]);
    assert_eq!(side["type"], "DIMENSION", "on its line: {side}");
    typed(doc, "dli");
    typed(doc, "0,0");
    typed(doc, "40,0");
    assert_eq!(typed(doc, "20,-8")["ended"], "finished");
    let bottom = picked(doc, [5.0, -8.0], 0.5, &[]);
    assert_eq!(bottom["type"], "DIMENSION", "on its line: {bottom}");
    assert_ne!(side["handle"], bottom["handle"]);
    (
        rect["handle"].clone(),
        side["handle"].clone(),
        bottom["handle"].clone(),
    )
}

#[test]
fn a_pick_between_a_dimensions_lines_takes_the_side_under_it() {
    let mut doc = Document::new(MockKernel::default());
    let (rect, side, bottom) = dimensioned_box(&mut doc);
    // The sides, inside their dimensions' boxes but off their lines; and
    // the side's dimension's box away from its lines and text: nothing.
    for at in [[40.0, 10.0], [20.0, 0.0], [42.0, 14.0]] {
        let e = picked(&doc, at, 0.5, &[]);
        let wanted = if at[0] > 40.0 {
            Value::Null
        } else {
            rect.clone()
        };
        assert_eq!(e["handle"], wanted, "at {at:?}: {e}");
    }
    // On the dimensions' lines: the dimensions.
    assert_eq!(picked(&doc, [48.0, 5.0], 0.5, &[])["handle"], side);
    assert_eq!(picked(&doc, [30.0, -8.0], 0.5, &[])["handle"], bottom);
    // By the side's extension line, nearer than the corner: the
    // dimension; asked for polylines only, the rectangle.
    assert_eq!(picked(&doc, [41.0, 0.2], 2.0, &[])["handle"], side);
    assert_eq!(
        picked(&doc, [41.0, 0.2], 2.0, &["lwpolyline"])["handle"],
        rect
    );
    assert_eq!(
        picked(&doc, [41.0, 0.2], 2.0, &["CIRCLE"]),
        Value::Null,
        "no circle there"
    );
}

#[test]
fn angular_takes_the_sides_that_have_dimensions() {
    let mut doc = Document::new(MockKernel::default());
    let (rect, side, _) = dimensioned_box(&mut doc);
    let r = typed(&mut doc, "dan");
    assert_eq!(r["prompt"]["ask"], "entity", "{r}");
    assert_eq!(
        r["prompt"]["types"],
        json!(["ARC", "CIRCLE", "LINE", "LWPOLYLINE"]),
        "{r}"
    );
    // A pick given on the side's dimension, as a client that does not
    // pass the types sends it: the side under it.
    let r = input(
        &mut doc,
        json!({"input": "pick", "handle": side, "at": [40.0, 10.0]}),
    );
    assert_eq!(r["prompt"]["prompt"], "Second line", "{r}");
    assert_eq!(r["prompt"]["types"], json!(["LINE", "LWPOLYLINE"]), "{r}");
    // The bottom typed, under its dimension's box.
    let r = typed(&mut doc, "20,0");
    assert_eq!(r["prompt"]["prompt"], "Dimension arc line location", "{r}");
    assert_eq!(typed(&mut doc, "35,5")["ended"], "finished");
    let all = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "types": ["DIMENSION"]}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone();
    assert_eq!(all.len(), 3, "{all:?}");
    let angular = all
        .iter()
        .find(|e| e["kind"] == "angular")
        .unwrap_or_else(|| panic!("{all:?}"));
    let links = angular["links"].as_array().unwrap();
    assert_eq!(links.len(), 4, "{angular}");
    assert!(links.iter().all(|l| l["entity"] == rect), "{angular}");
}
