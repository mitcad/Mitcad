// SPDX-License-Identifier: MIT
//! Convert to Features of a part whose own mount frames a feature of another
//! component names with a link (mitcad#6940), with the mock kernel. A fitting
//! inserted with options, placed away from the origin and turned, and three
//! construction planes of the design: one off its frame `end_b`, one between
//! `end_a` and `end_b`, and one with a link to the fitting that it does not
//! use. Converted, the first two are where they were, linked by the joint
//! origins that stand for the frames, one link each, and follow the fitting
//! when it is moved, saved and opened too; the third has no link left. Undo
//! gives the old state back. Both kinds of source: one of a section and an
//! extrusion, whose joint origins are copied, and a box, which becomes a
//! plain body with fixed joint origins.

use std::f64::consts::FRAC_PI_2;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::datum::{Datum, Vec3};
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::num;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::ConvertDerivedCommands;

use super::purchased_inserted_tests::base;
use super::purchased_items_tests::command;

pub(super) const FILE: &str = "fitting.mitcad";

pub(super) fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

pub(super) fn add(doc: &mut Document<MockKernel>, def: Value) -> FeatureUid {
    let made = run(doc, json!({"cmd": "add_feature", "def": def}));
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// A fitting `Height` high, its option, with the frames `end_a` and `end_b`,
/// both facing up: an extruded section, or a box.
pub(super) fn fitting(extruded: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Height", "expression": "40 mm"}),
    );
    if extruded {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [-10.0, -10.0], &num(20.0), &num(20.0))
            .unwrap()
            .region;
        add(
            &mut doc,
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": "Height"},
                   "operation": "new_body"}),
        );
    } else {
        add(
            &mut doc,
            json!({"type": "box", "plane": "xy", "corner": [-10, -10], "length": 20,
                   "width": 20, "height": "Height", "operation": "new_body"}),
        );
    }
    for (name, z) in [("end_a", 3), ("end_b", 23)] {
        add(
            &mut doc,
            json!({"type": "joint_origin",
                   "geometry": {"origin": [5, 0, z], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
                   "mount": {"name": name, "kind": "face"}}),
        );
    }
    doc
}

/// Turned a quarter about Y and moved: the fitting's (x, y, z) is the
/// design's (100 + z, 20 + y, -x).
pub(super) fn turned() -> Transform {
    Transform::translation([100.0, 20.0, 0.0])
        .after(&Transform::rotation([0.0; 3], [0.0, 1.0, 0.0], FRAC_PI_2).unwrap())
}

/// The plane is through `origin` and faces along `normal`.
fn plane_is(doc: &Document<MockKernel>, uid: FeatureUid, origin: Vec3, normal: Vec3, what: &str) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{what}");
    let Some(Datum::Plane(plane)) = doc.datum(uid) else {
        panic!("{what}: no plane");
    };
    for (got, want) in [(plane.origin, origin), (plane.normal(), normal)] {
        assert!(
            (0..3).all(|k| (got[k] - want[k]).abs() < 1e-6),
            "{what}: {got:?}, not {want:?}"
        );
    }
}

/// A feature's definition as the `feature` query writes it.
pub(super) fn written(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let asked = json!({"query": "feature", "uid": uid.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    answer["def"].clone()
}

fn planes_on_frames_stay_and_follow(extruded: bool) {
    let what = if extruded { "extruded" } else { "box" };
    let dir = mitcad_model::testing::unique_temp_dir(&format!("6940-convert-{what}"));
    std::fs::write(dir.join(FILE), fitting(extruded).to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "link": true,
               "base": base(&dir), "parameters": {"Height": "41 mm"}}),
    );
    let component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let at: OccurrenceUid = doc.assembly().occurrences_of(component).next().unwrap().uid;
    let part = doc.derived_part_of(component).expect("a derived part");
    doc.set_occurrence_transform(at, turned(), false).unwrap();

    let link = json!({"source": at.to_string()});
    let links = |features: &[&Value]| {
        let mut links = json!({});
        for feature in features {
            links[feature.as_str().unwrap()] = link.clone();
        }
        links
    };
    let of_part = links(&[&json!(part.to_string())]);
    let frame = |name: &str| json!({"mount": format!("{part}:mount({name})")});
    let off = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": frame("end_b"), "distance": 10},
               "datum_links": of_part}),
    );
    let between = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "midplane", "plane1": frame("end_a"),
                              "plane2": frame("end_b")},
               "datum_links": of_part}),
    );
    let unused = add(
        &mut doc,
        json!({"type": "construction_plane",
               "definition": {"type": "offset", "plane": "xy", "distance": 7},
               "datum_links": of_part}),
    );
    // With the fitting `up` along the design's Z from where it was placed.
    let check = |doc: &Document<MockKernel>, up: f64, when: &str| {
        let when = format!("{what}, {when}");
        let x = [1.0, 0.0, 0.0];
        plane_is(doc, off, [133.0, 20.0, up - 5.0], x, &when);
        plane_is(doc, between, [113.0, 20.0, up - 5.0], x, &when);
        plane_is(doc, unused, [0.0, 0.0, 7.0], [0.0, 0.0, 1.0], &when);
    };
    check(&doc, 0.0, "before");
    let before = doc.to_json();

    let convert = json!({"cmd": "convert_derived_part", "component": component.to_string()});
    let answer = run(&mut doc, convert);
    assert_eq!(answer["history"], extruded, "{answer}");
    assert!(doc.feature(part).is_none(), "{answer}");
    check(&doc, 0.0, "converted");

    // Each frame's joint origin has the part's link, and nothing else has.
    let made: Vec<&Value> = answer["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| &f["uid"])
        .collect();
    let def = written(&doc, off);
    let end_b = &def["definition"]["plane"];
    assert!(made.contains(&end_b), "{def}");
    assert_eq!(def["datum_links"], links(&[end_b]), "{def}");
    let def = written(&doc, between);
    let ends = &def["definition"];
    assert_eq!(&ends["plane2"], end_b, "{def}");
    assert!(made.contains(&&ends["plane1"]), "{def}");
    assert_ne!(&ends["plane1"], end_b, "{def}");
    assert_eq!(
        def["datum_links"],
        links(&[&ends["plane1"], end_b]),
        "{def}"
    );
    let def = written(&doc, unused);
    assert!(def.get("datum_links").is_none(), "{def}");

    // Moved, in the design as it is and in the one opened from its file.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    check(&opened, 0.0, "opened");
    let up = Transform::translation([0.0, 0.0, 15.0]).after(&turned());
    for doc in [&mut doc, &mut opened] {
        doc.set_occurrence_transform(at, up, false).unwrap();
        check(doc, 15.0, "moved");
    }

    // Back to before the move and the conversion.
    doc.undo().unwrap();
    check(&doc, 0.0, "the move undone");
    assert_eq!(doc.undo().as_deref(), Some("Convert to Features"));
    assert_eq!(doc.to_json(), before);
    check(&doc, 0.0, "undone");
    assert_eq!(written(&doc, off)["datum_links"], of_part);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn planes_on_the_frames_of_an_extruded_part_stay_and_follow_when_it_is_converted() {
    planes_on_frames_stay_and_follow(true);
}

#[test]
fn planes_on_the_frames_of_a_plain_part_stay_and_follow_when_it_is_converted() {
    planes_on_frames_stay_and_follow(false);
}
