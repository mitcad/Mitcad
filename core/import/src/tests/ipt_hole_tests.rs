// SPDX-License-Identifier: MIT
//! `.ipt` holes (mitcad#2830): the face a hole starts from by its decoded
//! direction, and a hole up to a face.

use super::*;
use mitcad_model_api::DocumentApi;

/// A box (40 x 20 x 10 mm, from the rectangle sketch's extrusion) with one
/// hole on the edge between its top and its side at y = 0, and that
/// hole's definition.
fn hole_on_the_edge(extra: Value) -> (Value, DesignReport) {
    let kernel = TestKernel {
        face_listing: true,
        ..TestKernel::default()
    };
    // The side faces get their planes (the mock's `side_planes`).
    kernel.mock.measures_selections.set(true);
    let mut detail = json!({
        "holeType": "SimpleHoleType",
        "holeDiameter": param("d6", "2 mm", 0.2, "mm"),
        "extentDefinition": {"_type": "DistanceExtentDefinition",
                             "distance": param("d8", "5 mm", 0.5, "mm")},
        "position": [2.0, 0.0, 1.0]
    });
    for (k, v) in extra.as_object().expect("an object") {
        detail[k] = v.clone();
    }
    let items = vec![
        rectangle_sketch(0),
        extrude(1, 0, "NewBodyFeatureOperation", "d2"),
        json!({"index": 2, "name": "Hole1", "objectType": "HoleFeature", "detail": detail}),
    ];
    let mut doc = Document::new(kernel);
    let report = import_design(
        &mut doc,
        &timeline_dump(items),
        &mut NoGeometry,
        &Options::default(),
    );
    let def =
        serde_json::from_str::<Value>(&doc.query(r#"{"query": "feature", "uid": "F3"}"#).unwrap())
            .unwrap()["def"]
            .clone();
    (def, report)
}

/// A hole whose point lies on two faces starts from the one facing the
/// way of its decoded direction, the outward normal of its face: the side
/// at y = 0 for -y, the top for +z (a hole on a side wall at the height of
/// a top face took the top face and went down, mitcad#2830).
#[test]
fn a_hole_starts_from_the_face_facing_its_direction() {
    for (direction, role) in [([0.0, -1.0, 0.0], "side"), ([0.0, 0.0, 1.0], "end")] {
        let (hole, report) = hole_on_the_edge(json!({"_ipt_direction": direction}));
        assert_eq!(
            report.items[2].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        assert_eq!(hole["type"], "hole", "{hole}");
        let face = hole["placement"]["face"].as_str().unwrap_or_default();
        assert!(
            face.starts_with(&format!("F2:{role}")),
            "{direction:?}: {hole}"
        );
    }
}

/// An `.ipt` hole that starts on a plane in which the body has no face
/// (mitcad#6193: a plane tangent to a shaft, or through its axis) starts on
/// that plane, drilled against its decoded direction whichever way the
/// plane's own normal points; where the body has a face there facing its
/// direction, on that face. All its inputs are read.
#[test]
fn a_hole_starts_on_its_plane_where_the_body_has_no_face() {
    let from = |z: f64, normal: f64| {
        json!({
            "position": [2.0, 1.0, z],
            "_ipt_direction": [0.0, 0.0, 1.0],
            "_ipt_start_plane": {"kind": "construction_plane", "origin": null,
                "timeline_index": null,
                "geometry": {"type": "Plane", "origin": [0.0, 0.0, z],
                             "normal": [0.0, 0.0, normal], "uDirection": [1.0, 0.0, 0.0]}}
        })
    };
    for (normal, flip) in [(1.0, false), (-1.0, true)] {
        let (hole, report) = hole_on_the_edge(from(0.7, normal));
        let text = report.text();
        assert_eq!(report.items[2].outcome, Outcome::Parametric, "{text}");
        assert_eq!(
            report.items[2].input_provenance,
            Some(InputProvenance::Read),
            "{text}"
        );
        assert_eq!(hole["placement"]["type"], "plane", "{hole}");
        assert_eq!(hole["flip"].as_bool().unwrap_or(false), flip, "{hole}");
    }
    let (hole, _) = hole_on_the_edge(from(1.0, 1.0));
    assert_eq!(hole["placement"]["type"], "face", "{hole}");
}

/// A hole up to a face (mitcad#2830) ends at the replay's face in the
/// decoded face's plane (the box's bottom, facing down); with no face
/// there, at that plane fixed where the file has it.
#[test]
fn a_hole_up_to_a_face_ends_at_that_face() {
    let up_to = |z: f64| {
        json!({
            "_ipt_direction": [0.0, 0.0, 1.0],
            "extentDefinition": {"_type": "ToEntityExtentDefinition", "entity": {
                "kind": "face", "objectType": "BRepFace",
                "geometry": {"type": "Plane", "origin": [1.0, 1.0, z],
                             "normal": [0.0, 0.0, -1.0]}}}
        })
    };
    let (hole, report) = hole_on_the_edge(up_to(0.0));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    let extent = &hole["extent"];
    assert_eq!(extent["type"], "to_object", "{hole}");
    assert_eq!(extent["object"]["type"], "face", "{hole}");
    assert!(
        extent["object"]["face"]
            .as_str()
            .is_some_and(|f| f.starts_with("F2:start")),
        "{hole}"
    );
    // A plane no face of the box lies in (4 mm up): that plane.
    let (hole, _) = hole_on_the_edge(up_to(0.4));
    let object = &hole["extent"]["object"];
    assert_eq!(object["type"], "plane", "{hole}");
    assert_eq!(object["plane"]["normal"], json!([0.0, 0.0, -1.0]), "{hole}");
    let z = object["plane"]["origin"][2].as_f64().unwrap_or(f64::NAN);
    assert!((z - 4.0).abs() < 1e-9, "{hole}");
}

/// A flat `.ipt` hole up to a planar face ends on that face (mitcad#2834):
/// the decoder marks the extent (`_ipt_end_on_face`) and the hole comes in
/// with `follow`, so that its end lies on a face that is not square to it
/// (a drafted wall) instead of leaving a wedge. A hole with a drill point,
/// or an extent without the mark, ends where its axis meets the face, as
/// before.
#[test]
fn a_flat_hole_up_to_a_face_ends_on_it() {
    let up_to = |marked: bool, flat: bool| {
        let mut extra = json!({
            "_ipt_direction": [0.0, 0.0, 1.0],
            "extentDefinition": {"_type": "ToEntityExtentDefinition", "entity": {
                "kind": "face", "objectType": "BRepFace",
                "geometry": {"type": "Plane", "origin": [1.0, 1.0, 0.0],
                             "normal": [0.0, 0.0, -1.0]}}}
        });
        if marked {
            extra["extentDefinition"]["_ipt_end_on_face"] = json!(true);
        }
        if flat {
            extra["tipAngle"] = param("d9", "180 deg", std::f64::consts::PI, "deg");
        }
        extra
    };
    let (hole, report) = hole_on_the_edge(up_to(true, true));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(hole["extent"]["type"], "to_object", "{hole}");
    assert_eq!(hole["extent"]["follow"], true, "{hole}");
    for (marked, flat) in [(false, true), (true, false)] {
        let (hole, _) = hole_on_the_edge(up_to(marked, flat));
        assert_eq!(hole["extent"]["type"], "to_object", "{hole}");
        assert!(hole["extent"].get("follow").is_none(), "{hole}");
    }
}

/// An `.ipt` hole with a drill point up to a planar face that leans off its
/// axis (mitcad#3108: up to another hole's flat bottom tilted 2 degrees,
/// where ending at the axis left a wedge the file's state has not) ends on
/// the face first, with `follow` (without the history the first definition
/// is taken); up to a face square to its axis it ends where its axis meets
/// the face, its drill point past it, as before.
#[test]
fn a_pointed_hole_up_to_a_slanted_face_ends_on_it_first() {
    let up_to = |normal: [f64; 3]| {
        json!({
            "_ipt_direction": [0.0, 0.0, 1.0],
            "extentDefinition": {"_type": "ToEntityExtentDefinition", "_ipt_end_on_face": true,
                "entity": {"kind": "face", "objectType": "BRepFace",
                    "geometry": {"type": "Plane", "origin": [1.0, 1.0, 0.0], "normal": normal}}}
        })
    };
    let tilt = 2f64.to_radians();
    let (hole, report) = hole_on_the_edge(up_to([0.0, tilt.sin(), -tilt.cos()]));
    assert_eq!(
        report.items[2].outcome,
        Outcome::Parametric,
        "{}",
        report.text()
    );
    assert_eq!(hole["extent"]["type"], "to_object", "{hole}");
    assert_eq!(hole["extent"]["follow"], true, "{hole}");
    assert!(hole.get("flat").is_none(), "{hole}");
    let (hole, _) = hole_on_the_edge(up_to([0.0, 0.0, -1.0]));
    assert_eq!(hole["extent"]["type"], "to_object", "{hole}");
    assert!(hole["extent"].get("follow").is_none(), "{hole}");
}

/// An `.ipt` rectangular pattern, whose compute option is not decoded
/// (`_ipt_compute`, mitcad#2830), tries the original's tool moved to every
/// copy first (Identical) and each copy rebuilt in its place after it:
/// without the history the first is taken. A pattern without the mark
/// keeps Adjust.
#[test]
fn an_ipt_pattern_tries_identical_copies_first() {
    let compute = |mark: bool| {
        let kernel = TestKernel {
            face_listing: true,
            ..TestKernel::default()
        };
        let mut pattern = json!({
            "inputEntities": [{"kind": "feature", "objectType": "HoleFeature",
                               "timeline_index": 2}],
            "patternEntityType": "FeaturesPatternType",
            "quantityOne": param("d10", "2", 2.0, ""),
            "distanceOne": param("d11", "10 mm", 1.0, "mm"),
            "directionOne": [1.0, 0.0, 0.0]
        });
        if mark {
            pattern["_ipt_compute"] = json!("undecoded");
        }
        let items = vec![
            rectangle_sketch(0),
            extrude(1, 0, "NewBodyFeatureOperation", "d2"),
            json!({"index": 2, "name": "Hole1", "objectType": "HoleFeature", "detail": {
                "holeType": "SimpleHoleType",
                "holeDiameter": param("d6", "2 mm", 0.2, "mm"),
                "extentDefinition": {"_type": "DistanceExtentDefinition",
                                     "distance": param("d8", "5 mm", 0.5, "mm")},
                "position": [1.0, 1.0, 1.0],
                "_ipt_direction": [0.0, 0.0, 1.0]}}),
            json!({"index": 3, "name": "Pattern1", "objectType": "RectangularPatternFeature",
                   "detail": pattern}),
        ];
        let mut doc = Document::new(kernel);
        let report = import_design(
            &mut doc,
            &timeline_dump(items),
            &mut NoGeometry,
            &Options::default(),
        );
        assert_eq!(
            report.items[3].outcome,
            Outcome::Parametric,
            "{}",
            report.text()
        );
        let def = serde_json::from_str::<Value>(
            &doc.query(&format!(
                r#"{{"query": "feature", "uid": "{}"}}"#,
                report.items[3].features[0]
            ))
            .unwrap(),
        )
        .unwrap()["def"]
            .clone();
        assert_eq!(def["type"], "rectangular_pattern", "{def}");
        def["compute"].as_str().unwrap_or("adjust").to_owned()
    };
    assert_eq!(compute(true), "identical");
    assert_eq!(compute(false), "adjust");
}
