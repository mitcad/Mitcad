// SPDX-License-Identifier: MIT
//! One sketch dimension label per exact-offset distance (mitcad#3468,
//! GitHub mitcad/Mitcad#1179), with the mock kernel.
//!
//! - Offset of a rounded rectangle by 2 mm keeps its eight distance
//!   dimensions (four line distances, four lengths across the arcs); the
//!   `sketch` query marks each with `offset_label`, the offset and a rank,
//!   rank 0 a line distance: the views draw that one label.
//! - A value set on the label is the offset's distance: the whole offset
//!   follows, and Undo, Redo, save and reopen and Edit Offset keep the
//!   result and the label.
//! - Symmetric has one distance (one label for both sides), Two Sides two.

use std::collections::BTreeMap;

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

fn sketch(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "sketch", "uid": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= 1e-6 * b.abs().max(1.0)
}

/// F1: a 60 x 40 rectangle with its corners rounded by 10, drawn (free
/// geometry), counter-clockwise from its bottom line: lines c13 to c16,
/// arcs c17 to c20.
fn rounded_rectangle() -> Document<MockKernel> {
    let mut d = Document::new(MockKernel::default());
    let points: [(&str, [f64; 2]); 12] = [
        ("p1", [10.0, 0.0]),
        ("p2", [50.0, 0.0]),
        ("p3", [60.0, 10.0]),
        ("p4", [60.0, 30.0]),
        ("p5", [50.0, 40.0]),
        ("p6", [10.0, 40.0]),
        ("p7", [0.0, 30.0]),
        ("p8", [0.0, 10.0]),
        ("p9", [50.0, 10.0]),
        ("p10", [50.0, 30.0]),
        ("p11", [10.0, 30.0]),
        ("p12", [10.0, 10.0]),
    ];
    let mut entities: Vec<Value> = points
        .iter()
        .map(|(id, at)| json!({"id": id, "type": "point", "at": at}))
        .collect();
    entities.extend([
        json!({"id": "c13", "type": "line", "start": "p1", "end": "p2"}),
        json!({"id": "c14", "type": "line", "start": "p3", "end": "p4"}),
        json!({"id": "c15", "type": "line", "start": "p5", "end": "p6"}),
        json!({"id": "c16", "type": "line", "start": "p7", "end": "p8"}),
        json!({"id": "c17", "type": "arc", "center": "p9", "start": "p2", "end": "p3"}),
        json!({"id": "c18", "type": "arc", "center": "p10", "start": "p4", "end": "p5"}),
        json!({"id": "c19", "type": "arc", "center": "p11", "start": "p6", "end": "p7"}),
        json!({"id": "c20", "type": "arc", "center": "p12", "start": "p8", "end": "p1"}),
    ]);
    command(
        &mut d,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
               "entities": entities}}),
    );
    d
}

const CHAIN: [&str; 8] = ["c13", "c17", "c14", "c18", "c15", "c19", "c16", "c20"];

fn offset(d: &mut Document<MockKernel>, fields: Value) {
    let mut cmd = json!({"cmd": "sketch.offset", "sketch": "F1", "curves": CHAIN});
    for (key, value) in fields.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    command(d, cmd);
}

/// Each marked dimension's offset and rank.
fn labels(s: &Value) -> BTreeMap<String, (String, u64)> {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["offset_label"].is_object())
        .map(|d| {
            let label = &d["offset_label"];
            (
                d["id"].as_str().unwrap().to_owned(),
                (
                    label["offset"].as_str().unwrap().to_owned(),
                    label["rank"].as_u64().unwrap(),
                ),
            )
        })
        .collect()
}

/// Each offset distance with its number of dimensions.
fn distances(s: &Value) -> BTreeMap<String, usize> {
    let mut out = BTreeMap::new();
    for (offset, _) in labels(s).values() {
        *out.entry(offset.clone()).or_insert(0) += 1;
    }
    out
}

/// Each offset distance's label: its dimension of rank 0.
fn label_ids(s: &Value) -> BTreeMap<String, String> {
    labels(s)
        .into_iter()
        .filter(|(_, (_, rank))| *rank == 0)
        .map(|(id, (offset, _))| (offset, id))
        .collect()
}

fn dimension<'a>(s: &'a Value, id: &str) -> &'a Value {
    s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .find(|d| d["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
}

/// Every arc an offset made lies `distance` from its source arc (none of
/// the sources vanishes here: the results follow the curves one to one).
fn check_arcs(s: &Value, distance: f64) {
    let radius = |id: &Value| {
        let e = s["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| &e["id"] == id)
            .unwrap_or_else(|| panic!("no {id} in {s}"));
        (e["type"] == "arc").then(|| e["geometry"]["radius"].as_f64().unwrap())
    };
    let mut arcs = 0;
    for offset in s["offsets"].as_array().unwrap() {
        let curves = offset["curves"].as_array().unwrap();
        let results = offset["results"].as_array().unwrap();
        assert_eq!(curves.len(), results.len(), "{s}");
        for (curve, result) in curves.iter().zip(results) {
            if let (Some(source), Some(r)) = (radius(curve), radius(result)) {
                assert!(
                    close((r - source).abs(), distance),
                    "{result}: radius {r}, its source's {source}"
                );
                arcs += 1;
            }
        }
    }
    assert!(arcs >= 4, "{s}");
}

#[test]
fn a_rounded_rectangles_offset_has_one_editable_label() {
    let mut d = rounded_rectangle();
    offset(&mut d, json!({"distance": 2}));
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let k = s["offsets"][0]["id"].as_str().unwrap().to_owned();
    // The eight stay in the sketch, on the offset's parameter; one label.
    let parameter = s["offsets"][0]["distance"].clone();
    let on_it = s["dimensions"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|d| d["value"] == parameter)
        .count();
    assert_eq!(on_it, 8, "{s}");
    assert_eq!(distances(&s), BTreeMap::from([(k.clone(), 8)]), "{s}");
    let label = label_ids(&s)[&k].clone();
    assert_eq!(dimension(&s, &label)["type"], "line_distance", "{s}");
    let marked = labels(&s);
    check_arcs(&s, 2.0);

    // Saved and opened again: the same label.
    assert_eq!(labels(&sketch(&reopened(&d))), marked);

    // The label set to 3: the whole offset follows, one label still.
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": label,
               "value": 3.0}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    check_arcs(&s, 3.0);
    assert_eq!(labels(&s), marked, "{s}");
    for id in marked.keys() {
        assert!(
            close(dimension(&s, id)["measured"].as_f64().unwrap(), 3.0),
            "{id}: {s}"
        );
    }
    // Undo and Redo.
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    check_arcs(&s, 2.0);
    assert_eq!(labels(&s), marked);
    command(&mut d, json!({"cmd": "redo"}));
    let s = sketch(&d);
    check_arcs(&s, 3.0);
    assert_eq!(labels(&s), marked);
    // Saved and opened again.
    let mut again = reopened(&d);
    let s = sketch(&again);
    check_arcs(&s, 3.0);
    assert_eq!(labels(&s), marked);
    // Edit Offset: the same label shows the new distance.
    command(
        &mut again,
        json!({"cmd": "sketch.edit_offset", "sketch": "F1", "offset": k, "distance": 1.5}),
    );
    let s = sketch(&again);
    check_arcs(&s, 1.5);
    assert_eq!(labels(&s), marked);
    assert!(
        close(dimension(&s, &label)["measured"].as_f64().unwrap(), 1.5),
        "{s}"
    );
}

#[test]
fn symmetric_shows_one_distance_and_two_sides_two() {
    let mut d = rounded_rectangle();
    offset(&mut d, json!({"distance": 2, "direction": "symmetric"}));
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let found = distances(&s);
    assert_eq!(found.values().copied().collect::<Vec<_>>(), [16], "{s}");
    // Set on its one label: both sides follow.
    let label = label_ids(&s).into_values().next().unwrap();
    command(
        &mut d,
        json!({"cmd": "sketch.set_dimension", "sketch": "F1", "dimension": label,
               "value": 3.0}),
    );
    let s = sketch(&d);
    check_arcs(&s, 3.0);
    assert_eq!(distances(&s), found, "{s}");

    let mut d = rounded_rectangle();
    offset(
        &mut d,
        json!({"distance": 2, "direction": "two_sides", "distance2": 3}),
    );
    let s = sketch(&d);
    assert!(s["error"].is_null(), "{s}");
    let found = distances(&s);
    assert_eq!(found.values().copied().collect::<Vec<_>>(), [8, 8], "{s}");
    let offsets: Vec<String> = s["offsets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|o| o["id"].as_str().unwrap().to_owned())
        .collect();
    assert_eq!(found.keys().cloned().collect::<Vec<_>>(), {
        let mut o = offsets.clone();
        o.sort();
        o
    });
}

#[test]
fn an_offsets_distance_is_linked_once_another_dimension_has_it() {
    // The dimensions of one offset share its parameter, which is no link
    // (mitcad#7410).
    let linked = |d: &Document<MockKernel>| -> Vec<Value> {
        sketch(d)["dimensions"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|k| k["parameter_link"] == true)
            .map(|k| k["id"].clone())
            .collect()
    };
    let mut d = rounded_rectangle();
    offset(&mut d, json!({"distance": 2, "direction": "symmetric"}));
    let s = sketch(&d);
    assert!(labels(&s).len() > 1, "{s}");
    assert_eq!(linked(&d), Vec::<Value>::new());

    // A line's length set to the distance's name: the offset's label and
    // that dimension are.
    let name = s["dimensions"][0]["value"].clone();
    let made = command(
        &mut d,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [100, 0], "end": [102, 0]}),
    );
    let line = made["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e.as_str().unwrap().starts_with('c'))
        .unwrap();
    let added = command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1", "value": name,
               "dimension": {"type": "length", "line": line}}),
    );
    let marked = linked(&d);
    assert!(marked.contains(&added["dimensions"][0]), "{marked:?}");
    assert_eq!(marked.len(), labels(&s).len() + 1, "{marked:?}");
}
