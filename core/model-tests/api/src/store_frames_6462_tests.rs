// SPDX-License-Identifier: MIT
//! Designs opened with the result store keep the frames and curves their
//! features gave (mitcad#6462): a joint on a pulley's axis, a belt between
//! two pulleys, a gear drive edited in place, a hub's spline on its shaft's
//! and a Pipe along a moved curve are after a warm open as they were saved.

use std::time::Duration;

use serde_json::{Value, json};

use mitcad_model::features::{SketchPlane, ValueInput};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{FaceName, SegmentKey};
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

use crate::store_tests::{Folder, open};

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// Adds a feature that evaluates.
fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    let uid = doc.add_feature(&def(value), None).unwrap().uid;
    ok(doc, uid);
    uid
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
}

/// Writes the design's results to the folder's store and gives the design
/// as its file has it.
fn saved(doc: &mut Document<MockKernel>, folder: &Folder) -> String {
    doc.set_result_store(Some(folder.store()));
    let report = doc.persist_results(Duration::ZERO);
    assert_eq!(report.failed, 0, "{report:?}");
    doc.to_json()
}

fn restored(doc: &Document<MockKernel>, uid: FeatureUid) -> bool {
    doc.stats().restored.contains(&uid)
}

fn pulley(teeth: u32, center: [f64; 2]) -> Value {
    json!({"type": "pulley", "kind": "toothed", "profile": "gt2_2mm", "plane": "xy",
           "center": center, "teeth": teeth, "belt_width": 6, "operation": "new_body"})
}

/// A joint is evaluated at every open, and reads the frame of the pulley
/// the store gives back; so does a belt's check.
#[test]
fn a_joint_on_a_pulleys_axis_and_a_belt_hold_after_a_warm_open() {
    let folder = Folder::new();
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(
        Some("Pulleys"),
        Transform::translation([30.0, 0.0, 0.0]),
        true,
    )
    .unwrap();
    let small = add(&mut doc, pulley(20, [0.0, 0.0]));
    let large = add(&mut doc, pulley(40, [80.0, 0.0]));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Shaft"), Transform::IDENTITY, false)
        .unwrap();
    let joint = add(
        &mut doc,
        json!({"type": "joint", "kind": "rigid",
               "a": {"occurrence": "O2", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "O1", "geometry": {"mount": format!("{large}:mount(bore)")}}}),
    );
    let placed = |doc: &Document<MockKernel>| [1, 2].map(|o| doc.placement(OccurrenceUid(o)));
    let belt = json!({"query": "belt_check", "pulleys": [small, large]});
    let checked = query(&doc, belt.clone());
    assert_eq!(checked["center_distance"], 80.0, "{checked}");

    let json = saved(&mut doc, &folder);
    let opened = open(&json, Some(folder.store()));
    assert!(restored(&opened, small) && restored(&opened, large));
    ok(&opened, joint);
    assert_eq!(placed(&opened), placed(&doc));
    assert_eq!(query(&opened, belt), checked);
}

/// An edit in place of a drive that changes no gear puts its joints and
/// housing at the frames of the gears the store gave back.
#[test]
fn a_gear_drive_is_edited_after_a_warm_open() {
    let folder = Folder::new();
    let mut doc = Document::new(MockKernel::default());
    let drive = |housing: bool| {
        json!({"type": "crown_drive", "module": 2, "face_width": 4, "pinion_teeth": 20,
               "crown_teeth": 40, "housing": housing})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": drive(false)}),
    );
    let gears: Vec<FeatureUid> = added["members"]
        .as_array()
        .unwrap()
        .iter()
        .map(|member| member["feature"].as_str().unwrap().parse().unwrap())
        .collect();
    assert_eq!(gears.len(), 2, "{added}");

    let json = saved(&mut doc, &folder);
    let mut opened = open(&json, Some(folder.store()));
    for gear in &gears {
        assert!(restored(&opened, *gear), "{gear}");
    }
    let edit = json!({"cmd": "edit_gear_drive", "component": "Crown Drive", "drive": drive(true)});
    let edited = command(&mut opened, edit.clone());
    // As in the design that was not closed.
    assert_eq!(edited["housing"], command(&mut doc, edit)["housing"]);
    assert!(edited["housing"].is_object(), "{edited}");
}

/// A round bar on XY about the origin: its body and side face.
fn bar(doc: &mut Document<MockKernel>, diameter: &str, length: f64) -> (String, String) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let added = doc
        .add_circle(sketch, [0.0, 0.0], &ValueInput::Name(diameter.into()))
        .unwrap();
    let extrude = add(
        doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": added.region}],
               "extent": {"type": "distance", "distance": length}, "operation": "new_body"}),
    );
    let side = FaceName::side(extrude, SegmentKey::closed(added.curves[0]));
    (format!("{extrude}.b0"), side.to_string())
}

/// The kernel finds `face` a hole's wall 25 mm in radius.
fn bore(doc: &Document<MockKernel>, face: &str) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        face.to_owned(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 25.0,
            length: 20.0,
            internal: true,
        },
    );
}

/// The hub turned on its shaft after a warm open: its spline, evaluated
/// again, reads the frame of the shaft's spline.
#[test]
fn a_hubs_spline_finds_its_shafts_after_a_warm_open() {
    let folder = Folder::new();
    let mut doc = Document::new(MockKernel::default());
    for (name, value) in [("shaft_d", "62.5 mm"), ("hub_d", "80 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value}),
        );
    }
    doc.create_component(Some("Shaft"), Transform::IDENTITY, true)
        .unwrap();
    let (shaft, side) = bar(&mut doc, "shaft_d", 40.0);
    let outside = add(
        &mut doc,
        json!({"type": "shaft_spline", "body": shaft, "face": side, "standard": "iso_4156",
               "module": 2.5, "teeth": 24, "fit": "f"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("Hub"), Transform::IDENTITY, true)
        .unwrap();
    let (hub, wall) = bar(&mut doc, "hub_d", 20.0);
    bore(&doc, &wall);
    let inside = add(
        &mut doc,
        json!({"type": "shaft_spline", "body": hub, "face": wall, "mate": outside,
               "mate_link": {"source": "O1", "target": "O2"}}),
    );

    let json = saved(&mut doc, &folder);
    let mut opened = Document::from_json(&json, MockKernel::default()).unwrap();
    bore(&opened, &wall);
    opened.set_result_store(Some(folder.store()));
    opened.recompute();
    assert!(restored(&opened, outside) && restored(&opened, inside));
    let turned = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], 0.5).unwrap();
    opened
        .set_occurrence_transform(OccurrenceUid(2), turned, false)
        .unwrap();
    assert!(opened.stats().evaluated.contains(&inside));
    ok(&opened, inside);
}

/// A curve a Move moved is drawn where the Move put it after a warm open,
/// not at its old place, and a Pipe along it is made again.
#[test]
fn a_pipe_follows_a_moved_curve_after_a_warm_open() {
    let folder = Folder::new();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "width", "expression": "2 mm"}),
    );
    // Half a circle rising 5 mm.
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "10*cos(t)", "y": "10*sin(t)", "z": "5*t/PI",
               "start": 0, "end": "PI"}),
    );
    let moved = add(
        &mut doc,
        json!({"type": "move", "bodies": [], "curves": [curve],
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 7}}),
    );
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": moved}, "size": "width",
               "operation": "new_body"}),
    );
    let drawn = doc.feature_curves();
    assert_eq!(drawn.iter().map(|c| c.uid).collect::<Vec<_>>(), [moved]);

    let json = saved(&mut doc, &folder);
    let mut opened = open(&json, Some(folder.store()));
    assert_eq!(opened.feature_curves(), drawn);
    assert!(restored(&opened, pipe));
    opened.set_parameter("width", 3.0).unwrap();
    assert!(opened.stats().evaluated.contains(&pipe));
    ok(&opened, pipe);
}

/// A Rebuild Surface is not computed again at an open, and its panel, opened
/// after a warm open, still tells the control points (mitcad#6976).
#[test]
fn a_rebuilt_surface_keeps_its_readout_after_a_warm_open() {
    let folder = Folder::new();
    let mut b = mitcad_model::test_support::block();
    add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": b.sketch, "region": b.region}],
               "extent": {"type": "distance", "distance": 10}, "operation": "new_body",
               "surface": true}),
    );
    let rebuild = json!({"type": "rebuild_surface", "body": "F3.b0", "tolerance": 0.02});
    let uid = add(&mut b.doc, rebuild.clone());

    let json = saved(&mut b.doc, &folder);
    let mut opened = open(&json, Some(folder.store()));
    assert!(restored(&opened, uid));
    let edit = json!({"cmd": "edit_feature", "uid": uid, "def": rebuild});
    let report: Value = serde_json::from_str(&opened.preview(&edit.to_string()).unwrap()).unwrap();
    let faces = report["rebuilt_faces"].as_array().unwrap();
    assert_eq!(faces.len(), 4, "{report}");
    assert_eq!(faces[0]["before"], json!([77, 6]));
}
