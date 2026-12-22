// SPDX-License-Identifier: MIT
//! An offset measured from faces at a distance keeps that distance
//! (mitcad#5927, a follow-up of mitcad#5789): a box joined to a linked
//! plate with X Offset 5 mm from the plate's end face stays 5 mm from that
//! face after the plate's design is made longer and Update Link reads it
//! again.
//!
//! The mock kernel reads a linked design's bodies as imported shapes whose
//! faces have no geometry of their own: the test gives the plate's end face
//! its plane as the linked file has it (`MockKernel::surfaces`), before and
//! after the file changed, as a reader of the real file would.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus, InsertOptions};
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    doc.command(&text)
        .map(|reply| serde_json::from_str(&reply).unwrap())
        .unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// The mock kernel with boxes whose sides are planes.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    kernel.box_face_outlines.set(true);
    kernel.box_edges.set(true);
    kernel.box_vertices.set(true);
    kernel
}

/// A box of `length` × `width` × `height` at the origin of the active
/// component. Its sides: bottom, top, side0 (front, -y), side1 (right,
/// +x), side2 (back, +y), side3 (left, -x).
fn box_body(doc: &mut Document<MockKernel>, length: f64, width: f64, height: f64) -> BodyUid {
    let made = run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
               "length": length, "width": width, "height": height, "operation": "new_body"}}),
    );
    let feature: FeatureUid = made["uid"].as_str().unwrap().parse().unwrap();
    BodyUid::new(feature, 0)
}

/// The face of `body` with the role `role`.
fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap_or_else(|| panic!("no face {role}"))
        .to_string()
}

fn on_face(occurrence: OccurrenceUid, body: BodyUid, face: &str) -> Value {
    json!({"occurrence": occurrence.to_string(), "geometry": {"body": body, "face": face}})
}

/// The plate as a design of its own: a box of `length` × 60 × 10.
fn write_plate(dir: &Path, length: f64) {
    let mut doc = Document::new(kernel());
    box_body(&mut doc, length, 60.0, 10.0);
    std::fs::write(dir.join("plate.mitcad"), doc.to_json()).unwrap();
}

/// The plate's end face (+x) where the linked file has it, a plate of
/// `length`.
fn plate_end(doc: &Document<MockKernel>, face: &str, length: f64) {
    doc.kernel().surfaces.borrow_mut().insert(
        face.to_owned(),
        SurfaceGeometry::Plane {
            origin: [length, 30.0, 5.0],
            normal: [1.0, 0.0, 0.0],
        },
    );
}

#[test]
fn x_offset_5_mm_from_a_linked_plates_end_stays_5_mm_after_update_link() {
    let dir = mitcad_model::testing::unique_temp_dir("5927-linked-plate");
    write_plate(&dir, 100.0);
    let base = dir.to_string_lossy().into_owned();
    let mut doc = Document::new(kernel());
    let options = InsertOptions {
        base: Some(dir.clone()),
        name: Some("Plate".to_owned()),
        ..InsertOptions::default()
    };
    let (linked, plate) = doc.insert_component("plate.mitcad", &options).unwrap();
    doc.set_occurrence_grounded(plate, true).unwrap();
    let plate_body = doc.component_bodies(linked)[0];
    let end = doc.body_shape(plate_body).unwrap().faces[1].to_string();
    plate_end(&doc, &end, 100.0);
    let (_, boxed) = doc
        .create_component(Some("Box"), Transform::translation([200.0, 0.0, 0.0]), true)
        .unwrap();
    let box_body = box_body(&mut doc, 20.0, 30.0, 15.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();

    // The box's bottom on the plate's xy plane (Flip), its front face
    // flush with the plate's xz plane, and its right face 5 mm beyond the
    // plate's end face along the joint's X axis.
    let plane = |name: &str| json!({"occurrence": plate.to_string(), "geometry": name});
    let side = |role: &str| on_face(boxed, box_body, &face(&doc, box_body, role));
    let cmd = json!({"cmd": "add_joint", "kind": "rigid", "flip": true,
                     "a": side("bottom"), "b": plane("xy"), "x_offset": "5 mm",
                     "offset_from": {
                         "x_offset": {"a": side("side1"), "b": on_face(plate, plate_body, &end)},
                         "y_offset": {"a": side("side0"), "b": plane("xz")}}});
    let added = run(&mut doc, cmd);
    assert_eq!(added["error"], Value::Null, "{added}");
    let joint: FeatureUid = added["uid"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    let at = |doc: &Document<MockKernel>| doc.placement(boxed).unwrap().apply_point([0.0; 3]);
    // The box's right face (its own x 20) at 105: 5 mm from the end at 100.
    assert_near(at(&doc), [85.0, 0.0, 0.0], "5 mm beyond the plate's end");
    let definition = |doc: &Document<MockKernel>| {
        let FeatureDef::Joint(j) = &doc.feature(joint).unwrap().def else {
            panic!("no joint");
        };
        (j.offset_from.clone(), j.x_offset)
    };
    let made = definition(&doc);

    // The plate's file made 40 mm longer: Update Link reads it again, its
    // end face now at 140. The row keeps its faces and its 5 mm, and the
    // box follows the end: still 5 mm from it.
    write_plate(&dir, 140.0);
    plate_end(&doc, &end, 140.0);
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base}),
    );
    assert_eq!(
        doc.body_shape(plate_body).unwrap().faces[1].to_string(),
        end,
        "the end face keeps its name"
    );
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok));
    assert_eq!(definition(&doc), made, "after Update Link");
    assert_near(at(&doc), [125.0, 0.0, 0.0], "still 5 mm from the end");
    mitcad_model::testing::remove_temp(&dir);
}
