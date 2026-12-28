// SPDX-License-Identifier: MIT
//! Rectangular Pattern's Distance Type To Object (mitcad#3316, reference/solid-features.md
//! "rectangular_pattern"): along a direction the extent is
//! measured from a face, an edge or a point of the original to the object
//! patterned to, less the offset, and the copies are spread evenly over it,
//! so that the last copy's face lands on the object. With the mock kernel,
//! whose prisms' end and start faces are planes at right angles to Z: a
//! 10 mm block (the boss) patterned along Z up to the far face of a taller
//! block (the plate).

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::RegionKey;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn preview(doc: &mut Document<MockKernel>, command: &Value) -> Value {
    serde_json::from_str(&doc.preview(&command.to_string()).unwrap()).unwrap()
}

/// The preview's elements' translations, by element number.
fn offsets(preview: &Value) -> Vec<[f64; 3]> {
    preview["elements"]
        .as_array()
        .unwrap_or_else(|| panic!("no elements: {preview}"))
        .iter()
        .map(|rows| std::array::from_fn(|r| rows[r][3].as_f64().expect("a number")))
        .collect()
}

/// The elements are these translations, in this order.
fn assert_offsets(preview: &Value, expected: &[[f64; 3]], what: &str) {
    let at = offsets(preview);
    assert_eq!(at.len(), expected.len(), "{what}: {preview}");
    for (e, (offset, wanted)) in at.iter().zip(expected).enumerate() {
        assert!(
            (0..3).all(|k| (offset[k] - wanted[k]).abs() < 1e-6),
            "{what}, element {e}: {offset:?}, expected {wanted:?}"
        );
    }
}

/// The elements are translations along Z by these distances.
fn assert_along_z(preview: &Value, expected: &[f64], what: &str) {
    let wanted: Vec<[f64; 3]> = expected.iter().map(|z| [0.0, 0.0, *z]).collect();
    assert_offsets(preview, &wanted, what);
}

/// The name of the face of `body` whose name starts with `prefix`.
fn face(doc: &Document<MockKernel>, body: &str, prefix: &str) -> String {
    doc.body_shape(body.parse().unwrap())
        .unwrap_or_else(|| panic!("no body {body}"))
        .faces
        .iter()
        .map(ToString::to_string)
        .find(|f| f.starts_with(prefix))
        .unwrap_or_else(|| panic!("{body} has no face {prefix}…"))
}

/// The boss: a 10 x 10 block 10 mm high (Extrude F2, body F2.b0, its top
/// face at z = 10); the plate: a 20 x 20 block at x = 50, 100 mm high
/// (Extrude F4 on Sketch F3, body F4.b0, its top face at z = 100). Returns
/// the plate's sketch and region, to change its height.
fn design() -> (Document<MockKernel>, FeatureUid, RegionKey) {
    let mut doc = Document::new(MockKernel::default());
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let boss = doc
        .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    assert_eq!(boss.to_string(), "F2");
    assert_eq!(status(&doc, boss), FeatureStatus::Ok);
    let plate_sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let plate_region = doc
        .add_rectangle(plate_sketch, [50.0, 0.0], &num(20.0), &num(20.0))
        .unwrap()
        .region;
    let plate = doc
        .add_feature(
            &extrude(plate_sketch, &[&plate_region], 100.0, "new_body", &[]),
            None,
        )
        .unwrap()
        .uid;
    assert_eq!(plate.to_string(), "F4");
    assert_eq!(status(&doc, plate), FeatureStatus::Ok);
    (doc, plate_sketch, plate_region)
}

/// The boss patterned along Z from its top face to the plate's top face.
fn pattern(doc: &Document<MockKernel>, quantity: u32) -> Value {
    json!({"type": "rectangular_pattern",
        "objects": {"type": "bodies", "bodies": ["F2.b0"]},
        "direction1": {"axis": {"type": "origin", "axis": "z"}, "quantity": quantity,
                       "from": {"body": "F2.b0", "face": face(doc, "F2.b0", "F2:end(")},
                       "to": {"body": "F4.b0", "face": face(doc, "F4.b0", "F4:end(")}},
        "distance_type": "to_object"})
}

fn add(doc: &mut Document<MockKernel>, value: &Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None).unwrap().uid
}

fn shown(doc: &mut Document<MockKernel>, uid: FeatureUid, value: &Value) -> Value {
    let shown = preview(
        doc,
        &json!({"cmd": "edit_feature", "uid": uid, "def": value}),
    );
    assert_eq!(shown["status"], "ok", "{shown}");
    shown
}

#[test]
fn the_last_copy_lands_on_the_object_and_follows_it() {
    let (mut doc, plate_sketch, plate_region) = design();
    let value = pattern(&doc, 5);
    let uid = add(&mut doc, &value);
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    // From z = 10 to z = 100: 90 mm in four steps; the last copy's top
    // face at 10 + 90 = 100, flush with the plate's.
    assert_along_z(
        &shown(&mut doc, uid, &value),
        &[0.0, 22.5, 45.0, 67.5, 90.0],
        "to the plate's top",
    );

    // The plate made 150 mm high: the copies spread over 140 mm on
    // recompute, the definition unchanged.
    doc.edit_feature(
        FeatureUid(4),
        &extrude(plate_sketch, &[&plate_region], 150.0, "new_body", &[]),
    )
    .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_along_z(
        &shown(&mut doc, uid, &value),
        &[0.0, 35.0, 70.0, 105.0, 140.0],
        "the plate made taller",
    );

    // Saved and opened again, the distance type and the objects stay.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern");
    assert_eq!(stored["distance_type"], "to_object", "{stored}");
    assert!(stored["direction1"].get("distance").is_none(), "{stored}");
    assert!(stored["direction1"]["to"].is_object(), "{stored}");
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    assert_eq!(status(&opened, uid), FeatureStatus::Ok);
}

#[test]
fn offset_symmetric_and_a_second_direction() {
    let (mut doc, ..) = design();
    let mut value = pattern(&doc, 5);
    let uid = add(&mut doc, &value);

    // An offset of 10 mm: the last copy stops 10 mm before the plate's
    // top, 80 mm in four steps.
    value["direction1"]["offset"] = json!(10.0);
    doc.edit_feature(uid, &def(value.clone())).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_along_z(
        &shown(&mut doc, uid, &value),
        &[0.0, 20.0, 40.0, 60.0, 80.0],
        "offset",
    );
    // A negative offset goes past the object.
    value["direction1"]["offset"] = json!(-10.0);
    assert_along_z(
        &shown(&mut doc, uid, &value),
        &[0.0, 25.0, 50.0, 75.0, 100.0],
        "negative offset",
    );

    // Symmetric: the outermost copies on both sides at 90 mm.
    value["direction1"]["offset"] = json!(0.0);
    value["direction1"]["symmetric"] = json!(true);
    assert_along_z(
        &shown(&mut doc, uid, &value),
        &[0.0, 45.0, 90.0, -45.0, -90.0],
        "symmetric",
    );

    // A second direction with its own objects: along X from the YZ plane
    // (x = 0) to a point at x = 60, three elements 30 mm apart; the first
    // direction two elements, 90 mm apart.
    let mut grid = pattern(&doc, 2);
    grid["direction2"] = json!({"axis": {"type": "origin", "axis": "x"}, "quantity": 3,
                                "from": "yz", "to": {"point": [60.0, 5.0, 5.0]}});
    doc.edit_feature(uid, &def(grid.clone())).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_offsets(
        &shown(&mut doc, uid, &grid),
        &[
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 90.0],
            [30.0, 0.0, 0.0],
            [30.0, 0.0, 90.0],
            [60.0, 0.0, 0.0],
            [60.0, 0.0, 90.0],
        ],
        "two directions",
    );
}

/// The failure's message for a person, and its places.
fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> (String, usize) {
    match status(doc, uid) {
        FeatureStatus::Failed(error) => (error.message.clone(), error.places.len()),
        other => panic!("the pattern did not fail: {other:?}"),
    }
}

#[test]
fn a_lost_object_or_a_slanted_plane_fails_the_pattern_in_words() {
    let (mut doc, ..) = design();
    let value = pattern(&doc, 5);
    let uid = add(&mut doc, &value);
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);

    // The plate suppressed: its face is gone; the message says which
    // object, in words, and the face's place is painted.
    doc.set_suppressed(FeatureUid(4), true).unwrap();
    let (message, places) = failure(&doc, uid);
    assert!(message.contains("the object to pattern to"), "{message}");
    assert!(!message.contains("F4"), "names in the message: {message}");
    assert!(places > 0, "no places: {message}");
    doc.set_suppressed(FeatureUid(4), false).unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);

    // A plane that is not at right angles to the direction.
    let mut slanted = value.clone();
    slanted["direction1"]["to"] = json!("xz");
    doc.edit_feature(uid, &def(slanted)).unwrap();
    let (message, _) = failure(&doc, uid);
    assert!(message.contains("right angles"), "{message}");

    // An offset as long as the distance.
    let mut short = value.clone();
    short["direction1"]["offset"] = json!(90.0);
    doc.edit_feature(uid, &def(short)).unwrap();
    let (message, _) = failure(&doc, uid);
    assert!(message.contains("offset"), "{message}");
}

#[test]
fn a_joint_origin_is_measured_to_at_its_origin() {
    // A joint origin level with the plate's top, its z slanted: as a mount
    // frame's (mitcad#6942), its origin is what the pattern goes up to.
    let (mut doc, ..) = design();
    let origin = add(
        &mut doc,
        &json!({"type": "joint_origin",
                "geometry": {"origin": [30.0, 5.0, 100.0], "normal": [1.0, 0.0, 1.0]}}),
    );
    let mut value = pattern(&doc, 5);
    value["direction1"]["to"] = json!(origin.to_string());
    let uid = add(&mut doc, &value);
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    assert_along_z(
        &shown(&mut doc, uid, &value),
        &[0.0, 22.5, 45.0, 67.5, 90.0],
        "to the joint origin",
    );
}

#[test]
fn the_definition_has_what_its_distance_type_needs() {
    let (mut doc, ..) = design();
    let value = pattern(&doc, 5);

    // No object to pattern to.
    let mut missing = value.clone();
    missing["direction1"].as_object_mut().unwrap().remove("to");
    let error = doc
        .add_feature(&def(missing), None)
        .unwrap_err()
        .to_string();
    assert!(error.contains("no object to pattern to"), "{error}");

    // A distance besides the objects.
    let mut both = value.clone();
    both["direction1"]["distance"] = json!(20.0);
    let error = doc.add_feature(&def(both), None).unwrap_err().to_string();
    assert!(error.contains("no distance of its own"), "{error}");

    // Objects with a spacing.
    let mut spaced = value.clone();
    spaced["distance_type"] = json!("spacing");
    spaced["direction1"]["distance"] = json!(20.0);
    let error = doc.add_feature(&def(spaced), None).unwrap_err().to_string();
    assert!(error.contains("only a pattern to an object"), "{error}");

    // A spacing without a distance.
    let error = doc
        .add_feature(
            &def(json!({"type": "rectangular_pattern",
                "objects": {"type": "bodies", "bodies": ["F2.b0"]},
                "direction1": {"axis": "z", "quantity": 3},
                "distance_type": "spacing"})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("has no distance"), "{error}");

    // A pattern on a path is not patterned to an object.
    let error = doc
        .add_feature(
            &def(json!({"type": "path_pattern",
                "objects": {"type": "bodies", "bodies": ["F2.b0"]},
                "path": {"type": "line", "start": [0.0, 0.0, 0.0], "end": [0.0, 0.0, 100.0]},
                "quantity": 3, "distance": 20.0, "distance_type": "to_object"})),
            None,
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("not patterned to an object"), "{error}");

    // A spacing pattern saves as before: no objects, no offset.
    let uid = add(
        &mut doc,
        &json!({"type": "rectangular_pattern",
            "objects": {"type": "bodies", "bodies": ["F2.b0"]},
            "direction1": {"axis": "z", "quantity": 3, "distance": 20.0},
            "distance_type": "spacing"}),
    );
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let stored = file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["type"] == "rectangular_pattern")
        .expect("the pattern");
    let direction = stored["direction1"].as_object().unwrap();
    assert!(direction.contains_key("distance"), "{stored}");
    for key in ["from", "to", "offset"] {
        assert!(!direction.contains_key(key), "{key}: {stored}");
    }
}
