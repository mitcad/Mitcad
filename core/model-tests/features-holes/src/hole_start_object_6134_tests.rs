// SPDX-License-Identifier: MIT
//! Holes of a sketch's points that start on a picked face or plane instead
//! of the sketch's (mitcad#6134, cloud report #2348): `sketch_points` with
//! `start`, with the mock kernel.
//!
//! - The reported case: one sketch on XY with points under two bodies of
//!   different heights, a Hole for each body started on its top face: its
//!   holes are at its points on that face and go into the body; a point
//!   moved in the sketch moves its hole, a body made higher takes its
//!   holes' starts with it.
//! - Which way the holes go: against a face's normal into the body whichever
//!   way the sketch faces, against a slanting plane's normal, from a plane
//!   facing away from the sketch as from the sketch's plane, and turned
//!   round by `flip`.
//! - A start square to the sketch fails the hole in words, an axis is
//!   refused, and a hole without `start` is saved and placed as before.

use serde_json::{Value, json};

use mitcad_model::test_support::{block, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{BodyUid, Document, FaceName, FeatureStatus, FeatureUid, features::SketchPlane};
use mitcad_model_api::DocumentApi;

type Point = [f64; 3];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn placement_of(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let query = json!({"query": "feature", "uid": uid}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&query).unwrap()).unwrap();
    answer["def"]["placement"].clone()
}

/// The start and the direction of each hole of `uid`, as the kernel was
/// asked for them last (`hole F5 at [([x, y, z], [x, y, z]), …] diameter`).
fn holes(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<(Point, Point)> {
    let begins = format!("hole {uid} at ");
    let specs = doc.kernel().specs.borrow();
    let spec = specs
        .iter()
        .rev()
        .find_map(|spec| spec.strip_prefix(&begins))
        .unwrap_or_else(|| panic!("no hole of {uid} was made"));
    let listed = spec.split(" diameter").next().unwrap();
    serde_json::from_str(&listed.replace('(', "[").replace(')', "]")).unwrap()
}

fn assert_near(at: Point, expected: Point) {
    let far = at
        .iter()
        .zip(expected)
        .map(|(a, b)| (a - b).abs())
        .fold(0.0, f64::max);
    assert!(far < 1e-6, "{at:?} is not {expected:?}");
}

/// Asserts the holes of `uid`: all going along `direction` from `starts`.
fn assert_holes(doc: &Document<MockKernel>, uid: FeatureUid, starts: &[Point], direction: Point) {
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    let made = holes(doc, uid);
    assert_eq!(made.len(), starts.len(), "{made:?}");
    for ((at, way), start) in made.into_iter().zip(starts) {
        assert_near(at, *start);
        assert_near(way, direction);
    }
}

/// A sketch on XY with a point at each of `at`, and the points' names.
fn sketch_with_points(
    doc: &mut Document<MockKernel>,
    at: &[[f64; 2]],
) -> (FeatureUid, Vec<String>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let names = at
        .iter()
        .map(|xy| {
            let made = command(
                doc,
                json!({"cmd": "sketch.add_point", "sketch": sketch, "at": xy}),
            );
            made["entities"][0].as_str().unwrap().to_owned()
        })
        .collect();
    (sketch, names)
}

/// A blind hole of 6 mm, 8 mm deep, at `placement`.
fn hole(placement: Value, participants: &[BodyUid]) -> Value {
    json!({"type": "hole", "placement": placement, "diameter": 6, "flat": true,
           "extent": {"type": "distance", "depth": 8}, "participants": participants})
}

#[test]
fn a_sketch_under_two_bodies_starts_its_holes_on_each_body_s_top() {
    // Body 1: 60 x 40, 20 high; body 2 beside it from x = 100: 40 x 40, 35
    // high.
    let mut b = block();
    let low_top = FaceName::end(b.extrude, b.region.clone());
    let second = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(second, [100.0, 0.0], &num(40.0), &num(40.0))
        .unwrap()
        .region;
    let tall = b
        .doc
        .add_feature(&extrude(second, &[&region], 35.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let tall_body = BodyUid::new(tall, 0);
    let tall_top = FaceName::end(tall, region);

    let (sketch, p) = sketch_with_points(
        &mut b.doc,
        &[[10.0, 10.0], [50.0, 30.0], [110.0, 10.0], [130.0, 30.0]],
    );
    let on_low = json!({"type": "sketch_points", "sketch": sketch.to_string(), "points": [p[0], p[1]],
                        "start": {"body": b.body, "face": low_top}});
    let on_tall = json!({"type": "sketch_points", "sketch": sketch.to_string(), "points": [p[2], p[3]],
                         "start": {"body": tall_body, "face": tall_top}});
    let mut add = |placement: &Value, body: BodyUid| {
        b.doc
            .add_feature(&def(hole(placement.clone(), &[body])), None)
            .unwrap()
            .uid
    };
    let low_holes = add(&on_low, b.body);
    let tall_holes = add(&on_tall, tall_body);

    let down = [0.0, 0.0, -1.0];
    assert_holes(
        &b.doc,
        low_holes,
        &[[10.0, 10.0, 20.0], [50.0, 30.0, 20.0]],
        down,
    );
    assert_holes(
        &b.doc,
        tall_holes,
        &[[110.0, 10.0, 35.0], [130.0, 30.0, 35.0]],
        down,
    );
    assert_eq!(placement_of(&b.doc, low_holes), on_low);
    assert_eq!(placement_of(&b.doc, tall_holes), on_tall);

    // A point of the sketch moved moves its hole on its face.
    command(
        &mut b.doc,
        json!({"cmd": "sketch.move", "sketch": sketch, "entities": [p[2]], "by": [5, 3]}),
    );
    assert_holes(
        &b.doc,
        tall_holes,
        &[[115.0, 13.0, 35.0], [130.0, 30.0, 35.0]],
        down,
    );
    // Body 1 made higher (its height is d3): its holes start on its top.
    command(
        &mut b.doc,
        json!({"cmd": "set_parameter", "name": "d3", "value": 25}),
    );
    assert_holes(
        &b.doc,
        low_holes,
        &[[10.0, 10.0, 25.0], [50.0, 30.0, 25.0]],
        down,
    );
}

#[test]
fn the_holes_go_into_the_face_or_as_from_the_sketch() {
    let mut b = block();
    let bottom = FaceName::start(b.extrude, b.region.clone());
    let (sketch, p) = sketch_with_points(&mut b.doc, &[[10.0, 10.0]]);
    let mut add = |start: Value, flip: bool| {
        let placement = json!({"type": "sketch_points", "sketch": sketch, "points": [p[0]],
                               "start": start});
        let mut hole = hole(placement, &[]);
        hole["flip"] = json!(flip);
        let uid = b.doc.add_feature(&def(hole), None).unwrap().uid;
        assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
        let made = holes(&b.doc, uid);
        assert_eq!(made.len(), 1, "{made:?}");
        made[0]
    };
    // The body's bottom face, which faces away from the sketch's normal:
    // into the body, up.
    let (at, way) = add(json!({"body": b.body, "face": bottom}), false);
    assert_near(at, [10.0, 10.0, 0.0]);
    assert_near(way, [0.0, 0.0, 1.0]);
    // A plane has no material side: the way the holes go from the sketch's
    // plane, whichever way the plane faces, and Flip turns it round.
    for normal in [1, -1] {
        let plane = json!({"origin": [0, 0, 12], "normal": [0, 0, normal]});
        let (at, way) = add(plane.clone(), false);
        assert_near(at, [10.0, 10.0, 12.0]);
        assert_near(way, [0.0, 0.0, -1.0]);
        let (at, way) = add(plane, true);
        assert_near(at, [10.0, 10.0, 12.0]);
        assert_near(way, [0.0, 0.0, 1.0]);
    }
    // A slanting plane: the point carried straight up onto it, the hole
    // square to it.
    let (at, way) = add(
        json!({"origin": [0, 0, 20], "normal": [0, -0.6, 0.8]}),
        false,
    );
    assert_near(at, [10.0, 10.0, 27.5]);
    assert_near(way, [0.0, 0.6, -0.8]);
}

#[test]
fn a_start_the_points_never_meet_fails_and_none_is_as_before() {
    let mut b = block();
    let (sketch, p) = sketch_with_points(&mut b.doc, &[[10.0, 10.0]]);
    let started = |start: Value| {
        let placement = json!({"type": "sketch_points", "sketch": sketch, "points": [p[0]],
                               "start": start});
        def(hole(placement, &[]))
    };
    // XZ stands square to a sketch on XY.
    let uid = b.doc.add_feature(&started(json!("xz")), None).unwrap().uid;
    assert_eq!(
        b.doc.status(uid),
        Some(&FeatureStatus::failed(
            "the hole's start stands square to its sketch, so the sketch's points never meet \
             it: pick a face or a plane that lies across the sketch's normal"
        ))
    );
    // An axis is no plane.
    let refused = b
        .doc
        .add_feature(&started(json!("x")), None)
        .unwrap_err()
        .to_string();
    assert!(refused.contains("is not a plane"), "{refused}");

    // Without a start: on the sketch's plane, saved without the field.
    let plain = json!({"type": "sketch_points", "sketch": sketch.to_string(), "points": [p[0]]});
    let uid = b
        .doc
        .add_feature(&def(hole(plain.clone(), &[])), None)
        .unwrap()
        .uid;
    assert_holes(&b.doc, uid, &[[10.0, 10.0, 0.0]], [0.0, 0.0, -1.0]);
    assert_eq!(placement_of(&b.doc, uid), plain);
}
