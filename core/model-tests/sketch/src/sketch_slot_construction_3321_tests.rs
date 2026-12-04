// SPDX-License-Identifier: MIT
//! Construction slots and arcs (mitcad#3321): with `construction` a slot's
//! whole outline is construction geometry, so it makes no profile, for
//! every slot mode; without it the outline makes its profile as before.
//! The centre line or centre arc is construction either way. A dimension
//! on a construction slot still drives it, and undo takes it back. Every
//! arc mode carries the flag.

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

fn with_sketch() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create"}));
    doc
}

fn entity(s: &Value, id: &str) -> Value {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .find(|e| e["id"] == id)
        .unwrap_or_else(|| panic!("no {id} in {s}"))
        .clone()
}

fn made(result: &Value) -> Vec<String> {
    result["made"]
        .as_array()
        .unwrap()
        .iter()
        .map(|v| v.as_str().unwrap().to_owned())
        .collect()
}

/// The sketch's curves (not points) that are not in `outline`: the
/// slot's centre line or centre arc.
fn others(s: &Value, outline: &[String]) -> Vec<Value> {
    s["entities"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["type"] != "point" && !outline.iter().any(|c| e["id"] == c.as_str()))
        .cloned()
        .collect()
}

fn slots() -> Vec<Value> {
    vec![
        json!({"mode": "center_to_center", "a": [0, 0], "b": [30, 0], "width": 10}),
        json!({"mode": "center_point", "center": [0, 0], "end": [15, 0], "width": 10}),
        json!({"mode": "arc", "center": [0, 0], "start": [50, 0], "end": [0, 50], "width": 10}),
    ]
}

fn slot_command(slot: &Value, construction: Option<bool>) -> Value {
    let mut cmd = slot.clone();
    cmd["cmd"] = json!("sketch.slot");
    cmd["sketch"] = json!("F1");
    if let Some(construction) = construction {
        cmd["construction"] = json!(construction);
    }
    cmd
}

#[test]
fn construction_slots_are_construction_outlines_without_a_profile() {
    for slot in slots() {
        let mut d = with_sketch();
        let result = command(&mut d, slot_command(&slot, Some(true)));
        let outline = made(&result);
        assert_eq!(outline.len(), 4, "{slot}");
        let s = sketch(&d);
        for c in &outline {
            assert_eq!(entity(&s, c)["construction"], true, "{slot}: {c}");
        }
        let centre = others(&s, &outline);
        assert_eq!(centre.len(), 1, "{slot}: {s}");
        assert_eq!(centre[0]["construction"], true, "{slot}");
        assert_eq!(s["regions"].as_array().unwrap().len(), 0, "{slot}: {s}");
    }
}

#[test]
fn ordinary_slots_keep_their_profile_and_construction_centre() {
    for construction in [None, Some(false)] {
        for slot in slots() {
            let mut d = with_sketch();
            let result = command(&mut d, slot_command(&slot, construction));
            let outline = made(&result);
            let s = sketch(&d);
            for c in &outline {
                assert_ne!(entity(&s, c)["construction"], true, "{slot}: {c}");
            }
            let centre = others(&s, &outline);
            assert_eq!(centre.len(), 1, "{slot}");
            assert_eq!(centre[0]["construction"], true, "{slot}");
            assert_eq!(s["regions"].as_array().unwrap().len(), 1, "{slot}: {s}");
        }
    }
}

#[test]
fn a_construction_slot_takes_a_dimension_and_undo() {
    let mut d = with_sketch();
    let before = sketch(&d)["entities"].as_array().unwrap().len();
    let result = command(&mut d, slot_command(&slots()[0], Some(true)));
    let top = made(&result)[0].clone();
    command(
        &mut d,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "length", "line": top}, "value": 40}),
    );
    let s = sketch(&d);
    let line = entity(&s, &top);
    assert_eq!(line["construction"], true);
    let g = &line["geometry"];
    let length = ((g["end"][0].as_f64().unwrap() - g["start"][0].as_f64().unwrap()).powi(2)
        + (g["end"][1].as_f64().unwrap() - g["start"][1].as_f64().unwrap()).powi(2))
    .sqrt();
    assert!((length - 40.0).abs() < 1e-6, "{line}");
    assert_eq!(s["regions"].as_array().unwrap().len(), 0);
    command(&mut d, json!({"cmd": "undo"}));
    command(&mut d, json!({"cmd": "undo"}));
    let s = sketch(&d);
    assert_eq!(s["entities"].as_array().unwrap().len(), before, "{s}");
}

#[test]
fn every_arc_mode_carries_construction() {
    let arcs = [
        json!({"mode": "three_point", "start": [10, 0], "through": [0, 10], "end": [-10, 0]}),
        json!({"mode": "center", "center": [0, 0], "start": [10, 0], "end": [0, 10]}),
    ];
    for arc in arcs {
        for construction in [true, false] {
            let mut d = with_sketch();
            let mut cmd = arc.clone();
            cmd["cmd"] = json!("sketch.arc");
            cmd["sketch"] = json!("F1");
            cmd["construction"] = json!(construction);
            let result = command(&mut d, cmd);
            let id = result["entities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .find(|id| id.starts_with('c'))
                .unwrap()
                .to_owned();
            assert_eq!(
                entity(&sketch(&d), &id)["construction"] == true,
                construction,
                "{arc}"
            );
        }
    }
    // Tangent and normal arcs leave a line of their own kind.
    for mode in ["tangent", "normal"] {
        for construction in [true, false] {
            let mut d = with_sketch();
            command(
                &mut d,
                json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [0, 0], "end": [10, 0],
                       "construction": construction}),
            );
            let result = command(
                &mut d,
                json!({"cmd": "sketch.arc", "sketch": "F1", "mode": mode, "from": "p3",
                       "end": [20, 10], "construction": construction}),
            );
            let id = result["entities"]
                .as_array()
                .unwrap()
                .iter()
                .map(|v| v.as_str().unwrap())
                .rfind(|id| id.starts_with('c'))
                .unwrap()
                .to_owned();
            assert_eq!(
                entity(&sketch(&d), &id)["construction"] == true,
                construction,
                "{mode}"
            );
        }
    }
}
