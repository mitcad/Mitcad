// SPDX-License-Identifier: MIT
//! A dimension's arrows inside or outside (mitcad#4120, GitHub #1425): a
//! Ø13 hole seen end on at 1:2 has its diameter's arrows outside the rim,
//! pointing in, by itself; `edit_drawing_annotation`'s `arrows` puts a
//! linear's and a diameter's arrows inside or outside, one undo step each,
//! kept through saving and opening, and `null` sets it back to Auto; what
//! takes no choice is refused it in words.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn undo_depth(doc: &Document<MockKernel>) -> u64 {
    query(doc, json!({"query": "document"}))["undo_depth"]
        .as_u64()
        .unwrap()
}

/// The first sheet as the `drawing` query draws it.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

fn point(v: &Value) -> [f64; 2] {
    [v[0].as_f64().unwrap(), v[1].as_f64().unwrap()]
}

fn distance(a: [f64; 2], b: [f64; 2]) -> f64 {
    (a[0] - b[0]).hypot(a[1] - b[1])
}

/// Whether annotation `id`'s two arrows on the sheet sit outside, pointing
/// in: each one's base farther from the middle between their tips than its
/// tip (both on one side).
fn arrows_outside(doc: &Document<MockKernel>, id: u64) -> bool {
    let groups = sheet(doc)["groups"].clone();
    let group = groups
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["id"] == format!("A{id}"))
        .cloned()
        .unwrap_or_else(|| panic!("no group of annotation {id}"));
    let arrows: Vec<([f64; 2], [f64; 2])> = group["items"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|item| item["fill"].as_array().cloned())
        .filter(|points| points.len() == 3)
        .map(|points| {
            let (b1, b2) = (point(&points[1]), point(&points[2]));
            (
                point(&points[0]),
                [(b1[0] + b2[0]) / 2.0, (b1[1] + b2[1]) / 2.0],
            )
        })
        .collect();
    assert_eq!(arrows.len(), 2, "annotation {id}: {group}");
    let (t1, t2) = (arrows[0].0, arrows[1].0);
    let middle = [(t1[0] + t2[0]) / 2.0, (t1[1] + t2[1]) / 2.0];
    let out: Vec<bool> = arrows
        .iter()
        .map(|(tip, base)| distance(*base, middle) > distance(*tip, middle))
        .collect();
    assert_eq!(out[0], out[1], "annotation {id}: arrows on both sides");
    out[0]
}

/// A block 40 x 30 x 20 (F2.b0) with a hole's circle of 13 mm diameter on
/// its top at (20, 15); a drawing with its front view at 1:2 (view 1) and
/// the top view above it (view 2); a linear dimension between the front's
/// sides (1), a diameter (2) and a center mark (3) on the circle.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    assert!(names.len() >= 3, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        for (name, x) in [(&names[0], 0.0), (&names[1], 40.0)] {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, 0.0],
                    end: [x, 0.0, 20.0],
                },
            );
        }
        curves.insert(
            names[2].clone(),
            CurveGeometry::Circle {
                center: [20.0, 15.0, 20.0],
                normal: [0.0, 0.0, 1.0],
                radius: 6.5,
                start: [26.5, 15.0, 20.0],
                end: [26.5, 15.0, 20.0],
            },
        );
    }
    // The circle on the top is drawn: its center mark is of what the view
    // shows (mitcad#1286).
    doc.kernel().drawn_curves.borrow_mut().push(
        (0..=32)
            .map(|i| {
                let a = std::f64::consts::TAU * f64::from(i) / 32.0;
                [20.0 + 6.5 * a.cos(), 15.0 + 6.5 * a.sin(), 20.0]
            })
            .collect(),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:2"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    let pick = |edge: &str| json!({"body": "F2.b0", "edge": edge});
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "linear",
               "picks": [pick(&names[0]), pick(&names[1])], "at": [100, 100]}),
    );
    for kind in ["diameter", "center_mark"] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 2, "type": kind,
                   "picks": [pick(&names[2])]}),
        );
    }
    for id in 1..=3 {
        let a = annotation(&doc, id);
        assert_eq!(a["broken"], false, "{a}");
        assert!(a.get("arrows").is_none(), "Auto by default: {a}");
    }
    doc
}

#[test]
fn a_small_holes_diameter_flips_its_arrows_and_a_choice_is_kept() {
    let mut doc = plate();
    // Auto: the 40 mm at 1:2 (20 mm on paper) inside, as before; the Ø13
    // at 1:2 (6.5 mm on paper) outside, pointing in.
    assert!(!arrows_outside(&doc, 1));
    assert!(arrows_outside(&doc, 2));

    // Outside by choice on the linear dimension, inside on the diameter:
    // one undo step each.
    let depth = undo_depth(&doc);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "arrows": "outside"}),
    );
    assert_eq!(undo_depth(&doc), depth + 1);
    assert_eq!(undo_label(&doc), "Edit dimension 1 of Drawing1");
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 2,
               "arrows": "inside"}),
    );
    assert_eq!(undo_depth(&doc), depth + 2);
    assert_eq!(annotation(&doc, 1)["arrows"], "outside");
    assert_eq!(annotation(&doc, 2)["arrows"], "inside");
    assert!(arrows_outside(&doc, 1));
    assert!(!arrows_outside(&doc, 2));

    // Saved and opened again: the choices kept.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let views = &file["drawings"][0]["sheets"][0]["views"];
    assert_eq!(views[0]["annotations"][0]["arrows"], "outside", "{views}");
    assert_eq!(views[1]["annotations"][0]["arrows"], "inside", "{views}");
    assert!(
        views[1]["annotations"][1].get("arrows").is_none(),
        "{views}"
    );
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(annotation(&loaded, 1)["arrows"], "outside");
    assert_eq!(annotation(&loaded, 2)["arrows"], "inside");

    // Edited otherwise, it keeps its choice.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "format": {"before": "2 x"}}),
    );
    assert_eq!(annotation(&doc, 1)["arrows"], "outside");

    // Auto again: nothing stored, the arrows by their room.
    for id in [1, 2] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id,
                   "arrows": null}),
        );
        assert!(annotation(&doc, id).get("arrows").is_none(), "{id}");
    }
    assert!(!arrows_outside(&doc, 1));
    assert!(arrows_outside(&doc, 2));
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let stored = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0];
    assert!(stored.get("arrows").is_none(), "{stored}");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, 2)["arrows"], "inside");
}

#[test]
fn what_takes_no_arrow_choice_is_refused_one() {
    let mut doc = plate();
    let error = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 3,
               "arrows": "outside"}),
    );
    assert!(error.contains("arrows inside or outside"), "{error}");
    let note = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "type": "text", "at": [20, 30],
               "text": "Break sharp edges"}),
    );
    refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": note["annotation"], "arrows": "inside"}),
    );
    // An unknown side.
    refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "arrows": "flipped"}),
    );
    // Nothing changed.
    assert!(annotation(&doc, 1).get("arrows").is_none());
    assert!(annotation(&doc, 3).get("arrows").is_none());
}
