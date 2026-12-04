// SPDX-License-Identifier: MIT
//! Profile offsets of a solid Extrude and Revolve (mitcad#3211, GitHub
//! mitcad/Mitcad#975) with the mock kernel: a 60 x 40 plate with a hole of
//! radius 10 offset outward (the plate grows, the hole shrinks) and inward
//! (the other way); the preview, the committed feature and the design saved
//! and opened again build the same profiles; the sketch still feeds another
//! feature at its own size; a distance of zero builds what no offset
//! builds; the faces keep their names; and the refusals in words: a
//! negative distance, an offset with thin walls, an inward offset that
//! leaves nothing, and a revolution the offset carries across its axis.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// Sketch1 (F1) on XY: a 60 x 40 rectangle (c1..c4) with a circle of
/// radius 10 in its middle; the plate's region (the rectangle less
/// the circle) and the circle's.
struct Plate {
    doc: Document<MockKernel>,
    plate: RegionKey,
    disc: RegionKey,
}

fn plate() -> Plate {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    assert_eq!(sketch, FeatureUid(1));
    let plate = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(60.0), &num(40.0))
        .unwrap()
        .region;
    let disc = doc
        .add_circle(sketch, [30.0, 20.0], &num(20.0))
        .unwrap()
        .region;
    Plate { doc, plate, disc }
}

fn extrusion(region: &RegionKey, offset: Option<Value>) -> Value {
    let mut value = json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": region}],
                           "extent": {"type": "distance", "distance": 10},
                           "operation": "new_body"});
    if let Some(offset) = offset {
        value["profile_offset"] = offset;
    }
    value
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn ok(doc: &Document<MockKernel>, uid: FeatureUid) {
    assert_eq!(
        status(doc, uid),
        FeatureStatus::Ok,
        "{:?}",
        status(doc, uid)
    );
}

fn error(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match status(doc, uid) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

/// The last profile offset the kernel made, `offset_regions <d>: <loops>`.
fn last_offset(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with("offset_regions "))
        .cloned()
        .unwrap_or_default()
}

fn body(uid: FeatureUid) -> BodyUid {
    format!("{uid}.b0").parse().unwrap()
}

/// The box of a body's plan (x and y).
fn plan(bounds: BoundingBox) -> [f64; 4] {
    [bounds.min[0], bounds.min[1], bounds.max[0], bounds.max[1]]
}

/// A plan within 1e-9 mm of the expected one: the offset corners are where
/// moved lines cross, computed to the last bits.
#[track_caller]
fn assert_plan(actual: [f64; 4], expected: [f64; 4]) {
    assert!(
        actual
            .iter()
            .zip(expected)
            .all(|(a, e)| (a - e).abs() < 1e-9),
        "{actual:?} != {expected:?}"
    );
}

fn committed_plan(doc: &Document<MockKernel>, uid: FeatureUid) -> [f64; 4] {
    plan(doc.body_shape(body(uid)).unwrap().bounds.unwrap())
}

fn faces(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<String> {
    doc.body_shape(body(uid))
        .unwrap()
        .faces
        .iter()
        .map(ToString::to_string)
        .collect()
}

#[test]
fn extrude_offsets_a_plate_with_a_hole_outward_and_inward() {
    let mut p = plate();
    let outward = extrusion(&p.plate, Some(json!({"distance": 2})));
    // The preview builds what the command commits.
    let command = json!({"cmd": "add_feature", "def": outward});
    p.doc.preview(&command.to_string()).unwrap();
    let previewed = plan(
        p.doc
            .preview_body(body(FeatureUid(2)))
            .unwrap()
            .bounds
            .unwrap(),
    );
    assert_eq!(last_offset(&p.doc), "offset_regions 2: LLLL | C8");
    let uid = add(&mut p.doc, outward);
    assert_eq!(uid, FeatureUid(2));
    ok(&p.doc, uid);
    assert_eq!(last_offset(&p.doc), "offset_regions 2: LLLL | C8");
    assert_plan(committed_plan(&p.doc, uid), [-2.0, -2.0, 62.0, 42.0]);
    assert_eq!(previewed, committed_plan(&p.doc, uid));
    // The faces are named after the sketch's curves as without an offset.
    let names = faces(&p.doc, uid);
    // The hole's side is named after the circle, the disc's one segment.
    let circle = p.disc.segments().next().expect("the disc's circle");
    assert!(names.contains(&format!("F2:side({circle})")), "{names:?}");
    assert!(
        names.iter().filter(|n| n.starts_with("F2:side(c")).count() == 5,
        "{names:?}"
    );

    // Inward: the plate shrinks, the hole grows; preview and commit agree.
    let inward = extrusion(&p.plate, Some(json!({"distance": 2, "inward": true})));
    let command = json!({"cmd": "edit_feature", "uid": "F2", "def": inward});
    p.doc.preview(&command.to_string()).unwrap();
    let previewed = plan(p.doc.preview_body(body(uid)).unwrap().bounds.unwrap());
    assert_eq!(last_offset(&p.doc), "offset_regions -2: LLLL | C12");
    p.doc.command(&command.to_string()).unwrap();
    ok(&p.doc, uid);
    assert_eq!(last_offset(&p.doc), "offset_regions -2: LLLL | C12");
    assert_plan(committed_plan(&p.doc, uid), [2.0, 2.0, 58.0, 38.0]);
    assert_eq!(previewed, committed_plan(&p.doc, uid));
}

#[test]
fn an_offset_is_saved_and_opened_again() {
    let mut p = plate();
    let uid = add(
        &mut p.doc,
        extrusion(
            &p.plate,
            Some(json!({"distance": "1.5 mm", "inward": true})),
        ),
    );
    ok(&p.doc, uid);
    let saved = p.doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let feature = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .cloned()
        .unwrap();
    assert_eq!(
        feature["profile_offset"]["inward"],
        json!(true),
        "{feature}"
    );
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    ok(&opened, uid);
    assert_eq!(last_offset(&opened), "offset_regions -1.5: LLLL | C11.5");
    assert_plan(committed_plan(&opened, uid), [1.5, 1.5, 58.5, 38.5]);
}

#[test]
fn the_sketch_feeds_other_features_at_its_own_size() {
    let mut p = plate();
    let grown = add(
        &mut p.doc,
        extrusion(&p.plate, Some(json!({"distance": 3}))),
    );
    ok(&p.doc, grown);
    let offsets = p.doc.kernel().count("offset_regions");
    // Another extrusion of the same region, and one of the hole's disc.
    let plain = add(&mut p.doc, extrusion(&p.plate, None));
    let disc = add(&mut p.doc, extrusion(&p.disc, None));
    ok(&p.doc, plain);
    ok(&p.doc, disc);
    assert_plan(committed_plan(&p.doc, grown), [-3.0, -3.0, 63.0, 43.0]);
    assert_plan(committed_plan(&p.doc, plain), [0.0, 0.0, 60.0, 40.0]);
    assert_plan(committed_plan(&p.doc, disc), [20.0, 10.0, 40.0, 30.0]);
    // Neither of them asked for an offset.
    assert_eq!(p.doc.kernel().count("offset_regions"), offsets);
}

#[test]
fn a_distance_of_zero_builds_what_no_offset_builds() {
    let mut p = plate();
    let plain = add(&mut p.doc, extrusion(&p.plate, None));
    let zero = add(
        &mut p.doc,
        extrusion(&p.plate, Some(json!({"distance": 0, "inward": true}))),
    );
    ok(&p.doc, zero);
    assert_eq!(p.doc.kernel().count("offset_regions"), 0);
    assert_eq!(committed_plan(&p.doc, zero), committed_plan(&p.doc, plain));
    let history = |uid: FeatureUid| p.doc.body_shape(body(uid)).unwrap().history.clone();
    assert_eq!(
        history(zero).replace("F3", "F"),
        history(plain).replace("F2", "F")
    );
}

#[test]
fn offsets_that_cannot_be_made_are_refused_in_words() {
    let mut p = plate();
    // A negative distance: the direction is Inward's.
    let refused = p
        .doc
        .add_feature(
            &def(extrusion(&p.plate, Some(json!({"distance": -1})))),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(refused.contains("must not be negative"), "{refused}");
    assert!(refused.contains("Inward"), "{refused}");
    // Thin walls follow the curves themselves.
    let mut thin = extrusion(&p.plate, Some(json!({"distance": 1})));
    thin["thin"] = json!({"location": "side1", "thickness": 1});
    let refused = p.doc.add_feature(&def(thin), None).unwrap_err().to_string();
    assert!(refused.contains("not to thin walls"), "{refused}");
    // An inward offset of 25 leaves nothing of the 40 mm wide plate.
    let uid = add(
        &mut p.doc,
        extrusion(&p.plate, Some(json!({"distance": 25, "inward": true}))),
    );
    let message = error(&p.doc, uid);
    assert!(message.contains("nothing of it would be left"), "{message}");
}

#[test]
fn thin_walls_are_placed_as_before() {
    let mut p = plate();
    let mut thin = extrusion(&p.plate, None);
    thin["thin"] = json!({"location": "side1", "thickness": 1});
    let uid = add(&mut p.doc, thin);
    ok(&p.doc, uid);
    assert_eq!(p.doc.kernel().count("offset_regions"), 0);
}

/// A full revolution about the sketch's y axis.
fn revolution(region: &RegionKey, offset: Option<Value>) -> Value {
    let mut value = json!({"type": "revolve", "profiles": [{"sketch": "F1", "region": region}],
                           "axis": "y", "extent": {"type": "full"}, "operation": "new_body"});
    if let Some(offset) = offset {
        value["profile_offset"] = offset;
    }
    value
}

#[test]
fn revolve_offsets_a_profile_with_a_hole_outward_and_inward() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    // A 20 x 20 square 20 from the axis with a hole of radius 4.
    let square = doc
        .add_rectangle(sketch, [20.0, 0.0], &num(20.0), &num(20.0))
        .unwrap()
        .region;
    doc.add_circle(sketch, [30.0, 10.0], &num(8.0)).unwrap();
    let outward = revolution(&square, Some(json!({"distance": 1})));
    let command = json!({"cmd": "add_feature", "def": outward});
    doc.preview(&command.to_string()).unwrap();
    assert_eq!(last_offset(&doc), "offset_regions 1: LLLL | C3");
    let uid = add(&mut doc, outward);
    ok(&doc, uid);
    assert_eq!(last_offset(&doc), "offset_regions 1: LLLL | C3");
    let inward = revolution(&square, Some(json!({"distance": 1, "inward": true})));
    doc.edit_feature(uid, &def(inward)).unwrap();
    ok(&doc, uid);
    assert_eq!(last_offset(&doc), "offset_regions -1: LLLL | C5");
    // Saved and opened again, the same.
    let saved = doc.to_json();
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    opened.recompute();
    ok(&opened, uid);
    assert_eq!(last_offset(&opened), "offset_regions -1: LLLL | C5");
}

#[test]
fn revolve_refuses_an_offset_across_its_axis() {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    // A profile drawn up to the axis: a 10 x 20 rectangle from x = 0.
    let half = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(20.0))
        .unwrap()
        .region;
    let uid = add(&mut doc, revolution(&half, Some(json!({"distance": 1}))));
    let message = error(&doc, uid);
    assert!(message.contains("across the revolve axis"), "{message}");
    // Inward it leaves the axis: a tube.
    doc.edit_feature(
        uid,
        &def(revolution(
            &half,
            Some(json!({"distance": 1, "inward": true})),
        )),
    )
    .unwrap();
    ok(&doc, uid);
    assert_eq!(last_offset(&doc), "offset_regions -1: LLLL");
}
