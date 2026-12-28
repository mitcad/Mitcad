// SPDX-License-Identifier: MIT
//! A Sweep with one Guide Rail that starts at the airfoil's other end than
//! the path and ends with it at a wing's tip (mitcad#7388, GitHub #2018),
//! with the mock kernel and the picks as reported: the closed region between
//! the airfoil's two fit-point splines, the line of the second sketch as the
//! path and its fit-point spline as the rail, Chain Selection off, Square to
//! Path, Scale. The kernel gets the line alone as the path and the spline
//! alone as the rail, the whole path or 0.9999 of it, also after the design
//! is saved and opened; the choices stay as picked. The geometry is checked
//! in `geometry.sweep_shared_tip`, the reporter's design in
//! `cli.sweep_shared_tip_reported`.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn point(id: &str, at: [f64; 2]) -> Value {
    json!({"id": id, "type": "point", "at": at, "fixed": true})
}

fn added(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// Sketch1 (F1, YZ, its x along -Z): an airfoil of the splines c5 and c8
/// from the origin to Y 100. Sketch2 (F2, XY): the line c3 from the
/// airfoil's end to the tip at (80, 92) and the spline c8 from the origin
/// to the same tip.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    added(
        &mut doc,
        json!({"type": "sketch", "plane": "yz", "entities": [
            point("p1", [0.0, 0.0]),
            point("p2", [-6.0, 20.0]),
            point("p3", [-7.0, 60.0]),
            point("p4", [0.0, 100.0]),
            {"id": "c5", "type": "fitted_spline", "points": ["p1", "p2", "p3", "p4"]},
            point("p6", [4.0, 20.0]),
            point("p7", [5.0, 60.0]),
            {"id": "c8", "type": "fitted_spline", "points": ["p1", "p6", "p7", "p4"]},
        ]}),
    );
    added(
        &mut doc,
        json!({"type": "sketch", "plane": "xy", "entities": [
            point("p1", [0.0, 100.0]),
            point("p2", [80.0, 92.0]),
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"},
            point("p4", [0.0, 0.0]),
            point("p5", [30.0, 30.0]),
            point("p6", [60.0, 70.0]),
            {"id": "c8", "type": "fitted_spline", "points": ["p4", "p5", "p6", "p2"]},
        ]}),
    );
    doc
}

fn wing(region: &str, extent: Value) -> Value {
    json!({"type": "sweep", "profiles": [{"sketch": "F1", "region": region}],
        "path": {"sketch": "F2", "curves": ["c3"], "chain": false},
        "guide_rail": {"sketch": "F2", "curves": ["c8"], "chain": false},
        "rail_point": "plane", "profile_scaling": "scale", "extent": extent,
        "operation": "new_body"})
}

fn last_sweep(doc: &Document<MockKernel>) -> String {
    let specs = doc.kernel().specs.borrow();
    let last = specs.iter().rev().find(|s| s.starts_with("sweep "));
    last.cloned().unwrap_or_default()
}

fn spec(extent: &str) -> String {
    format!(
        "sweep F3 path c3 extents {extent} 1 Perpendicular twist 0 taper 0 rail c8 Scale rail point plane"
    )
}

#[test]
fn the_reported_picks_reach_the_kernel_whole_and_in_part() {
    let mut doc = design();
    let profiles: Value = serde_json::from_str(
        &doc.query(&json!({"query": "profiles", "sketch": "F1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    let region = profiles[0]["region"].as_str().unwrap().to_owned();
    let uid = added(&mut doc, wing(&region, json!({"type": "full"})));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(last_sweep(&doc), spec("1"));
    // The path is the line from the airfoil's end to the tip.
    let (_, path) = doc.kernel().swept_paths.borrow().last().cloned().unwrap();
    match path.first().map(|piece| &piece.curve) {
        Some(Curve3::Line { start, end }) if path.len() == 1 => {
            assert_eq!((*start, *end), ([0.0, 100.0, 0.0], [80.0, 92.0, 0.0]));
        }
        other => panic!("not the line alone: {other:?}"),
    }

    let part = json!({"type": "partial", "fraction": 0.9999});
    doc.edit_feature(uid, &def(wing(&region, part))).unwrap();
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(last_sweep(&doc), spec("0.9999"));

    let text = doc.to_json();
    let mut opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), text);
    opened
        .command(&json!({"cmd": "recompute"}).to_string())
        .unwrap();
    assert_eq!(opened.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(last_sweep(&opened), spec("0.9999"));
}
