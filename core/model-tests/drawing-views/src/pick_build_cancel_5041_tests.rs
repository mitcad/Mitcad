// SPDX-License-Identifier: MIT
//! A view's picks whose build a cancel stopped (mitcad#5041): the job that
//! prepares an annotation tool's picks gives way to a click, and the next
//! build goes on from what it had worked out rather than from nothing. On
//! the mock kernel: a cancelled build keeps no view's picks, and the build
//! after it answers as a build that was never stopped.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, RecomputeMonitor};
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::DrawingCache;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

/// Two 40 x 30 x 20 blocks 60 apart along x, seen in a front view (view
/// 1) and the top view above it (view 2) at 1:1, the sheet drawn.
fn blocks() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (sketch, x) in [("F1", 0), ("F3", 60)] {
        command(
            &mut doc,
            json!([
                {"cmd": "sketch.create"},
                {"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [x, 0], "width": 40, "height": 30},
                {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": sketch, "region": R}],
                  "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            ]),
        );
    }
    doc.kernel().lists_geometry.set(true);
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "projected", "parent": 1,
               "side": "above"}),
    );
    query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    doc
}

/// A press held still of the Dimension tool's Auto at a corner of the
/// second block in the top view.
fn held_query(doc: &Document<MockKernel>) -> Value {
    let sheet = query(doc, json!({"query": "drawing", "drawing": "D1"}));
    let view = sheet["sheets"][0]["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == 2)
        .cloned()
        .expect("the top view");
    let place = [
        view["place"][0].as_f64().unwrap(),
        view["place"][1].as_f64().unwrap(),
    ];
    json!({"query": "drawing_pick", "drawing": "D1", "view": 2,
           "at": [place[0] + 60.2, place[1] + 0.1], "choices": true, "outline": true})
}

/// What that press lists: its pick and every choice.
fn held(doc: &Document<MockKernel>) -> Value {
    query(doc, held_query(doc))
}

#[test]
fn a_build_a_cancel_stopped_is_finished_by_the_next_as_if_never_stopped() {
    let never_stopped = held(&blocks());
    assert!(
        never_stopped["pick"].is_object(),
        "the corner is picked: {never_stopped}"
    );

    let mut doc = blocks();
    let kept = doc.drawing_cache().pick_views();
    let asked = held_query(&doc);
    // A pick asked while its job is cancelled: the build stops before its
    // first body, and nothing is kept as the view's picks (what it
    // answers, or that it refuses, is the cancelled job's).
    let monitor = Arc::new(RecomputeMonitor::new());
    monitor.cancel();
    doc.set_monitor(Some(Arc::clone(&monitor)));
    let _ = doc.query(&asked.to_string());
    assert_eq!(
        doc.drawing_cache().pick_views(),
        kept,
        "a cancelled build keeps no view's picks"
    );
    // The next build goes on from it and answers as one never stopped,
    // and is kept.
    doc.set_monitor(None);
    assert_eq!(held(&doc), never_stopped);
    assert_eq!(doc.drawing_cache().pick_views(), kept + 1);
    // Asked again: the same.
    assert_eq!(held(&doc), never_stopped);
}
