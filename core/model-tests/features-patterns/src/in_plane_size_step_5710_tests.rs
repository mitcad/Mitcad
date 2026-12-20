// SPDX-License-Identifier: MIT
//! Size per Step across the pattern only (`size_step_mode` `in_plane`,
//! mitcad#5710) with the mock kernel: a Rectangular Pattern scales its
//! copies only in the plane of its first two directions, each copy keeping
//! its extent along the plane's normal (a body its height, a fixed-depth
//! cut its depth); two percentages multiply, growth and 100 % work, a
//! tilted plane of directions not at right angles too; holes are built
//! again with only their diameters scaled, through a pattern of the
//! pattern too; the option needs two directions that are not parallel,
//! and saves, opens, previews and undoes. Without it the copies scale in
//! every direction as before. The real kernel's through openings of the
//! reported plate: `tools/cli/in-plane-size-step-reported-test.py`.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::test_support::{block, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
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

fn bounds(doc: &Document<MockKernel>, body: &str) -> BoundingBox {
    let uid: BodyUid = body.parse().unwrap();
    doc.body_shape(uid)
        .unwrap_or_else(|| panic!("no body {body}"))
        .bounds
        .expect("bounds")
}

fn has_body(doc: &Document<MockKernel>, body: &str) -> bool {
    doc.bodies().iter().any(|b| b.uid.to_string() == body)
}

fn axis(name: &str) -> Value {
    json!({"type": "origin", "axis": name})
}

/// Body1 (F2.b0): a 20 × 10 × 5 box from the origin.
fn small_block() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(20.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    doc
}

/// A grid of Body1: 3 along `first` 100 apart at `size1` %, 2 along
/// `second` 100 apart at `size2` %; `in_plane`: across the pattern only.
fn grid(first: Value, second: Value, size1: f64, size2: f64, in_plane: bool) -> Value {
    let mut value = json!({"type": "rectangular_pattern",
           "objects": {"type": "bodies", "bodies": ["F2.b0"]},
           "direction1": {"axis": first, "quantity": 3, "distance": 100.0,
                          "size_step": size1},
           "direction2": {"axis": second, "quantity": 2, "distance": 100.0,
                          "size_step": size2},
           "distance_type": "spacing"});
    if in_plane {
        value["size_step_mode"] = json!("in_plane");
    }
    value
}

/// The box of the 20 × 10 × 5 block scaled by `s` within the plane at
/// right angles to the unit `normal` about its centre, then moved by
/// `offset`: each extent is the sum over the block's sides of the map's
/// entries times their lengths.
fn expected_box(s: f64, normal: [f64; 3], offset: [f64; 3]) -> BoundingBox {
    let sides = [20.0, 10.0, 5.0];
    let centre = [10.0, 5.0, 2.5];
    let extent: [f64; 3] = std::array::from_fn(|r| {
        (0..3)
            .map(|c| {
                let same = if r == c { 1.0 } else { 0.0 };
                (s * same + (1.0 - s) * normal[r] * normal[c]).abs() * sides[c]
            })
            .sum()
    });
    BoundingBox {
        min: std::array::from_fn(|i| centre[i] + offset[i] - extent[i] / 2.0),
        max: std::array::from_fn(|i| centre[i] + offset[i] + extent[i] / 2.0),
    }
}

fn assert_box(got: &BoundingBox, want: &BoundingBox, what: &str) {
    assert!(
        (0..3).all(|i| near(got.min[i], want.min[i]) && near(got.max[i], want.max[i])),
        "{what}: {got:?}, expected {want:?}"
    );
}

/// The grid's copies F3.b0.. in element order (cells (1, 0), (2, 0),
/// (0, 1), (1, 1), (2, 1)), each `size1`^i `size2`^j of the block across
/// the plane, at its place, its extent along `normal` kept.
fn assert_grid(
    doc: &Document<MockKernel>,
    d1: [f64; 3],
    d2: [f64; 3],
    size: (f64, f64),
    normal: [f64; 3],
) {
    let cells = [(1, 0), (2, 0), (0, 1), (1, 1), (2, 1)];
    for (n, (i, j)) in cells.into_iter().enumerate() {
        let s = size.0.powi(i) * size.1.powi(j);
        let offset: [f64; 3] =
            std::array::from_fn(|a| 100.0 * (f64::from(i) * d1[a] + f64::from(j) * d2[a]));
        let body = format!("F3.b{n}");
        assert_box(
            &bounds(doc, &body),
            &expected_box(s, normal, offset),
            &format!("copy ({i}, {j})"),
        );
    }
}

#[test]
fn bodies_scale_across_the_pattern_only_keeping_their_height() {
    let mut doc = small_block();
    // 90 % along X, growth 120 % along Y: the factors multiply, the
    // copies keep the 5 mm height (z from 0 to 5).
    let pattern = add(&mut doc, grid(axis("x"), axis("y"), 90.0, 120.0, true));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    let (x, y, z) = ([1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]);
    assert_grid(&doc, x, y, (0.9, 1.2), z);
    let b = bounds(&doc, "F3.b4");
    assert!(near(b.min[2], 0.0) && near(b.max[2], 5.0), "{b:?}");

    // Without the option, as before: copy (2, 1) is 0.9² · 1.2 of the
    // block in every direction, its height too.
    doc.edit_feature(
        pattern,
        &def(grid(axis("x"), axis("y"), 90.0, 120.0, false)),
    )
    .unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let b = bounds(&doc, "F3.b4");
    assert!(near(b.max[2] - b.min[2], 5.0 * 0.81 * 1.2), "{b:?}");

    // 100 %: every copy the block's size, with the option too.
    doc.edit_feature(
        pattern,
        &def(grid(axis("x"), axis("y"), 100.0, 100.0, true)),
    )
    .unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_grid(&doc, x, y, (1.0, 1.0), z);
}

#[test]
fn a_tilted_plane_of_directions_not_at_right_angles() {
    let mut doc = small_block();
    // Direction 2 leans 53° off X and out of the XY plane: the plane's
    // normal is (0, -0.8, 0.6), and only lengths across it scale.
    let d1 = [1.0, 0.0, 0.0];
    let d2 = [0.6, 0.48, 0.64];
    let fixed = |d: [f64; 3]| json!({"origin": [0.0, 0.0, 0.0], "direction": d});
    let pattern = add(&mut doc, grid(fixed(d1), fixed(d2), 90.0, 80.0, true));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert_grid(&doc, d1, d2, (0.9, 0.8), [0.0, -0.8, 0.6]);
}

#[test]
fn the_option_needs_two_directions_that_are_not_parallel() {
    let mut doc = small_block();
    // No second direction: refused when added, in words.
    let mut one = grid(axis("x"), axis("y"), 90.0, 100.0, true);
    one.as_object_mut().unwrap().remove("direction2");
    let error = doc.add_feature(&def(one), None).unwrap_err().to_string();
    assert!(error.contains("needs a second direction"), "{error}");

    // Parallel directions: the pattern fails and says why.
    let back = json!({"origin": [0.0, 0.0, 0.0], "direction": [-1.0, 0.0, 0.0]});
    let pattern = add(&mut doc, grid(axis("x"), back, 90.0, 100.0, true));
    assert!(
        matches!(status(&doc, pattern), FeatureStatus::Failed(e)
            if e.message.contains("two directions that are not parallel")),
        "{:?}",
        status(&doc, pattern)
    );
}

#[test]
fn a_suppressed_copy_is_left_out_and_the_others_keep_their_sizes() {
    let mut doc = small_block();
    let mut value = grid(axis("x"), axis("y"), 90.0, 120.0, true);
    value["suppressed_elements"] = json!([2]);
    let pattern = add(&mut doc, value);
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    // Elements 1, 3, 4, 5 remain: (1, 0), (0, 1), (1, 1), (2, 1); a copy
    // keeps its element's body number, so element 2's F3.b1 is left out.
    for (body, (i, j)) in
        ["F3.b0", "F3.b2", "F3.b3", "F3.b4"]
            .iter()
            .zip([(1, 0), (0, 1), (1, 1), (2, 1)])
    {
        let s = 0.9_f64.powi(i) * 1.2_f64.powi(j);
        let offset = [100.0 * f64::from(i), 100.0 * f64::from(j), 0.0];
        assert_box(
            &bounds(&doc, body),
            &expected_box(s, [0.0, 0.0, 1.0], offset),
            body,
        );
    }
    assert!(!has_body(&doc, "F3.b1"));
}

/// Hole1 (F3): 6 mm across, 10 deep, into the 60 × 40 × 20 block's top
/// at (8, 20).
fn block_with_hole() -> Document<MockKernel> {
    let mut b = block();
    let hole = add(
        &mut b.doc,
        json!({"type": "hole",
               "placement": {"type": "face", "body": "F2.b0", "face": TOP,
                             "points": [[8, 20, 20]]},
               "diameter": 6, "extent": {"type": "distance", "depth": 10}}),
    );
    assert_eq!(status(&b.doc, hole), FeatureStatus::Ok);
    b.doc
}

/// A grid of `feature`: 3 along X 14 apart, 2 along Y 10 apart, both at
/// 90 %, across the pattern only.
fn feature_grid(feature: &str, compute: &str) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [feature]},
           "direction1": {"axis": axis("x"), "quantity": 3, "distance": 14.0,
                          "size_step": 90.0},
           "direction2": {"axis": axis("y"), "quantity": 2, "distance": 10.0,
                          "size_step": 90.0},
           "distance_type": "spacing", "compute": compute,
           "size_step_mode": "in_plane"})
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

/// The grid's copies of Hole1 built from `from` on, `shift` along Y
/// besides: copy (i, j) at (8 + 14 i, 20 + 10 j), starting on the top face,
/// 10 deep, 6 · 0.9^(i + j) across.
fn assert_holes(doc: &Document<MockKernel>, from: usize, shift: f64) {
    let built = holes_since(doc, from);
    for (i, j) in [(1, 0), (2, 0), (0, 1), (1, 1), (2, 1)] {
        let (x, y) = (
            8.0 + 14.0 * f64::from(i),
            20.0 + 10.0 * f64::from(j) + shift,
        );
        let diameter = 6.0 * 0.9_f64.powi(i + j);
        let (at, d, spec) = built
            .iter()
            .find(|(at, _, _)| near(at[0], x) && near(at[1], y))
            .unwrap_or_else(|| panic!("no hole built at ({x}, {y}): {built:?}"));
        assert!(
            near(at[2], 20.0),
            "copy ({i}, {j}) is not on the top: {spec}"
        );
        assert!(near(*d, diameter), "copy ({i}, {j}) is {d} across: {spec}");
        assert!(
            spec.contains("depth 10"),
            "copy ({i}, {j}) is not 10 deep: {spec}"
        );
    }
}

#[test]
fn holes_are_built_again_with_their_diameters_scaled_whatever_the_compute_option() {
    let mut doc = block_with_hole();
    let from = doc.kernel().specs.borrow().len();
    let pattern = add(&mut doc, feature_grid("F3", "adjust"));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    assert_holes(&doc, from, 0.0);
    for compute in ["identical", "optimized"] {
        let from = doc.kernel().specs.borrow().len();
        doc.edit_feature(pattern, &def(feature_grid("F3", compute)))
            .unwrap();
        assert_eq!(status(&doc, pattern), FeatureStatus::Ok, "{compute}");
        assert_holes(&doc, from, 0.0);
    }
}

#[test]
fn a_pattern_of_the_pattern_scales_its_copies_across_the_same_plane() {
    let mut doc = block_with_hole();
    let inner = add(&mut doc, feature_grid("F3", "adjust"));
    assert_eq!(status(&doc, inner), FeatureStatus::Ok);
    // A pattern of the grid 5 mm along Y: the copies of its copies are
    // built again as the grid built them, 5 mm on.
    let from = doc.kernel().specs.borrow().len();
    let outer = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": [inner.to_string()]},
               "direction1": {"axis": axis("y"), "quantity": 2, "distance": 5.0},
               "distance_type": "spacing"}),
    );
    assert_eq!(status(&doc, outer), FeatureStatus::Ok);
    assert_holes(&doc, from, 5.0);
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
fn a_blind_cut_keeps_its_depth_and_its_start_on_the_face() {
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
    let feature = cut.to_string();
    // Every copy spans z = 0 to 5: its box's middle at 2.5 (scaled in
    // every direction it would be at 2.5 · s).
    for compute in ["adjust", "identical", "optimized"] {
        let value = feature_grid(&feature, compute);
        let points = element_points(doc, &value);
        assert_eq!(points.len(), 6, "{points:?}");
        for (e, point) in points.iter().enumerate() {
            let (i, j) = (e % 3, e / 3);
            let expected = [7.0 + 14.0 * i as f64, 19.0 + 10.0 * j as f64, 2.5];
            assert!(
                (0..3).all(|a| near(point[a], expected[a])),
                "{compute}: copy ({i}, {j}) at {point:?}, expected {expected:?}"
            );
        }
    }
    let uid = add(doc, feature_grid(&feature, "adjust"));
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

#[test]
fn the_option_saves_opens_and_undoes() {
    let mut doc = small_block();
    let pattern = add(&mut doc, grid(axis("x"), axis("y"), 90.0, 120.0, true));
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern")
        .clone();
    assert_eq!(stored["size_step_mode"], json!("in_plane"), "{stored}");
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.kernel().measures.set(true);
    opened.recompute();
    assert_eq!(status(&opened, pattern), FeatureStatus::Ok);
    let b = bounds(&opened, "F3.b4");
    assert!(near(b.min[2], 0.0) && near(b.max[2], 5.0), "{b:?}");

    // Uniform, the default, is left out when saved.
    doc.edit_feature(
        pattern,
        &def(grid(axis("x"), axis("y"), 90.0, 120.0, false)),
    )
    .unwrap();
    let plain: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let plain = plain["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern")
        .clone();
    assert!(plain.get("size_step_mode").is_none(), "{plain}");
    // Undo brings the option back; redo takes it away again.
    doc.undo();
    assert_eq!(doc.to_json(), saved);
    doc.redo();
    let b = bounds(&doc, "F3.b4");
    assert!(near(b.max[2] - b.min[2], 5.0 * 0.81 * 1.2), "{b:?}");
}
