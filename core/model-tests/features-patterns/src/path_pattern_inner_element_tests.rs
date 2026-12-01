// SPDX-License-Identifier: MIT
//! A path pattern of one element of an earlier pattern (mitcad#2710): its
//! `inner_elements` choose which of the inner pattern's elements it copies.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

/// The names of the hole's side faces on the block, sorted.
fn hole_sides(doc: &Document<MockKernel>) -> Vec<String> {
    let uid = "F2.b0".parse().unwrap();
    let mut names: Vec<String> = doc
        .body_shape(uid)
        .expect("the block")
        .faces
        .iter()
        .map(ToString::to_string)
        .filter(|f| f.contains("side(c1)"))
        .collect();
    names.sort();
    names
}

/// The path pattern of `objects` along the block's line c1 (from (0, 0) to
/// (60, 0)): one copy 15 along x.
fn along_c1(objects: &[FeatureUid], extra: Value) -> Value {
    let mut value = json!({"type": "path_pattern",
        "objects": {"type": "features", "features": objects},
        "path": {"type": "sketch_curve", "sketch": "F1", "curve": "c1"},
        "quantity": 2, "distance": 15, "distance_type": "spacing",
        "compute": "identical"});
    for (key, item) in extra.as_object().unwrap() {
        value[key] = item.clone();
    }
    value
}

#[test]
fn a_path_pattern_copies_the_chosen_elements_of_the_pattern_it_repeats() {
    let mut b = block();
    // A hole at (10, 10) through the block (Sketch2 F3, Extrude2 F4), and
    // a row of it, two 20 apart along x (F5): holes at x = 10 and 30.
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    let row = add(
        &mut b.doc,
        json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": [cut]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 20},
               "distance_type": "spacing", "compute": "identical"}),
    );
    assert_eq!(status(&b.doc, row), FeatureStatus::Ok);

    // Every element of the row by default: both holes 15 along x.
    let pattern = add(&mut b.doc, along_c1(&[row], json!({})));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)",
            "F5:inst1(F4:side(c1))",
            "F6:inst1(F4:side(c1))",
            "F6:inst1(F5:inst1(F4:side(c1)))",
        ]
    );

    // The row's element 1 only (the hole at x = 30, copied to x = 45), as a
    // design's path pattern copies the inner pattern's element at the
    // path's start.
    b.doc
        .edit_feature(
            pattern,
            &def(along_c1(&[row], json!({"inner_elements": [1]}))),
        )
        .unwrap();
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)",
            "F5:inst1(F4:side(c1))",
            "F6:inst1(F5:inst1(F4:side(c1)))",
        ]
    );
    // The definition keeps them.
    let answer: Value = serde_json::from_str(
        &b.doc
            .query(&json!({"query": "feature", "uid": pattern}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(answer["def"]["inner_elements"], json!([1]), "{answer}");

    // Element 0: the row's original once, as a pattern of the hole itself.
    b.doc
        .edit_feature(
            pattern,
            &def(along_c1(&[row], json!({"inner_elements": [0]}))),
        )
        .unwrap();
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)",
            "F5:inst1(F4:side(c1))",
            "F6:inst1(F4:side(c1))",
        ]
    );

    // An element the row does not have fails, in words.
    b.doc
        .edit_feature(
            pattern,
            &def(along_c1(&[row], json!({"inner_elements": [2]}))),
        )
        .unwrap();
    assert!(
        matches!(status(&b.doc, pattern), FeatureStatus::Failed(m)
            if m.contains("has 2 elements: there is no element 2")),
        "{:?}",
        status(&b.doc, pattern)
    );

    // Inner elements need a pattern among the objects, each number once.
    for (objects, inner, expected) in [
        (vec![cut], json!([1]), "need a pattern or mirror"),
        (vec![row], json!([1, 1]), "listed more than once"),
    ] {
        let error = b
            .doc
            .add_feature(
                &def(along_c1(&objects, json!({"inner_elements": inner}))),
                None,
            )
            .map(|_| ())
            .unwrap_err();
        assert!(error.to_string().contains(expected), "{error}");
    }
}

#[test]
fn a_rectangular_pattern_copies_the_chosen_elements_of_the_pattern_it_repeats() {
    // mitcad#2722: a rectangular pattern of an earlier pattern takes
    // `inner_elements` as a path pattern does (mitcad#2710).
    let mut b = block();
    // A hole at (10, 10) through the block (Sketch2 F3, Extrude2 F4), and
    // a row of it, two 20 apart along x (F5): holes at x = 10 and 30.
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    let row = add(
        &mut b.doc,
        json!({"type": "rectangular_pattern", "objects": {"type": "features", "features": [cut]},
               "direction1": {"axis": "x", "quantity": 2, "distance": 20},
               "distance_type": "spacing", "compute": "identical"}),
    );
    assert_eq!(status(&b.doc, row), FeatureStatus::Ok);
    // The row copied once 15 along y (F6).
    let along_y = |extra: Value| {
        let mut value = json!({"type": "rectangular_pattern",
            "objects": {"type": "features", "features": [row]},
            "direction1": {"axis": "y", "quantity": 2, "distance": 15},
            "distance_type": "spacing", "compute": "identical"});
        for (key, item) in extra.as_object().unwrap() {
            value[key] = item.clone();
        }
        value
    };

    // Every element of the row by default: both holes.
    let pattern = add(&mut b.doc, along_y(json!({})));
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)",
            "F5:inst1(F4:side(c1))",
            "F6:inst1(F4:side(c1))",
            "F6:inst1(F5:inst1(F4:side(c1)))",
        ]
    );

    // The row's element 1 only: the hole at x = 30, copied 15 along y.
    b.doc
        .edit_feature(pattern, &def(along_y(json!({"inner_elements": [1]}))))
        .unwrap();
    assert_eq!(status(&b.doc, pattern), FeatureStatus::Ok);
    assert_eq!(
        hole_sides(&b.doc),
        [
            "F4:side(c1)",
            "F5:inst1(F4:side(c1))",
            "F6:inst1(F5:inst1(F4:side(c1)))",
        ]
    );
    let answer: Value = serde_json::from_str(
        &b.doc
            .query(&json!({"query": "feature", "uid": pattern}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(answer["def"]["inner_elements"], json!([1]), "{answer}");

    // An element the row does not have fails, in words; inner elements
    // need a pattern among the objects.
    b.doc
        .edit_feature(pattern, &def(along_y(json!({"inner_elements": [2]}))))
        .unwrap();
    assert!(
        matches!(status(&b.doc, pattern), FeatureStatus::Failed(m)
            if m.contains("has 2 elements: there is no element 2")),
        "{:?}",
        status(&b.doc, pattern)
    );
    let mut plain = along_y(json!({"inner_elements": [1]}));
    plain["objects"]["features"] = json!([cut]);
    let error = b
        .doc
        .add_feature(&def(plain), None)
        .map(|_| ())
        .unwrap_err();
    assert!(
        error.to_string().contains("need a pattern or mirror"),
        "{error}"
    );
}
