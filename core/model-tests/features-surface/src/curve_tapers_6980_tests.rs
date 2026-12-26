// SPDX-License-Identifier: MIT
//! Tapers on surface extrusions of curves (mitcad#6980, GitHub
//! mitcad/Mitcad#1960) with the mock kernel: what the kernel is asked for
//! (the sides' angles and the side each chain leans to), that an extrusion
//! without a taper asks as before, and what stays refused.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Adds the feature and gives its uid.
fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(feature.parse().unwrap())
        .cloned()
        .expect("recomputed")
}

/// The surface extrusion of the curves over the extent; what it asked of
/// the kernel after its name.
fn asked(doc: &mut Document<MockKernel>, curves: Value, extent: Value, more: Value) -> String {
    let mut def = json!({"type": "extrude", "surface": true, "curves": curves, "extent": extent,
                         "operation": "new_body"});
    for (key, value) in more.as_object().into_iter().flatten() {
        def[key] = value.clone();
    }
    let feature = add(doc, def);
    assert_eq!(status(doc, &feature), FeatureStatus::Ok, "{feature}");
    let specs = doc.kernel().specs.borrow();
    let last = specs
        .iter()
        .rfind(|s| s.contains(&format!("_sheet({feature}: ")))
        .expect("a sheet was asked for");
    last.replace(&feature, "F")
}

/// The one curve of the sketch.
fn curve_of(sketch: &str) -> Value {
    json!({"sketch": sketch, "curves": ["c1"]})
}

/// The report's spline in Sketch1 (F1), a line along x in Sketch2 (F2) and
/// a circle in Sketch3 (F3).
fn sketches() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.spline", "sketch": "F1", "points": [[0, 0], [30, 12], [60, 0]]}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_line", "sketch": "F2", "start": [0, 50], "end": [30, 50]}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F3", "center": [100, 0], "diameter": 20}),
    );
    doc
}

#[test]
fn the_reported_spline_leans_to_its_left_as_drawn() {
    let mut doc = sketches();
    // The report's extent. The spline bends to the right, so its chain runs
    // against its drawing: the left of the drawing is the chain's right.
    let taper = json!({"type": "distance", "distance": 20, "taper": "3 deg"});
    assert_eq!(
        asked(&mut doc, curve_of("F1"), taper.clone(), json!({})),
        "extrude_leaning_sheet(F: c1 along [0, 0, 1] 20 at 3 deg to right of [0, 0, 1])"
    );
    // Run as drawn it is the chain's left: the same side of the curve.
    assert_eq!(
        asked(
            &mut doc,
            curve_of("F1"),
            taper.clone(),
            json!({"curves_as_drawn": true})
        ),
        "extrude_leaning_sheet(F: c1 along [0, 0, 1] 20 at 3 deg to left of [0, 0, 1])"
    );
    // Flip turns the way it goes, not the side it leans to.
    assert_eq!(
        asked(
            &mut doc,
            curve_of("F2"),
            taper.clone(),
            json!({"flip": true})
        ),
        "extrude_leaning_sheet(F: c1 along [0, 0, -1] 20 at 3 deg to left of [0, 0, 1])"
    );
    // A closed curve outwards, as a profile: to its right as it runs.
    assert_eq!(
        asked(&mut doc, curve_of("F3"), taper, json!({})),
        "extrude_leaning_sheet(F: c1 along [0, 0, 1] 20 at 3 deg to right of [0, 0, 1])"
    );
}

#[test]
fn each_side_leans_by_its_own_taper() {
    let mut doc = sketches();
    let side = |distance: f64, taper: &str| json!({"type": "distance", "distance": distance, "taper": taper});
    assert_eq!(
        asked(
            &mut doc,
            curve_of("F2"),
            json!({"type": "two_sides", "side1": side(10.0, "3 deg"), "side2": side(6.0, "-5 deg")}),
            json!({})
        ),
        "extrude_leaning_sheet(F: c1 along [0, 0, 1] 10 at 3 deg back 6 at -5 deg to left of [0, 0, 1])"
    );
    // One side alone tapered; symmetric: both alike.
    assert_eq!(
        asked(
            &mut doc,
            curve_of("F2"),
            json!({"type": "two_sides", "side1": {"type": "distance", "distance": 10},
                   "side2": side(6.0, "4 deg")}),
            json!({})
        ),
        "extrude_leaning_sheet(F: c1 along [0, 0, 1] 10 at 0 deg back 6 at 4 deg to left of [0, 0, 1])"
    );
    assert_eq!(
        asked(
            &mut doc,
            curve_of("F2"),
            json!({"type": "symmetric", "distance": 5, "taper": "2 deg"}),
            json!({})
        ),
        "extrude_leaning_sheet(F: c1 along [0, 0, 1] 5 at 2 deg back 5 at 2 deg to left of [0, 0, 1])"
    );
}

#[test]
fn without_a_taper_the_kernel_is_asked_as_before() {
    let mut doc = sketches();
    let expected = "extrude_sheet(F: c1 along [0, 0, 1] 20 back 0)";
    for extent in [
        json!({"type": "distance", "distance": 20}),
        json!({"type": "distance", "distance": 20, "taper": "0 deg"}),
    ] {
        assert_eq!(asked(&mut doc, curve_of("F1"), extent, json!({})), expected);
    }
    assert_eq!(doc.kernel().count("extrude_leaning_sheet"), 0);
}
