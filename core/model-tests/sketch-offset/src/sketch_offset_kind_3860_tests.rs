// SPDX-License-Identifier: MIT
//! Offset's Constrain to Source and Geometry Type (mitcad#3860), with the
//! mock kernel, through `sketch.offset`'s `constrained` and `construction`:
//!
//! - Left out, the offset is linked and normal, as before.
//! - `constrained: false` makes the same curves in one step as plain sketch
//!   geometry: no offset record, no dimension, helper line, constraint or
//!   parameter; the curves of each chain share their corner points, a round
//!   corner's arc has a centre of its own. Changing the source (a drag, its
//!   dimension) leaves them where they are, and they can be dragged.
//! - `construction: true` makes every curve of the result construction
//!   geometry, corner arcs and splines included: it bounds no profile, and
//!   stays construction when the linked offset is made again (the source
//!   moves, Edit Offset changes its distance, corners or direction), saved
//!   and opened again.
//! - One Side, Two Sides and Symmetric, an exact chain with round corners
//!   and a derived (spline) offset, both settings each; Undo takes the
//!   step back.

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "sketch", "uid": "F1"}))
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), json, "saving again gives the same file");
    loaded.recompute();
    loaded
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

fn strings(v: &Value) -> Vec<String> {
    list(v)
        .iter()
        .map(|x| x.as_str().unwrap().to_owned())
        .collect()
}

fn entity<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

fn xy(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).hypot(a[1] - b[1]) < 1e-6
}

fn construction(s: &Value, id: &str) -> bool {
    entity(s, id)["construction"] == true
}

/// A curve's solved geometry.
fn geometry(s: &Value, id: &str) -> Value {
    entity(s, id)["geometry"].clone()
}

/// The ids of the sketch's curves that are not in `before`.
fn new_curves(s: &Value, before: &Value) -> Vec<String> {
    let old: Vec<Value> = list(&before["entities"])
        .iter()
        .map(|e| e["id"].clone())
        .collect();
    list(&s["entities"])
        .iter()
        .filter(|e| e["type"] != "point" && !old.contains(&e["id"]))
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .collect()
}

fn regions(s: &Value) -> usize {
    list(&s["regions"]).len()
}

fn sketch_of(entities: Value, dimensions: Value) -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
               "entities": entities, "dimensions": dimensions}}),
    );
    d
}

/// F1: a line c3 from p1 (0, 0) to p2 (40, 0), its length k4 40 mm.
fn line() -> Document<MockKernel> {
    sketch_of(
        json!([
            {"id": "p1", "type": "point", "at": [0.0, 0.0], "fixed": true},
            {"id": "p2", "type": "point", "at": [40.0, 0.0]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]),
        json!([{"id": "k4", "type": "length", "line": "c3", "value": "40 mm"}]),
    )
}

/// F1: a 40 x 20 rectangle, counter-clockwise, c5 to c8.
fn rectangle() -> Document<MockKernel> {
    sketch_of(
        json!([
            {"id": "p1", "type": "point", "at": [0.0, 0.0]},
            {"id": "p2", "type": "point", "at": [40.0, 0.0]},
            {"id": "p3", "type": "point", "at": [40.0, 20.0]},
            {"id": "p4", "type": "point", "at": [0.0, 20.0]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]),
        json!([]),
    )
}

const RECTANGLE: [&str; 4] = ["c5", "c6", "c7", "c8"];

/// F1 with an open fitted spline; its id.
fn spline() -> (Document<MockKernel>, String) {
    let mut d = sketch_of(json!([]), json!([]));
    command(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1",
               "points": [[0, 0], [10, 6], [20, 4], [30, 10]]}),
    );
    let id = list(&sketch(&d)["entities"])
        .iter()
        .find(|e| e["type"] == "fitted_spline")
        .map(|e| e["id"].as_str().unwrap().to_owned())
        .unwrap();
    (d, id)
}

fn offset(d: &mut Document<MockKernel>, curves: &[&str], fields: Value) -> Value {
    let mut cmd = json!({"cmd": "sketch.offset", "sketch": "F1", "curves": curves});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd)
}

fn edit_offset(d: &mut Document<MockKernel>, k: &str, fields: Value) {
    let mut cmd = json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd);
}

/// Every curve the sketch's offsets made (results and corner arcs).
fn offset_curves(s: &Value) -> Vec<String> {
    let mut made = Vec::new();
    for o in list(&s["offsets"]) {
        made.extend(strings(&o["results"]));
        for c in list(&o["corners"]) {
            made.push(c["arc"].as_str().unwrap().to_owned());
        }
    }
    made
}

fn parameters(d: &Document<MockKernel>) -> Value {
    query(d, json!({"query": "parameters"}))
}

/// Nothing of an offset is left: no record, no constraint or dimension
/// but the sketch's `before`, no new parameter (`params` were there
/// before), and no new curve but `made` (no helper line).
fn nothing_of_an_offset(d: &Document<MockKernel>, before: &Value, params: &Value, made: &[String]) {
    let s = sketch(d);
    assert!(s["error"].is_null(), "{s}");
    assert!(list(&s["offsets"]).is_empty(), "{s}");
    assert_eq!(s["constraints"], before["constraints"], "{s}");
    assert_eq!(s["dimensions"], before["dimensions"], "{s}");
    assert_eq!(&parameters(d), params);
    let mut new = new_curves(&s, before);
    let mut made = made.to_vec();
    new.sort();
    made.sort();
    assert_eq!(new, made, "{s}");
}

/// Whether two solved geometries are the same within 1e-9: their numbers
/// (positions, radii, knots), their other values alike.
fn same(a: &Value, b: &Value) -> bool {
    match (a, b) {
        (Value::Number(x), Value::Number(y)) => {
            (x.as_f64().unwrap() - y.as_f64().unwrap()).abs() <= 1e-9
        }
        (Value::Array(x), Value::Array(y)) => {
            x.len() == y.len() && x.iter().zip(y).all(|(p, q)| same(p, q))
        }
        (Value::Object(x), Value::Object(y)) => {
            x.len() == y.len() && x.iter().all(|(k, v)| y.get(k).is_some_and(|w| same(v, w)))
        }
        _ => a == b,
    }
}

#[test]
fn left_out_the_offset_is_linked_and_normal_as_before() {
    let mut d = rectangle();
    offset(
        &mut d,
        &RECTANGLE,
        json!({"distance": 3, "corners": "round"}),
    );
    let s = sketch(&d);
    assert_eq!(list(&s["offsets"]).len(), 1, "{s}");
    let made = offset_curves(&s);
    assert_eq!(made.len(), 8, "{s}");
    assert!(made.iter().all(|c| !construction(&s, c)), "{s}");
    // The band and the rectangle.
    assert_eq!(regions(&s), 2, "{}", s["regions"]);
}

#[test]
fn an_unlinked_offset_of_a_line_stays_when_its_source_changes() {
    let mut d = line();
    let before = sketch(&d);
    let params = parameters(&d);
    let answer = offset(
        &mut d,
        &["c3"],
        json!({"distance": 3, "constrained": false}),
    );
    let made = strings(&answer["made"]);
    assert_eq!(made.len(), 1, "{answer}");
    assert!(list(&answer["constraints"]).is_empty(), "{answer}");
    assert!(list(&answer["dimensions"]).is_empty(), "{answer}");
    assert!(list(&answer["parameters"]).is_empty(), "{answer}");
    nothing_of_an_offset(&d, &before, &params, &made);
    let s = sketch(&d);
    let result = made[0].clone();
    assert!(!construction(&s, &result), "{s}");
    // 3 mm to the right of the line, below it.
    let placed = geometry(&s, &result);
    assert!(near(xy(&placed["start"]), [0.0, -3.0]), "{s}");
    assert!(near(xy(&placed["end"]), [40.0, -3.0]), "{s}");

    // The source's dimension and a drag of its end leave it in place.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": "k4", "value": 60.0}),
    );
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p2", "to": [50.0, 25.0]}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    assert!(same(&geometry(&s, &result), &placed), "{s}");
    assert!(!near(xy(&geometry(&s, "c3")["end"]), [40.0, 0.0]), "{s}");

    // It is dragged on its own.
    let end = entity(&s, &result)["end"].as_str().unwrap().to_owned();
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": end, "to": [45.0, -8.0]}),
    );
    let s = sketch(&d);
    assert!(near(xy(&geometry(&s, &result)["end"]), [45.0, -8.0]), "{s}");
}

#[test]
fn an_unlinked_closed_loop_keeps_its_corners_and_bounds_profiles() {
    for (direction, normal) in [
        ("symmetric", true),
        ("two_sides", true),
        ("symmetric", false),
    ] {
        let mut d = rectangle();
        let before = sketch(&d);
        let mut fields = json!({"distance": 3, "direction": direction, "corners": "round",
                                "constrained": false});
        if direction == "two_sides" {
            fields["distance2"] = json!(5);
        }
        if !normal {
            fields["construction"] = json!(true);
        }
        let answer = offset(&mut d, &RECTANGLE, fields);
        assert_eq!(strings(&answer["made"]).len(), 8, "{answer}");
        assert!(list(&answer["constraints"]).is_empty(), "{answer}");
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{s}");
        assert!(list(&s["offsets"]).is_empty(), "{s}");
        assert!(list(&s["constraints"]).is_empty(), "no tangent: {s}");
        assert!(list(&s["dimensions"]).is_empty(), "{s}");
        assert_eq!(
            query(&d, json!({"query": "parameters"})),
            json!([]),
            "{direction}"
        );
        let made = new_curves(&s, &before);
        // Eight lines and the outer side's four round corners.
        assert_eq!(made.len(), 12, "{s}");
        assert_eq!(
            made.iter().all(|c| construction(&s, c)),
            !normal,
            "{direction} {normal}: {s}"
        );
        // Each chain is closed by shared points: every end of a made curve
        // is an end of another made curve.
        let ends = |c: &str| {
            let e = entity(&s, c);
            [
                e["start"].as_str().unwrap().to_owned(),
                e["end"].as_str().unwrap().to_owned(),
            ]
        };
        for c in &made {
            for p in ends(c) {
                assert!(
                    made.iter().any(|o| o != c && ends(o).contains(&p)),
                    "{c}'s end {p} is shared: {s}"
                );
            }
        }
        // The corner arcs have centres of their own.
        for c in &made {
            let e = entity(&s, c);
            if e["type"] == "arc" {
                let center = e["center"].as_str().unwrap();
                assert!(!["p1", "p2", "p3", "p4"].contains(&center), "{s}");
            }
        }
        // Normal: three nested profiles; construction: the rectangle only.
        assert_eq!(regions(&s), if normal { 3 } else { 1 }, "{}", s["regions"]);
        // The source moves alone.
        let placed: Vec<Value> = made.iter().map(|c| geometry(&s, c)).collect();
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p3", "to": [50.0, 30.0]}),
        );
        let s = sketch(&d);
        let now = Value::Array(made.iter().map(|c| geometry(&s, c)).collect());
        assert!(same(&now, &Value::Array(placed)), "{s}");
        // One Undo takes back the drag, another the offset.
        command(&mut d, json!({"cmd": "undo"}));
        command(&mut d, json!({"cmd": "undo"}));
        let s = sketch(&d);
        assert_eq!(
            list(&s["entities"]).len(),
            list(&before["entities"]).len(),
            "{s}"
        );
        assert!(list(&s["offsets"]).is_empty(), "{s}");
    }
}

#[test]
fn a_construction_offset_stays_construction_when_it_is_made_again() {
    let mut d = rectangle();
    let answer = offset(
        &mut d,
        &RECTANGLE,
        json!({"distance": 3, "corners": "round", "construction": true}),
    );
    let k = answer["constraints"][0].as_str().unwrap().to_owned();
    let all_construction = |d: &Document<MockKernel>, count: usize| {
        let s = sketch(d);
        assert!(s["error"].is_null(), "{s}");
        let made = offset_curves(&s);
        assert_eq!(made.len(), count, "{s}");
        assert!(made.iter().all(|c| construction(&s, c)), "{s}");
        // It bounds no profile: the rectangle's only.
        assert_eq!(regions(&s), 1, "{}", s["regions"]);
        s
    };
    let s = all_construction(&d, 8);
    // Linked: the source moves, the offset follows.
    let side = offset_curves(&s)[1].clone();
    let placed = geometry(&s, &side);
    command(
        &mut d,
        json!({"cmd": "sketch.drag", "sketch": "F1", "entity": "p3", "to": [50.0, 30.0]}),
    );
    let s = all_construction(&d, 8);
    assert_ne!(geometry(&s, &side), placed, "{s}");
    // Edit Offset: another distance, Sharp corners and Round again (new
    // corner arcs), then Two Sides (a new side).
    edit_offset(&mut d, &k, json!({"distance": 4}));
    all_construction(&d, 8);
    edit_offset(&mut d, &k, json!({"corners": "sharp"}));
    all_construction(&d, 4);
    edit_offset(&mut d, &k, json!({"corners": "round"}));
    all_construction(&d, 8);
    edit_offset(
        &mut d,
        &k,
        json!({"direction": "two_sides", "distance2": 2}),
    );
    all_construction(&d, 12);
    // Saved and opened again.
    let loaded = reopened(&d);
    all_construction(&loaded, 12);
    // Undo, step by step, back to the construction offset to one side.
    for _ in 0..5 {
        command(&mut d, json!({"cmd": "undo"}));
    }
    all_construction(&d, 8);
}

#[test]
fn a_linked_construction_offset_to_both_sides_bounds_no_profile() {
    for (direction, distance2) in [("two_sides", Some(5)), ("symmetric", None)] {
        let mut d = rectangle();
        let mut fields = json!({"distance": 3, "direction": direction, "construction": true});
        if let Some(d2) = distance2 {
            fields["distance2"] = json!(d2);
        }
        offset(&mut d, &RECTANGLE, fields);
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{s}");
        assert_eq!(list(&s["offsets"]).len(), 2, "{s}");
        let made = offset_curves(&s);
        assert_eq!(made.len(), 8, "{s}");
        assert!(made.iter().all(|c| construction(&s, c)), "{s}");
        assert_eq!(regions(&s), 1, "{}", s["regions"]);
        // Still linked: one Undo takes both sides back.
        command(&mut d, json!({"cmd": "undo"}));
        assert!(list(&sketch(&d)["offsets"]).is_empty());
    }
}

#[test]
fn a_spline_offset_takes_both_settings() {
    for (constrained, as_construction) in [(true, true), (false, false), (false, true)] {
        let (mut d, source) = spline();
        let before = sketch(&d);
        let params = parameters(&d);
        let answer = offset(
            &mut d,
            &[&source],
            json!({"distance": 3, "constrained": constrained, "construction": as_construction}),
        );
        let made = strings(&answer["made"]);
        assert_eq!(made.len(), 1, "{answer}");
        let result = made[0].clone();
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{s}");
        assert_eq!(construction(&s, &result), as_construction, "{s}");
        assert_eq!(list(&s["offsets"]).len(), usize::from(constrained), "{s}");
        if !constrained {
            nothing_of_an_offset(&d, &before, &params, &made);
            assert_ne!(entity(&s, &result)["derived"], true, "{s}");
        }
        // A fit point of the source moves: a linked result follows and
        // stays construction, an unlinked one stays where it is.
        let placed = geometry(&s, &result);
        let fit = entity(&s, &source)["points"][2]
            .as_str()
            .unwrap()
            .to_owned();
        command(
            &mut d,
            json!({"cmd": "sketch.drag", "sketch": "F1", "entity": fit, "to": [20, 1]}),
        );
        let s = sketch(&d);
        assert!(s["error"].is_null(), "{s}");
        assert_eq!(construction(&s, &result), as_construction, "{s}");
        assert_eq!(same(&geometry(&s, &result), &placed), !constrained, "{s}");
        let loaded = reopened(&d);
        let s = sketch(&loaded);
        assert_eq!(construction(&s, &result), as_construction, "{s}");
    }
}
