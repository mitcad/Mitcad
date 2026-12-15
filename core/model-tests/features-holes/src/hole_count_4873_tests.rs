// SPDX-License-Identifier: MIT
//! A hole's number of holes in the `feature` query (mitcad#4873), which the
//! Hole panel's line gives, with the mock kernel on the 60 × 40 × 20 block
//! (its top face at z = 20, the profile sketch F1's lines c1 along y = 0
//! and c4 along x = 0): a hole on every point of its placement sketch
//! counts the sketch's points, and follows a point added there; a hole at
//! listed points counts them, one point as one hole.

use serde_json::{Value, json};

use mitcad_model::test_support::block;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, FeatureUid};
use mitcad_model_api::DocumentApi;

const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

/// A through hole of 5 mm with `placement`.
fn hole(placement: Value) -> Value {
    json!({"type": "hole", "placement": placement, "diameter": 5,
           "extent": {"type": "through_all"}})
}

/// A place on the block's top at `offset1` from F1's line c1 (y = 0) and
/// `offset2` from its line c4 (x = 0).
fn place(offset1: f64, offset2: f64) -> Value {
    json!({"face": {"body": "F2.b0", "face": TOP},
           "edge1": {"sketch": "F1", "curve": "c1"}, "offset1": offset1,
           "edge2": {"sketch": "F1", "curve": "c4"}, "offset2": offset2})
}

/// The `feature` query's number of holes of `uid`.
fn holes(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "feature", "uid": uid}))["holes"].clone()
}

#[test]
fn a_hole_on_every_point_of_its_sketch_counts_the_sketch_points() {
    let mut b = block();
    // Four holes clicked on the top, kept as their placement sketch.
    let reply = command(
        &mut b.doc,
        json!({"cmd": "add_feature",
               "def": hole(json!({"type": "face", "body": "F2.b0", "face": TOP,
                                  "points": [[15, 10, 20], [45, 10, 20], [45, 30, 20], [15, 30, 20]]})),
               "placement_sketch": [place(10.0, 15.0), place(10.0, 45.0), place(30.0, 45.0),
                                    place(30.0, 15.0)]}),
    );
    let uid: FeatureUid = reply["uid"].as_str().unwrap().parse().unwrap();
    let sketch: FeatureUid = reply["sketch"].as_str().unwrap().parse().unwrap();
    assert_eq!(b.doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(holes(&b.doc, uid), json!(4));

    // A point added to the sketch is one hole more.
    command(
        &mut b.doc,
        json!({"cmd": "sketch.add_point", "sketch": sketch, "at": [30.0, 20.0]}),
    );
    assert_eq!(holes(&b.doc, uid), json!(5));

    // The sketch itself is no hole: no count.
    assert_eq!(holes(&b.doc, sketch), Value::Null);
}

#[test]
fn a_hole_at_listed_points_counts_them() {
    let mut b = block();
    let listed = b
        .doc
        .add_feature(
            &mitcad_model::test_support::def(hole(
                json!({"type": "face", "body": "F2.b0", "face": TOP,
                       "points": [[15, 10, 20], [45, 10, 20]]}),
            )),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(holes(&b.doc, listed), json!(2));
    let one = b
        .doc
        .add_feature(
            &mitcad_model::test_support::def(hole(
                json!({"type": "face", "body": "F2.b0", "face": TOP, "points": [[30, 20, 20]]}),
            )),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(holes(&b.doc, one), json!(1));
}
