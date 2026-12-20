// SPDX-License-Identifier: MIT
//! Size per Step copies of features that start on a face (mitcad#5626),
//! with the mock kernel: a Rectangular Pattern of a hole into the block's
//! top builds each copy again with its start on the top face, its own depth
//! and only its diameter scaled (90 % and 120 %; 100 % moves the copies as
//! before), whatever the Compute Option; an extruded cut from the block's
//! bottom is scaled about where it meets that face, so each smaller copy
//! still starts on it. The real kernel's open holes and the warning of a
//! copy that would be a closed void: `tools/cli/scaled-hole-pattern-reported-test.py`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{Block, block, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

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

/// Hole1 (F3): 6 mm across, 10 deep, into the block's top at (8, 20).
fn block_with_hole() -> Block {
    let mut b = block();
    let hole = add(
        &mut b.doc,
        json!({"type": "hole",
               "placement": {"type": "face", "body": "F2.b0", "face": TOP,
                             "points": [[8, 20, 20]]},
               "diameter": 6, "extent": {"type": "distance", "depth": 10}}),
    );
    assert_eq!(status(&b.doc, hole), FeatureStatus::Ok);
    b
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

/// The holes the mock kernel built from `from` on: each one's start and
/// diameter, and its spec.
fn holes_since(doc: &Document<MockKernel>, from: usize) -> Vec<([f64; 3], f64, String)> {
    let specs = doc.kernel().specs.borrow();
    specs[from..]
        .iter()
        .filter(|spec| spec.starts_with("hole "))
        .map(|spec| {
            // `hole F3 at [([x, y, z], [dx, dy, dz])] diameter d ...`
            let at = spec.split("at [([").nth(1).expect("a position");
            let numbers: Vec<f64> = at
                .split(']')
                .next()
                .unwrap()
                .split(',')
                .map(|n| n.trim().parse().expect("a coordinate"))
                .collect();
            let diameter: f64 = spec
                .split("diameter ")
                .nth(1)
                .and_then(|rest| rest.split(' ').next())
                .and_then(|d| d.parse().ok())
                .expect("a diameter");
            ([numbers[0], numbers[1], numbers[2]], diameter, spec.clone())
        })
        .collect()
}

/// Checks that the holes built from `from` on are the copies 1.. of Hole1
/// at x = 8 + 14 k, each starting on the top face (z = 20), 10 deep, `s`^k
/// of its 6 mm across.
fn assert_scaled_holes(doc: &Document<MockKernel>, from: usize, s: f64, copies: i32) {
    let built = holes_since(doc, from);
    for k in 1..=copies {
        let x = 8.0 + 14.0 * f64::from(k);
        let diameter = 6.0 * s.powi(k);
        let found = built
            .iter()
            .find(|(at, _, _)| near(at[0], x))
            .unwrap_or_else(|| panic!("no hole built at x = {x}: {built:?}"));
        let (at, d, spec) = found;
        assert!(
            near(at[1], 20.0) && near(at[2], 20.0),
            "copy {k} does not start on the top face: {spec}"
        );
        assert!(
            near(*d, diameter),
            "copy {k} is {d} across, not {diameter}: {spec}"
        );
        assert!(spec.contains("depth 10"), "copy {k} is not 10 deep: {spec}");
    }
}

#[test]
fn scaled_copies_of_a_hole_keep_their_start_and_depth() {
    let mut b = block_with_hole();
    let doc = &mut b.doc;
    // 90 %: 6, 5.4, 4.86, 4.374 mm across, each from the top face.
    let from = doc.kernel().specs.borrow().len();
    let uid = add(doc, pattern("F3", 4, 14.0, 90.0, "adjust"));
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    assert_scaled_holes(doc, from, 0.9, 3);

    // 120 %: 7.2, 8.64, 10.368 mm across.
    let from = doc.kernel().specs.borrow().len();
    doc.edit_feature(uid, &def(pattern("F3", 4, 14.0, 120.0, "adjust")))
        .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert_scaled_holes(doc, from, 1.2, 3);

    // Identical copies too: a scaled hole is built in its place.
    let from = doc.kernel().specs.borrow().len();
    doc.edit_feature(uid, &def(pattern("F3", 4, 14.0, 90.0, "identical")))
        .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert_scaled_holes(doc, from, 0.9, 3);

    // 100 %: the copies as before, the hole moved, none built again.
    let from = doc.kernel().specs.borrow().len();
    doc.edit_feature(uid, &def(pattern("F3", 4, 14.0, 100.0, "adjust")))
        .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    let built = holes_since(doc, from);
    assert!(
        built.iter().all(|(_, d, _)| near(*d, 6.0)),
        "100 % built smaller or larger holes: {built:?}"
    );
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
