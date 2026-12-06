// SPDX-License-Identifier: MIT
//! Profiles of curves and Boundary Surface loops of 10 mm curves at the
//! origin and 200 km from it (mitcad#3581, a follow-up of mitcad#3563),
//! with the mock kernel.
//!
//! The curves of a profile or a loop (`core/model/src/features/curve_loop.rs`)
//! joined their ends, and found the joins inside longer curves, within 1e-6
//! of the largest coordinate: 200 mm 200 km from the origin, where every end
//! of a 10 mm square became one point ("more than two of them meet at one
//! point") and an end lying inside another curve was taken for its end. They
//! now join within `curves::join_tolerance`, as a path feature's pieces do.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// 200 km from the origin (mm), along -X.
const FAR: f64 = 200_000_000.0;

/// Where the curves start along X.
const PLACES: [f64; 2] = [0.0, -FAR];

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|error| panic!("{value}: {error}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// A sketch on the XY plane with these entities; its uid.
fn sketch(doc: &mut Document<MockKernel>, entities: Value) -> String {
    let added = command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy", "entities": entities}}),
    );
    added["uid"].as_str().unwrap().to_owned()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// The feature built; at `x0` in the message.
fn ok(doc: &Document<MockKernel>, uid: FeatureUid, x0: f64) {
    let status = doc.status(uid).cloned().expect("recomputed");
    assert!(status.is_ok(), "at {x0}: {uid}: {status:?}");
}

/// The person's message of a failed feature.
fn failure(doc: &Document<MockKernel>, uid: FeatureUid, x0: f64) -> String {
    match doc.status(uid).cloned().expect("recomputed") {
        FeatureStatus::Failed(message) => message.message.clone(),
        other => panic!("at {x0}: {uid} did not fail: {other:?}"),
    }
}

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> ([f64; 3], [f64; 3]) {
    let shape = doc.body_shape(body.parse().unwrap()).expect("the body");
    let b = shape.bounds.as_ref().expect("bounds");
    (b.min, b.max)
}

/// A 10 mm square of four lines from (x0, 0): in one sketch, or its bottom
/// and right side in one sketch and its top and left side in another, the
/// top running 5 mm on past the right side (its tail is left out).
fn square_lines(doc: &mut Document<MockKernel>, x0: f64) -> (String, String, String) {
    let whole = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [x0, 0.0]},
            {"id": "p2", "type": "point", "at": [x0 + 10.0, 0.0]},
            {"id": "p3", "type": "point", "at": [x0 + 10.0, 10.0]},
            {"id": "p4", "type": "point", "at": [x0, 10.0]},
            {"id": "c5", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
            {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
            {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]),
    );
    let lower = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [x0, 0.0]},
            {"id": "p2", "type": "point", "at": [x0 + 10.0, 0.0]},
            {"id": "p3", "type": "point", "at": [x0 + 10.0, 10.0]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    let upper = sketch(
        doc,
        json!([
            {"id": "p1", "type": "point", "at": [x0 + 15.0, 10.0]},
            {"id": "p2", "type": "point", "at": [x0, 10.0]},
            {"id": "p3", "type": "point", "at": [x0, 0.0]},
            {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
            {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
    );
    (whole, lower, upper)
}

/// A solid extrusion of the square assembled from two sketches is the one
/// of the square drawn in one sketch, at the origin and 200 km from it;
/// the two lines of one sketch alone do not close, and say so.
#[test]
fn a_profile_of_two_sketches_far_from_the_origin_extrudes_as_one_sketch_does() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        let (whole, lower, upper) = square_lines(&mut doc, x0);
        let region = query(&doc, json!({"query": "profiles", "sketch": whole}))[0]["region"]
            .as_str()
            .unwrap_or_else(|| panic!("at {x0}: the square's region"))
            .to_owned();
        let one = add(
            &mut doc,
            json!({"type": "extrude", "profiles": [{"sketch": whole, "region": region}],
                   "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
        );
        ok(&doc, one, x0);
        let two = add(
            &mut doc,
            json!({"type": "extrude",
                   "profile_curves": [{"sketch": lower, "curves": ["c4", "c5"]},
                                      {"sketch": upper, "curves": ["c4", "c5"]}],
                   "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
        );
        ok(&doc, two, x0);
        let (a, b) = (format!("{one}.b0"), format!("{two}.b0"));
        // The cut is computed: within a micrometre of the one sketch's.
        let (min, max) = bounds(&doc, &b);
        let (one_min, one_max) = bounds(&doc, &a);
        for k in 0..3 {
            assert!((min[k] - one_min[k]).abs() <= 1e-6, "at {x0}: {min:?}");
            assert!((max[k] - one_max[k]).abs() <= 1e-6, "at {x0}: {max:?}");
        }
        assert!((min[0] - x0).abs() <= 1e-3, "at {x0}: {min:?}");
        assert!((max[0] - x0 - 10.0).abs() <= 1e-3, "at {x0}: {max:?}");
        let shape = doc.body_shape(b.parse().unwrap()).unwrap();
        assert_eq!(shape.faces.len(), 6, "at {x0}: {:?}", shape.faces);
        let open = add(
            &mut doc,
            json!({"type": "extrude",
                   "profile_curves": [{"sketch": lower, "curves": ["c4", "c5"]}],
                   "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}),
        );
        let message = failure(&doc, open, x0);
        assert!(message.contains("do not close"), "at {x0}: {message}");
    }
}

/// A Boundary Surface's loop of a 30 mm line of one sketch and two lines of
/// another, the second ending inside the first line 20 mm along it: filled
/// to the join, at the origin and 200 km from it.
#[test]
fn a_boundary_loop_far_from_the_origin_fills_to_the_join() {
    for x0 in PLACES {
        let mut doc = Document::new(MockKernel::default());
        let long = sketch(
            &mut doc,
            json!([
                {"id": "p1", "type": "point", "at": [x0, 0.0]},
                {"id": "p2", "type": "point", "at": [x0 + 30.0, 0.0]},
                {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]),
        );
        let roof = sketch(
            &mut doc,
            json!([
                {"id": "p1", "type": "point", "at": [x0, 0.0]},
                {"id": "p2", "type": "point", "at": [x0, 10.0]},
                {"id": "p3", "type": "point", "at": [x0 + 20.0, 0.0]},
                {"id": "c4", "type": "line", "start": "p1", "end": "p2"},
                {"id": "c5", "type": "line", "start": "p2", "end": "p3"}]),
        );
        let uid = add(
            &mut doc,
            json!({"type": "boundary_surface", "boundary": [
                {"sketch": long, "curves": ["c3"]},
                {"sketch": roof, "curves": ["c4", "c5"]}]}),
        );
        ok(&doc, uid, x0);
        let made = specs(&doc, "boundary_surface");
        assert_eq!(made.len(), 1, "at {x0}: {made:?}");
        assert!(
            made[0].contains("curves c3 g0") && made[0].contains("c4>c5"),
            "at {x0}: {made:?}"
        );
    }
}
