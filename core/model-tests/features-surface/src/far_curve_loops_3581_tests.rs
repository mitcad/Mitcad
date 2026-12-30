// SPDX-License-Identifier: MIT
//! Boundary Surface loops of 10 mm curves at the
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

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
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

fn specs(doc: &Document<MockKernel>, prefix: &str) -> Vec<String> {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(prefix))
        .cloned()
        .collect()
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
