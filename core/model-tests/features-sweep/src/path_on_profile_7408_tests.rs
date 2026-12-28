// SPDX-License-Identifier: MIT
//! A sweep of a ring along an arc that leaves it at its rim, the arc joined
//! there by a line in the ring's own plane (mitcad#7408), with the mock
//! kernel: which curves of the chain reach the kernel, and what a Join says
//! that touches no body because the path ends in the profile's plane. The
//! solids: `cli.sweep_ring_along_rim_arc_7408`.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// Sketch1 (F1) on XY: a ring of radii 6 and 10 about (0, 10), region
/// `r{c2}`. Sketch2 (F2) across it, x along Y and y up: the arc c4 about
/// the ring's rim point (0, 0) from the opposite one (20, 0) up by 30
/// degrees, and from that point the line c6 to (`leg`, 0) in the ring's
/// plane. Extrude1 (F3): the ring downwards.
fn ring_with_arc(leg: f64) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for def in [
        json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [0, 10]},
            {"id": "c2", "type": "circle", "center": "p1", "radius": 10},
            {"id": "c3", "type": "circle", "center": "p1", "radius": 6}]}),
        json!({"type": "sketch", "plane": "yz",
            "frame": {"origin": [0, 0, 0], "x_axis": [0, 1, 0], "y_axis": [-1, 0, 0]},
            "entities": [
            {"id": "p1", "type": "point", "at": [0, 0]},
            {"id": "p2", "type": "point", "at": [20, 0]},
            {"id": "p3", "type": "point", "at": [17.320508075688775, 10]},
            {"id": "c4", "type": "arc", "center": "p1", "start": "p2", "end": "p3"},
            {"id": "p5", "type": "point", "at": [leg, 0]},
            {"id": "c6", "type": "line", "start": "p2", "end": "p5"}]}),
        json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": "r{c2}"}],
            "extent": {"type": "distance", "distance": 30}, "flip": true,
            "operation": "new_body"}),
    ] {
        let uid = add(&mut doc, &def);
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{def}");
    }
    doc
}

fn add(doc: &mut Document<MockKernel>, def: &Value) -> FeatureUid {
    let command = json!({"cmd": "add_feature", "def": def});
    let answer: Value = serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap();
    answer["uid"].as_str().unwrap().parse().unwrap()
}

fn sweep(curves: &[&str], chain: bool, operation: &str) -> Value {
    json!({"type": "sweep", "profiles": [{"sketch": "F1", "region": "r{c2}"}],
           "path": {"sketch": "F2", "curves": curves, "chain": chain},
           "operation": operation})
}

#[test]
fn chain_selection_leaves_out_a_line_across_the_profile_and_keeps_a_leg_past_it() {
    for (leg, path, place) in [
        // Across the ring's wall into its hole, and right across to its rim.
        (14.0, "c4", "start"),
        (0.0, "c4", "start"),
        // On past the ring: a leg of the path, the ring at its corner.
        (45.0, "c4,c6", "end"),
    ] {
        let mut doc = ring_with_arc(leg);
        let def = sweep(&["c4"], true, "new_body");
        let command = json!({"cmd": "add_feature", "def": def});
        let report: Value =
            serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
        assert_eq!(
            report["sweep_path"],
            json!({"closed": false, "profile_at": place}),
            "a line to {leg}: {report}"
        );
        add(&mut doc, &def);
        let specs = doc.kernel().specs.borrow();
        let spec = specs.last().unwrap();
        assert!(
            spec.starts_with(&format!("sweep F4 path {path} extents")),
            "a line to {leg}: {spec}"
        );
    }
}

#[test]
fn a_join_that_touches_nothing_says_that_the_path_ends_in_the_profiles_plane() {
    let mut doc = ring_with_arc(14.0);
    *doc.kernel().touch.borrow_mut() = Some(vec![false]);
    let mut failure = |curves: &[&str]| {
        let uid = add(&mut doc, &sweep(curves, false, "join"));
        match doc.status(uid) {
            Some(FeatureStatus::Failed(error)) => error.clone(),
            other => panic!("expected a failure, got {other:?}"),
        }
    };
    // The line picked with the arc.
    let error = failure(&["c4", "c6"]);
    assert!(
        error
            .message
            .contains("does not touch any participant body")
            && error.message.contains("the profile's own plane"),
        "{error:?}"
    );
    assert_eq!(error.places.len(), 1, "{error:?}");
    // The arc alone: the path is not the cause.
    let error = failure(&["c4"]);
    assert!(
        error
            .message
            .contains("does not touch any participant body")
            && !error.message.contains("own plane"),
        "{error:?}"
    );
}
