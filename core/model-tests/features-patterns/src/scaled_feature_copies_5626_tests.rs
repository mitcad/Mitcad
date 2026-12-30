// SPDX-License-Identifier: MIT
//! Size per Step copies of features that start on a face (mitcad#5626), with
//! the mock kernel: an extruded cut from the block's bottom is scaled about
//! where it meets that face, so each smaller copy still starts on it. The
//! real kernel's open holes and the warning of a copy that would be a closed
//! void: `tools/cli/scaled-hole-pattern-reported-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None)
        .unwrap_or_else(|e| panic!("{e}"))
        .uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-6
}

/// A rectangular pattern of `feature` along X: `quantity` copies
/// `spacing` apart, each `size_step` % of the one before.
fn pattern(feature: &str, quantity: u32, spacing: f64, size_step: f64, compute: &str) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [feature]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                          "distance": spacing, "size_step": size_step},
           "distance_type": "spacing", "compute": compute})
}

/// The preview's `element_points` of `value` added: the middle of each
/// copy's box, element order.
fn element_points(doc: &mut Document<MockKernel>, value: &Value) -> Vec<[f64; 3]> {
    let command = json!({"cmd": "add_feature", "def": value});
    let shown: Value = serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap();
    shown["element_points"]
        .as_array()
        .unwrap_or_else(|| panic!("no element points: {shown}"))
        .iter()
        .map(|p| std::array::from_fn(|i| p[i].as_f64().expect("a point")))
        .collect()
}

#[test]
fn scaled_copies_of_a_cut_start_on_its_face() {
    let mut b = block();
    let doc = &mut b.doc;
    doc.kernel().measures.set(true);
    // Sketch2 (F3) on the block's bottom (z = 0), a 6 × 6 square at
    // (4, 16); Extrude2 (F4) cuts it 5 mm up into the block.
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [4.0, 16.0], &num(6.0), &num(6.0))
        .unwrap()
        .region;
    let cut = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "cut", &[]), None)
        .unwrap()
        .uid;
    assert_eq!(status(doc, cut), FeatureStatus::Ok);
    let feature = cut.to_string();
    // 90 %: copy k scaled 0.9^k about its middle on the bottom face, so it
    // spans z = 0 to 5 · 0.9^k: its box's middle at 2.5 · 0.9^k (about the
    // centre of mass it stayed at 2.5, closed off from the bottom).
    for (s, compute) in [(0.9, "adjust"), (1.2, "adjust"), (0.9, "identical")] {
        let value = pattern(&feature, 3, 15.0, s * 100.0, compute);
        let points = element_points(doc, &value);
        assert_eq!(points.len(), 3, "{points:?}");
        for (k, point) in points.iter().enumerate().skip(1) {
            let factor = s.powi(k as i32);
            let expected = [7.0 + 15.0 * k as f64, 19.0, 2.5 * factor];
            assert!(
                (0..3).all(|i| near(point[i], expected[i])),
                "{compute} {s}: copy {k} at {point:?}, expected {expected:?}"
            );
        }
    }
    let uid = add(doc, pattern(&feature, 3, 15.0, 90.0, "adjust"));
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}
