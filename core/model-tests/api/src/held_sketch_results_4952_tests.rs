// SPDX-License-Identifier: MIT
//! Leaving a sketch edited with the timeline rolled back takes the later
//! features from the results before the edit, also when the results exceed
//! the memory budget (mitcad#4952, GitHub mitcad/Mitcad#1676): Edit Sketch
//! moves the marker with `hold_results`, which keeps them held until the
//! marker is back. The budget here is one byte: every result no result of
//! the document holds goes at each recompute.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// A block (F1 with its width d1, F2) and a boss joined to it (F3, F4),
/// with the marker at the end; the block's sketch, its extrusion, the
/// boss's sketch and the boss.
fn design() -> (
    Document<MockKernel>,
    FeatureUid,
    FeatureUid,
    FeatureUid,
    FeatureUid,
) {
    let mut b = block();
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [10.0, 10.0], &num(20.0), &num(10.0))
        .unwrap()
        .region;
    let join = extrude(sketch, &[&region], 30.0, "join", &[b.body]);
    let boss = b.doc.add_feature(&join, None).unwrap().uid;
    assert_eq!(b.doc.marker(), 4);
    (b.doc, b.sketch, b.extrude, sketch, boss)
}

/// Edit Sketch of the first sketch as the application sends it: the
/// marker just after it, the results from before held.
fn edit_first_sketch(doc: &mut Document<MockKernel>) {
    let answer: Value = serde_json::from_str(
        &doc.command(
            &json!({"cmd": "set_marker", "position": 1, "hold_results": true}).to_string(),
        )
        .unwrap(),
    )
    .unwrap();
    // The answer of any marker move: rolling back evaluates nothing.
    assert_eq!(answer["recomputed"], 0, "{answer}");
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(doc.marker(), 1);
    assert!(doc.holds_results());
    assert_eq!(doc.held_results_marker(), Some(4));
}

/// The cache query's sources of the last recompute, by feature name.
fn sources(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    let report: Value = serde_json::from_str(
        &doc.query(&json!({"query": "cache", "disk": false}).to_string())
            .unwrap(),
    )
    .unwrap();
    report["last_recompute"]["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| {
            (
                f["name"].as_str().unwrap().to_owned(),
                f["source"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

#[test]
fn without_the_hold_a_small_budget_drops_the_rolled_back_results() {
    // The case as it was, and still is for a marker moved by hand: the
    // rolled-back features' results go during the roll-back and moving the
    // marker forward evaluates them again.
    let (mut doc, _, extrude, _, boss) = design();
    doc.set_memory_budget(Some(1));
    doc.set_marker(1).unwrap();
    assert!(!doc.holds_results());
    doc.set_marker(4).unwrap();
    assert!(
        doc.stats().evaluated.contains(&extrude),
        "{:?}",
        doc.stats()
    );
    assert!(doc.stats().evaluated.contains(&boss), "{:?}", doc.stats());
}

#[test]
fn cancel_of_an_unchanged_sketch_evaluates_no_feature() {
    let (mut doc, _, _, _, _) = design();
    doc.set_memory_budget(Some(1));
    // What the document's results hold: the budget's floor.
    let floor = doc.memory_cache_bytes();
    let (revision, depth) = (doc.revision(), doc.undo_depth());
    edit_first_sketch(&mut doc);
    // Nothing changed in the sketch: Cancel Sketch leaves it as Finish
    // Sketch does, by undoing the marker's move.
    assert_eq!(doc.undo().as_deref(), Some("Move Timeline Marker"));
    assert_eq!(doc.marker(), 4);
    let stats = doc.stats();
    assert!(stats.evaluated.is_empty(), "{stats:?}");
    assert!(stats.restored.is_empty(), "{stats:?}");
    assert_eq!(
        sources(&doc),
        [
            ("Sketch1".to_owned(), "cache".to_owned()),
            ("Extrude1".to_owned(), "cache".to_owned()),
            ("Sketch2".to_owned(), "cache".to_owned()),
            ("Extrude2".to_owned(), "cache".to_owned()),
        ]
    );
    // Released with the roll-forward: the budget holds again at once.
    assert!(!doc.holds_results());
    assert_eq!(doc.memory_cache_bytes(), floor);
    // The history as before Edit Sketch, the marker's move to redo.
    assert_eq!((doc.revision(), doc.undo_depth()), (revision, depth));
    assert_eq!(doc.redo_label(), Some("Move Timeline Marker"));
}

#[test]
fn finish_of_an_unchanged_sketch_evaluates_no_feature() {
    let (mut doc, _, _, _, _) = design();
    doc.set_memory_budget(Some(1));
    let floor = doc.memory_cache_bytes();
    edit_first_sketch(&mut doc);
    // Finish Sketch when the marker's move is not the last step: the marker
    // moved back by a command of its own.
    let answer: Value = serde_json::from_str(
        &doc.command(&json!({"cmd": "set_marker", "position": 4}).to_string())
            .unwrap(),
    )
    .unwrap();
    // The command's answer counts the features evaluated: none.
    assert_eq!(answer["recomputed"], 0, "{answer}");
    assert_eq!(answer["error"], Value::Null, "{answer}");
    assert_eq!(doc.marker(), 4);
    let stats = doc.stats();
    assert!(stats.evaluated.is_empty(), "{stats:?}");
    assert!(stats.restored.is_empty(), "{stats:?}");
    assert!(!doc.holds_results());
    assert_eq!(doc.memory_cache_bytes(), floor);
}

#[test]
fn a_changed_sketch_evaluates_the_features_it_reaches() {
    let (mut doc, sketch, extrude, boss_sketch, boss) = design();
    doc.set_memory_budget(Some(1));
    let depth = doc.undo_depth();
    edit_first_sketch(&mut doc);
    // The block's sketch wider: only the sketch is evaluated while the
    // marker is after it, and the results stay held.
    doc.set_parameter("d1", 70.0).unwrap();
    assert_eq!(doc.stats().evaluated, vec![sketch]);
    assert!(doc.holds_results());
    // Finish Sketch: the extrusions read the wider block and are evaluated
    // again; the boss's sketch, which reads nothing of it, comes from the
    // held results.
    doc.set_marker(4).unwrap();
    assert_eq!(doc.stats().evaluated, vec![extrude, boss]);
    assert!(!doc.stats().evaluated.contains(&boss_sketch));
    assert!(!doc.holds_results());
    // Cancel Sketch of the changed sketch takes the edit back as one step
    // (the marker's moves and the change merged, then undone): the state
    // before it is evaluated again, as without the hold.
    doc.command(
        &json!({"cmd": "merge_undo", "depth": depth, "label": "Edit Sketch1", "sketch_steps": false})
            .to_string(),
    )
    .unwrap();
    assert_eq!(doc.undo().as_deref(), Some("Edit Sketch1"));
    assert_eq!((doc.marker(), doc.undo_depth()), (4, depth));
    assert!(!doc.holds_results());
    assert!(
        doc.stats().evaluated.contains(&extrude),
        "{:?}",
        doc.stats()
    );
}

#[test]
fn a_marker_moved_forward_or_in_place_holds_nothing() {
    let (mut doc, _, _, _, _) = design();
    doc.set_marker(1).unwrap();
    doc.set_marker_holding(3).unwrap();
    assert!(!doc.holds_results());
    doc.set_marker_holding(3).unwrap();
    assert!(!doc.holds_results());
    // Past the end: refused, nothing held.
    assert!(doc.set_marker_holding(9).is_err());
    assert!(!doc.holds_results());
}

#[test]
fn recompute_all_releases_the_held_results() {
    let (mut doc, _, _, _, _) = design();
    doc.set_memory_budget(Some(1));
    edit_first_sketch(&mut doc);
    doc.try_recompute_all().unwrap();
    assert!(!doc.holds_results());
    assert_eq!(doc.marker(), 1);
}

#[test]
fn a_feature_removed_during_the_edit_does_not_keep_the_results_held() {
    // A block's own sketch goes when its edit ends (mitcad#6911), before the
    // marker rolls forward: the timeline's end is then before the marker
    // the results were held at.
    let (mut doc, _, _, _, boss) = design();
    doc.set_memory_budget(Some(1));
    edit_first_sketch(&mut doc);
    doc.delete_feature(boss, false).unwrap();
    assert!(doc.holds_results());
    doc.set_marker(3).unwrap();
    assert_eq!(doc.features().count(), 3);
    assert!(!doc.holds_results());
}
