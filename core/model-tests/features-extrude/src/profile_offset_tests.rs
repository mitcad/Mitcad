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
//! A planar body face's profile offset (mitcad#3903): the reporter's
//! recess cut inward, a new body and a join outward and inward, edited,
//! saved and opened again, the face followed upstream, up to a face and To
//! Next, zero as none, and the refusals.

use serde_json::{Value, json};

use mitcad_model::datum::SurfaceGeometry;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, FeatureUid};
use mitcad_model::kernel::BoundingBox;
use mitcad_model::test_support::{Block, block, def, num};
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

// A planar body face's profile offset (mitcad#3903): the 60 x 40 x 20 block
// of `test_support::block` (F2.b0) and its top.

/// The last body face extrusion the kernel made, `extrude_face ...`.
fn last_face_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|spec| spec.starts_with("extrude_face "))
        .cloned()
        .unwrap_or_default()
}

/// An extrusion of `face` of `body` with `extent`, `operation` and offset.
fn face_extrusion(
    body: BodyUid,
    face: &str,
    extent: Value,
    operation: &str,
    offset: Option<Value>,
) -> Value {
    let mut value = json!({"type": "extrude", "profile_face": {"body": body, "face": face},
                           "extent": extent, "operation": operation});
    if let Some(offset) = offset {
        value["profile_offset"] = offset;
    }
    value
}

fn distance(d: f64) -> Value {
    json!({"type": "distance", "distance": d})
}

fn top(b: &Block) -> String {
    format!("F2:end({})", b.region)
}

/// The reporter's case: the block's top 5 into the block, 3 mm inward, a
/// Cut that leaves a rim of 3 all round; the preview builds what the
/// command commits; the sides keep the names of the top's edges.
#[test]
fn a_body_face_offset_inward_cuts_a_recess() {
    let mut b = block();
    let top = top(&b);
    let cut = face_extrusion(
        b.body,
        &top,
        distance(-5.0),
        "cut",
        Some(json!({"distance": 3, "inward": true})),
    );
    let expected = format!("extrude_face F3 {top} key {top} reversed from 0: 5 profile offset -3");
    let command = json!({"cmd": "add_feature", "def": cut});
    b.doc.preview(&command.to_string()).unwrap();
    assert_eq!(last_face_spec(&b.doc), expected);
    let uid = add(&mut b.doc, cut);
    assert_eq!(uid, FeatureUid(3));
    ok(&b.doc, uid);
    assert_eq!(last_face_spec(&b.doc), expected);
    assert_eq!(
        b.history(b.body),
        format!("cut(prism(F2:0..20),face_prism(F3:{top}:-0..5))")
    );
    // No sketch region was offset.
    assert_eq!(b.doc.kernel().count("offset_regions"), 0);
}

/// The block's top as a New Body 15 out, 2 mm outward (the plan grows by 2
/// all round), edited to Inward (it shrinks by 2) and to Join; saved and
/// opened again; the block made 30 high upstream, the face followed.
#[test]
fn a_body_face_offset_survives_edits_saving_and_upstream_changes() {
    let mut b = block();
    let top = top(&b);
    let uid = add(
        &mut b.doc,
        face_extrusion(
            b.body,
            &top,
            distance(15.0),
            "new_body",
            Some(json!({"distance": 2})),
        ),
    );
    ok(&b.doc, uid);
    assert_eq!(
        last_face_spec(&b.doc),
        format!("extrude_face F3 {top} key {top} from 0: 15 profile offset 2")
    );
    assert_plan(committed_plan(&b.doc, uid), [-2.0, -2.0, 62.0, 42.0]);
    // The sides named after the top's edges, the caps after the top.
    let names = faces(&b.doc, uid);
    for name in [
        format!("F3:start({top})"),
        format!("F3:end({top})"),
        format!("F3:side(E{{{top}|F2:side(c1[c4,c2])}})"),
    ] {
        assert!(names.contains(&name), "{name} not in {names:?}");
    }

    let inward = face_extrusion(
        b.body,
        &top,
        distance(15.0),
        "new_body",
        Some(json!({"distance": "2 mm", "inward": true})),
    );
    let command = json!({"cmd": "edit_feature", "uid": "F3", "def": inward});
    b.doc.preview(&command.to_string()).unwrap();
    let previewed = plan(b.doc.preview_body(body(uid)).unwrap().bounds.unwrap());
    b.doc.command(&command.to_string()).unwrap();
    ok(&b.doc, uid);
    assert_plan(committed_plan(&b.doc, uid), [2.0, 2.0, 58.0, 38.0]);
    assert_eq!(previewed, committed_plan(&b.doc, uid));

    // Saved and opened again: the offset and its direction kept.
    let saved = b.doc.to_json();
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
    assert!(feature.get("profile_face").is_some(), "{feature}");
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    ok(&opened, uid);
    assert_eq!(
        last_face_spec(&opened),
        format!("extrude_face F3 {top} key {top} from 0: 15 profile offset -2")
    );
    assert_plan(committed_plan(&opened, uid), [2.0, 2.0, 58.0, 38.0]);

    // The block 30 high: the offset face is found on the new top.
    b.doc.set_parameter("d3", 30.0).unwrap();
    ok(&b.doc, uid);
    let bounds = b.doc.body_shape(body(uid)).unwrap().bounds.unwrap();
    assert!((bounds.min[2] - 30.0).abs() < 1e-9, "{bounds:?}");
    assert_plan(plan(bounds), [2.0, 2.0, 58.0, 38.0]);

    // Joined to the block, a shaft on it.
    b.doc
        .edit_feature(
            uid,
            &def(face_extrusion(
                b.body,
                &top,
                distance(15.0),
                "join",
                Some(json!({"distance": 2, "inward": true})),
            )),
        )
        .unwrap();
    ok(&b.doc, uid);
    assert_eq!(
        b.history(b.body),
        format!("join(prism(F2:0..30),face_prism(F3:{top}:0..15))")
    );
}

/// A distance of zero, or none, sends the face as it is: the extrusion is
/// the one made before profile offsets of faces.
#[test]
fn a_body_face_without_an_offset_is_extruded_as_before() {
    let mut b = block();
    let top = top(&b);
    let zero = add(
        &mut b.doc,
        face_extrusion(
            b.body,
            &top,
            distance(5.0),
            "new_body",
            Some(json!({"distance": 0, "inward": true})),
        ),
    );
    ok(&b.doc, zero);
    assert_eq!(
        last_face_spec(&b.doc),
        format!("extrude_face F3 {top} key {top} from 0: 5")
    );
    let none = add(
        &mut b.doc,
        face_extrusion(b.body, &top, distance(5.0), "new_body", None),
    );
    ok(&b.doc, none);
    assert_eq!(
        last_face_spec(&b.doc),
        format!("extrude_face F4 {top} key {top} from 0: 5")
    );
    assert_eq!(committed_plan(&b.doc, zero), committed_plan(&b.doc, none));
}

/// Up to the higher step's top and To Next: the offset goes with the face,
/// so the kernel trims the offset face where it reaches the target.
#[test]
fn a_body_face_offset_reaches_its_target_and_to_next() {
    let mut b = block();
    let lower = top(&b);
    let sketch = b.doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = b
        .doc
        .add_rectangle(sketch, [30.0, 0.0], &num(30.0), &num(40.0))
        .unwrap()
        .region;
    let step = b
        .doc
        .add_feature(
            &mitcad_model::test_support::extrude(sketch, &[&region], 30.0, "join", &[b.body]),
            None,
        )
        .unwrap()
        .uid;
    let higher = format!("{step}:end({region})");
    let face = json!({"type": "face", "body": b.body, "face": higher});
    let uid = add(
        &mut b.doc,
        face_extrusion(
            b.body,
            &lower,
            json!({"type": "to_object", "object": face}),
            "join",
            Some(json!({"distance": 2, "inward": true})),
        ),
    );
    ok(&b.doc, uid);
    assert_eq!(
        last_face_spec(&b.doc),
        format!(
            "extrude_face {uid} {lower} key {lower} from 0: to face {higher} extend true offset 0 \
             profile offset -2"
        )
    );
    // To Next into another block: the offset tool cut down to its next
    // face.
    let mut c = block();
    let top = top(&c);
    let mut next = face_extrusion(
        c.body,
        &top,
        json!({"type": "to_next"}),
        "cut",
        Some(json!({"distance": 3, "inward": true})),
    );
    next["flip"] = json!(true);
    let cut = add(&mut c.doc, next);
    ok(&c.doc, cut);
    let spec = last_face_spec(&c.doc);
    assert!(
        spec.starts_with(&format!(
            "extrude_face {cut} {top} key {top} reversed from 0: to "
        )),
        "{spec}"
    );
    assert!(spec.ends_with(" profile offset -3"), "{spec}");
}

/// Refused in words: a negative distance, thin walls, a revolution of a
/// face, an inward offset that leaves nothing, a curved face.
#[test]
fn body_face_offsets_that_cannot_be_made_are_refused() {
    let mut b = block();
    let top = top(&b);
    let refused = |doc: &mut Document<MockKernel>, value: Value, text: &str| {
        let why = doc.add_feature(&def(value), None).unwrap_err().to_string();
        assert!(why.contains(text), "{text}: {why}");
    };
    refused(
        &mut b.doc,
        face_extrusion(
            b.body,
            &top,
            distance(5.0),
            "join",
            Some(json!({"distance": -1})),
        ),
        "must not be negative",
    );
    let mut thin = face_extrusion(
        b.body,
        &top,
        distance(5.0),
        "join",
        Some(json!({"distance": 1})),
    );
    thin["thin"] = json!({"location": "side1", "thickness": 1});
    refused(&mut b.doc, thin, "not to thin walls");
    let revolution = json!({"type": "revolve", "profile_face": {"body": b.body, "face": top},
                            "axis": "y", "extent": {"type": "full"}, "operation": "new_body",
                            "profile_offset": {"distance": 1}});
    refused(&mut b.doc, revolution, "a revolved body face");
    // 21 inward leaves nothing of the 40 mm wide top.
    let uid = add(
        &mut b.doc,
        face_extrusion(
            b.body,
            &top,
            distance(5.0),
            "new_body",
            Some(json!({"distance": 21, "inward": true})),
        ),
    );
    let message = error(&b.doc, uid);
    assert!(message.contains("nothing of it would be left"), "{message}");
    // A curved face, along a direction of its own.
    let side = "F2:side(c1[c4,c2])";
    b.doc.kernel().surfaces.borrow_mut().insert(
        side.to_owned(),
        SurfaceGeometry::Cylinder {
            origin: [0.0, 0.0, 0.0],
            axis: [0.0, 0.0, 1.0],
            radius: 5.0,
        },
    );
    let mut curved = face_extrusion(
        b.body,
        side,
        distance(5.0),
        "new_body",
        Some(json!({"distance": 1})),
    );
    curved["direction"] = json!([0, -1, 0]);
    let uid = add(&mut b.doc, curved);
    let message = error(&b.doc, uid);
    assert!(
        message.contains("a profile offset takes a planar face"),
        "{message}"
    );
}
