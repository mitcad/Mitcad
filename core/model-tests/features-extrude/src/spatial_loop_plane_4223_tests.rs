// SPDX-License-Identifier: MIT
//! A 3D sketch's closed loop in a plane other than its sketch plane
//! (mitcad#4223): the side of a pyramid, a trapezoid of a base line, two
//! lines rising to the apex and a line between them, bounds a profile of
//! curves in its own plane, which Extrude takes along that plane's normal;
//! its faces keep their curves' names when the sketch is edited.

use serde_json::{Value, json};

use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};

/// The apex's height and the top line's: the reported design's
/// (225.97 mm, 145 mm), its side's corners at (60, ±60, 0).
const APEX: f64 = 225.974_025_974_026;
const TOP: f64 = 145.0;

/// The 3D sketch on XY: the pyramid's side, base line c5 from (60, -60,
/// 0) to (60, 60, 0), c6 up to the top line's end on the line to the apex,
/// c7 across the top, c8 down again; the top at `top`.
fn side(top: f64) -> Value {
    let x = 60.0 * (1.0 - top / APEX);
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": [60.0, -60.0, 0.0]},
                      {"id": "p2", "at": [60.0, 60.0, 0.0]},
                      {"id": "p3", "at": [x, x, top]},
                      {"id": "p4", "at": [x, -x, top]}],
           "curves": [{"id": "c5", "type": "line", "start": "p1", "end": "p2"},
                      {"id": "c6", "type": "line", "start": "p2", "end": "p3"},
                      {"id": "c7", "type": "line", "start": "p3", "end": "p4"},
                      {"id": "c8", "type": "line", "start": "p4", "end": "p1"}]})
}

fn extrusion() -> Value {
    json!({"type": "extrude",
           "profile_curves": [{"sketch": "F1", "curves": ["c5", "c6", "c7", "c8"]}],
           "extent": {"type": "distance", "distance": 2}, "operation": "new_body"})
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

/// The last extrusion the kernel was asked for.
fn last_extrusion(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|s| s.starts_with("extrude "))
        .cloned()
        .expect("an extrusion")
}

/// The direction of an extrusion request (`along [x, y, z]`).
fn direction(spec: &str) -> [f64; 3] {
    let start = spec.find("along [").expect("a direction") + "along [".len();
    let end = start + spec[start..].find(']').expect("its end");
    let values: Vec<f64> = spec[start..end]
        .split(',')
        .map(|v| v.trim().parse().expect("a number"))
        .collect();
    [values[0], values[1], values[2]]
}

/// The names of a feature's first body's faces.
fn faces(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    let mut names: Vec<String> = doc
        .body_shape(BodyUid::new(uid, 0))
        .expect("the body")
        .faces
        .iter()
        .map(ToString::to_string)
        .collect();
    names.sort();
    names
}

/// The reported case: the trapezoid lies in the plane of the side, whose
/// normal is (0.9665, 0, 0.2566) (the one nearer the sketch's +Z); the
/// extrusion goes along it, and its faces are named by the curves.
#[test]
fn a_loop_rising_out_of_the_sketch_plane_is_extruded_along_its_own_plane() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = add(&mut doc, side(TOP));
    assert_eq!(doc.status(sketch).cloned(), Some(FeatureStatus::Ok));
    let extrude = add(&mut doc, extrusion());
    let status = doc.status(extrude).cloned().expect("recomputed");
    assert!(status.is_ok(), "{status:?}");
    let along = direction(&last_extrusion(&doc));
    let length = (APEX * APEX + 60.0 * 60.0).sqrt();
    let expected = [APEX / length, 0.0, 60.0 / length];
    for k in 0..3 {
        assert!(
            (along[k] - expected[k]).abs() < 1e-6,
            "{along:?} against {expected:?}"
        );
    }
    let names = faces(&doc, extrude);
    for curve in ["c5", "c6", "c7", "c8"] {
        assert!(
            names
                .iter()
                .any(|n| n.starts_with(&format!("{extrude}:side({curve}"))),
            "{curve}: {names:?}"
        );
    }
}

/// The top line moved up (the sketch edited): the same loop in the same
/// plane, its faces keeping their names.
#[test]
fn the_loop_s_faces_keep_their_names_when_the_sketch_is_edited() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = add(&mut doc, side(TOP));
    let extrude = add(&mut doc, extrusion());
    let before = faces(&doc, extrude);
    doc.edit_feature(sketch, &def(side(TOP + 20.0))).unwrap();
    let status = doc.status(extrude).cloned().expect("recomputed");
    assert!(status.is_ok(), "{status:?}");
    assert_eq!(faces(&doc, extrude), before);
}

/// The loop is offered (mitcad#7383) with the profile of curves that
/// Extrude takes it by, along the plane it is offered in; the feature's
/// profile is found among those offered, also when the sketch is edited.
/// An outline that needs a construction or a reference curve to close is
/// offered to nothing.
#[test]
fn the_loop_is_offered_as_the_extrusion_takes_it() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = add(&mut doc, side(TOP));
    let offered = doc.spatial_loops(sketch);
    let [offer] = offered.as_slice() else {
        panic!("one loop: {offered:?}");
    };
    let mut value = extrusion();
    value["profile_curves"] = json!([offer.curves]);
    let extrude = add(&mut doc, value);
    let status = doc.status(extrude).cloned().expect("recomputed");
    assert!(status.is_ok(), "{status:?}");
    let (along, normal) = (direction(&last_extrusion(&doc)), offer.frame.normal());
    assert!(
        (0..3).all(|k| (along[k] - normal[k]).abs() < 1e-6),
        "{along:?} against {normal:?}"
    );
    let entries = std::slice::from_ref(&offer.curves);
    assert_eq!(doc.spatial_loops_taken(entries), [offer.clone()]);
    doc.edit_feature(sketch, &def(side(TOP + 20.0))).unwrap();
    let taken = doc.spatial_loops_taken(entries);
    assert_eq!(taken.len(), 1, "{taken:?}");
    assert_eq!(taken[0].key, offer.key);
    assert_ne!(taken[0].region, offer.region);

    let mut construction = side(TOP);
    construction["curves"][2]["construction"] = json!(true);
    let construction = add(&mut doc, construction);
    let base = add(
        &mut doc,
        json!({"type": "sketch", "plane": "xy", "entities": [
            {"id": "p1", "type": "point", "at": [60, -60]},
            {"id": "p2", "type": "point", "at": [60, 60]},
            {"id": "c3", "type": "line", "start": "p1", "end": "p2"}]}),
    );
    let mut reference = side(TOP);
    reference["curves"][0] = json!({"id": "c5", "type": "reference",
        "source": {"sketch": base.to_string(), "curve": "c3"}});
    let reference = add(&mut doc, reference);
    for uid in [construction, reference] {
        assert_eq!(doc.status(uid).cloned(), Some(FeatureStatus::Ok));
        assert!(doc.spatial_loops(uid).is_empty(), "{uid}");
    }
}

/// Curves of a 3D sketch that lie in no one plane are still refused in
/// words.
#[test]
fn curves_in_no_one_plane_are_refused() {
    let mut doc = Document::new(MockKernel::default());
    let mut twisted = side(TOP);
    twisted["points"][3]["at"] = json!([10.0, -10.0, TOP]);
    add(&mut doc, twisted);
    let extrude = add(&mut doc, extrusion());
    let status = doc.status(extrude).cloned().expect("recomputed");
    assert!(
        format!("{status:?}").contains("do not lie in one plane"),
        "{status:?}"
    );
}
