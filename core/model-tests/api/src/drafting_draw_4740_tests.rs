// SPDX-License-Identifier: MIT
//! The draw commands through the drafting command line as a JSON command
//! (mitcad#4740): each typed by its alias or id with its options on a
//! drawing's model space, each one undo step named after it, listed by
//! `drafting_commands` with its aliases.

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

/// A design with one drawing, D1.
fn drawing() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    doc
}

/// Types each text in turn on D1's command line (the model space); the
/// last response. Every input is taken.
fn typed(doc: &mut Document<MockKernel>, texts: &[&str]) -> Value {
    let mut last = Value::Null;
    for text in texts {
        last = command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1",
                   "input": {"input": "text", "text": text}}),
        );
        assert!(last.get("message").is_none(), "“{text}” refused: {last}");
    }
    last
}

fn enter(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_command_line", "drawing": "D1", "input": {"input": "enter"}}),
    )
}

/// The model space's entities: those the window crosses, so that a
/// construction line and a ray, which no window holds whole, are there.
fn entities(doc: &Document<MockKernel>) -> Vec<Value> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .clone()
}

fn last_of(doc: &Document<MockKernel>, kind: &str) -> Value {
    entities(doc)
        .into_iter()
        .rev()
        .find(|e| e["type"] == kind)
        .unwrap_or_else(|| panic!("no {kind}"))
}

fn near(v: &Value, want: f64) -> bool {
    v.as_f64().is_some_and(|x| (x - want).abs() < 1e-9)
}

#[test]
fn every_draw_command_is_listed_with_its_aliases() {
    let doc = drawing();
    let commands = query(&doc, json!({"query": "drafting_commands"}));
    let list = commands["commands"].as_array().unwrap();
    for (id, name, alias) in [
        ("polyline", "Polyline", Some("pl")),
        ("circle", "Circle", Some("c")),
        ("arc", "Arc", Some("a")),
        ("rectangle", "Rectangle", Some("rec")),
        ("polygon", "Polygon", Some("pol")),
        ("ellipse", "Ellipse", Some("el")),
        ("spline", "Spline", Some("spl")),
        ("point", "Point", Some("po")),
        ("xline", "Construction Line", Some("xl")),
        ("ray", "Ray", None),
        ("donut", "Donut", Some("do")),
        ("revcloud", "Revision Cloud", None),
        ("wipeout", "Wipeout", None),
    ] {
        let c = list
            .iter()
            .find(|c| c["id"] == id)
            .unwrap_or_else(|| panic!("no {id}: {commands}"));
        assert_eq!(c["name"], name);
        assert_eq!(c["transparent"], false);
        match alias {
            Some(a) => assert_eq!(c["aliases"], json!([a]), "{c}"),
            None => assert_eq!(c["aliases"], json!([]), "{c}"),
        }
    }
}

#[test]
fn a_polyline_with_an_arc_and_widths_is_one_undo_step() {
    let mut doc = drawing();
    typed(
        &mut doc,
        &["pl", "0,0", "w", "1", "1", "10,0", "a", "10,10"],
    );
    // One entity, changed as the command goes on.
    assert_eq!(entities(&doc).len(), 1);
    typed(&mut doc, &["l", "0,10"]);
    let r = typed(&mut doc, &["c"]);
    assert_eq!(r["ended"], "finished", "{r}");
    assert_eq!(r["undo"], "Polyline in the model space of Drawing1", "{r}");
    let p = last_of(&doc, "LWPOLYLINE");
    assert_eq!(p["closed"], true, "{p}");
    assert_eq!(p["vertices"].as_array().unwrap().len(), 4, "{p}");
    assert!(near(&p["vertices"][1]["bulge"], 1.0), "{p}");
    assert!(near(&p["vertices"][0]["start_width"], 1.0), "{p}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(entities(&doc).is_empty(), "one undo takes it back");
}

#[test]
fn circles_arcs_and_ellipses_by_their_forms() {
    let mut doc = drawing();
    let r = typed(&mut doc, &["c", "10,10", "5"]);
    assert_eq!(r["undo"], "Circle in the model space of Drawing1", "{r}");
    typed(&mut doc, &["c", "3p", "10,0", "0,10", "-10,0"]);
    let c = last_of(&doc, "CIRCLE");
    assert!(near(&c["radius"], 10.0), "{c}");
    // Tangent to the two lines of a corner, radius 10.
    typed(&mut doc, &["l", "100,0", "200,0"]);
    enter(&mut doc);
    typed(&mut doc, &["l", "100,0", "100,100"]);
    enter(&mut doc);
    let r = typed(&mut doc, &["c", "ttr", "140,0"]);
    assert_eq!(
        r["prompt"]["prompt"], "Point on object for second tangent",
        "{r}"
    );
    typed(&mut doc, &["100,30", "10"]);
    let c = last_of(&doc, "CIRCLE");
    assert!(
        near(&c["center"][0], 110.0) && near(&c["center"][1], 10.0),
        "{c}"
    );

    let r = typed(&mut doc, &["a", "10,0", "0,10", "-10,0"]);
    assert_eq!(r["undo"], "Arc in the model space of Drawing1", "{r}");
    let a = last_of(&doc, "ARC");
    assert!(near(&a["radius"], 10.0), "{a}");
    typed(&mut doc, &["arc", "10,0", "e", "0,10", "r", "10"]);
    let a = last_of(&doc, "ARC");
    assert!(
        near(&a["center"][0], 0.0) && near(&a["center"][1], 0.0),
        "{a}"
    );

    let r = typed(&mut doc, &["el", "0,0", "20,0", "5"]);
    assert_eq!(r["undo"], "Ellipse in the model space of Drawing1", "{r}");
    let e = last_of(&doc, "ELLIPSE");
    assert!(near(&e["ratio"], 0.5), "{e}");
    typed(&mut doc, &["el", "a", "-10,0", "10,0", "5", "0", "90"]);
    let e = last_of(&doc, "ELLIPSE");
    assert!(near(&e["end"], std::f64::consts::FRAC_PI_2), "{e}");
}

#[test]
fn shapes_splines_points_and_construction_lines() {
    let mut doc = drawing();
    let r = typed(&mut doc, &["rec", "f", "2", "0,0", "20,10"]);
    assert_eq!(r["undo"], "Rectangle in the model space of Drawing1", "{r}");
    let p = last_of(&doc, "LWPOLYLINE");
    assert_eq!(p["vertices"].as_array().unwrap().len(), 8, "{p}");
    typed(&mut doc, &["pol", "6", "50,50"]);
    let r = enter(&mut doc);
    assert_eq!(r["prompt"]["prompt"], "Radius of circle", "{r}");
    let r = typed(&mut doc, &["10"]);
    assert_eq!(r["undo"], "Polygon in the model space of Drawing1", "{r}");
    assert_eq!(
        last_of(&doc, "LWPOLYLINE")["vertices"]
            .as_array()
            .unwrap()
            .len(),
        6
    );
    typed(&mut doc, &["do", "4", "10", "0,50", "20,50"]);
    let r = enter(&mut doc);
    assert_eq!(r["undo"], "Donut in the model space of Drawing1", "{r}");
    let r = typed(&mut doc, &["revcloud", "a", "10", "0,100", "40,120"]);
    assert_eq!(
        r["undo"], "Revision Cloud in the model space of Drawing1",
        "{r}"
    );
    typed(&mut doc, &["wipeout", "100,100", "120,100", "120,120"]);
    let r = enter(&mut doc);
    assert_eq!(r["undo"], "Wipeout in the model space of Drawing1", "{r}");
    assert_eq!(
        last_of(&doc, "WIPEOUT")["boundary"]
            .as_array()
            .unwrap()
            .len(),
        3
    );

    typed(&mut doc, &["spl", "0,200", "10,210", "20,200"]);
    let r = enter(&mut doc);
    assert_eq!(r["undo"], "Spline in the model space of Drawing1", "{r}");
    let s = last_of(&doc, "SPLINE");
    assert_eq!(s["fit"].as_array().unwrap().len(), 3, "{s}");
    assert_eq!(s["control"].as_array().unwrap().len(), 5, "{s}");
    typed(
        &mut doc,
        &["spline", "m", "cv", "0,300", "10,310", "20,300"],
    );
    enter(&mut doc);
    let s = last_of(&doc, "SPLINE");
    assert_eq!(s["control"].as_array().unwrap().len(), 3, "{s}");

    let r = typed(&mut doc, &["po", "5,5"]);
    assert_eq!(r["undo"], "Point in the model space of Drawing1", "{r}");
    typed(&mut doc, &["xl", "h", "0,7"]);
    let r = enter(&mut doc);
    assert_eq!(
        r["undo"], "Construction Line in the model space of Drawing1",
        "{r}"
    );
    let x = last_of(&doc, "XLINE");
    assert_eq!(x["direction"], json!([1.0, 0.0]), "{x}");
    typed(&mut doc, &["ray", "1,1", "1,5"]);
    let r = enter(&mut doc);
    assert_eq!(r["undo"], "Ray in the model space of Drawing1", "{r}");
    assert!(near(&last_of(&doc, "RAY")["direction"][1], 1.0));
}
