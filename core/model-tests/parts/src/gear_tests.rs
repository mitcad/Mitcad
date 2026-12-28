// SPDX-License-Identifier: MIT
//! Gears (mitcad#472) in documents with the mock kernel: parameters as
//! expressions, rebuilds, saved designs, checks and meshes.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, ModelError};
use mitcad_model_api::DocumentApi;

use crate::seat_tests::mount;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.command(&value.to_string()).unwrap()).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> Result<FeatureUid, ModelError> {
    doc.add_feature(&def(value), None).map(|added| added.uid)
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn specs(doc: &Document<MockKernel>) -> Vec<String> {
    doc.kernel().specs.borrow().clone()
}

fn bounds(doc: &Document<MockKernel>, body: &str) -> ([f64; 3], [f64; 3]) {
    let uid: BodyUid = body.parse().unwrap();
    let shape = doc.body_shape(uid).expect("the body");
    let b = shape.bounds.expect("bounds");
    (b.min, b.max)
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1.0e-6
}

fn rejected(doc: &mut Document<MockKernel>, value: Value) -> String {
    match add(doc, value) {
        Err(error) => error.to_string(),
        Ok(uid) => match status(doc, uid) {
            FeatureStatus::Failed(message) => message.agent_text().to_owned(),
            other => panic!("expected a failure, got {other:?}"),
        },
    }
}

#[test]
fn gears_take_expressions_rebuild_and_reopen() {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "gm", "expression": "2 mm"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "z", "expression": "20", "unit": ""}),
    );
    let gear = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": "gm", "teeth": "z",
               "face_width": "gm * 5", "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, gear), FeatureStatus::Ok);
    assert!(
        specs(&doc)
            .last()
            .unwrap()
            .ends_with("from 0 length 10 twist 0"),
        "{:?}",
        specs(&doc)
    );
    // The outside diameter m (z + 2).
    let (min, max) = bounds(&doc, "F1.b0");
    assert!(near(max[0], 22.0) && near(min[0], -22.0), "{min:?} {max:?}");
    assert!(near(max[2], 10.0));

    // A new module rebuilds the gear.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "gm", "expression": "3 mm"}),
    );
    assert_eq!(status(&doc, gear), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F1.b0");
    assert!(near(max[0], 33.0) && near(min[0], -33.0), "{min:?} {max:?}");
    assert!(near(max[2], 15.0));

    // Saved and opened again: the same definition and gear.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, gear), FeatureStatus::Ok);
    assert_eq!(
        loaded.feature(gear).unwrap().def,
        doc.feature(gear).unwrap().def
    );
    let (min, max) = bounds(&loaded, "F1.b0");
    assert!(near(max[0], 33.0) && near(min[0], -33.0));
    assert!(near(max[2], 15.0));
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert!(saved.contains("\"module\": \"gm\"") || file.to_string().contains("\"module\":\"gm\""));
}

#[test]
fn gears_check_their_values() {
    let mut doc = Document::new(MockKernel::default());
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "helical", "plane": "xy", "module": 2, "teeth": 20,
               "face_width": 10, "operation": "new_body"}),
    );
    assert!(message.contains("needs a helix angle"), "{message}");
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20,
               "face_width": 10, "helix_angle": 0.3, "operation": "new_body"}),
    );
    assert!(message.contains("has no helix angle"), "{message}");
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20.5,
               "face_width": 10, "operation": "new_body"}),
    );
    assert!(message.contains("must be whole"), "{message}");
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20,
               "face_width": 10, "bore": {"type": "plain", "diameter": 36},
               "operation": "new_body"}),
    );
    assert!(message.contains("the bore reaches the teeth"), "{message}");
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "ring", "plane": "xy", "module": 2, "teeth": 40,
               "face_width": 10, "operation": "new_body"}),
    );
    assert!(message.contains("needs a rim thickness"), "{message}");
}

#[test]
fn bores_hubs_and_keyways() {
    let mut doc = Document::new(MockKernel::default());
    let gear = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 30,
               "face_width": 10, "bore": {"type": "plain", "diameter": 12}, "keyway": true,
               "hub": {"diameter": 30, "length": 8}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, gear), FeatureStatus::Ok);
    let specs = specs(&doc);
    // The teeth, the hub and the bore with its keyway (4 curves).
    assert_eq!(specs.len(), 3, "{specs:?}");
    assert!(specs[1].contains("from 10 length 8"), "{}", specs[1]);
    assert!(
        specs[2].contains("curves 4 from -1 length 20"),
        "{}",
        specs[2]
    );
    let threaded = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "center": [100, 0], "module": 2,
               "teeth": 30, "face_width": 10,
               "bore": {"type": "thread", "thread": {"designation": "M8x1.25"}},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, threaded), FeatureStatus::Ok);
    // The teeth and the bore's tap drill.
    let sweeps = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with("gear_sweep F2 "))
        .count();
    assert_eq!(sweeps, 2);
}

#[test]
fn gears_mesh_with_gears_and_racks() {
    let mut doc = Document::new(MockKernel::default());
    let pinion = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20,
               "face_width": 10, "operation": "new_body"}),
    )
    .unwrap();
    // A 30-tooth gear along the y axis: 50 mm away.
    let gear = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "module": 2, "teeth": 30, "face_width": 10,
               "mesh_with": {"gear": pinion, "angle": "90 deg"}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, gear), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F2.b0");
    assert!(near((min[1] + max[1]) / 2.0, 50.0), "{min:?} {max:?}");
    // A rack below the pinion: its tips towards it, its reference line
    // 20 mm from the axis.
    let rack = add(
        &mut doc,
        json!({"type": "gear", "kind": "rack", "module": 2, "teeth": 10, "height": 12,
               "face_width": 10, "mesh_with": {"gear": pinion, "angle": "-90 deg"},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, rack), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F3.b0");
    assert!(near(max[1], -18.0), "{min:?} {max:?}");
    assert!(near(min[1], -30.0), "{min:?} {max:?}");
    // Different modules do not mesh.
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "module": 3, "teeth": 30, "face_width": 10,
               "mesh_with": {"gear": pinion}, "operation": "new_body"}),
    );
    assert!(message.contains("different modules"), "{message}");
    // A meshed gear takes no plane.
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 30,
               "face_width": 10, "mesh_with": {"gear": pinion}, "operation": "new_body"}),
    );
    assert!(message.contains("takes its plane from it"), "{message}");
    // The derived values of the mesh.
    let values: Value = serde_json::from_str(
        &doc.query(&json!({"query": "gear_values", "uid": gear}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert!(
        (values["centre_distance"].as_f64().unwrap() - 50.0).abs() < 1.0e-9,
        "{values}"
    );
    assert!((values["outside_diameter"].as_f64().unwrap() - 64.0).abs() < 1.0e-9);
}

fn gear_values(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "gear_values", "uid": uid}).to_string())
            .unwrap(),
    )
    .unwrap()
}

#[test]
fn cycloid_gears_mesh_with_cycloid_gears_racks_and_rings() {
    let mut doc = Document::new(MockKernel::default());
    // A cycloid spur gear (mitcad#2607): 20 teeth of module 2, the default
    // rolling circles 7.5 modules across.
    let pinion = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "cycloid", "plane": "xy", "module": 2,
               "teeth": 20, "face_width": 10, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, pinion), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F1.b0");
    assert!(near(max[0], 22.0) && near(min[0], -22.0), "{min:?} {max:?}");
    let values = gear_values(&doc, pinion);
    assert_eq!(values["tooth_form"], json!("cycloid"), "{values}");
    assert!(values.get("pressure_angle").is_none(), "{values}");
    assert!(values.get("error").is_none(), "{values}");
    for (key, expected) in [
        ("pitch_diameter", 40.0),
        ("outside_diameter", 44.0),
        ("root_diameter", 35.0),
        ("addendum_rolling_diameter", 15.0),
        ("dedendum_rolling_diameter", 15.0),
    ] {
        assert!(
            (values[key].as_f64().unwrap() - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert_eq!(
        values["computed"],
        json!(["addendum_rolling_diameter", "dedendum_rolling_diameter"]),
        "{values}"
    );
    assert!(values["section_area"].as_f64().unwrap() > 0.0, "{values}");

    // A 30-tooth cycloid gear meshes along the y axis, 50 mm away.
    let gear = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "cycloid", "module": 2, "teeth": 30,
               "face_width": 10, "mesh_with": {"gear": pinion, "angle": "90 deg"},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, gear), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F2.b0");
    assert!(near((min[1] + max[1]) / 2.0, 50.0), "{min:?} {max:?}");
    let values = gear_values(&doc, gear);
    assert!(
        (values["centre_distance"].as_f64().unwrap() - 50.0).abs() < 1.0e-9,
        "{values}"
    );
    // A cycloid rack below the pinion, its reference line 20 mm from the
    // axis.
    let rack = add(
        &mut doc,
        json!({"type": "gear", "kind": "rack", "tooth_form": "cycloid", "module": 2, "teeth": 10,
               "height": 12, "face_width": 10, "mesh_with": {"gear": pinion, "angle": "-90 deg"},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, rack), FeatureStatus::Ok);
    let (_, max) = bounds(&doc, "F3.b0");
    assert!(near(max[1], -18.0), "{max:?}");
    // A cycloid ring of 60 teeth and a pinion of 20 inside it: 40 mm apart.
    let ring = add(
        &mut doc,
        json!({"type": "gear", "kind": "ring", "tooth_form": "cycloid", "plane": "xy",
               "center": [300, 0], "module": 2, "teeth": 60, "rim": 5, "face_width": 10,
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, ring), FeatureStatus::Ok);
    let inside = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "cycloid", "module": 2, "teeth": 20,
               "face_width": 10, "mesh_with": {"gear": ring}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, inside), FeatureStatus::Ok);
    let values = gear_values(&doc, inside);
    assert!(
        (values["centre_distance"].as_f64().unwrap() - 40.0).abs() < 1.0e-9,
        "{values}"
    );
    let values = gear_values(&doc, ring);
    assert!(
        (values["inside_diameter"].as_f64().unwrap() - 116.0).abs() < 1.0e-9,
        "{values}"
    );

    // Saved and opened again: the same form.
    let saved = doc.to_json();
    assert!(saved.contains("cycloid"));
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, gear), FeatureStatus::Ok);
    assert_eq!(
        loaded.feature(gear).unwrap().def,
        doc.feature(gear).unwrap().def
    );
    // An involute gear's definition has no tooth form or rolling circles:
    // it is written as before.
    let involute = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "plane": "xy", "center": [0, -200], "module": 2,
               "teeth": 20, "face_width": 10, "operation": "new_body"}),
    )
    .unwrap();
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": involute}).to_string())
            .unwrap(),
    )
    .unwrap();
    let written = feature["def"].to_string();
    assert!(feature["def"]["kind"] == json!("spur"), "{feature}");
    assert!(!written.contains("tooth_form"), "{written}");
    assert!(!written.contains("rolling"), "{written}");
}

#[test]
fn cycloid_gears_refuse_what_their_teeth_do_not_have() {
    let mut doc = Document::new(MockKernel::default());
    let pinion = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "cycloid", "plane": "xy", "module": 2,
               "teeth": 20, "face_width": 10, "operation": "new_body"}),
    )
    .unwrap();
    // An involute gear does not mesh with it.
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "module": 2, "teeth": 30, "face_width": 10,
               "mesh_with": {"gear": pinion}, "operation": "new_body"}),
    );
    assert!(
        message.contains("only with a gear with cycloidal teeth"),
        "{message}"
    );
    // Nor does one whose addendum circle is not the pinion's dedendum circle.
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "cycloid", "module": 2, "teeth": 30,
               "face_width": 10, "addendum_rolling_diameter": 12, "mesh_with": {"gear": pinion},
               "operation": "new_body"}),
    );
    assert!(
        message.contains("the other's dedendum rolling circle"),
        "{message}"
    );
    // A ring too close to its pinion's size fouls it.
    let ring = add(
        &mut doc,
        json!({"type": "gear", "kind": "ring", "tooth_form": "cycloid", "plane": "xy",
               "center": [300, 0], "module": 2, "teeth": 30, "rim": 5, "face_width": 10,
               "operation": "new_body"}),
    )
    .unwrap();
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "cycloid", "module": 2, "teeth": 20,
               "face_width": 10, "mesh_with": {"gear": ring}, "operation": "new_body"}),
    );
    assert!(
        message.contains("by at least the two rolling circles"),
        "{message}"
    );
    // No pressure angle, no profile shift, no bevel gear; an involute gear
    // has no rolling circles.
    for (extra, expected) in [
        (
            json!({"tooth_form": "cycloid", "pressure_angle": "25 deg"}),
            "has no pressure angle",
        ),
        (
            json!({"tooth_form": "cycloid", "profile_shift": 0.2}),
            "has no profile shift",
        ),
        (
            json!({"addendum_rolling_diameter": 15}),
            "has no rolling circles",
        ),
        // Too few teeth for the default circles.
        (
            json!({"tooth_form": "cycloid", "teeth": 8}),
            "dedendum rolling circle",
        ),
    ] {
        let mut gear = json!({"type": "gear", "kind": "spur", "plane": "xy", "center": [0, 200],
                              "module": 2, "teeth": 20, "face_width": 10,
                              "operation": "new_body"});
        for (key, value) in extra.as_object().unwrap() {
            gear[key] = value.clone();
        }
        let message = rejected(&mut doc, gear);
        assert!(message.contains(expected), "{message}");
    }
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "bevel", "tooth_form": "cycloid", "plane": "xy",
               "module": 2, "teeth": 20, "face_width": 8, "operation": "new_body"}),
    );
    assert!(
        message.contains("a bevel gear has involute teeth"),
        "{message}"
    );
}

fn number(values: &Value, key: &str) -> f64 {
    values[key]
        .as_f64()
        .unwrap_or_else(|| panic!("{key}: {values}"))
}

#[test]
fn a_worm_makes_its_wheel_and_meshes_with_wheels() {
    let mut doc = Document::new(MockKernel::default());
    // A worm of one start (mitcad#2607), axial module 2, the lead angle of a
    // diameter factor of 10: pitch diameter 20, 40 long along z; its pair
    // makes a wheel of 30 teeth beside it along x, 40 mm from its axis.
    let worm = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "module": 2, "teeth": 1,
               "lead_angle": 0.09966865249116204, "face_width": 40, "pair": true,
               "mate_teeth": 30, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, worm), FeatureStatus::Ok);
    // Its section (one thread: 4 curves) twisted a turn per lead (2 pi):
    // 40 radians over its 40 mm.
    let sweeps = specs(&doc);
    let twist = sweeps
        .iter()
        .find(|s| s.contains("curves 4 "))
        .and_then(|s| s.rsplit("twist ").next())
        .and_then(|t| t.trim().parse::<f64>().ok())
        .unwrap_or_else(|| panic!("{sweeps:?}"));
    assert!((twist - 40.0).abs() < 1.0e-9, "{sweeps:?}");
    let values = gear_values(&doc, worm);
    assert!(values.get("error").is_none(), "{values}");
    let tip = 10.0 + 2.0 * 0.09966865249116204f64.cos();
    for (key, expected) in [
        ("module", 2.0),
        ("pitch_diameter", 20.0),
        ("diameter_factor", 10.0),
        ("outside_diameter", 2.0 * tip),
        ("lead", 2.0 * std::f64::consts::PI),
        ("mate_pitch_diameter", 60.0),
        ("centre_distance", 40.0),
        ("ratio", 30.0),
        ("mate_face_width", tip),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert_eq!(values["computed"], json!(["mate_face_width"]), "{values}");
    // The worm: the outside radius across, 40 along z.
    let (min, max) = bounds(&doc, "F1.b0");
    assert!(
        near(max[0], tip) && near(min[2], 0.0) && near(max[2], 40.0),
        "{min:?} {max:?}"
    );
    // The wheel: its axis along y through (40, 0, 20), its middle plane
    // through the worm's axis.
    let (min, max) = bounds(&doc, "F1.b1");
    assert!(
        near(min[1], -tip / 2.0) && near(max[1], tip / 2.0),
        "{min:?} {max:?}"
    );

    // A wheel of its own and a worm meshing it, at 0 degrees: the worm's
    // axis along y, 40 mm from the wheel's, through the wheel's middle.
    let wheel = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm_wheel", "plane": "xy", "center": [200, 0], "module": 2,
               "teeth": 30, "lead_angle": 0.09966865249116204, "face_width": 12,
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, wheel), FeatureStatus::Ok);
    let meshing = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "module": 2, "teeth": 1,
               "lead_angle": 0.09966865249116204, "face_width": 40,
               "mesh_with": {"gear": wheel, "angle": 0}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, meshing), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F3.b0");
    assert!(near(min[1], -20.0) && near(max[1], 20.0), "{min:?} {max:?}");
    assert!(min[0] > 220.0 && max[0] < 260.0, "{min:?} {max:?}");
    let values = gear_values(&doc, meshing);
    assert!(
        (number(&values, "centre_distance") - 40.0).abs() < 1.0e-9,
        "{values}"
    );
    assert!((number(&values, "ratio") - 30.0).abs() < 1.0e-9, "{values}");

    // A left-handed worm of two starts and a wheel meshing it at 90
    // degrees: the wheel's axis along -x, its middle plane through the
    // worm's axis.
    let two = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "center": [0, 300], "module": 2,
               "teeth": 2, "lead_angle": "11 deg", "left_handed": true, "face_width": 30,
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, two), FeatureStatus::Ok);
    let driven = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm_wheel", "module": 2, "teeth": 40,
               "lead_angle": "11 deg", "left_handed": true, "face_width": 10,
               "mesh_with": {"gear": two, "angle": "90 deg"}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, driven), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F5.b0");
    assert!(near(min[0], -5.0) && near(max[0], 5.0), "{min:?} {max:?}");
    let values = gear_values(&doc, driven);
    let r1 = 2.0 / 11f64.to_radians().tan();
    assert!(
        (number(&values, "centre_distance") - (r1 + 40.0)).abs() < 1.0e-9,
        "{values}"
    );
    assert!((number(&values, "lead_angle") - 11f64.to_radians()).abs() < 1.0e-12);
}

#[test]
fn worms_and_wheels_refuse_what_does_not_mesh() {
    let mut doc = Document::new(MockKernel::default());
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "module": 2, "teeth": 1,
               "face_width": 40, "operation": "new_body"}),
    );
    assert!(message.contains("a worm needs a lead angle"), "{message}");
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "module": 2, "teeth": 9,
               "lead_angle": "20 deg", "face_width": 40, "operation": "new_body"}),
    );
    assert!(
        message.contains("starts must be a whole number"),
        "{message}"
    );
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "worm_wheel", "plane": "xy", "module": 2, "teeth": 30,
               "lead_angle": "5 deg", "helix_angle": "5 deg", "face_width": 10,
               "operation": "new_body"}),
    );
    assert!(
        message.contains("its lead angle gives its threads"),
        "{message}"
    );
    let worm = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "module": 2, "teeth": 1,
               "lead_angle": "5 deg", "face_width": 40, "operation": "new_body"}),
    )
    .unwrap();
    for (gear, expected) in [
        (
            json!({"kind": "spur", "teeth": 30}),
            "a worm meshes only with a worm wheel",
        ),
        (
            json!({"kind": "worm_wheel", "teeth": 30, "lead_angle": "6 deg"}),
            "lead angle must be the worm's",
        ),
        (
            json!({"kind": "worm_wheel", "teeth": 30, "lead_angle": "5 deg", "left_handed": true}),
            "need the same hand",
        ),
    ] {
        let mut def = json!({"type": "gear", "module": 2, "face_width": 10,
                             "mesh_with": {"gear": worm}, "operation": "new_body"});
        for (key, value) in gear.as_object().unwrap() {
            def[key] = value.clone();
        }
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{message}");
    }
    // The worm's pair needs the wheel's teeth.
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "center": [0, 100], "module": 2,
               "teeth": 1, "lead_angle": "5 deg", "face_width": 40, "pair": true,
               "operation": "new_body"}),
    );
    assert!(message.contains("needs the wheel's teeth"), "{message}");
}

#[test]
fn a_crown_gear_makes_its_pinion_and_meshes_with_spur_gears() {
    let mut doc = Document::new(MockKernel::default());
    // A crown gear of 40 teeth (mitcad#2607), module 2, for a pinion of 20
    // teeth, its teeth 4 mm along the radius on a rim of 5; its pair makes
    // the pinion along x, its axis at the rim, the dedendum and its pitch
    // radius above the back: 5 + 2.5 + 20.
    let crown = add(
        &mut doc,
        json!({"type": "gear", "kind": "crown", "plane": "xy", "module": 2, "teeth": 40,
               "mate_teeth": 20, "face_width": 4, "rim": 5, "pair": true,
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, crown), FeatureStatus::Ok);
    // A tooth lofted at a time.
    let lofts = specs(&doc)
        .iter()
        .filter(|s| s.starts_with("gear_loft "))
        .count();
    assert_eq!(lofts, 40);
    let values = gear_values(&doc, crown);
    assert!(values.get("error").is_none(), "{values}");
    for (key, expected) in [
        ("pitch_diameter", 80.0),
        ("mate_teeth", 20.0),
        ("mate_pitch_diameter", 40.0),
        ("ratio", 2.0),
        ("mate_axis_height", 27.5),
        ("height", 9.5),
        ("mate_face_width", 8.0),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert_eq!(values["computed"], json!(["mate_face_width"]), "{values}");
    // The teeth 4 mm along the radius, from about the pitch circle.
    let (inside, outside) = (
        number(&values, "inside_diameter"),
        number(&values, "outside_diameter"),
    );
    assert!((outside - inside - 8.0).abs() < 1.0e-9, "{values}");
    assert!(inside > 78.0 && inside < 84.0, "{values}");
    assert!(number(&values, "max_face_width") > 4.0, "{values}");
    // The pinion: 8 wide along x, centred on the teeth, its axis 27.5 up.
    // (y and z within 0.5 mm only: a pair's mate keeps no frame, so its axis
    // is read from the box round its teeth.)
    let (min, max) = bounds(&doc, "F1.b1");
    assert!(near(max[0] - min[0], 8.0), "{min:?} {max:?}");
    assert!(
        ((min[0] + max[0]) / 2.0 - (inside + outside) / 4.0).abs() < 1.0e-6,
        "{min:?} {max:?}"
    );
    assert!(
        ((min[2] + max[2]) / 2.0 - 27.5).abs() < 0.5,
        "{min:?} {max:?}"
    );
    assert!(((min[1] + max[1]) / 2.0).abs() < 0.5, "{min:?} {max:?}");

    // A crown gear of its own and a spur pinion meshing it at 90 degrees:
    // the pinion's axis along y over the crown's teeth.
    let alone = add(
        &mut doc,
        json!({"type": "gear", "kind": "crown", "plane": "xy", "center": [300, 0], "module": 2,
               "teeth": 30, "mate_teeth": 15, "face_width": 2, "rim": 4, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, alone), FeatureStatus::Ok);
    let pinion = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "module": 2, "teeth": 15, "face_width": 6,
               "mesh_with": {"gear": alone, "angle": "90 deg"}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, pinion), FeatureStatus::Ok);
    let (min, max) = bounds(&doc, "F3.b0");
    assert!(near(max[1] - min[1], 6.0), "{min:?} {max:?}");
    // Its axis 4 + 2.5 + 15 above the crown's back.
    let (origin, _) = mount(&doc, pinion, "gear");
    assert!(
        near(origin[0], 300.0) && near(origin[2], 21.5),
        "{origin:?}"
    );
    let values = gear_values(&doc, pinion);
    assert!(
        (number(&values, "pitch_plane_distance") - 15.0).abs() < 1.0e-9,
        "{values}"
    );
    assert!((number(&values, "ratio") - 2.0).abs() < 1.0e-9, "{values}");
    assert!(values.get("centre_distance").is_none(), "{values}");
}

#[test]
fn crown_gears_refuse_what_does_not_mesh() {
    let mut doc = Document::new(MockKernel::default());
    let crown = |extra: Value| {
        let mut def = json!({"type": "gear", "kind": "crown", "plane": "xy", "module": 2,
                             "teeth": 40, "mate_teeth": 20, "face_width": 4, "rim": 5,
                             "operation": "new_body"});
        for (key, value) in extra.as_object().unwrap() {
            if value.is_null() {
                def.as_object_mut().unwrap().remove(key);
            } else {
                def[key] = value.clone();
            }
        }
        def
    };
    for (extra, expected) in [
        (
            json!({"mate_teeth": null}),
            "a crown gear needs its pinion's number of teeth",
        ),
        (
            json!({"rim": null}),
            "a crown gear needs a rim thickness below its teeth",
        ),
        (json!({"teeth": 20}), "needs more teeth than its pinion"),
        (json!({"face_width": 20}), "make the face width at most"),
        (
            json!({"helix_angle": "10 deg"}),
            "a crown gear has no helix angle",
        ),
        (
            json!({"profile_shift": 0.2}),
            "a crown gear has no profile shift",
        ),
        (
            json!({"tooth_form": "cycloid", "pressure_angle": null}),
            "a crown gear has involute teeth",
        ),
        (
            json!({"teeth": 40, "mate_teeth": 6, "face_width": 1}),
            "has no room for its teeth",
        ),
    ] {
        let message = rejected(&mut doc, crown(extra));
        assert!(message.contains(expected), "{message}");
    }
    let crown = add(&mut doc, crown(json!({}))).unwrap();
    assert_eq!(status(&doc, crown), FeatureStatus::Ok);
    for (gear, expected) in [
        (
            json!({"kind": "helical", "teeth": 20, "helix_angle": "10 deg"}),
            "a crown gear meshes only with a spur gear",
        ),
        (
            json!({"kind": "spur", "teeth": 18}),
            "made for a pinion of 20 teeth",
        ),
        (
            json!({"kind": "spur", "teeth": 20, "pressure_angle": "25 deg"}),
            "different pressure angles do not mesh",
        ),
        (
            json!({"kind": "spur", "teeth": 20, "profile_shift": 0.3}),
            "a crown gear's pinion has no profile shift",
        ),
    ] {
        let mut def = json!({"type": "gear", "module": 2, "face_width": 10,
                             "mesh_with": {"gear": crown}, "operation": "new_body"});
        for (key, value) in gear.as_object().unwrap() {
            def[key] = value.clone();
        }
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{message}");
    }
}

/// The bounds of all of a feature's bodies: the mock kernel's union keeps
/// a lantern gear's discs and pins as solids of their own, each a body.
fn feature_bounds(doc: &Document<MockKernel>, uid: FeatureUid) -> ([f64; 3], [f64; 3]) {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for body in doc.bodies().iter().filter(|b| b.uid.feature == uid) {
        let b = body.shape.bounds.expect("bounds");
        min = std::array::from_fn(|i| min[i].min(b.min[i]));
        max = std::array::from_fn(|i| max[i].max(b.max[i]));
    }
    (min, max)
}

#[test]
fn a_lantern_gear_meshes_with_its_driver() {
    let mut doc = Document::new(MockKernel::default());
    // A lantern gear of 10 pins of module 2 (mitcad#2607): pins of half the
    // pitch across (pi mm) on its pitch circle of 20, 10 long between two
    // discs as thick as a pin, a module outside the pins.
    let lantern = add(
        &mut doc,
        json!({"type": "gear", "kind": "lantern", "plane": "xy", "module": 2, "teeth": 10,
               "face_width": 10, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, lantern), FeatureStatus::Ok);
    let pi = std::f64::consts::PI;
    let values = gear_values(&doc, lantern);
    assert!(values.get("error").is_none(), "{values}");
    assert!(values.get("pressure_angle").is_none(), "{values}");
    for (key, expected) in [
        ("pins", 10.0),
        ("pitch_diameter", 20.0),
        ("pin_diameter", pi),
        ("inside_diameter", 20.0 - pi),
        ("outside_diameter", 24.0 + pi),
        ("rim", pi),
        ("length", 10.0 + 2.0 * pi),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert_eq!(
        values["computed"],
        json!(["pin_diameter", "rim"]),
        "{values}"
    );
    // Two discs and ten pins, the discs below the plane and beyond the pins.
    let sweeps = specs(&doc)
        .iter()
        .filter(|s| s.starts_with("gear_sweep F1 "))
        .count();
    assert_eq!(sweeps, 12);
    let (min, max) = feature_bounds(&doc, lantern);
    assert!(
        near(min[2], -pi) && near(max[2], 10.0 + pi),
        "{min:?} {max:?}"
    );
    assert!(near(max[0], 12.0 + pi / 2.0), "{min:?} {max:?}");

    // Its driver of 30 teeth meshing it at the centre distance 30 + 10.
    let driver = add(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "lantern", "module": 2, "teeth": 30,
               "mate_teeth": 10, "face_width": 10, "mesh_with": {"gear": lantern},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, driver), FeatureStatus::Ok);
    let (origin, _) = mount(&doc, driver, "gear");
    assert!(near(origin[0], 40.0) && near(origin[1], 0.0), "{origin:?}");
    let (min, max) = bounds(&doc, "F2.b0");
    assert!(near(min[2], 0.0) && near(max[2], 10.0), "{min:?} {max:?}");
    let values = gear_values(&doc, driver);
    assert!(values.get("error").is_none(), "{values}");
    assert_eq!(values["tooth_form"], json!("lantern"), "{values}");
    assert!(values.get("pressure_angle").is_none(), "{values}");
    for (key, expected) in [
        ("pitch_diameter", 60.0),
        ("mate_teeth", 10.0),
        ("mate_pitch_diameter", 20.0),
        ("pin_diameter", pi),
        ("centre_distance", 40.0),
        ("ratio", 10.0 / 30.0),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    // Teeth out to where they are a quarter module wide, in contact more
    // than a pitch; the roots a quarter module below a pin.
    assert!(number(&values, "contact_ratio") > 1.0, "{values}");
    let outside = number(&values, "outside_diameter");
    assert!(outside > 64.0 && outside < 68.0, "{values}");
    assert!(
        (number(&values, "root_diameter") - (60.0 - pi - 1.0)).abs() < 1.0e-9,
        "{values}"
    );
    assert_eq!(values["computed"], json!(["pin_diameter"]), "{values}");

    // A lantern gear meshing a driver: beside it at its angle.
    let other = add(
        &mut doc,
        json!({"type": "gear", "kind": "lantern", "module": 2, "teeth": 10, "face_width": 12,
               "rim": 3, "mesh_with": {"gear": driver, "angle": "90 deg"},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, other), FeatureStatus::Ok);
    let (origin, _) = mount(&doc, other, "gear");
    assert!(near(origin[0], 40.0) && near(origin[1], 40.0), "{origin:?}");
    let (min, max) = feature_bounds(&doc, other);
    assert!(near(min[2], -3.0) && near(max[2], 15.0), "{min:?} {max:?}");
    let values = gear_values(&doc, other);
    assert!(
        (number(&values, "centre_distance") - 40.0).abs() < 1.0e-9,
        "{values}"
    );
}

#[test]
fn lantern_gears_refuse_what_does_not_mesh() {
    let mut doc = Document::new(MockKernel::default());
    let with = |base: Value, extra: Value| {
        let mut def = base;
        for (key, value) in extra.as_object().unwrap() {
            if value.is_null() {
                def.as_object_mut().unwrap().remove(key);
            } else {
                def[key] = value.clone();
            }
        }
        def
    };
    let lantern = json!({"type": "gear", "kind": "lantern", "plane": "xy", "module": 2,
                         "teeth": 10, "face_width": 10, "operation": "new_body"});
    let driver = json!({"type": "gear", "kind": "spur", "tooth_form": "lantern", "plane": "xy",
                        "center": [200, 0], "module": 2, "teeth": 30, "mate_teeth": 10,
                        "face_width": 10, "operation": "new_body"});
    for (def, expected) in [
        (
            with(lantern.clone(), json!({"backlash": 0.1})),
            "a lantern gear takes no backlash",
        ),
        (
            with(lantern.clone(), json!({"pressure_angle": "20 deg"})),
            "a lantern gear has no pressure angle",
        ),
        (
            with(lantern.clone(), json!({"pin_diameter": 6.5})),
            "the pins touch each other",
        ),
        (
            with(lantern.clone(), json!({"tooth_form": "cycloid"})),
            "a lantern gear has pins: it takes no tooth form",
        ),
        (
            with(lantern.clone(), json!({"teeth": 4})),
            "at least 5 pins",
        ),
        (
            with(driver.clone(), json!({"mate_teeth": null})),
            "needs the number of pins of the lantern gear it drives",
        ),
        (
            with(
                driver.clone(),
                json!({"kind": "helical", "helix_angle": "10 deg"}),
            ),
            "lantern teeth are for a spur gear",
        ),
        (
            with(driver.clone(), json!({"teeth": 12, "mate_teeth": 6})),
            "less than a pitch",
        ),
        (
            with(driver.clone(), json!({"pin_diameter": 5.5})),
            "the pins are too thick",
        ),
        (
            with(driver.clone(), json!({"profile_shift": 0.2})),
            "a gear with lantern teeth has no profile shift",
        ),
        (
            json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20,
                   "face_width": 10, "pin_diameter": 3, "operation": "new_body"}),
            "a spur gear has no pin diameter",
        ),
    ] {
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{message}");
    }
    let made = add(&mut doc, lantern.clone()).unwrap();
    assert_eq!(status(&doc, made), FeatureStatus::Ok);
    let meshing = |extra: Value| {
        let placed = with(
            driver.clone(),
            json!({"plane": null, "center": null, "mesh_with": {"gear": made}}),
        );
        with(placed, extra)
    };
    for (def, expected) in [
        (
            meshing(json!({"mate_teeth": 8})),
            "made for a lantern gear of 8 pins",
        ),
        (
            meshing(json!({"face_width": 12})),
            "no wider than the lantern gear's pins",
        ),
        (meshing(json!({"pin_diameter": 3})), "made for pins of 3 mm"),
        (
            meshing(json!({"module": 1, "teeth": 60})),
            "of different modules do not mesh",
        ),
        (
            meshing(json!({"tooth_form": null, "mate_teeth": null, "teeth": 20})),
            "a lantern gear meshes only with a spur gear with lantern teeth",
        ),
        (
            json!({"type": "gear", "kind": "lantern", "module": 2, "teeth": 10, "face_width": 10,
                   "mesh_with": {"gear": made}, "operation": "new_body"}),
            "two lantern gears do not mesh",
        ),
    ] {
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{message}");
    }
    // A driver's tips reach into a lantern gear's bore: a lantern gear of
    // 20 pins of 1 mm with a bore of 16 mm, its driver of 100 teeth
    // reaching within 7.81 mm of its axis.
    let bored = add(
        &mut doc,
        json!({"type": "gear", "kind": "lantern", "plane": "xy", "center": [0, 300], "module": 1,
               "teeth": 20, "face_width": 10, "bore": {"type": "plain", "diameter": 16},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, bored), FeatureStatus::Ok);
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "spur", "tooth_form": "lantern", "module": 1, "teeth": 100,
               "mate_teeth": 20, "face_width": 10, "mesh_with": {"gear": bored},
               "operation": "new_body"}),
    );
    assert!(
        message.contains("the driver's tips reach into the lantern gear's bore"),
        "{message}"
    );
}

#[test]
fn a_hypocycloid_disc_rolls_in_its_pin_ring() {
    let mut doc = Document::new(MockKernel::default());
    let pi = std::f64::consts::PI;
    // A hypocycloid disc of 11 lobes (mitcad#2607) for 12 pins of module 2
    // on a pin circle of 24: pins of half the pitch across (pi mm), the
    // eccentricity 0.35 modules (0.7), 8 wide, six output holes worked out;
    // its pair makes a pin ring of its own, a pin's diameter thick outside
    // the pins.
    let disc = add(
        &mut doc,
        json!({"type": "gear", "kind": "hypocycloid_disc", "plane": "xy", "module": 2, "teeth": 11,
               "face_width": 8, "output_holes": 6, "pair": true, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, disc), FeatureStatus::Ok);
    let values = gear_values(&doc, disc);
    assert!(values.get("error").is_none(), "{values}");
    assert!(values.get("pressure_angle").is_none(), "{values}");
    // The holes 0.55 of the way out to a module inside the valleys, each
    // 0.7 of the room between neighbours there (the output pin and twice
    // the eccentricity).
    let outer = 12.0 - 0.7 - pi / 2.0 - 2.0;
    for (key, expected) in [
        ("lobes", 11.0),
        ("pins", 12.0),
        ("pin_circle_diameter", 24.0),
        ("pin_diameter", pi),
        ("eccentricity", 0.7),
        ("outside_diameter", 25.4 - pi),
        ("root_diameter", 22.6 - pi),
        ("ratio", 11.0),
        ("centre_distance", 0.7),
        ("rim", pi),
        ("mate_outside_diameter", 24.0 + 3.0 * pi),
        ("output_holes", 6.0),
        ("output_circle_diameter", 1.1 * outer),
        ("output_hole_diameter", 0.385 * outer),
        ("output_pin_diameter", 0.385 * outer - 1.4),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert_eq!(
        values["computed"],
        json!([
            "pin_diameter",
            "eccentricity",
            "output_circle_diameter",
            "output_pin_diameter",
            "rim"
        ]),
        "{values}"
    );
    // The disc's 22 flanks and 6 holes, the ring's outside and its 12 pins
    // and 12 seats, each swept 8 along z.
    let sweeps: Vec<String> = specs(&doc)
        .into_iter()
        .filter(|s| s.starts_with("gear_sweep F1 "))
        .collect();
    assert_eq!(sweeps.len(), 2, "{sweeps:?}");
    assert!(
        sweeps[0].ends_with("curves 28 from 0 length 8 twist 0"),
        "{sweeps:?}"
    );
    assert!(
        sweeps[1].ends_with("curves 25 from 0 length 8 twist 0"),
        "{sweeps:?}"
    );
    // The ring's centre 0.7 back along the valley before lobe 1 (lobe 1's
    // tip on x), its outside 12 + pi / 2 + pi in radius.
    let (min, max) = feature_bounds(&doc, disc);
    let half = pi / 11.0;
    let centre = [-0.7 * half.cos(), 0.7 * half.sin()];
    let outside = 12.0 + 1.5 * pi;
    assert!(
        ((min[0] + max[0]) / 2.0 - centre[0]).abs() < 1.0e-9
            && ((min[1] + max[1]) / 2.0 - centre[1]).abs() < 1.0e-9,
        "{min:?} {max:?}"
    );
    assert!(near(max[0] - min[0], 2.0 * outside), "{min:?} {max:?}");
    assert!(near(min[2], 0.0) && near(max[2], 8.0), "{min:?} {max:?}");

    // A disc alone at (100, 0) and a lantern gear of its 12 pins meshing
    // it at 90 degrees: the lantern gear's centre 0.7 along y from the
    // disc's.
    let alone = add(
        &mut doc,
        json!({"type": "gear", "kind": "hypocycloid_disc", "plane": "xy", "center": [100, 0],
               "module": 2, "teeth": 11, "face_width": 8, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, alone), FeatureStatus::Ok);
    let ring = add(
        &mut doc,
        json!({"type": "gear", "kind": "lantern", "module": 2, "teeth": 12, "face_width": 10,
               "mesh_with": {"gear": alone, "angle": "90 deg"}, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, ring), FeatureStatus::Ok);
    let (min, max) = feature_bounds(&doc, ring);
    assert!(
        ((min[0] + max[0]) / 2.0 - 100.0).abs() < 1.0e-9
            && ((min[1] + max[1]) / 2.0 - 0.7).abs() < 1.0e-9,
        "{min:?} {max:?}"
    );
    assert!(
        near(min[2], -pi) && near(max[2], 10.0 + pi),
        "{min:?} {max:?}"
    );
    let values = gear_values(&doc, ring);
    assert!(values.get("error").is_none(), "{values}");
    assert!(
        (number(&values, "centre_distance") - 0.7).abs() < 1.0e-9,
        "{values}"
    );
    assert!((number(&values, "ratio") - 11.0).abs() < 1.0e-9, "{values}");
    // No motion link: the disc's centre circles the ring's axis.
    let link: Value = serde_json::from_str(
        &doc.query(&json!({"query": "gear_link", "gear": ring}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert!(
        link["reason"]
            .as_str()
            .is_some_and(|r| r.contains("is not linked to its pin ring")),
        "{link}"
    );

    // A lantern gear at (0, 200) and a disc meshing it at 0 degrees: the
    // disc's centre 0.7 along x from the lantern gear's.
    let lantern = add(
        &mut doc,
        json!({"type": "gear", "kind": "lantern", "plane": "xy", "center": [0, 200], "module": 2,
               "teeth": 12, "face_width": 10, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, lantern), FeatureStatus::Ok);
    let meshed = add(
        &mut doc,
        json!({"type": "gear", "kind": "hypocycloid_disc", "module": 2, "teeth": 11,
               "face_width": 10, "backlash": 0.1, "mesh_with": {"gear": lantern},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, meshed), FeatureStatus::Ok);
    let (origin, _) = mount(&doc, meshed, "gear");
    assert!(near(origin[0], 0.7) && near(origin[1], 200.0), "{origin:?}");
    let (min, max) = feature_bounds(&doc, meshed);
    assert!(near(min[2], 0.0) && near(max[2], 10.0), "{min:?} {max:?}");
    let values = gear_values(&doc, meshed);
    assert!(values.get("error").is_none(), "{values}");
    assert!(
        (number(&values, "centre_distance") - 0.7).abs() < 1.0e-9,
        "{values}"
    );
}

#[test]
fn hypocycloid_discs_refuse_what_does_not_roll() {
    let mut doc = Document::new(MockKernel::default());
    let with = |base: Value, extra: Value| {
        let mut def = base;
        for (key, value) in extra.as_object().unwrap() {
            if value.is_null() {
                def.as_object_mut().unwrap().remove(key);
            } else {
                def[key] = value.clone();
            }
        }
        def
    };
    let disc = json!({"type": "gear", "kind": "hypocycloid_disc", "plane": "xy", "center": [0, 400],
                      "module": 2, "teeth": 11, "face_width": 8, "operation": "new_body"});
    for (def, expected) in [
        (
            with(disc.clone(), json!({"tooth_form": "cycloid"})),
            "a hypocycloid disc has lobes: it takes no tooth form",
        ),
        (
            with(disc.clone(), json!({"pressure_angle": "20 deg"})),
            "a hypocycloid disc has no pressure angle",
        ),
        (
            with(disc.clone(), json!({"helix_angle": "10 deg"})),
            "a hypocycloid disc has no helix angle",
        ),
        (
            with(disc.clone(), json!({"mate_teeth": 12})),
            "a hypocycloid disc has no mate",
        ),
        (
            with(disc.clone(), json!({"eccentricity": 1})),
            "less than half the module",
        ),
        (with(disc.clone(), json!({"teeth": 4})), "at least 5 lobes"),
        (
            with(disc.clone(), json!({"teeth": 11.5})),
            "number of lobes must be whole",
        ),
        (
            with(disc.clone(), json!({"pin_diameter": 6.5})),
            "the pins touch each other",
        ),
        (
            with(disc.clone(), json!({"output_circle": 10})),
            "need the number of output holes",
        ),
        (
            with(disc.clone(), json!({"rim": 3})),
            "takes a rim only for the pin ring its pair makes",
        ),
        (
            with(
                disc.clone(),
                json!({"output_holes": 6, "output_circle": 18, "output_pin_diameter": 2}),
            ),
            "the output holes reach the lobes",
        ),
        (
            with(
                disc.clone(),
                json!({"output_holes": 6, "bore": {"type": "plain", "diameter": 10}}),
            ),
            "the bore reaches the output holes",
        ),
        (
            with(
                disc.clone(),
                json!({"output_holes": 6, "hub": {"diameter": 8, "length": 4}}),
            ),
            "the hub covers the output holes",
        ),
        (
            json!({"type": "gear", "kind": "spur", "plane": "xy", "module": 2, "teeth": 20,
                   "face_width": 10, "eccentricity": 0.5, "operation": "new_body"}),
            "a spur gear has no eccentricity or output holes",
        ),
    ] {
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{expected}: {message}");
    }
    let made = add(&mut doc, disc.clone()).unwrap();
    assert_eq!(status(&doc, made), FeatureStatus::Ok);
    let paired = add(
        &mut doc,
        with(disc.clone(), json!({"center": [200, 400], "pair": true})),
    )
    .unwrap();
    assert_eq!(status(&doc, paired), FeatureStatus::Ok);
    let lantern = json!({"type": "gear", "kind": "lantern", "module": 2, "teeth": 12,
                         "face_width": 10, "mesh_with": {"gear": made}, "operation": "new_body"});
    for (def, expected) in [
        (
            json!({"type": "gear", "kind": "spur", "module": 2, "teeth": 20, "face_width": 8,
                   "mesh_with": {"gear": made}, "operation": "new_body"}),
            "a hypocycloid disc meshes only with a lantern gear",
        ),
        (
            with(lantern.clone(), json!({"teeth": 10})),
            "a hypocycloid disc of 11 lobes rolls in 12 pins, the lantern gear has 10",
        ),
        (
            with(lantern.clone(), json!({"pin_diameter": 3})),
            "the disc's lobes are made for pins of",
        ),
        (
            with(lantern.clone(), json!({"face_width": 6})),
            "the disc must be no wider than the lantern gear's pins",
        ),
        (
            with(lantern.clone(), json!({"module": 1, "teeth": 24})),
            "of different modules do not mesh",
        ),
        (
            with(
                disc.clone(),
                json!({"plane": null, "center": null, "mesh_with": {"gear": made}}),
            ),
            "two hypocycloid discs do not mesh",
        ),
        (
            with(lantern.clone(), json!({"mesh_with": {"gear": paired}})),
            "makes a pin ring of its own",
        ),
    ] {
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{expected}: {message}");
    }
}

#[test]
fn a_spiral_bevel_gear_makes_its_mate() {
    let mut doc = Document::new(MockKernel::default());
    // A spiral bevel gear of 20 teeth (mitcad#2607), module 2, for a mate of
    // 30 at 90 degrees, 8 wide, the spiral 35 degrees left-handed: its
    // teeth on the spherical involute, lofted through sections, and cut by
    // the blank; its pair makes the mate the same way. That the mate is
    // right-handed is not seen here (the mock keeps no sections):
    // `cli.gears_spiral_bevel` checks that the real pair does not interfere.
    let gear = add(
        &mut doc,
        json!({"type": "gear", "kind": "bevel", "plane": "xy", "module": 2, "teeth": 20,
               "mate_teeth": 30, "face_width": 8, "spiral_angle": "35 deg", "left_handed": true,
               "pair": true, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, gear), FeatureStatus::Ok);
    let count = |prefix: &str| specs(&doc).iter().filter(|s| s.starts_with(prefix)).count();
    assert_eq!(count("gear_loft F1 "), 2, "{:?}", specs(&doc));
    assert_eq!(count("gear_cone F1 "), 2, "{:?}", specs(&doc));
    let _ = bounds(&doc, "F1.b1");
    let values = gear_values(&doc, gear);
    assert!(values.get("error").is_none(), "{values}");
    let cone = 20f64.hypot(30.0);
    for (key, expected) in [
        ("pitch_diameter", 40.0),
        ("pitch_angle", (20f64 / 30.0).atan()),
        ("cone_distance", cone),
        ("mean_cone_distance", cone - 4.0),
        ("ratio", 1.5),
        ("spiral_angle", 35f64.to_radians()),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert_eq!(values["hand"], json!("left"), "{values}");
    assert_eq!(
        values["tooth_form"],
        json!("spherical_involute"),
        "{values}"
    );
    // Written as given: the spiral and its hand, no tooth form (a spiral's
    // teeth are on the spherical involute).
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": gear}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert!(!feature["def"]["spiral_angle"].is_null(), "{feature}");
    assert_eq!(feature["def"]["left_handed"], json!(true), "{feature}");
    assert!(feature["def"].get("tooth_form").is_none(), "{feature}");
}

#[test]
fn bevel_gears_keep_their_tooth_form() {
    let mut doc = Document::new(MockKernel::default());
    // A bevel gear without a tooth form keeps the involute form on its
    // back cone (the designs saved before mitcad#2607): its outside
    // diameter m (z + 2 cos(delta)).
    let old = add(
        &mut doc,
        json!({"type": "gear", "kind": "bevel", "plane": "xy", "module": 2, "teeth": 20,
               "face_width": 8, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, old), FeatureStatus::Ok);
    let values = gear_values(&doc, old);
    assert!(values.get("tooth_form").is_none(), "{values}");
    assert!(values.get("spiral_angle").is_none(), "{values}");
    let tredgold = 40.0 + 4.0 * std::f64::consts::FRAC_1_SQRT_2;
    assert!(
        (number(&values, "outside_diameter") - tredgold).abs() < 1.0e-9,
        "{values}"
    );
    // On the spherical involute: the tips where the tip cone meets the back
    // cone, R_e (sin(delta) + cos(delta) tan(m / R_e)) from the axis.
    let spherical = add(
        &mut doc,
        json!({"type": "gear", "kind": "bevel", "tooth_form": "spherical_involute", "plane": "xy",
               "center": [0, 200], "module": 2, "teeth": 20, "face_width": 8, "pair": true,
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, spherical), FeatureStatus::Ok);
    let values = gear_values(&doc, spherical);
    assert_eq!(
        values["tooth_form"],
        json!("spherical_involute"),
        "{values}"
    );
    let re = 20.0 * 2f64.sqrt();
    let outside = 40.0 + 40.0 * (2.0 / re).tan();
    assert!(
        (number(&values, "outside_diameter") - outside).abs() < 1.0e-9,
        "{values}"
    );
    assert!((number(&values, "ratio") - 1.0).abs() < 1.0e-12, "{values}");
    let feature: Value = serde_json::from_str(
        &doc.query(&json!({"query": "feature", "uid": spherical}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(
        feature["def"]["tooth_form"],
        json!("spherical_involute"),
        "{feature}"
    );
    // Straight teeth are ruled to the apex: no loft.
    assert!(
        !specs(&doc).iter().any(|s| s.starts_with("gear_loft ")),
        "{:?}",
        specs(&doc)
    );
}

#[test]
fn spiral_and_spherical_teeth_refuse_what_they_do_not_have() {
    let mut doc = Document::new(MockKernel::default());
    let bevel = json!({"type": "gear", "kind": "bevel", "plane": "xy", "module": 2, "teeth": 20,
                       "mate_teeth": 30, "face_width": 8, "operation": "new_body"});
    let with = |extra: Value| {
        let mut def = bevel.clone();
        for (key, value) in extra.as_object().unwrap() {
            def[key] = value.clone();
        }
        def
    };
    for (def, expected) in [
        (
            with(json!({"kind": "spur", "mate_teeth": null, "spiral_angle": "30 deg"})),
            "a spur gear has no spiral angle (a bevel gear has)",
        ),
        (
            with(json!({"kind": "spur", "mate_teeth": null, "tooth_form": "spherical_involute"})),
            "spherical involute teeth are for bevel gears, not for a spur gear",
        ),
        (
            with(json!({"left_handed": true})),
            "a bevel gear has no hand without a spiral angle",
        ),
        (
            with(json!({"spiral_angle": "35 deg", "profile_shift": 0.2})),
            "a spiral bevel gear has no profile shift",
        ),
        (
            with(json!({"tooth_form": "spherical_involute", "profile_shift": 0.2})),
            "a bevel gear with spherical involute teeth has no profile shift",
        ),
        (
            with(json!({"spiral_angle": "61 deg"})),
            "the spiral angle must be at least 0 and less than 60 degrees",
        ),
        (
            with(json!({"spiral_angle": "35 deg", "helix_angle": "20 deg"})),
            "a bevel gear has no helix angle",
        ),
    ] {
        let mut def = def;
        if def["mate_teeth"].is_null() {
            def.as_object_mut().unwrap().remove("mate_teeth");
        }
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{expected}: {message}");
    }
}

#[test]
fn a_throated_worm_wheel_wraps_round_its_worm() {
    let mut doc = Document::new(MockKernel::default());
    let lead: f64 = 0.09966865249116204;
    // A worm of one start (mitcad#2607) making a throated wheel of 30
    // teeth: the wheel lofted through its sections.
    let worm = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "plane": "xy", "module": 2, "teeth": 1,
               "lead_angle": lead, "face_width": 40, "pair": true, "mate_teeth": 30,
               "throated": true, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, worm), FeatureStatus::Ok);
    let lofts: Vec<String> = specs(&doc)
        .into_iter()
        .filter(|s| s.starts_with("gear_loft F1 "))
        .collect();
    assert_eq!(lofts, vec!["gear_loft F1 sections 13".to_owned()]);
    let _ = bounds(&doc, "F1.b1");
    // A throated wheel of its own for that worm: its throat 2 (r2 + m_n)
    // across in its middle plane, wider at its faces; the worm 40 mm from
    // its axis.
    let wheel = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm_wheel", "plane": "xy", "center": [200, 0],
               "module": 2, "teeth": 30, "lead_angle": lead, "face_width": 12,
               "throated": true, "mate_teeth": 1, "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, wheel), FeatureStatus::Ok);
    let values = gear_values(&doc, wheel);
    assert!(values.get("error").is_none(), "{values}");
    let normal = 2.0 * lead.cos();
    assert_eq!(values["throated"], json!(true), "{values}");
    for (key, expected) in [
        ("throat_diameter", 2.0 * (30.0 + normal)),
        ("root_diameter", 2.0 * (30.0 - 1.25 * normal)),
        ("throat_radius", 10.0 - normal),
        ("centre_distance", 40.0),
        ("worm_starts", 1.0),
    ] {
        assert!(
            (number(&values, key) - expected).abs() < 1.0e-9,
            "{key}: {values}"
        );
    }
    assert!(number(&values, "outside_diameter") > number(&values, "throat_diameter"));
    // A worm meshing it, as with a plain-face wheel.
    let meshing = add(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "module": 2, "teeth": 1, "lead_angle": lead,
               "face_width": 40, "mesh_with": {"gear": wheel, "angle": 0},
               "operation": "new_body"}),
    )
    .unwrap();
    assert_eq!(status(&doc, meshing), FeatureStatus::Ok);
    // A worm of two starts does not fit it.
    let message = rejected(
        &mut doc,
        json!({"type": "gear", "kind": "worm", "module": 2, "teeth": 2, "lead_angle": lead,
               "face_width": 40, "mesh_with": {"gear": wheel, "angle": "90 deg"},
               "operation": "new_body"}),
    );
    assert!(
        message.contains("made for a worm of 1 starts, the worm has 2"),
        "{message}"
    );
    // Only a worm wheel has a throat, a worm's only for the wheel it
    // makes; the throat round the worm's roots bounds the face width.
    for (def, expected) in [
        (
            json!({"type": "gear", "kind": "spur", "plane": "xy", "center": [0, 300], "module": 2,
                   "teeth": 20, "face_width": 10, "throated": true, "operation": "new_body"}),
            "a spur gear has no throat (a worm wheel has)",
        ),
        (
            json!({"type": "gear", "kind": "worm", "plane": "xy", "center": [0, 300], "module": 2,
                   "teeth": 1, "lead_angle": lead, "face_width": 40, "throated": true,
                   "operation": "new_body"}),
            "only when it makes its wheel",
        ),
        (
            json!({"type": "gear", "kind": "worm_wheel", "plane": "xy", "center": [0, 300],
                   "module": 2, "teeth": 30, "lead_angle": lead, "face_width": 20,
                   "throated": true, "operation": "new_body"}),
            "less than its worm's root diameter",
        ),
        (
            json!({"type": "gear", "kind": "worm_wheel", "plane": "xy", "center": [0, 300],
                   "module": 2, "teeth": 30, "lead_angle": lead, "face_width": 10,
                   "mate_teeth": 1, "operation": "new_body"}),
            "has no mate",
        ),
    ] {
        let message = rejected(&mut doc, def);
        assert!(message.contains(expected), "{expected}: {message}");
    }
}
