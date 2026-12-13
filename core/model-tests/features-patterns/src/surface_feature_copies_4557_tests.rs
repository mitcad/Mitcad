// SPDX-License-Identifier: MIT
//! Mirrors and patterns of Features that repeat a standalone Patch or a
//! Boundary Surface (mitcad#4557): each copy is a copy of every surface
//! body the feature made, a surface body of its own, with Adjust and with
//! Identical, in Mirror, Circular, Rectangular and Path patterns, Pattern
//! at Points and Table Pattern. A Patch of two sketch regions gives two
//! bodies at each copy. A Patch sewn onto the body it fills is refused in
//! words that point to Bodies, and Bodies keeps copying finished bodies.
//! Before, Mirror refused the Patch: `a patch has no tool body`.

use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::{BoundingBox, Kernel};
use mitcad_model::tables::Table;
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{BodyKind, Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.add_feature(&def(value.clone()), None) {
        Ok(added) => panic!("{value} was added as {}", added.uid),
        Err(e) => e.to_string(),
    }
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn assert_ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
}

fn body(text: &str) -> BodyUid {
    text.parse().unwrap()
}

fn kind(doc: &Document<MockKernel>, uid: &str) -> BodyKind {
    let shape = doc
        .body_shape(body(uid))
        .unwrap_or_else(|| panic!("no body {uid}"));
    doc.kernel().body_kind(shape).unwrap()
}

/// The bodies, each checked to be a surface body.
fn sheets(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies()
        .iter()
        .map(|b| {
            assert!(
                matches!(doc.kernel().body_kind(b.shape), Ok(BodyKind::Sheet)),
                "{} is no surface body: {:?}",
                b.uid,
                b.shape
            );
            b.uid.to_string()
        })
        .collect()
}

fn faces(doc: &Document<MockKernel>, uid: &str) -> Vec<String> {
    doc.body_shape(body(uid))
        .unwrap_or_else(|| panic!("no body {uid}"))
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

fn bounds(doc: &Document<MockKernel>, uid: &str) -> BoundingBox {
    doc.body_shape(body(uid))
        .unwrap_or_else(|| panic!("no body {uid}"))
        .bounds
        .expect("bounds")
}

fn assert_bounds(doc: &Document<MockKernel>, uid: &str, min: [f64; 3], max: [f64; 3]) {
    let b = bounds(doc, uid);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-9);
    assert!(
        near(b.min, min) && near(b.max, max),
        "{uid}: {:?} .. {:?}, expected {min:?} .. {max:?}",
        b.min,
        b.max
    );
}

/// Sketch1 (F1) with two rectangles, 20 x 10 at the origin and 10 x 10 at
/// (40, 0), and Patch1 (F2) of both regions: two surface bodies, F2.b0
/// and F2.b1.
fn two_region_patch() -> (Document<MockKernel>, FeatureUid, RegionKey, RegionKey) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let a = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(20.0), &num(10.0))
        .unwrap()
        .region;
    let b = doc
        .add_rectangle(sketch, [40.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let patch = add(
        &mut doc,
        json!({"type": "patch", "profiles": [
            {"sketch": sketch, "region": a}, {"sketch": sketch, "region": b}]}),
    );
    assert_ok(&doc, patch);
    assert_eq!(sheets(&doc), ["F2.b0", "F2.b1"]);
    (doc, patch, a, b)
}

/// Sketch1 (F1) with a closed loop of four lines from (0, 0) to (10, 10)
/// and Boundary1 (F2), a network through them: one surface body, F2.b0.
fn boundary_surface() -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let mut lines = Vec::new();
    for (start, end) in [
        ([0, 0], [10, 0]),
        ([10, 0], [10, 10]),
        ([10, 10], [0, 10]),
        ([0, 10], [0, 0]),
    ] {
        let made = command(
            &mut doc,
            json!({"cmd": "sketch.add_line", "sketch": "F1", "start": start, "end": end}),
        );
        lines.push(made["made"][0].as_str().unwrap().to_owned());
    }
    let curve = |c: &str| json!({"sketch": "F1", "curves": [c]});
    let boundary = add(
        &mut doc,
        json!({"type": "boundary_surface", "u": [curve(&lines[0]), curve(&lines[2])],
               "v": [curve(&lines[1]), curve(&lines[3])]}),
    );
    assert_ok(&doc, boundary);
    assert_eq!(sheets(&doc), ["F2.b0"]);
    (doc, boundary)
}

fn mirror_of(feature: FeatureUid, compute: &str) -> Value {
    // An off-centre mirror plane: x = 100.
    json!({"type": "mirror", "objects": {"type": "features", "features": [feature]},
           "plane": {"type": "fixed", "origin": [100, 0, 0], "normal": [1, 0, 0]},
           "compute": compute})
}

fn circular(feature: FeatureUid, compute: &str) -> Value {
    json!({"type": "circular_pattern",
           "objects": {"type": "features", "features": [feature]},
           "axis": {"type": "origin", "axis": "z"}, "quantity": 3, "angle": TAU,
           "symmetric": false, "compute": compute})
}

#[test]
fn a_mirror_of_a_patch_of_two_regions_adds_the_image_of_each_region() {
    // The reported case: Mirror, Type Features, Objects Patch1, an
    // off-centre plane, both compute options.
    for compute in ["adjust", "identical"] {
        let (mut doc, patch, a, b) = two_region_patch();
        let mirror = add(&mut doc, mirror_of(patch, compute));
        assert_ok(&doc, mirror);
        assert_eq!(
            sheets(&doc),
            ["F2.b0", "F2.b1", "F3.b0", "F3.b1"],
            "{compute}"
        );
        // Each region's image, named after the mirror's copy of its face.
        assert_bounds(&doc, "F3.b0", [180.0, 0.0, 0.0], [200.0, 10.0, 0.0]);
        assert_bounds(&doc, "F3.b1", [150.0, 0.0, 0.0], [160.0, 10.0, 0.0]);
        assert_eq!(faces(&doc, "F3.b0"), [format!("F3:inst1(F2:patch({a}))")]);
        assert_eq!(faces(&doc, "F3.b1"), [format!("F3:inst1(F2:patch({b}))")]);
        // The originals are as the patch made them.
        assert_bounds(&doc, "F2.b0", [0.0, 0.0, 0.0], [20.0, 10.0, 0.0]);
    }
}

#[test]
fn the_copies_of_a_patch_stay_after_recompute_and_save_and_reopen() {
    let (mut doc, patch, _, _) = two_region_patch();
    let mirror = add(&mut doc, mirror_of(patch, "adjust"));
    assert_ok(&doc, mirror);
    doc.recompute();
    assert_ok(&doc, mirror);
    assert_eq!(sheets(&doc), ["F2.b0", "F2.b1", "F3.b0", "F3.b1"]);
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    assert_ok(&opened, mirror);
    assert_eq!(sheets(&opened), ["F2.b0", "F2.b1", "F3.b0", "F3.b1"]);
    assert_bounds(&opened, "F3.b0", [180.0, 0.0, 0.0], [200.0, 10.0, 0.0]);
    assert_bounds(&opened, "F3.b1", [150.0, 0.0, 0.0], [160.0, 10.0, 0.0]);
}

#[test]
fn a_circular_pattern_of_a_patch_copies_both_regions_at_each_element() {
    for compute in ["adjust", "identical"] {
        let (mut doc, patch, a, b) = two_region_patch();
        let pattern = add(&mut doc, circular(patch, compute));
        assert_ok(&doc, pattern);
        assert_eq!(
            sheets(&doc),
            ["F2.b0", "F2.b1", "F3.b0", "F3.b1", "F3.b2", "F3.b3"],
            "{compute}"
        );
        // Element by element, the regions in the patch's order.
        assert_eq!(faces(&doc, "F3.b0"), [format!("F3:inst1(F2:patch({a}))")]);
        assert_eq!(faces(&doc, "F3.b1"), [format!("F3:inst1(F2:patch({b}))")]);
        assert_eq!(faces(&doc, "F3.b2"), [format!("F3:inst2(F2:patch({a}))")]);
        assert_eq!(faces(&doc, "F3.b3"), [format!("F3:inst2(F2:patch({b}))")]);
    }
}

#[test]
fn a_mirror_and_a_circular_pattern_of_a_boundary_surface_add_surface_bodies() {
    for compute in ["adjust", "identical"] {
        let (mut doc, boundary) = boundary_surface();
        let mirror = add(&mut doc, mirror_of(boundary, compute));
        assert_ok(&doc, mirror);
        assert_eq!(sheets(&doc), ["F2.b0", "F3.b0"], "{compute}");
        assert_eq!(faces(&doc, "F3.b0"), ["F3:inst1(F2:boundary)"]);
        doc.undo();
        let pattern = add(&mut doc, circular(boundary, compute));
        assert_ok(&doc, pattern);
        assert_eq!(sheets(&doc), ["F2.b0", "F3.b0", "F3.b1"], "{compute}");
    }
}

#[test]
fn a_rectangular_pattern_of_a_patch_copies_both_regions() {
    for compute in ["adjust", "identical"] {
        let (mut doc, patch, _, _) = two_region_patch();
        let pattern = add(
            &mut doc,
            json!({"type": "rectangular_pattern",
                   "objects": {"type": "features", "features": [patch]},
                   "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 3,
                                  "distance": 50},
                   "distance_type": "spacing", "compute": compute}),
        );
        assert_ok(&doc, pattern);
        assert_eq!(sheets(&doc).len(), 6, "{compute}");
        assert_bounds(&doc, "F3.b0", [0.0, 50.0, 0.0], [20.0, 60.0, 0.0]);
        assert_bounds(&doc, "F3.b3", [40.0, 100.0, 0.0], [50.0, 110.0, 0.0]);
    }
}

#[test]
fn a_path_pattern_of_a_boundary_surface_adds_a_surface_body() {
    let (mut doc, boundary) = boundary_surface();
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let made = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F3", "start": [0, -20], "end": [100, -20]}),
    );
    let path = made["made"][0].as_str().unwrap().to_owned();
    let pattern = add(
        &mut doc,
        json!({"type": "path_pattern",
               "objects": {"type": "features", "features": [boundary]},
               "path": {"type": "sketch_curve", "sketch": "F3", "curve": path},
               "quantity": 2, "distance": 100, "distance_type": "extent",
               "along_path": false}),
    );
    assert_ok(&doc, pattern);
    assert_eq!(sheets(&doc), ["F2.b0", "F4.b0"]);
}

#[test]
fn a_pattern_at_points_of_a_patch_places_its_regions_about_their_middle() {
    let (mut doc, patch, _, _) = two_region_patch();
    // The automatic anchor is the middle of the patch's bodies, (25, 5, 0).
    let pattern = add(
        &mut doc,
        json!({"type": "pattern_at_points",
               "objects": {"type": "features", "features": [patch]},
               "targets": [{"point": {"point": [100.0, 100.0, 0.0]}}]}),
    );
    assert_ok(&doc, pattern);
    assert_eq!(sheets(&doc), ["F2.b0", "F2.b1", "F3.b0", "F3.b1"]);
    assert_bounds(&doc, "F3.b0", [75.0, 95.0, 0.0], [95.0, 105.0, 0.0]);
    assert_bounds(&doc, "F3.b1", [115.0, 95.0, 0.0], [125.0, 105.0, 0.0]);
}

#[test]
fn a_table_pattern_of_a_patch_copies_both_regions_per_row() {
    let (mut doc, patch, _, _) = two_region_patch();
    let table: Table = serde_json::from_value(json!({
        "name": "Places",
        "columns": [{"name": "X", "unit": "mm"}, {"name": "Y", "unit": "mm"}],
        "rows": [[100.0, 0.0], [0.0, 100.0]],
    }))
    .unwrap();
    doc.set_table(table).unwrap();
    let pattern = add(
        &mut doc,
        json!({"type": "table_pattern", "objects": {"type": "features", "features": [patch]},
               "table": "Places", "placement": {"x": "X", "y": "Y"}}),
    );
    assert_ok(&doc, pattern);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    assert_eq!(sheets(&doc).len(), 6);
    assert_bounds(&doc, "F3.b0", [100.0, 0.0, 0.0], [120.0, 10.0, 0.0]);
    assert_bounds(&doc, "F3.b1", [140.0, 0.0, 0.0], [150.0, 10.0, 0.0]);
    assert_bounds(&doc, "F3.b2", [0.0, 100.0, 0.0], [20.0, 110.0, 0.0]);
    assert_bounds(&doc, "F3.b3", [40.0, 100.0, 0.0], [50.0, 110.0, 0.0]);
}

#[test]
fn a_mirror_of_an_extrusion_and_a_patch_copies_the_solid_and_the_surface() {
    // Solid replay is unchanged beside the patch's copies.
    let mut b = block();
    let patch = add(
        &mut b.doc,
        json!({"type": "patch", "profiles": [{"sketch": b.sketch, "region": b.region}]}),
    );
    assert_ok(&b.doc, patch);
    let mirror = add(
        &mut b.doc,
        json!({"type": "mirror",
               "objects": {"type": "features", "features": [b.extrude, patch]},
               "plane": {"type": "fixed", "origin": [100, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_ok(&b.doc, mirror);
    let uids: Vec<String> = b.doc.bodies().iter().map(|x| x.uid.to_string()).collect();
    assert_eq!(uids, ["F2.b0", "F3.b0", "F4.b0", "F4.b1"]);
    assert_eq!(kind(&b.doc, "F4.b0"), BodyKind::Solid);
    assert_eq!(kind(&b.doc, "F4.b1"), BodyKind::Sheet);
    assert_bounds(&b.doc, "F4.b1", [140.0, 0.0, 0.0], [200.0, 40.0, 0.0]);
}

#[test]
fn a_patch_of_a_loop_is_copied_and_a_stitched_patch_points_to_bodies() {
    let (mut doc, _, a, _) = two_region_patch();
    let face = format!("F2:patch({a})");
    // A patch of the first region's opening, not sewn: a body of its own,
    // copied as one.
    let plain = add(
        &mut doc,
        json!({"type": "patch", "boundary": {"body": "F2.b0", "opening": {"faces": [face]}}}),
    );
    assert_ok(&doc, plain);
    let mirror = add(&mut doc, mirror_of(plain, "identical"));
    assert_ok(&doc, mirror);
    assert_eq!(sheets(&doc), ["F2.b0", "F2.b1", "F3.b0", "F4.b0"]);
    assert_eq!(faces(&doc, "F4.b0"), ["F4:inst1(F3:patch)"]);
    doc.undo();
    doc.undo();
    // Sewn onto the body it fills: the body changes, which a copy of the
    // feature cannot repeat; the words name the patch and point to Bodies.
    doc.kernel().stitch_closes.set(true);
    let stitched = add(
        &mut doc,
        json!({"type": "patch", "boundary": {"body": "F2.b0",
               "opening": {"faces": [face]}, "stitch": true}}),
    );
    assert_ok(&doc, stitched);
    assert_eq!(kind(&doc, "F2.b0"), BodyKind::Solid);
    let name = doc
        .features()
        .find(|f| f.uid == stitched)
        .unwrap()
        .name
        .clone();
    let error = refused(&mut doc, mirror_of(stitched, "adjust"));
    assert!(
        error.contains(&format!("{name} sews its patch onto the body it fills"))
            && error.contains("choose Bodies as the type"),
        "{error}"
    );
    // Bodies copies the sewn body as it is.
    let bodies = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "bodies", "bodies": ["F2.b0"]},
               "plane": {"type": "fixed", "origin": [100, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_ok(&doc, bodies);
    assert_eq!(kind(&doc, "F2.b0"), BodyKind::Solid);
    assert_eq!(doc.bodies().len(), 3);
}

#[test]
fn bodies_keep_copying_the_bodies_of_a_patch() {
    let (mut doc, _, _, _) = two_region_patch();
    let pattern = add(
        &mut doc,
        json!({"type": "circular_pattern",
               "objects": {"type": "bodies", "bodies": ["F2.b0", "F2.b1"]},
               "axis": {"type": "origin", "axis": "z"}, "quantity": 2, "angle": TAU,
               "symmetric": false}),
    );
    assert_ok(&doc, pattern);
    assert_eq!(sheets(&doc).len(), 4);
}
