// SPDX-License-Identifier: MIT
//! A link that stood for its design's one component and comes back whole
//! (mitcad#2441) with a mount frame (mitcad#3480, follow-up of
//! mitcad#3388), with the mock kernel:
//!
//! - the link's mount frames are joint origins of the linked component on
//!   fixed planes (`mounts::add_linked_mounts`): a joint, or an as-built
//!   joint, made on a fixed point of the link and aimed along one is
//!   refused in words, before and after the link comes back whole, so a
//!   point cannot go on into the new occurrence while its direction stays
//!   on the frame;
//! - a design whose file has such a joint all the same opens, and the joint
//!   holds and can be edited (mitcad#7218). When the link comes back whole
//!   the update says that the direction is lost, and the joint fails in
//!   words (`DocState::deepen_fixed_origins`);
//! - a joint on the mount frame itself and those on a fixed point aimed
//!   along the link's origin axis or a face of it hold where they did once
//!   the link comes back whole: the frame stays the linked component's, in the
//!   coordinates of the design's root, and the point goes on into the new
//!   occurrence with its direction.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::features::{FeatureDef, GeomRef, JointOrigin};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

fn uid(reply: &Value) -> FeatureUid {
    reply["uid"].as_str().unwrap().parse().unwrap()
}

/// A block of 10 × 10 × 5 at the origin of the active component.
fn block(doc: &mut Document<MockKernel>) {
    let sketch = doc
        .add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap()
        .uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// The joint's side b (the one on the link).
fn side_b(doc: &Document<MockKernel>, joint: FeatureUid) -> JointOrigin {
    match &doc.feature(joint).unwrap().def {
        FeatureDef::Joint(j) => j.b.clone(),
        other => panic!("{joint} is no joint: {other:?}"),
    }
}

fn holds(doc: &Document<MockKernel>, joint: FeatureUid) {
    assert!(
        doc.status(joint).is_some_and(|s| s.is_ok()),
        "{joint}: {:?}",
        doc.status(joint)
    );
}

/// The occurrence named `name` (`Component1:1`).
fn named(doc: &Document<MockKernel>, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("no occurrence {name}"))
        .uid
}

/// A new design (the root and Component1, active) with a block and a
/// mount frame `seat` in Component1 at (0, 0, 5), its z along +Y and its x
/// along +X; the root places Component1 at (0, 0, 10).
fn one_component() -> Document<MockKernel> {
    let mut doc = Document::new_design(MockKernel::default());
    block(&mut doc);
    run(
        &mut doc,
        json!({"cmd": "add_feature", "name": "Mount seat",
               "def": {"type": "joint_origin",
                       "geometry": {"origin": [0.0, 0.0, 5.0], "normal": [0.0, 1.0, 0.0],
                                    "x_axis": [1.0, 0.0, 0.0]},
                       "mount": {"name": "seat", "kind": "face"}}}),
    );
    let only = doc
        .assembly()
        .children(ComponentUid::ROOT)
        .next()
        .unwrap()
        .uid;
    doc.set_occurrence_transform(only, Transform::translation([0.0, 0.0, 10.0]), false)
        .unwrap();
    doc
}

fn write_part(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join("part.mitcad"), doc.to_json()).unwrap();
}

/// The design of [`one_component`] linked from `dir` and grounded: the
/// linked component, its occurrence and its mount frame, a joint origin of
/// the linked component.
fn linked(
    dir: &Path,
) -> (
    Document<MockKernel>,
    ComponentUid,
    OccurrenceUid,
    FeatureUid,
) {
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "part.mitcad", "base": dir.to_string_lossy(),
               "transform": {"translation": [5.0, 0.0, 0.0]}}),
    );
    let made: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let occurrence: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    doc.set_occurrence_grounded(occurrence, true).unwrap();
    let frame = doc
        .features()
        .find(|f| {
            f.component == made && matches!(&f.def, FeatureDef::JointOrigin(d) if d.mount.is_some())
        })
        .expect("the link's mount frame")
        .uid;
    (doc, made, occurrence, frame)
}

/// A second component in the design's root, which the link then comes back
/// whole with: the answer of the update.
fn comes_back_whole(
    source: &mut Document<MockKernel>,
    dir: &Path,
    doc: &mut Document<MockKernel>,
) -> Value {
    source.activate_component(ComponentUid::ROOT).unwrap();
    source
        .create_component(Some("Second"), Transform::IDENTITY, true)
        .unwrap();
    block(source);
    write_part(dir, source);
    run(
        doc,
        json!({"cmd": "update_link", "component": "part", "base": dir.to_string_lossy()}),
    )
}

/// A joint and an as-built joint on the link's fixed point (1, 2, 3) aimed
/// along its mount frame, held to `part`: refused, in words.
fn aimed_along_the_frame_is_refused(
    doc: &mut Document<MockKernel>,
    part: OccurrenceUid,
    occurrence: OccurrenceUid,
    frame: FeatureUid,
    when: &str,
) {
    let aimed = json!({"occurrence": occurrence.to_string(), "geometry": {"point": [1, 2, 3]},
                       "direction": {"geometry": frame.to_string()}});
    for joint in [
        json!({"cmd": "add_joint", "kind": "rigid", "b": aimed,
               "a": {"occurrence": part.to_string(), "geometry": {"point": [0, 0, 0]}}}),
        json!({"cmd": "add_as_built_joint", "kind": "revolute", "a": part.to_string(),
               "b": occurrence.to_string(), "origin": aimed}),
    ] {
        let error = command(doc, joint).expect_err(when);
        assert!(
            error.contains("takes no direction along a mount frame of that design"),
            "{when}: {error}"
        );
    }
}

#[test]
fn a_mount_frame_of_a_one_component_link_that_comes_back_whole() {
    let mut source = one_component();
    let dir = mitcad_model::testing::unique_temp_dir("3480-mount");
    write_part(&dir, &source);
    let (mut doc, made, occurrence, frame) = linked(&dir);
    let (_, pin) = doc
        .create_component(Some("Pin"), Transform::translation([60.0, 0.0, 0.0]), true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    aimed_along_the_frame_is_refused(&mut doc, pin, occurrence, frame, "before");

    // A face of the link's body, round along +Y.
    let own_body = doc.component_bodies(made)[0];
    let round = doc.body_shape(own_body).unwrap().faces[1].to_string();
    doc.kernel().surfaces.borrow_mut().insert(
        round.clone(),
        SurfaceGeometry::Cylinder {
            origin: [5.0, 5.0, 2.5],
            axis: [0.0, 1.0, 0.0],
            radius: 2.0,
        },
    );

    // Lid:1 held on the frame itself, Plate:1 on the link's point
    // (1, 2, 3) aimed along its origin X axis, Cap:1 on that point aimed
    // along the round face.
    let mut joints = Vec::new();
    let mut parts = Vec::new();
    for (name, b) in [
        (
            "Lid",
            json!({"occurrence": occurrence.to_string(), "geometry": frame.to_string()}),
        ),
        (
            "Plate",
            json!({"occurrence": occurrence.to_string(), "geometry": {"point": [1, 2, 3]},
                   "direction": {"geometry": "x"}}),
        ),
        (
            "Cap",
            json!({"occurrence": occurrence.to_string(), "geometry": {"point": [1, 2, 3]},
                   "direction": {"geometry": {"body": own_body, "face": round}}}),
        ),
    ] {
        let (_, part) = doc
            .create_component(Some(name), Transform::translation([30.0, 0.0, 0.0]), true)
            .unwrap();
        block(&mut doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let reply = run(
            &mut doc,
            json!({"cmd": "add_joint", "kind": "rigid",
                   "a": {"occurrence": part.to_string(), "geometry": {"point": [0, 0, 0]}},
                   "b": b}),
        );
        assert_eq!(reply["solved"], true, "{reply}");
        joints.push(uid(&reply));
        parts.push(part);
    }
    let (lid, plate) = (parts[0], parts[1]);
    // Through the link's occurrence at (5, 0, 10): the frame at (5, 0, 15)
    // with its z along +Y, the point at (6, 2, 13).
    let check = |doc: &Document<MockKernel>, when: &str| {
        let lid_at = doc.placement(lid).unwrap();
        assert_near(lid_at.apply_point([0.0; 3]), [5.0, 0.0, 15.0], when);
        assert_near(lid_at.apply_vector([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0], when);
        let plate_at = doc.placement(plate).unwrap();
        assert_near(plate_at.apply_point([0.0; 3]), [6.0, 2.0, 13.0], when);
        assert_near(
            plate_at.apply_vector([0.0, 0.0, 1.0]),
            [1.0, 0.0, 0.0],
            when,
        );
    };
    check(&doc, "before");

    // The whole structure comes in, and nothing needs to be picked again.
    let reply = comes_back_whole(&mut source, &dir, &mut doc);
    let messages = reply["messages"].to_string();
    assert!(
        messages.contains("the references to its parts follow them"),
        "{messages}"
    );
    assert!(!messages.contains("picked again"), "{messages}");
    assert!(!messages.contains("direction is lost"), "{messages}");
    let first = named(&doc, "Component1:1");
    // The frame stays the linked component's, and so does the joint on
    // it; the point goes on into Component1:1 with its origin axis.
    assert_eq!(
        doc.feature(frame).map(|f| f.component),
        Some(made),
        "the frame stays the link's"
    );
    let on_frame = side_b(&doc, joints[0]);
    assert_eq!(on_frame.occurrence.0, [occurrence]);
    assert_eq!(on_frame.geometry, GeomRef::Datum(frame));
    let on_point = side_b(&doc, joints[1]);
    assert_eq!(on_point.occurrence.0, [occurrence, first]);
    assert_eq!(
        on_point.direction.map(|d| d.geometry),
        Some(GeomRef::Origin(mitcad_model::OriginDatum::X))
    );
    assert_eq!(
        side_b(&doc, joints[2]).direction.map(|d| d.geometry),
        Some(GeomRef::Face {
            body: own_body,
            face: round.parse().unwrap()
        })
    );
    for joint in &joints {
        holds(&doc, *joint);
    }
    check(&doc, "after");
    // Aiming along the frame is still refused in words.
    aimed_along_the_frame_is_refused(&mut doc, pin, occurrence, frame, "after");
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_direction_along_the_frame_in_a_file_is_said_to_be_lost_when_the_link_comes_back_whole() {
    let mut source = one_component();
    let dir = mitcad_model::testing::unique_temp_dir("7218-lost");
    write_part(&dir, &source);
    let (mut doc, _, occurrence, frame) = linked(&dir);
    let (_, plate) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let reply = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": plate.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": occurrence.to_string(), "geometry": {"point": [1, 2, 3]},
                     "direction": {"geometry": "x"}}}),
    );
    let joint = uid(&reply);

    // Aimed along the frame in the file: it opens, and the joint holds.
    let mut file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let saved = file["features"]
        .as_array_mut()
        .unwrap()
        .iter_mut()
        .find(|f| f["uid"] == joint.to_string())
        .expect("the joint");
    saved["b"]["direction"]["geometry"] = json!(frame.to_string());
    let mut doc = Document::from_json(&file.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    let check = |doc: &Document<MockKernel>, when: &str| {
        holds(doc, joint);
        let at = doc.placement(plate).unwrap();
        assert_near(at.apply_point([0.0; 3]), [6.0, 2.0, 13.0], when);
        assert_near(at.apply_vector([0.0, 0.0, 1.0]), [0.0, 1.0, 0.0], when);
    };
    check(&doc, "opened");

    // An edit of something else keeps the direction it has.
    let asked = json!({"query": "feature", "uid": joint.to_string()}).to_string();
    let answer: Value = serde_json::from_str(&doc.query(&asked).unwrap()).unwrap();
    let mut def = answer["def"].clone();
    def["angle"] = json!("90 deg");
    run(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": joint.to_string(), "def": def}),
    );
    check(&doc, "edited");

    let reply = comes_back_whole(&mut source, &dir, &mut doc);
    let messages = reply["messages"].to_string();
    assert!(messages.contains("direction is lost"), "{messages}");
    let side = side_b(&doc, joint);
    assert_eq!(side.occurrence.0, [occurrence, named(&doc, "Component1:1")]);
    let Some(GeomRef::Face { face, .. }) = side.direction.map(|d| d.geometry) else {
        panic!("the direction is not marked");
    };
    assert_eq!(face.role, "replaced");
    let Some(FeatureStatus::Failed(error)) = doc.status(joint) else {
        panic!("{:?}", doc.status(joint));
    };
    assert!(
        error
            .message
            .contains("the geometry its direction was along is gone"),
        "{}",
        error.message
    );
    mitcad_model::testing::remove_temp(&dir);
}
