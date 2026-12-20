// SPDX-License-Identifier: MIT
//! A pattern's own `scale` about where the features start on their faces
//! (`scale_about` contact, mitcad#5630), with the mock kernel: a
//! Rectangular Pattern with a `scale` of a hole into the block's top builds
//! each copy again with its start on the top face, its own depth and only
//! its diameter scaled (Adjust and Identical), and so does a Scale Pattern
//! of it; without `scale_about` the copies are moved scaled about the
//! tool's centre of mass as before (the `.FCStd` import's Scaled
//! transformations write no `scale_about`). An extruded cut from the
//! block's bottom keeps its start on that face with `scale_about` contact
//! and its centre of mass without it. The options are checked. The real
//! kernel's open holes: `tools/cli/scale-about-contact-reported-test.py`.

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
/// `spacing` apart, the last one `scale` of the original's size, about
/// where the feature starts when `contact`.
fn pattern(
    feature: &str,
    quantity: u32,
    spacing: f64,
    scale: f64,
    compute: &str,
    contact: bool,
) -> Value {
    let mut value = json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [feature]},
           "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": quantity,
                          "distance": spacing},
           "distance_type": "spacing", "compute": compute, "scale": scale});
    if contact {
        value["scale_about"] = json!("contact");
    }
    value
}

/// Element e's factor of a `scale` over `quantity` elements: 1 + (scale -
/// 1) · e / (quantity - 1).
fn factor(scale: f64, quantity: u32, e: u32) -> f64 {
    1.0 + (scale - 1.0) * f64::from(e) / f64::from(quantity - 1)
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

/// Checks that a hole was built from `from` on for each `(x, diameter)`:
/// starting at (x, 20, 20) on the top face, 10 deep, that many across.
fn assert_holes(doc: &Document<MockKernel>, from: usize, wanted: &[(f64, f64)]) {
    let built = holes_since(doc, from);
    for (k, (x, diameter)) in wanted.iter().enumerate() {
        let found = built
            .iter()
            .find(|(at, d, _)| near(at[0], *x) && near(*d, *diameter))
            .unwrap_or_else(|| {
                panic!("copy {k}: no hole {diameter} across built at x = {x}: {built:?}")
            });
        let (at, _, spec) = found;
        assert!(
            near(at[1], 20.0) && near(at[2], 20.0),
            "copy {k} does not start on the top face: {spec}"
        );
        assert!(spec.contains("depth 10"), "copy {k} is not 10 deep: {spec}");
    }
}

#[test]
fn a_scaled_pattern_of_a_hole_keeps_its_start_with_scale_about_contact() {
    let mut b = block_with_hole();
    let doc = &mut b.doc;
    // Scale 0.7 over 4 elements: 0.9, 0.8 and 0.7 of the 6 mm, each copy
    // built again from the top face, 14 mm apart; Identical alike.
    let wanted: Vec<(f64, f64)> = (1..4)
        .map(|e| (8.0 + 14.0 * f64::from(e), 6.0 * factor(0.7, 4, e)))
        .collect();
    let from = doc.kernel().specs.borrow().len();
    let uid = add(doc, pattern("F3", 4, 14.0, 0.7, "adjust", true));
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
    assert_holes(doc, from, &wanted);

    let from = doc.kernel().specs.borrow().len();
    doc.edit_feature(uid, &def(pattern("F3", 4, 14.0, 0.7, "identical", true)))
        .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert_holes(doc, from, &wanted);

    // Larger copies too: 1.25 and 1.5 of the 6 mm.
    let from = doc.kernel().specs.borrow().len();
    doc.edit_feature(uid, &def(pattern("F3", 3, 14.0, 1.5, "adjust", true)))
        .unwrap();
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert_holes(doc, from, &[(22.0, 7.5), (36.0, 9.0)]);

    // Without `scale_about` (an imported Scaled transformation, a design
    // saved before it): the stored tool moved scaled about its centre of
    // mass, no hole built again with another diameter. The mock kernel's
    // hole tool has no bounds, so its centre of mass cannot be measured
    // here and the pattern may fail; only that no hole is rebuilt scaled is
    // checked (the real kernel's copies about the centre of mass:
    // `tools/cli/scale-about-contact-reported-test.py`, `holes-center`).
    doc.kernel().measures.set(true);
    let from = doc.kernel().specs.borrow().len();
    doc.edit_feature(uid, &def(pattern("F3", 4, 14.0, 0.7, "adjust", false)))
        .unwrap();
    let built = holes_since(doc, from);
    assert!(
        built.iter().all(|(_, d, _)| near(*d, 6.0)),
        "a pattern scaling about the centre of mass built scaled holes: {built:?}"
    );
}

#[test]
fn a_scale_pattern_of_a_hole_keeps_its_start_with_scale_about_contact() {
    let mut b = block_with_hole();
    let doc = &mut b.doc;
    // Three elements, the last half the size: copies 4.5 and 3 mm across,
    // each from the hole's start on the top face, 10 deep.
    let from = doc.kernel().specs.borrow().len();
    let uid = add(
        doc,
        json!({"type": "scale_pattern",
               "objects": {"type": "features", "features": ["F3"]},
               "quantity": 3, "scale": 0.5, "scale_about": "contact"}),
    );
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert_holes(doc, from, &[(8.0, 4.5), (8.0, 3.0)]);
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
fn a_scaled_pattern_of_a_cut_starts_on_its_face_with_scale_about_contact() {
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
    // Scale 0.7 over 3 elements (0.85, 0.7): with contact copy e is scaled
    // about its middle on the bottom face, spanning z = 0 to 5 · f, its
    // box's middle at 2.5 · f; about the centre of mass (without
    // `scale_about`) the middle stays at 2.5, closed off from the bottom.
    for (contact, compute) in [(true, "adjust"), (true, "identical"), (false, "adjust")] {
        let value = pattern(&feature, 3, 15.0, 0.7, compute, contact);
        let points = element_points(doc, &value);
        assert_eq!(points.len(), 3, "{points:?}");
        for (e, point) in points.iter().enumerate().skip(1) {
            let f = factor(0.7, 3, e as u32);
            let z = if contact { 2.5 * f } else { 2.5 };
            let expected = [7.0 + 15.0 * e as f64, 19.0, z];
            assert!(
                (0..3).all(|i| near(point[i], expected[i])),
                "contact {contact}, {compute}: copy {e} at {point:?}, expected {expected:?}"
            );
        }
    }
    let uid = add(doc, pattern(&feature, 3, 15.0, 0.7, "adjust", true));
    assert_eq!(status(doc, uid), FeatureStatus::Ok);
    assert!(doc.warnings(uid).is_empty(), "{:?}", doc.warnings(uid));
}

#[test]
fn scale_about_contact_is_checked_and_saved_only_when_set() {
    let mut b = block_with_hole();
    let doc = &mut b.doc;
    let refused = |doc: &mut Document<MockKernel>, value: Value| {
        doc.add_feature(&def(value), None).unwrap_err().to_string()
    };
    // No scale to scale with.
    let mut value = pattern("F3", 3, 14.0, 0.5, "adjust", true);
    value.as_object_mut().unwrap().remove("scale");
    let error = refused(doc, value);
    assert!(
        error.contains("scaling about where the features start needs a scale"),
        "{error}"
    );
    // A centre of its own besides.
    let mut value = pattern("F3", 3, 14.0, 0.5, "adjust", true);
    value["scale_center"] = json!({"type": "origin"});
    let error = refused(doc, value);
    assert!(
        error.contains("a scale center cannot be used with scaling about where the features start"),
        "{error}"
    );
    // Bodies have no face they start on.
    let mut value = pattern("F3", 3, 70.0, 0.5, "adjust", true);
    value["objects"] = json!({"type": "bodies", "bodies": ["F2.b0"]});
    let error = refused(doc, value);
    assert!(
        error.contains("scaling about where the features start applies to features only"),
        "{error}"
    );
    // Written only when set: definitions without it read and save as
    // before.
    let plain = serde_json::to_value(def(pattern("F3", 3, 14.0, 0.5, "adjust", false))).unwrap();
    assert!(plain.get("scale_about").is_none(), "{plain}");
    let contact = serde_json::to_value(def(pattern("F3", 3, 14.0, 0.5, "adjust", true))).unwrap();
    assert_eq!(contact["scale_about"], "contact", "{contact}");
}
