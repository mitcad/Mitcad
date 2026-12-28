// SPDX-License-Identifier: MIT
//! Router Edge (mitcad#2604, step 6) in documents with the mock kernel:
//! what reaches the kernel for a profile along an edge (one sweep run out
//! past the outside corners at its ends, no turn of the bit), along all
//! the edges of a face (four runs that meet at the corners), and along a
//! sketch path stopped at its end (a sweep run out at the start and the bit
//! turned at the end); a custom profile following its sketch; the body
//! keeps its id; the refusals; a join of the cut the kernel refuses,
//! refused in words (mitcad#4949). The volumes are checked
//! with OCCT in `cli.router_edge` (`tools/cli/tests/router_edge.json`).

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn body(text: &str) -> BodyUid {
    text.parse().unwrap()
}

/// A board 100 x 60 x 22 from the origin (Box1, F1.b0): its top F1:top at
/// z = 22, its edges and the top's outline on its bounds, points inside
/// it by its bounds.
fn board() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let kernel = doc.kernel();
    kernel.box_faces.set(true);
    kernel.box_edges.set(true);
    kernel.box_edge_curves.set(true);
    kernel.box_face_outlines.set(true);
    kernel.copies_by_bounds.set(true);
    add(
        &mut doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 100, "width": 60,
               "height": 22, "operation": "new_body"}),
    )
    .unwrap();
    doc
}

/// A Router Edge on the board's top with `more` fields.
fn router(more: Value) -> Value {
    let mut def = json!({"type": "router_edge", "body": "F1.b0", "face": "F1:top"});
    for (key, value) in more.as_object().unwrap() {
        def[key] = value.clone();
    }
    def
}

/// The kernel's sweeps and revolves of the feature, in order.
fn tool_specs(doc: &Document<MockKernel>, feature: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| {
            s.starts_with(&format!("sweep {feature} "))
                || s.starts_with(&format!("revolve {feature} "))
        })
        .cloned()
        .collect()
}

fn history(doc: &Document<MockKernel>, uid: &str) -> String {
    doc.body_shape(body(uid)).unwrap().history.clone()
}

#[test]
fn a_roundover_along_an_edge_is_one_sweep_run_out_past_its_corners() {
    let mut doc = board();
    let uid = add(
        &mut doc,
        router(
            json!({"edges": ["E{F1:side0|F1:top}"], "profile": "roundover", "radius": 6,
                      "bearing": 12.7}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let specs = tool_specs(&doc, "F2");
    // The edge, and 1 mm on past each end, where the sides turn away at
    // right angles: one run; no inside corner, so the bit turns nowhere.
    assert_eq!(specs.len(), 1, "{specs:?}");
    assert!(
        specs[0].starts_with("sweep F2 path c501,c502,c503 extents 1 0 Perpendicular"),
        "{specs:?}"
    );
    assert!(specs[0].contains("binormal 0 0 1"), "{specs:?}");
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
}

#[test]
fn all_the_edges_of_a_face_are_runs_meeting_at_the_corners() {
    let mut doc = board();
    let uid = add(
        &mut doc,
        router(json!({"edges": ["E{F1:side0|F1:top}", "E{F1:side1|F1:top}",
                                "E{F1:side2|F1:top}", "E{F1:side3|F1:top}"],
                      "profile": "chamfer", "diameter": 30, "bearing": 10, "depth": 4})),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Four outside corners: four runs, each 1 mm on past both corners.
    let specs = tool_specs(&doc, "F2");
    assert_eq!(specs.len(), 4, "{specs:?}");
    assert!(
        specs.iter().all(|s| s.starts_with("sweep F2 ")),
        "{specs:?}"
    );
    assert!(
        specs[1].starts_with("sweep F2 path c1501,c1502,c1503 "),
        "{specs:?}"
    );
}

#[test]
fn a_stopped_groove_along_a_path_turns_the_bit_at_its_end() {
    let mut doc = board();
    // A line across the board from its front edge to 20 before its back.
    add(
        &mut doc,
        json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [50, 0], "fixed": true},
            {"id": "p2", "type": "point", "at": [50, 40], "fixed": true},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2", "fixed": true}]}),
    )
    .unwrap();
    let uid = add(
        &mut doc,
        router(
            json!({"path": {"sketch": "F2", "curves": ["c3"]}, "profile": "dovetail",
                      "diameter": 14, "length": 12, "depth": 8, "ends": "stopped_end"}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let specs = tool_specs(&doc, "F3");
    assert_eq!(specs.len(), 2, "{specs:?}");
    // The start runs out through the board, then the line.
    assert!(
        specs[0].starts_with("sweep F3 path c501,c502 "),
        "{specs:?}"
    );
    // The bit turned at the line's end, 8 below the top.
    assert!(
        specs[1].starts_with("revolve F3 axis [50.0, 40.0, 14.0] [0.0, 0.0, 1.0]"),
        "{specs:?}"
    );
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
}

#[test]
fn a_custom_profile_drawn_in_a_sketch_follows_the_sketch() {
    let mut doc = board();
    // A stepped half profile drawn top down left of the Y axis (F2), its
    // last line from the point `start`.
    let drawn = |start: &str| {
        json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [-4, 15], "fixed": true},
            {"id": "p2", "type": "point", "at": [-4, 12], "fixed": true},
            {"id": "p3", "type": "point", "at": [-6, 10], "fixed": true},
            {"id": "p4", "type": "point", "at": [-6, 5], "fixed": true},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2", "fixed": true},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3", "fixed": true},
            {"id": "p8", "type": "point", "at": [-6, 9], "fixed": true},
            {"id": "c7", "type": "line", "start": start, "end": "p4", "fixed": true}]})
    };
    let sketch = add(&mut doc, drawn("p3")).unwrap();
    let uid = add(
        &mut doc,
        router(
            json!({"edges": ["E{F1:side0|F1:top}"], "profile": "custom", "bearing": 0,
                      "profile_sketch": {"sketch": "F2", "curves": ["c5", "c6", "c7"]}}),
        ),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // One run along the edge, as for a named profile.
    let specs = tool_specs(&doc, "F3");
    assert_eq!(specs.len(), 1, "{specs:?}");
    assert!(specs[0].starts_with("sweep F3 "), "{specs:?}");
    // The sketch edited, its last line from 1 mm below the line before it:
    // the cut follows and is refused; edited back, it is made again.
    doc.edit_feature(sketch, &def(drawn("p8"))).unwrap();
    let apart = error(&doc, uid);
    assert!(
        apart.contains("must join end to end into one open line"),
        "{apart}"
    );
    doc.edit_feature(sketch, &def(drawn("p3"))).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // Its points belong to the sketch, not to the definition as well; and
    // a named profile is not drawn.
    let both = add(
        &mut doc,
        router(json!({"edges": ["E{F1:side2|F1:top}"], "profile": "custom",
                      "points": [[6, 0], [6, 10]],
                      "profile_sketch": {"sketch": "F2", "curves": ["c5"]}})),
    )
    .unwrap_err()
    .to_string();
    assert!(both.contains("not both"), "{both}");
    let named = add(
        &mut doc,
        router(
            json!({"edges": ["E{F1:side2|F1:top}"], "profile": "roundover", "radius": 6,
                      "profile_sketch": {"sketch": "F2", "curves": ["c5"]}}),
        ),
    )
    .unwrap_err()
    .to_string();
    assert!(named.contains("only a custom profile is drawn"), "{named}");
}

#[test]
fn what_cannot_be_cut_is_refused_with_the_reason() {
    let mut doc = board();
    let refused = |doc: &mut Document<MockKernel>, more: Value| -> String {
        add(doc, router(more)).unwrap_err().to_string()
    };
    let neither = refused(&mut doc, json!({"profile": "roundover", "radius": 6}));
    assert!(
        neither.contains("needs edges of the face or a path"),
        "{neither}"
    );
    let both = refused(
        &mut doc,
        json!({"edges": ["E{F1:side0|F1:top}"], "path": {"sketch": "F1", "curves": ["c1"]},
               "profile": "roundover", "radius": 6}),
    );
    assert!(both.contains("edges or a path, not both"), "{both}");
    let ends = refused(
        &mut doc,
        json!({"edges": ["E{F1:side0|F1:top}"], "profile": "roundover", "radius": 6,
               "ends": "stopped"}),
    );
    assert!(
        ends.contains("only a path's cut has stopped ends"),
        "{ends}"
    );
    let zero = refused(
        &mut doc,
        json!({"edges": ["E{F1:side0|F1:top}"], "profile": "roundover", "radius": 0}),
    );
    assert!(zero.contains("radius must be greater than zero"), "{zero}");

    // What only the bit's sizes together tell, when the feature is made.
    let failed = |doc: &mut Document<MockKernel>, more: Value| -> String {
        let mut fields = json!({"edges": ["E{F1:side0|F1:top}"]});
        for (key, value) in more.as_object().unwrap() {
            fields[key] = value.clone();
        }
        let uid = add(doc, router(fields)).unwrap();
        let message = error(doc, uid);
        doc.delete_feature(uid, false).unwrap();
        message
    };
    let no_radius = failed(&mut doc, json!({"profile": "cove"}));
    assert_eq!(
        no_radius,
        "a roundover, cove, ogee or beading bit needs its radius"
    );
    let deep = failed(
        &mut doc,
        json!({"profile": "straight", "diameter": 10, "length": 10, "depth": 12}),
    );
    assert_eq!(
        deep,
        "the cut is deeper than the router bit's cutting length"
    );
    let bearing = failed(
        &mut doc,
        json!({"profile": "straight", "diameter": 10, "depth": 5, "bearing": 12}),
    );
    assert_eq!(bearing, "the router bit's bearing is wider than its cutter");
    let no_depth = failed(&mut doc, json!({"profile": "straight", "diameter": 10}));
    assert_eq!(no_depth, "a straight or dovetail bit needs the cut's depth");
}

#[test]
fn a_join_of_the_cut_the_kernel_refuses_fails_in_words_and_cuts_nothing() {
    // mitcad#4949: the runs along the four edges are joined into one tool
    // before the cut; where the kernel refuses a join, Router Edge fails
    // saying what it could not join, and the board stays as it was.
    let mut doc = board();
    let before = history(&doc, "F1.b0");
    doc.kernel().fail.borrow_mut().insert("join");
    let uid = add(
        &mut doc,
        router(json!({"edges": ["E{F1:side0|F1:top}", "E{F1:side1|F1:top}",
                                "E{F1:side2|F1:top}", "E{F1:side3|F1:top}"],
                      "profile": "chamfer", "diameter": 30, "bearing": 10, "depth": 4})),
    )
    .unwrap();
    let message = error(&doc, uid);
    assert!(
        message.starts_with(
            "the geometry kernel could not join the cut along an edge to the rest of the \
             router bit's cut"
        ),
        "{message}"
    );
    assert_eq!(history(&doc, "F1.b0"), before);
    // The kernel joining again: the four runs, cut.
    doc.kernel().fail.borrow_mut().remove("join");
    doc.edit_feature(
        uid,
        &def(router(
            json!({"edges": ["E{F1:side0|F1:top}", "E{F1:side1|F1:top}",
                             "E{F1:side2|F1:top}", "E{F1:side3|F1:top}"],
                   "profile": "chamfer", "diameter": 30, "bearing": 10, "depth": 5}),
        )),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert!(history(&doc, "F1.b0").starts_with("cut(box(F1"));
}
