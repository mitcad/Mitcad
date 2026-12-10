// SPDX-License-Identifier: MIT
//! Patterns of Features that repeat a surface loft (mitcad#4049), with the
//! mock kernel set to find no solids in a sheet, as the real kernel finds
//! none in an open surface: each copy is a surface body of its own, with
//! Adjust and with Identical, in a circular pattern, a rectangular pattern
//! and a mirror. Before, the copies of a sheet made no body and the
//! pattern ended without copies and without a word.

use std::f64::consts::TAU;

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyKind, Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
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

/// The bodies, each checked to be a surface body.
fn sheets(doc: &Document<MockKernel>) -> Vec<String> {
    doc.bodies()
        .iter()
        .map(|body| {
            assert!(
                matches!(doc.kernel().body_kind(body.shape), Ok(BodyKind::Sheet)),
                "{} is no surface body: {:?}",
                body.uid,
                body.shape
            );
            body.uid.to_string()
        })
        .collect()
}

/// As the reported design: two sketches of an open line each (Sketch1 F1
/// on XY, Sketch2 F2 on XZ), 20 to 40 mm along X, and a Surface Loft of
/// them (Loft1 F3), one surface body, F3.b0.
fn surface_loft() -> (Document<MockKernel>, FeatureUid) {
    let kernel = MockKernel::default();
    kernel.sheets_hold_no_solids.set(true);
    let mut doc = Document::new(kernel);
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let first = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F1", "start": [20, 0], "end": [40, 0]}),
    );
    let first = first["made"][0].as_str().unwrap().to_owned();
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let second = command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [20, 10], "end": [40, 10]}),
    );
    let second = second["made"][0].as_str().unwrap().to_owned();
    let loft = add(
        &mut doc,
        json!({"type": "loft", "sections": [
            {"type": "curves", "sketch": "F1", "curves": [first]},
            {"type": "curves", "sketch": "F2", "curves": [second]}],
            "surface": true, "operation": "new_body"}),
    );
    assert_ok(&doc, loft);
    assert_eq!(sheets(&doc), ["F3.b0"]);
    (doc, loft)
}

fn circular(loft: FeatureUid, compute: &str) -> Value {
    json!({"type": "circular_pattern",
           "objects": {"type": "features", "features": [loft]},
           "axis": {"type": "origin", "axis": "z"}, "quantity": 4, "angle": TAU,
           "symmetric": false, "compute": compute})
}

fn rectangular(loft: FeatureUid, compute: &str) -> Value {
    json!({"type": "rectangular_pattern",
           "objects": {"type": "features", "features": [loft]},
           "direction1": {"axis": {"type": "origin", "axis": "y"}, "quantity": 3,
                          "distance": 50},
           "distance_type": "spacing", "compute": compute})
}

#[test]
fn a_circular_pattern_of_a_surface_loft_adds_a_surface_body_per_copy() {
    // The reported case: Circular Pattern, Pattern Type Features, Objects
    // Loft1, an axis away from the loft, Quantity 4, Total Angle 360 deg.
    for compute in ["adjust", "identical"] {
        let (mut doc, loft) = surface_loft();
        let pattern = add(&mut doc, circular(loft, compute));
        assert_ok(&doc, pattern);
        assert_eq!(
            sheets(&doc),
            ["F3.b0", "F4.b0", "F4.b1", "F4.b2"],
            "{compute}"
        );
    }
}

#[test]
fn identical_copies_of_a_surface_loft_are_not_united() {
    // A union would join sheets that cross into one body: each copy is
    // its own body.
    let (mut doc, loft) = surface_loft();
    let unions = doc.kernel().count("unite");
    let pattern = add(&mut doc, circular(loft, "identical"));
    assert_ok(&doc, pattern);
    assert_eq!(doc.kernel().count("unite"), unions);
    assert_eq!(sheets(&doc).len(), 4);
}

#[test]
fn a_rectangular_pattern_of_a_surface_loft_adds_a_surface_body_per_copy() {
    for compute in ["adjust", "identical"] {
        let (mut doc, loft) = surface_loft();
        let pattern = add(&mut doc, rectangular(loft, compute));
        assert_ok(&doc, pattern);
        assert_eq!(sheets(&doc), ["F3.b0", "F4.b0", "F4.b1"], "{compute}");
    }
}

#[test]
fn a_mirror_of_a_surface_loft_adds_its_image_as_a_surface_body() {
    let (mut doc, loft) = surface_loft();
    let mirror = add(
        &mut doc,
        json!({"type": "mirror", "objects": {"type": "features", "features": [loft]},
               "plane": {"type": "fixed", "origin": [0, 0, 0], "normal": [1, 0, 0]}}),
    );
    assert_ok(&doc, mirror);
    assert_eq!(sheets(&doc), ["F3.b0", "F4.b0"]);
}
