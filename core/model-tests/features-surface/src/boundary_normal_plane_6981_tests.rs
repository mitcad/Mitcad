// SPDX-License-Identifier: MIT
//! Boundary Surface leaving a plane at right angles along curves in it
//! (`normal_to`, mitcad#6981, GitHub mitcad/Mitcad#1961) with the mock
//! kernel: an outer curve of a network and a loop's sketch curves take an
//! origin plane or a construction plane with G1 or G2. The kernel gets the
//! plane, the feature follows the construction plane, the design file keeps
//! the entries, a surface without it is saved and given the kernel as
//! before, and what cannot take a plane is refused in words. The geometry is
//! checked by `geometry.boundary_normal_plane` and
//! `cli.boundary_normal_plane_6981`.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, def: Value) -> String {
    let value = json!({"cmd": "add_feature", "def": def});
    match doc.command(&value.to_string()) {
        Ok(answer) => panic!("{value} was taken: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn line(doc: &mut Document<MockKernel>, sketch: &str, start: [f64; 2], end: [f64; 2]) -> String {
    let made = command(
        doc,
        json!({"cmd": "sketch.add_line", "sketch": sketch, "start": start, "end": end}),
    );
    made["made"][0].as_str().expect("a line").to_owned()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

/// What the kernel was given for the last boundary surface.
fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("boundary_surface("))
        .cloned()
        .expect("a boundary surface")
}

fn offset_plane(distance: f64) -> Value {
    json!({"type": "construction_plane",
           "definition": {"type": "offset", "plane": "xz", "distance": distance}})
}

/// The report's half: Sketch1 (F1) on XZ and Sketch2 (F3) on Plane1 (F2),
/// 60 mm off it, a line each; the lines' ids.
fn half() -> (Document<MockKernel>, String, String) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xz"}));
    let first = line(&mut doc, "F1", [0.0, 0.0], [60.0, 0.0]);
    assert_eq!(add(&mut doc, offset_plane(60.0)), "F2");
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "F2"}));
    let second = line(&mut doc, "F3", [0.0, 0.0], [60.0, 10.0]);
    (doc, first, second)
}

#[test]
fn an_outer_curve_of_a_network_leaves_a_plane_at_right_angles() {
    let (mut doc, first, second) = half();
    // Without a continuity, as before: no plane in the file nor given on.
    let plain = json!({"type": "boundary_surface",
        "u": [{"sketch": "F1", "curves": [first]}, {"sketch": "F3", "curves": [second]}]});
    assert_eq!(add(&mut doc, plain), "F4");
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    assert!(!last_spec(&doc).contains("normal to"));
    assert!(!doc.to_json().contains("normal_to"));

    let square = json!({"type": "boundary_surface",
        "u": [{"sketch": "F1", "curves": [first], "continuity": "g1", "normal_to": "xz"},
              {"sketch": "F3", "curves": [second], "continuity": "g2", "normal_to": "F2"}]});
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F4", "def": square}),
    );
    assert_eq!(status(&doc, "F4"), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(
        spec.contains("g1 normal to (0, 1, 0) at (0, 0, 0)"),
        "{spec}"
    );
    assert!(
        spec.contains("g2 normal to (0, 1, 0) at (0, 60, 0)"),
        "{spec}"
    );

    // The surface follows the construction plane.
    let references = doc.feature(uid("F4")).unwrap().def.references();
    assert!(references.features.contains(&uid("F2")));
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": offset_plane(70.0)}),
    );
    let spec = last_spec(&doc);
    assert!(
        spec.contains("g2 normal to (0, 1, 0) at (0, 70, 0)"),
        "{spec}"
    );

    // Kept in the design file, and given the kernel so again.
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, "F4"), FeatureStatus::Ok);
    assert_eq!(last_spec(&loaded), spec);
    let queried: Value = serde_json::from_str(
        &loaded
            .query(&json!({"query": "feature", "uid": "F4"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(queried["def"]["u"][0]["normal_to"], "xz", "{queried}");
    assert_eq!(queried["def"]["u"][1]["normal_to"], "F2", "{queried}");
}

#[test]
fn a_loops_sketch_curves_leave_a_plane_at_right_angles() {
    let (mut doc, first, _) = half();
    // Sketch3 (F4) on XY closes the loop from the end of Sketch1's line.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    let there = line(&mut doc, "F4", [60.0, 0.0], [30.0, 40.0]);
    let back = line(&mut doc, "F4", [30.0, 40.0], [0.0, 0.0]);
    for continuity in ["g1", "g2"] {
        let uid = add(
            &mut doc,
            json!({"type": "boundary_surface", "boundary": [
                {"sketch": "F1", "curves": [first], "continuity": continuity, "normal_to": "xz"},
                {"sketch": "F4", "curves": [there, back]}]}),
        );
        assert_eq!(status(&doc, &uid), FeatureStatus::Ok);
        let spec = last_spec(&doc);
        assert!(spec.contains("loop ["), "{spec}");
        assert_eq!(spec.matches("normal to").count(), 1, "{spec}");
        assert!(
            spec.contains(&format!("{continuity} normal to (0, 1, 0) at (0, 0, 0)")),
            "{spec}"
        );
    }
}

#[test]
fn a_plane_where_none_can_be_left_is_refused_in_words() {
    let (mut doc, first, second) = half();
    // A strip of Sketch1's line (F4), for its edges and its face.
    let strip = json!({"type": "extrude", "curves": {"sketch": "F1", "curves": [first]},
        "extent": {"type": "distance", "distance": 10}, "operation": "new_body", "surface": true});
    assert_eq!(add(&mut doc, strip), "F4");
    let body: BodyUid = "F4.b0".parse().unwrap();
    let face = doc.body_shape(body).expect("the strip").faces[0].to_string();
    let other = json!({"sketch": "F3", "curves": [second]});
    let with = |more: Value| {
        let mut curve = json!({"sketch": "F1", "curves": [first]});
        for (key, value) in more.as_object().unwrap() {
            curve[key.as_str()] = value.clone();
        }
        curve
    };
    let cases = [
        // The report's form: a plane is not a face along the curve.
        (
            json!({"type": "boundary_surface",
                "u": [with(json!({"continuity": "g1", "to_face": {"plane": "xz"}})), other]}),
            "unknown field `plane`",
        ),
        (
            json!({"type": "boundary_surface",
                "u": [with(json!({"continuity": "g1", "normal_to": "xz",
                                  "to_face": {"body": "F4.b0", "face": face}})), other]}),
            "not both",
        ),
        (
            json!({"type": "boundary_surface", "u": [with(json!({"normal_to": "xz"})), other]}),
            "a plane to leave at right angles goes with G1 or G2",
        ),
        (
            json!({"type": "boundary_surface",
                "u": [with(json!({"continuity": "g1", "normal_to": "x"})), other]}),
            "is not",
        ),
        (
            json!({"type": "boundary_surface",
                "u": [{"body": "F4.b0", "openings": [{"opening": {"faces": [face]}}],
                       "continuity": "g1", "normal_to": "xz"}, other]}),
            "edges meet the face beside them",
        ),
        (
            json!({"type": "boundary_surface",
                "u": [other, with(json!({"continuity": "g1", "normal_to": "xz"})), other]}),
            "an inner curve of a network has no continuity",
        ),
        (
            json!({"type": "boundary_surface", "boundary": [other],
                "guides": [with(json!({"normal_to": "xz"}))]}),
            "a guide curve has no continuity",
        ),
        (
            json!({"type": "boundary_surface", "boundary": [with(json!({"normal_to": "xz"}))]}),
            "a plane to leave at right angles goes with G1 or G2",
        ),
        // Sketch curves outside with G1 but neither a face nor a plane.
        (
            json!({"type": "boundary_surface", "u": [with(json!({"continuity": "g1"})), other]}),
            "pick the face it meets",
        ),
    ];
    for (def, expected) in cases {
        let error = refused(&mut doc, def);
        assert!(error.contains(expected), "{expected}: {error}");
    }
    assert!(doc.feature(uid("F5")).is_none());
}
