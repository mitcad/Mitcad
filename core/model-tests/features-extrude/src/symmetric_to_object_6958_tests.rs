// SPDX-License-Identifier: MIT
//! Extrude both ways up to an object (mitcad#6958, GitHub
//! mitcad/Mitcad#1984): `to_object` with `both_sides`, with the mock
//! kernel. What reaches the kernel (side one up to the object with its
//! offset, side two as side one mirrored, both with the side's taper), for
//! sketch profiles, thin walls and a body face; an object of another
//! component by its link, followed when it moves; the stored form; and
//! `to_object` without `both_sides` as before. The lengths themselves are
//! the kernel's: geometry.extrude_symmetric_to_object and
//! cli.extrude_symmetric_to_object.

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{block, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn last_spec(doc: &Document<MockKernel>) -> String {
    doc.kernel()
        .specs
        .borrow()
        .last()
        .cloned()
        .unwrap_or_default()
}

/// Feature `uid`'s extent as the design file writes it.
fn stored_extent(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["features"]
        .as_array()
        .unwrap()
        .iter()
        .find(|f| f["uid"] == uid.to_string())
        .expect("the feature")["extent"]
        .clone()
}

#[test]
fn both_sides_go_as_far_as_the_object_of_the_same_component() {
    let mut b = block();
    let top = format!("F2:end({})", b.region);
    let object = json!({"type": "face", "body": b.body, "face": top});
    let extrusion = |extent: Value, extra: Value| {
        let mut value = json!({"type": "extrude",
            "profiles": [{"sketch": b.sketch, "region": b.region}],
            "extent": extent, "operation": "new_body"});
        for (key, field) in extra.as_object().unwrap() {
            value[key] = field.clone();
        }
        value
    };
    let symmetric = json!({"type": "to_object", "object": object, "offset": 2,
                           "both_sides": true, "taper": 0.1});
    let uid = add(&mut b.doc, extrusion(symmetric.clone(), json!({})));
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with(&format!(
            "from offset 0: to face {top} extend true offset 2 taper 0.1; mirrored taper 0.1"
        )),
        "{spec}"
    );
    // The file keeps the form, `through_all`'s way of both sides.
    let stored = stored_extent(&b.doc, uid);
    assert_eq!(stored["type"], "to_object", "{stored}");
    assert_eq!(stored["both_sides"], json!(true), "{stored}");
    let mut loaded = Document::from_json(&b.doc.to_json(), MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(status(&loaded, uid), FeatureStatus::Ok);
    assert_eq!(last_spec(&loaded), spec);

    // The offset is the feature's parameter.
    b.doc
        .edit_feature(
            uid,
            &def(extrusion(
                json!({"type": "to_object", "object": object, "offset": -3, "both_sides": true}),
                json!({"start": {"type": "offset", "offset": 4},
                       "thin": {"location": "side1", "thickness": 1}}),
            )),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with(&format!(
            "from offset 4: to face {top} extend true offset -3 taper 0 thin Side1 1; \
             mirrored taper 0 thin Side1 1"
        )),
        "{spec}"
    );

    // Without `both_sides` one side as before, and the field left out.
    b.doc
        .edit_feature(
            uid,
            &def(extrusion(
                json!({"type": "to_object", "object": object}),
                json!({}),
            )),
        )
        .unwrap();
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&b.doc);
    assert!(
        spec.ends_with(&format!("to face {top} extend true offset 0 taper 0")),
        "{spec}"
    );
    assert!(stored_extent(&b.doc, uid).get("both_sides").is_none());
}

#[test]
fn a_body_face_goes_both_ways_up_to_an_object() {
    let mut b = block();
    let top = format!("F2:end({})", b.region);
    let plane = json!({"type": "plane", "plane": {"origin": [0, 0, 30], "normal": [0, 0, 1]}});
    let uid = add(
        &mut b.doc,
        json!({"type": "extrude", "profile_face": {"body": b.body, "face": top},
               "extent": {"type": "to_object", "object": plane, "both_sides": true, "taper": 0.1},
               "operation": "new_body"}),
    );
    assert_eq!(status(&b.doc, uid), FeatureStatus::Ok);
    assert_eq!(
        last_spec(&b.doc),
        format!(
            "extrude_face F3 {top} key {top} from 0: to plane [0.0, 0.0, 30.0] [0.0, 0.0, 1.0] \
             offset 0; mirrored taper 0.1 0.1"
        )
    );
}

/// The reporter's case: the object belongs to another component, side by
/// side with the extrusion's, and goes with its body's link; the extrusion
/// follows it when its component moves.
#[test]
fn an_object_of_another_component_is_followed_both_ways() {
    let at = |x: f64, y: f64, z: f64| Transform::translation([x, y, z]);
    let mut doc = Document::new(MockKernel::default());
    let rectangle = |doc: &mut Document<MockKernel>| {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        (sketch, region)
    };
    doc.create_component(Some("A"), at(100.0, 0.0, 10.0), true)
        .unwrap();
    let (sketch, region) = rectangle(&mut doc);
    let made = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let body = BodyUid::new(made, 0);
    let face = format!("{made}:end({region})");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.create_component(Some("B"), at(0.0, 50.0, -3.0), true)
        .unwrap();
    let (sketch, region) = rectangle(&mut doc);
    let extrusion = |object: Value| {
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "to_object", "object": object, "both_sides": true},
               "object_links": {body.to_string(): {"source": "O1", "target": "O2"}},
               "operation": "new_body"})
    };
    let uid = add(
        &mut doc,
        extrusion(json!({"type": "face", "body": body, "face": face})),
    );
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(
        spec.ends_with(&format!(
            "to face {face} extend true offset 0 taper 0; mirrored taper 0"
        )),
        "{spec}"
    );

    // Its whole body, whose place the mock kernel tells: A in B's
    // coordinates, before and after A is moved up 10.
    doc.edit_feature(uid, &def(extrusion(json!({"type": "body", "body": body}))))
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(
        spec.contains(",100,-50,13") && spec.ends_with("; mirrored taper 0"),
        "{spec}"
    );
    doc.set_occurrence_transform(OccurrenceUid(1), at(100.0, 0.0, 20.0), false)
        .unwrap();
    assert_eq!(status(&doc, uid), FeatureStatus::Ok);
    let spec = last_spec(&doc);
    assert!(
        spec.contains(",100,-50,23") && spec.ends_with("; mirrored taper 0"),
        "{spec}"
    );
}
