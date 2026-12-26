// SPDX-License-Identifier: MIT
//! Patterns that step a parameter (mitcad#5440) with a chamfer among the
//! patterned features (mitcad#6473), with the mock kernel measuring bodies,
//! as the build-once of identical copies needs (mitcad#2694). Copies with
//! values of their own are no identical copies: one whose feature cannot be
//! built with its values is left out as its warning says, and a feature
//! that keeps its own sizes is never called suppressed.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::test_support::{def, num, top_edge};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{Document, FeatureStatus, ValueInput};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

fn assert_ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
}

/// A design with the parameters Width = 20 and Gap = 5 and Sketch1 (F1), a
/// Width × 10 rectangle from the origin; the kernel measures bodies.
fn profile() -> (Document<MockKernel>, FeatureUid, RegionKey) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.add_parameter("Width", 20.0, "").unwrap();
    doc.add_parameter("Gap", 5.0, "").unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Width".to_owned()),
            &num(10.0),
        )
        .unwrap()
        .region;
    (doc, sketch, region)
}

/// A 1 mm chamfer of the first edge of the far end of the body `solid`
/// made of Sketch1's rectangle.
fn chamfer(doc: &mut Document<MockKernel>, solid: FeatureUid, region: &RegionKey) -> FeatureUid {
    let chamfer = add(
        doc,
        json!({"type": "chamfer", "body": BodyUid::new(solid, 0),
               "edges": [top_edge(solid, 1, region, 0)],
               "size": {"type": "equal_distance", "distance": 1}}),
    );
    assert_ok(doc, chamfer);
    chamfer
}

/// `features` patterned along X, 50 mm apart, `parameter` stepped by
/// `step` at each copy.
fn stepped(features: &[FeatureUid], quantity: u32, parameter: &str, step: f64) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": features},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                          "distance": 50.0,
                          "param_steps": [{"parameter": parameter, "step": step}]},
           "distance_type": "spacing"})
}

fn bodies(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies().iter().map(|b| b.uid.to_string()).collect()
}

#[test]
fn a_chamfered_copy_that_cannot_be_built_is_left_out_as_its_warning_says() {
    let (mut doc, sketch, region) = profile();
    // 5 mm high; the copy's Gap of 10 mm leaves no height.
    let block = add(
        &mut doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "distance", "distance": "10 mm - Gap"},
               "operation": "new_body"}),
    );
    assert_ok(&doc, block);
    let chamfer = chamfer(&mut doc, block, &region);
    let pattern = add(&mut doc, stepped(&[block, chamfer], 2, "Gap", 5.0));

    // No copy, and the reason: the pattern itself did not fail.
    assert_ok(&doc, pattern);
    assert_eq!(bodies(&doc), [BodyUid::new(block, 0).to_string()]);
    let warnings = doc.warnings(pattern).join("; ");
    assert!(warnings.contains("copy 1 is left out"), "{warnings}");
}

#[test]
fn a_swept_and_chamfered_copy_keeps_its_sizes_and_is_not_called_suppressed() {
    let (mut doc, sketch, region) = profile();
    let path = doc.add_sketch(SketchPlane::Xz).unwrap().uid;
    let line = doc
        .command(
            &json!({"cmd": "sketch.add_line", "sketch": path, "start": [0, 0], "end": [0, 30]})
                .to_string(),
        )
        .unwrap();
    let line: Value = serde_json::from_str(&line).unwrap();
    doc.kernel().swept_bounds.set(Some(BoundingBox {
        min: [0.0; 3],
        max: [20.0, 10.0, 30.0],
    }));
    let sweep = add(
        &mut doc,
        json!({"type": "sweep", "profiles": [{"sketch": sketch, "region": region}],
               "path": {"sketch": path, "curves": [line["made"][0]]},
               "operation": "new_body"}),
    );
    assert_ok(&doc, sweep);
    let chamfer = chamfer(&mut doc, sweep, &region);
    let pattern = add(&mut doc, stepped(&[sweep, chamfer], 3, "Width", 2.0));

    // Both copies are there, in their places and as large as the original.
    assert_ok(&doc, pattern);
    assert_eq!(doc.bodies().len(), 3, "{:?}", bodies(&doc));
    for (k, start) in [(0, 50.0), (1, 100.0)] {
        let copy = doc
            .body_shape(BodyUid::new(pattern, k))
            .expect("the copy")
            .bounds
            .expect("bounds");
        assert!((copy.min[0] - start).abs() < 1e-9, "{copy:?}");
        assert!((copy.max[0] - start - 20.0).abs() < 1e-9, "{copy:?}");
    }
    // They say that the sweep keeps its sizes, not that it is suppressed.
    let warnings = doc.warnings(pattern).join("; ");
    assert!(
        warnings.contains("cannot be built again with stepped values"),
        "{warnings}"
    );
    assert!(!warnings.contains("suppressed"), "{warnings}");
}
