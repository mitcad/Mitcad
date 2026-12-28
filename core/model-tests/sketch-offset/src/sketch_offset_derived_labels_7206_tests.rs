// SPDX-License-Identifier: MIT
//! The distance labels of offsets of ellipses and splines (mitcad#7206,
//! GitHub mitcad/Mitcad#2005), with the mock kernel.
//!
//! - Such an offset is computed from its source and has no dimension; the
//!   `sketch` query's `derived_offset_labels` give one label per distance,
//!   with where it stands across the gap: one for One Side and Symmetric,
//!   two for Two Sides, one for an offset of another one's copy, which
//!   shows its own distance.
//! - A value set on a label (`sketch.set_dimension` with the offset's id) is
//!   the offset's distance, as `sketch.edit_offset` sets it, in one undo
//!   step; what that refuses is refused in the same words.
//! - No dimension is made and nothing is saved for a label.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// How far a label's length may be from the distance: each copy is within
/// 1e-4 mm of the exact offset.
const NEAR: f64 = 1e-3;

type P2 = [f64; 2];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn rejected(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .map(|r| panic!("{command} must fail, got {r}"))
        .unwrap_err()
        .to_string()
}

fn sketch(doc: &Document<MockKernel>) -> Value {
    let s: Value = serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(s["error"], Value::Null, "{}", s["error"]);
    s
}

fn with_sketch() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    command(&mut d, json!({"cmd": "sketch.create"}));
    d
}

fn text(v: &Value) -> String {
    v.as_str()
        .unwrap_or_else(|| panic!("{v} is no id"))
        .to_owned()
}

fn list(v: &Value) -> Vec<Value> {
    v.as_array().cloned().unwrap_or_default()
}

/// The curve or curves a command made.
fn made(d: &mut Document<MockKernel>, cmd: Value) -> Vec<String> {
    list(&command(d, cmd)["made"]).iter().map(text).collect()
}

fn offset(d: &mut Document<MockKernel>, curves: &[String], fields: Value) {
    let mut cmd = json!({"cmd": "sketch.offset", "sketch": "F1", "curves": curves});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd);
}

fn set_label(id: &str, value: Value) -> Value {
    json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": id, "value": value})
}

/// The labels, each with its offset's id and what it shows.
fn labels(s: &Value) -> Vec<(String, f64)> {
    list(&s["derived_offset_labels"])
        .iter()
        .map(|l| (text(&l["offset"]), l["measured"].as_f64().unwrap()))
        .collect()
}

fn label(s: &Value, id: &str) -> Value {
    list(&s["derived_offset_labels"])
        .into_iter()
        .find(|l| l["offset"] == id)
        .unwrap_or_else(|| panic!("no label {id} in {}", s["derived_offset_labels"]))
}

fn record(s: &Value, id: &str) -> Value {
    list(&s["offsets"])
        .into_iter()
        .find(|o| o["id"] == id)
        .unwrap_or_else(|| panic!("no offset {id} in {}", s["offsets"]))
}

fn at(v: &Value) -> P2 {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn dist(a: P2, b: P2) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Every label spans its own offset's distance, from a source curve of an
/// offset of its group to that curve's copy, no two at one place, and shows
/// what the record's parameter has.
fn check(s: &Value) {
    let shown = list(&s["derived_offset_labels"]);
    for l in &shown {
        let id = text(&l["offset"]);
        let o = record(s, &id);
        assert_eq!(o["derived"], true, "{o}");
        assert_eq!(l["value"], o["value"]["parameter"], "{l}");
        assert_eq!(l["expression"], o["value"]["expression"], "{l}");
        assert_eq!(l["measured"], o["value"]["value"], "{l}");
        let (from, to) = (at(&l["from"]), at(&l["to"]));
        let distance = l["measured"].as_f64().unwrap();
        assert!((dist(from, to) - distance).abs() < NEAR, "{l}");
        assert!(list(&o["curves"]).contains(&l["source"]), "{l} {o}");
        assert!(list(&o["results"]).contains(&l["copy"]), "{l} {o}");
        for other in shown.iter().filter(|other| other["offset"] != l["offset"]) {
            assert!(dist(from, at(&other["from"])) > 1.0, "{l} {other}");
        }
    }
    // They are no dimensions.
    let dimensions = list(&s["dimensions"]);
    for l in &shown {
        assert!(dimensions.iter().all(|d| d["id"] != l["offset"]), "{s}");
    }
}

/// The reported ellipse, about 99 by 114 mm, about the origin.
fn ellipse(d: &mut Document<MockKernel>) -> Vec<String> {
    made(
        d,
        json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
               "major": [0, 57], "minor_radius": 49.5}),
    )[..1]
        .to_vec()
}

fn spline(d: &mut Document<MockKernel>, points: Value) -> Vec<String> {
    made(
        d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": points}),
    )[..1]
        .to_vec()
}

/// The reported sketch: a Symmetric offset of the ellipse by 7 mm, then an
/// offset of its outer copy by 5 mm. Returns the ids of the two labels.
fn reported(d: &mut Document<MockKernel>) -> (String, String) {
    let source = ellipse(d);
    offset(d, &source, json!({"distance": 7, "direction": "symmetric"}));
    let s = sketch(d);
    let outer = list(&s["offsets"])
        .into_iter()
        .find(|o| o["left"] != true)
        .unwrap();
    let copy: Vec<String> = list(&outer["results"]).iter().map(text).collect();
    offset(d, &copy, json!({"distance": 5}));
    let shown = labels(&sketch(d));
    assert_eq!(shown.len(), 2, "{shown:?}");
    (shown[0].0.clone(), shown[1].0.clone())
}

/// How far each offset's copy reaches along y, where the ellipse's radius is
/// 57, in the offsets' order.
fn reach(s: &Value) -> Vec<f64> {
    list(&s["offsets"])
        .iter()
        .map(|o| {
            let id = &o["results"][0];
            let e = list(&s["entities"])
                .into_iter()
                .find(|e| &e["id"] == id)
                .unwrap();
            list(&e["geometry"]["control"])
                .iter()
                .map(|p| p[1].as_f64().unwrap().abs())
                .fold(0.0, f64::max)
        })
        .collect()
}

#[test]
fn the_reported_offsets_have_a_label_of_7_and_one_of_5() {
    let mut d = with_sketch();
    let (pair, second) = reported(&mut d);
    let s = sketch(&d);
    assert_eq!(labels(&s), [(pair.clone(), 7.0), (second.clone(), 5.0)]);
    check(&s);
    // The first from the ellipse at its middle, the second from the copy it
    // was made of, not from the ellipse.
    let first = label(&s, &pair);
    assert!(dist(at(&first["from"]), [0.0, -57.0]) < 1e-9, "{first}");
    let source = label(&s, &second)["source"].clone();
    assert_eq!(record(&s, &second)["curves"], json!([source]));
    assert_ne!(source, first["source"]);

    // The pair's label set to 8: both copies move, and the second offset
    // with the outer one; one Undo takes it back.
    let before = reach(&s);
    assert_eq!(before.len(), 3);
    command(&mut d, set_label(&pair, json!(8.0)));
    let s = sketch(&d);
    assert_eq!(labels(&s), [(pair.clone(), 8.0), (second.clone(), 5.0)]);
    check(&s);
    let now = reach(&s);
    let mut moved: Vec<f64> = now.iter().zip(&before).map(|(a, b)| a - b).collect();
    moved.sort_by(f64::total_cmp);
    for (moved, expected) in moved.iter().zip([-1.0, 1.0, 1.0]) {
        assert!((moved - expected).abs() < NEAR, "{now:?} {before:?}");
    }
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(labels(&s), [(pair.clone(), 7.0), (second.clone(), 5.0)]);
    for (a, b) in reach(&s).iter().zip(&before) {
        assert!((a - b).abs() < NEAR, "{a} {b}");
    }

    // The second one's, by an expression: only its own copy moves.
    command(&mut d, set_label(&second, json!("2 * 3 mm")));
    let s = sketch(&d);
    assert_eq!(labels(&s), [(pair.clone(), 7.0), (second.clone(), 6.0)]);
    assert_eq!(label(&s, &second)["expression"], "2 * 3 mm");
    check(&s);
    command(&mut d, json!({"cmd": "undo"}));
    assert_eq!(labels(&sketch(&d)), [(pair, 7.0), (second, 5.0)]);
}

#[test]
fn every_kind_of_derived_offset_has_one_label_per_distance() {
    // Each source, with a distance its offsets to both sides hold.
    type Source = fn(&mut Document<MockKernel>) -> Vec<String>;
    let sources: [(&str, Source); 4] = [
        ("ellipse", ellipse),
        ("elliptical arc", |d| {
            made(
                d,
                json!({"cmd": "sketch.ellipse", "sketch": "F1", "center": [0, 0],
                       "major": [40, 0], "minor_radius": 30, "start": [40, 0],
                       "end": [-40, 0]}),
            )[..1]
                .to_vec()
        }),
        ("spline", |d| {
            spline(d, json!([[0, 0], [20, 12], [40, 8], [60, 20]]))
        }),
        ("chain of a line and a spline", |d| {
            let curve = spline(d, json!([[40, 0], [60, 4], [80, 16]]));
            let s = sketch(d);
            let start = list(&s["entities"])
                .into_iter()
                .find(|e| e["id"] == curve[0].as_str())
                .unwrap()["points"][0]
                .clone();
            let line = made(
                d,
                json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": start}),
            );
            vec![line[0].clone(), curve[0].clone()]
        }),
    ];
    for (name, source) in sources {
        for (fields, distances) in [
            (json!({"distance": 3}), vec![3.0]),
            (json!({"distance": -3}), vec![3.0]),
            (json!({"distance": 3, "direction": "symmetric"}), vec![3.0]),
            (
                json!({"distance": 3, "direction": "two_sides", "distance2": 2}),
                vec![3.0, 2.0],
            ),
        ] {
            let mut d = with_sketch();
            let curves = source(&mut d);
            offset(&mut d, &curves, fields.clone());
            let s = sketch(&d);
            let shown: Vec<f64> = labels(&s).iter().map(|(_, v)| *v).collect();
            assert_eq!(shown, distances, "{name} {fields}");
            check(&s);
            // An offset of its first copy has its own, from that copy.
            let copy: Vec<String> = list(&s["offsets"][0]["results"]).iter().map(text).collect();
            offset(&mut d, &copy[..1], json!({"distance": 1}));
            let s = sketch(&d);
            let shown: Vec<f64> = labels(&s).iter().map(|(_, v)| *v).collect();
            assert_eq!(shown, [distances, vec![1.0]].concat(), "{name} {fields}");
            check(&s);
        }
    }
}

#[test]
fn a_label_where_the_copy_is_trimmed_stands_at_the_nearest_place_it_reaches() {
    let mut d = with_sketch();
    // A narrow arch: its top bends too tightly for an offset of 3 mm to the
    // inside, where the copy has a corner.
    let arch = made(
        &mut d,
        json!({"cmd": "sketch.spline", "sketch": "F1", "degree": 3,
               "points": [[-10, 0], [-1, 30], [1, 30], [10, 0]]}),
    )[..1]
        .to_vec();
    offset(&mut d, &arch, json!({"distance": 3}));
    let s = sketch(&d);
    let shown = labels(&s);
    assert_eq!(shown.len(), 1, "{shown:?}");
    assert_eq!(shown[0].1, 3.0);
    check(&s);
}

#[test]
fn a_distance_the_offset_refuses_is_refused_on_its_label() {
    let mut d = with_sketch();
    let source = ellipse(&mut d);
    // To the inside: nothing is left of it at 200 mm.
    offset(&mut d, &source, json!({"distance": -7}));
    let s = sketch(&d);
    let id = labels(&s)[0].0.clone();
    for distance in [json!(200.0), json!(-1.0), json!("no_such_name")] {
        let by_label = rejected(&mut d, set_label(&id, distance.clone()));
        let by_offset = rejected(
            &mut d,
            json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": id,
                   "distance": distance}),
        );
        assert_eq!(by_label, by_offset);
        assert_eq!(labels(&sketch(&d)), [(id.clone(), 7.0)]);
    }
}

#[test]
fn nothing_is_stored_for_a_label_and_an_exact_offset_has_none() {
    let mut d = with_sketch();
    let (pair, second) = reported(&mut d);
    let s = sketch(&d);
    assert_eq!(list(&s["dimensions"]).len(), 0, "{s}");
    let saved = d.to_json();
    assert!(!saved.contains("derived_offset_labels"));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    let s = sketch(&opened);
    assert_eq!(labels(&s), [(pair, 7.0), (second, 5.0)]);
    check(&s);

    // A circle's offset holds its distance with dimensions, whose label the
    // query marks among them.
    let mut d = with_sketch();
    let circle = made(
        &mut d,
        json!({"cmd": "sketch.circle", "sketch": "F1", "mode": "center",
               "center": [0, 0], "radius": 20}),
    );
    offset(&mut d, &circle[..1], json!({"distance": 4}));
    let s = sketch(&d);
    assert_eq!(s["derived_offset_labels"], Value::Null);
    let marked = list(&s["dimensions"])
        .iter()
        .filter(|d| d["offset_label"].is_object())
        .count();
    assert!(marked > 0, "{s}");
}

#[test]
fn a_label_set_to_a_parameters_name_is_linked() {
    let mut d = with_sketch();
    let (pair, second) = reported(&mut d);
    command(
        &mut d,
        json!({"cmd": "add_parameter", "name": "Gap", "expression": "8 mm"}),
    );
    command(&mut d, set_label(&pair, json!("Gap")));
    let s = sketch(&d);
    // Its expression reads as a typed number (mitcad#7410).
    assert_eq!(label(&s, &pair)["expression"], "8 mm", "{s}");
    assert_eq!(label(&s, &pair)["parameter_link"], true, "{s}");
    assert_eq!(label(&s, &second)["parameter_link"], Value::Null, "{s}");
}
