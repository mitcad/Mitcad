// SPDX-License-Identifier: MIT
//! A circle made tangent to an ellipse from inside, off the ellipse's axes
//! (mitcad#3744, GitHub mitcad/Mitcad#1304), with the mock kernel: the
//! solved sketch has two profiles, the disc and the ellipse with the disc
//! as its hole, which the `profiles` query lists. Each extrudes by itself,
//! and its reference finds the same area after the design is saved and
//! opened again. The circle is drawn and picked first or second. Before,
//! the contact's pieces were sorted the wrong way round on one side and
//! neither area came out.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::ProfileRef;
use mitcad_model::ids::FeatureUid;
use mitcad_model::internal::features::selected_regions;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const F1: FeatureUid = FeatureUid(1);

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn status(doc: &Document<MockKernel>, uid: &str) -> Value {
    query(doc, json!({"query": "timeline"}))["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == json!(uid))
        .unwrap_or_else(|| panic!("no {uid} in the timeline"))["status"]
        .clone()
}

/// Saved and opened again.
fn reopened(doc: &Document<MockKernel>) -> Document<MockKernel> {
    let json = doc.to_json();
    let mut loaded = Document::from_json(&json, MockKernel::default()).unwrap();
    loaded.recompute();
    loaded
}

/// Sketch1 (F1): an ellipse about the origin (radii 20 along x and 10),
/// fixed, and a circle of radius 4 (dimensioned) whose centre starts 1 mm
/// farther in than touching at the ellipse's parameter 2.2 (its upper
/// left, off the axes), then Tangent between them. `circle_first`: the
/// circle drawn first and picked first. Returns the document and the ids
/// of the ellipse and the circle.
fn tangent_inside(circle_first: bool) -> (Document<MockKernel>, String, String) {
    let (s, c) = 2.2f64.sin_cos();
    let p = [20.0 * c, 10.0 * s];
    let d = [-20.0 * s, 10.0 * c];
    let len = d[0].hypot(d[1]);
    let centre = [p[0] - 5.0 * d[1] / len, p[1] + 5.0 * d[0] / len];
    let ellipse = |n: u32| {
        vec![
            json!({"id": format!("p{n}"), "type": "point", "at": [0.0, 0.0]}),
            json!({"id": format!("p{}", n + 1), "type": "point", "at": [20.0, 0.0]}),
            json!({"id": format!("c{}", n + 2), "type": "ellipse", "center": format!("p{n}"),
                   "major": format!("p{}", n + 1), "minor_radius": 10.0}),
        ]
    };
    let circle = |n: u32| {
        vec![
            json!({"id": format!("p{n}"), "type": "point", "at": centre}),
            json!({"id": format!("c{}", n + 1), "type": "circle", "center": format!("p{n}"),
                   "radius": 4.0}),
        ]
    };
    let (entities, e, k) = if circle_first {
        ([circle(1), ellipse(3)].concat(), "c5", "c2")
    } else {
        ([ellipse(1), circle(4)].concat(), "c3", "c5")
    };
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "sketch", "plane": "xy",
               "entities": entities}}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.set_fixed", "sketch": "F1", "entities": [e]}),
    );
    command(
        &mut doc,
        json!({"cmd": "sketch.add_dimension", "sketch": "F1",
               "dimension": {"type": "radius", "curve": k}, "value": 4}),
    );
    let (a, b) = if circle_first { (k, e) } else { (e, k) };
    command(
        &mut doc,
        json!({"cmd": "sketch.add_constraint", "sketch": "F1",
               "constraint": {"type": "tangent", "a": a, "b": b}}),
    );
    let sketch = query(&doc, json!({"query": "sketch", "uid": "F1"}));
    assert!(sketch["error"].is_null(), "{sketch}");
    (doc, e.to_owned(), k.to_owned())
}

/// The regions of Sketch1: each key with its area and number of loops.
fn regions(doc: &Document<MockKernel>) -> Vec<(String, f64, usize)> {
    doc.sketch_output(F1)
        .expect("Sketch1 evaluated")
        .region_info
        .iter()
        .map(|r| (r.profile.key.to_string(), r.area, r.profile.loops.len()))
        .collect()
}

/// The key of the region `profile` selects in Sketch1.
fn selected(doc: &Document<MockKernel>, profile: &ProfileRef) -> String {
    let output = doc.sketch_output(F1).expect("Sketch1 evaluated");
    let found = selected_regions(output, std::slice::from_ref(profile))
        .unwrap_or_else(|p| panic!("no region for {}", p.region));
    assert_eq!(found.len(), 1, "{found:?}");
    output
        .region_info
        .iter()
        .find(|r| r.profile.loops == found[0].loops)
        .unwrap_or_else(|| panic!("{} is no region of the sketch", found[0].key))
        .profile
        .key
        .to_string()
}

#[test]
fn a_circle_tangent_inside_an_ellipse_gives_two_profiles_that_extrude_and_reopen() {
    for circle_first in [true, false] {
        let (mut doc, e, k) = tangent_inside(circle_first);
        // The disc and the ellipse's area with the disc as its hole, open
        // at the contact.
        let ring = format!("r{{{e}[{k},{k}]}}");
        let disc = format!("r{{{k}[{e},{e}]}}");
        let mut expected = vec![ring.clone(), disc.clone()];
        expected.sort();
        let found = regions(&doc);
        let names: Vec<&str> = found.iter().map(|r| r.0.as_str()).collect();
        assert_eq!(names, expected, "{circle_first}");
        for (key, area, loops) in &found {
            let (want, holes) = if *key == ring {
                (PI * (200.0 - 16.0), 1)
            } else {
                (PI * 16.0, 0)
            };
            assert!((area - want).abs() < 1e-6, "{key}: {area}");
            assert_eq!(*loops, holes + 1, "{key}");
        }
        // Show Profiles lists the same areas.
        let listed = query(&doc, json!({"query": "profiles", "sketch": "F1"}));
        let mut listed: Vec<String> = listed
            .as_array()
            .unwrap()
            .iter()
            .map(|p| p["region"].as_str().unwrap().to_owned())
            .collect();
        listed.sort();
        assert_eq!(listed, expected);
        // Each area picked by itself extrudes.
        let mut extrusions = Vec::new();
        for key in [&ring, &disc] {
            let region = doc
                .sketch_output(F1)
                .unwrap()
                .region_info
                .iter()
                .find(|r| r.profile.key.to_string() == *key)
                .unwrap()
                .profile
                .key
                .clone();
            let profile = ProfileRef::new(F1, region);
            let def = json!({"type": "extrude", "profiles": [profile],
                             "extent": {"type": "distance", "distance": 5},
                             "operation": "new_body"});
            let added = command(&mut doc, json!({"cmd": "add_feature", "def": def}));
            let uid = added["uid"].as_str().unwrap().to_owned();
            assert_eq!(status(&doc, &uid), json!("ok"), "{key}");
            assert_eq!(selected(&doc, &profile), *key);
            extrusions.push((uid, profile));
        }
        // Saved and opened again: the same areas, each reference finds
        // its own and the extrusions build.
        let loaded = reopened(&doc);
        let again = regions(&loaded);
        assert_eq!(again.len(), found.len());
        for (now, before) in again.iter().zip(&found) {
            assert_eq!((&now.0, now.2), (&before.0, before.2));
            assert!((now.1 - before.1).abs() < 1e-9, "{now:?} {before:?}");
        }
        for (uid, profile) in &extrusions {
            assert_eq!(status(&loaded, uid), json!("ok"), "{uid}");
            assert_eq!(selected(&loaded, profile), profile.region.to_string());
        }
    }
}
