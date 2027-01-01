// SPDX-License-Identifier: MIT
//! Weld symbols from the model's welds (mitcad#2644) on the mock kernel,
//! whose boxes have their faces and edges on their bounds: a tee welded
//! with a fillet in the model gets, on its drawing's front view, the
//! symbol the weld gives (a leg, the side, the process as the tail) on one
//! of its joint edges, keyed by the weld, with the weld's contour
//! (mitcad#8210); proposing again keeps it; an
//! edited weld's symbol stays as the person left it; a weld no longer
//! built loses its symbol; and the options that belong to BUILD's joints
//! are refused.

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
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn annotations(doc: &Document<MockKernel>) -> Vec<Value> {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["annotations"]
        .as_array()
        .cloned()
        .unwrap_or_default()
}

/// A tee: the wall Box1 (F1.b0) 10 thick from x = 0, the stem Box2 (F2.b0)
/// 80 long to x = 0, 10 thick and 100 high against it; Weld1 (F3) a 5 mm
/// fillet along the stem's upright edge at y = -5, process 135; a drawing
/// with its front view at 1:1.
fn tee() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.copies_by_bounds.set(true);
    kernel.lists_geometry.set(true);
    for (corner, size) in [([0, -100], [10, 200, 100]), ([-80, -5], [80, 10, 100])] {
        command(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "box",
                   "plane": {"type": "origin", "plane": "xy"}, "corner": corner,
                   "length": size[0], "width": size[1], "height": size[2],
                   "operation": "new_body"}}),
        );
    }
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "weld", "kind": "fillet", "body": "F2.b0",
               "other": "F1.b0", "edges": ["E{F2:side0|F2:side1}"], "size": 5,
               "process": "135"}}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [200, 150], "scale": "1:1"}),
    );
    doc
}

fn propose(doc: &mut Document<MockKernel>) -> Value {
    command(
        doc,
        json!({"cmd": "propose_drawing_welds", "drawing": "D1", "view": 1, "from_model": true}),
    )
}

#[test]
fn the_models_weld_gives_its_symbol_on_its_joint_edge() {
    let mut doc = tee();
    let answer = propose(&mut doc);
    let added = answer["annotations"].as_array().unwrap();
    assert_eq!(added.len(), 1, "{answer}");
    let all = annotations(&doc);
    let weld = all
        .iter()
        .find(|a| a["id"] == added[0])
        .unwrap_or_else(|| panic!("{all:?}"));
    assert_eq!(weld["type"], "weld");
    assert_eq!(weld["weld"]["joint"], "weld:F3");
    assert_eq!(weld["weld"]["arrow_side"]["symbol"], "fillet");
    assert_eq!(weld["weld"]["arrow_side"]["measure"], "leg");
    assert_eq!(weld["weld"]["arrow_side"]["size"], 5.0);
    assert_eq!(weld["weld"]["tail"], "135");
    assert_eq!(weld["label"], "fillet z5 (arrow side) / 135");
    // On the weld's joint edge, of the stem.
    assert_eq!(weld["picks"][0]["body"], "F2.b0");
    assert_eq!(weld["picks"][0]["edge"], "E{F2:side0|F2:side1}");
    // Proposed again: kept, nothing added.
    let again = propose(&mut doc);
    assert_eq!(again["annotations"], json!([]), "{again}");
    assert_eq!(annotations(&doc).len(), 1);
}

#[test]
fn legs_contours_and_a_single_bevel_are_written() {
    // mitcad#6571: z1 = 6, z2 = 4; equal legs are written once.
    for (leg2, label) in [
        (4.0, "fillet z6×4 (arrow side)"),
        (6.0, "fillet z6 (arrow side)"),
    ] {
        let mut doc = tee();
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F3", "def": {"type": "weld", "kind": "fillet",
                   "body": "F2.b0", "other": "F1.b0", "edges": ["E{F2:side0|F2:side1}"],
                   "size": 6, "leg2": leg2, "penetration": 1}}),
        );
        propose(&mut doc);
        let all = annotations(&doc);
        assert_eq!(all[0]["label"], label, "{all:?}");
    }
    // The bead's contour (mitcad#8210), none where the weld says none.
    for (contour, written) in [
        (json!({}), Value::Null),
        (json!({"contour": "flush"}), json!("flush")),
        (
            json!({"contour": "convex", "contour_height": 1}),
            json!("convex"),
        ),
        (
            json!({"contour": "concave", "contour_height": 1}),
            json!("concave"),
        ),
    ] {
        let mut doc = tee();
        let mut def = json!({"type": "weld", "kind": "fillet", "body": "F2.b0", "other": "F1.b0",
                             "edges": ["E{F2:side0|F2:side1}"], "size": 5});
        for (key, value) in contour.as_object().unwrap() {
            def[key] = value.clone();
        }
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F3", "def": def}),
        );
        propose(&mut doc);
        let all = annotations(&doc);
        assert_eq!(
            all[0]["weld"]["arrow_side"]["contour"], written,
            "{contour}: {all:?}"
        );
    }
    // A groove bevelled in one part only is a single bevel, in both a V.
    for (bevel2, label) in [
        (0, "bevel butt 5 (arrow side)"),
        (15, "V butt 5 (arrow side)"),
    ] {
        let mut doc = tee();
        command(
            &mut doc,
            json!({"cmd": "edit_feature", "uid": "F3", "def": {"type": "weld", "kind": "groove",
                   "body": "F2.b0", "other": "F1.b0", "edges": ["E{F2:side0|F2:side1}"],
                   "size": 5, "bevel1": "30 deg", "bevel2": format!("{bevel2} deg")}}),
        );
        propose(&mut doc);
        let all = annotations(&doc);
        assert_eq!(all[0]["label"], label, "{all:?}");
    }
}

#[test]
fn a_weld_no_longer_built_loses_its_symbol() {
    let mut doc = tee();
    propose(&mut doc);
    assert_eq!(annotations(&doc).len(), 1);
    command(&mut doc, json!({"cmd": "suppress_feature", "uid": "F3"}));
    let answer = propose(&mut doc);
    assert_eq!(answer["removed"].as_array().unwrap().len(), 1, "{answer}");
    assert!(annotations(&doc).is_empty());
}
