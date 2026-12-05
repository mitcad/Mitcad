// SPDX-License-Identifier: MIT
//! A joint origin's direction (mitcad#3185) through Replace Component, a
//! linked design read again and a link that comes back whole
//! (mitcad#3388), with the mock kernel:
//!
//! - Replace Component re-points an origin's direction as it re-points the
//!   origin itself (by name, else by place) and reports it as a reference
//!   of its own (`a: direction`); the joint holds the replacement as it
//!   held the old component;
//! - a direction the replacement has nothing to match stays, marked, is
//!   reported in words, and the joint fails saying in words that its
//!   direction is gone;
//! - a design linked with its components whose file turns the axis one of
//!   its joints is aimed along: Update Link turns the part with it;
//! - a link that stood for its design's one component and comes back
//!   whole (mitcad#2441): the joints on a point of it aimed along its
//!   body's face or its origin axis name them through the new occurrence
//!   and hold where they did.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::{SurfaceGeometry, Vec3};
use mitcad_model::features::{FeatureDef, GeomRef, JointOrigin, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::VertexName;
use mitcad_model::transform::Transform;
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

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A block of 10 × 10 × 5 with its corner at (`x`, 0, 0) in the active
/// component: its body.
fn block(doc: &mut Document<MockKernel>, x: f64) -> BodyUid {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [x, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let feature = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    BodyUid::new(feature, 0)
}

/// A construction point at `at` in the active component.
fn point(doc: &mut Document<MockKernel>, at: [f64; 3]) -> FeatureUid {
    uid(&run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_point",
               "definition": {"type": "fixed", "point": at}}}),
    ))
}

/// A construction axis through `at` along `direction` in the active
/// component.
fn axis(doc: &mut Document<MockKernel>, at: [f64; 3], direction: [f64; 3]) -> FeatureUid {
    uid(&run(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "construction_axis",
               "definition": {"type": "fixed", "origin": at, "direction": direction}}}),
    ))
}

/// A joint's side a.
fn side_a(doc: &Document<MockKernel>, joint: FeatureUid) -> JointOrigin {
    match &doc.feature(joint).unwrap().def {
        FeatureDef::Joint(j) => j.a.clone(),
        other => panic!("{joint} is no joint: {other:?}"),
    }
}

/// The joint's own side b (the one on the link in the tests below).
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

fn error_of(doc: &Document<MockKernel>, joint: FeatureUid) -> Option<String> {
    doc.status(joint)
        .and_then(|s| s.error().map(ToString::to_string))
}

/// The row of the replacement's answer for a slot of a feature.
fn row<'a>(reply: &'a Value, feature: FeatureUid, slot: &str) -> &'a Value {
    reply["references"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["feature"] == feature.to_string() && r["slot"] == slot)
        .unwrap_or_else(|| panic!("{feature} {slot} not reported: {reply}"))
}

/// `text` with the feature `from` of its faces' names as `to`.
fn renamed(text: &str, from: FeatureUid, to: FeatureUid) -> String {
    text.replace(&format!("{from}:"), &format!("{to}:"))
}

// Replace Component.

/// A bracket design: block A at the origin and block B at x = 20.
fn bracket() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    block(&mut doc, 0.0);
    block(&mut doc, 20.0);
    doc
}

#[test]
fn replace_component_re_points_the_direction_as_it_re_points_the_origin() {
    let dir = mitcad_model::testing::unique_temp_dir("3388-replace");
    for name in ["Bracket.mitcad", "Bracket_v2.mitcad"] {
        std::fs::write(dir.join(name), bracket().to_json()).unwrap();
    }
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "Bracket.mitcad", "base": base(&dir)}),
    );
    let old: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let occurrence: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    let mut bodies = doc.component_bodies(old);
    bodies.sort();
    let a = bodies[0];
    let old_feature = doc
        .assembly()
        .component(old)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .unwrap();
    // Block A's corner at the origin aimed along a round face's axis
    // (+Y), and the same under the names a replacement inserted later
    // gives them (the mock's geometry is the test's, not the file's).
    let faces: Vec<_> = doc.body_shape(a).unwrap().faces.clone();
    assert!(faces.len() >= 4, "{faces:?}");
    let corner = |feature: FeatureUid| {
        VertexName::new(faces[..3].iter().map(|f| {
            renamed(&f.to_string(), old_feature, feature)
                .parse()
                .unwrap()
        }))
        .unwrap()
    };
    let round = faces[3].to_string();
    let cylinder = SurfaceGeometry::Cylinder {
        origin: [5.0, 5.0, 2.5],
        axis: [0.0, 1.0, 0.0],
        radius: 2.0,
    };
    for n in old_feature.0..old_feature.0 + 80 {
        let feature = FeatureUid(n);
        doc.kernel()
            .vertex_points
            .borrow_mut()
            .insert(corner(feature).to_string(), [0.0; 3]);
        doc.kernel()
            .surfaces
            .borrow_mut()
            .insert(renamed(&round, old_feature, feature), cylinder.clone());
    }
    let joint = uid(&run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": occurrence.to_string(),
                     "geometry": {"body": a, "vertex": corner(old_feature).to_string()},
                     "direction": {"geometry": {"body": a, "face": round}}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    ));
    holds(&doc, joint);
    // The corner at the root's origin, the face's axis along its z.
    let placed = doc.placement(occurrence).unwrap();
    assert_near(placed.apply_point([0.0; 3]), [0.0; 3], "corner");
    assert_near(
        placed.apply_vector([0.0, 1.0, 0.0]),
        [0.0, 0.0, 1.0],
        "direction",
    );

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "path": "Bracket_v2.mitcad", "base": base(&dir)}),
    );
    assert_eq!(reply["unmatched"], 0, "{reply}");
    assert_eq!(reply["references"].as_array().unwrap().len(), 2, "{reply}");
    assert_eq!(row(&reply, joint, "a")["matched"], "name", "{reply}");
    let direction = row(&reply, joint, "a: direction");
    assert_eq!(direction["matched"], "name", "{reply}");
    let message = direction["message"].as_str().unwrap();
    assert!(
        message.contains("direction is along the replacement's face of the same name"),
        "{message}"
    );
    // The origin and its direction on the replacement's corner and face of
    // the same names; the joint holds it where it held the old one.
    let new: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let new_feature = doc
        .assembly()
        .component(new)
        .and_then(|c| c.link.as_ref())
        .map(|l| l.feature)
        .unwrap();
    let side = side_a(&doc, joint);
    let body = BodyUid::new(new_feature, 0);
    assert_eq!(
        side.geometry,
        GeomRef::Vertex {
            body,
            vertex: corner(new_feature)
        }
    );
    assert_eq!(
        side.direction.map(|d| d.geometry),
        Some(GeomRef::Face {
            body,
            face: renamed(&round, old_feature, new_feature).parse().unwrap()
        })
    );
    holds(&doc, joint);
    let placed = doc.placement(occurrence).unwrap();
    assert_near(placed.apply_point([0.0; 3]), [0.0; 3], "corner after");
    assert_near(
        placed.apply_vector([0.0, 1.0, 0.0]),
        [0.0, 0.0, 1.0],
        "direction after",
    );
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_direction_the_replacement_cannot_match_is_reported_and_fails_in_words() {
    let mut doc = Document::new(MockKernel::default());
    // Old: a block, a point at (0, 0, 5) and an axis along +Y; New, made
    // before the joint: a block and the point, no axis.
    let (_, occurrence) = doc
        .create_component(Some("Old"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 0.0);
    let old_point = point(&mut doc, [0.0, 0.0, 5.0]);
    let old_axis = axis(&mut doc, [0.0, 0.0, 5.0], [0.0, 1.0, 0.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (new, _) = doc
        .create_component(Some("New"), Transform::translation([0.0, 50.0, 0.0]), true)
        .unwrap();
    block(&mut doc, 0.0);
    let new_point = point(&mut doc, [0.0, 0.0, 5.0]);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let joint = uid(&run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": occurrence.to_string(), "geometry": old_point.to_string(),
                     "direction": {"geometry": old_axis.to_string()}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    ));
    holds(&doc, joint);
    let placed = doc.placement(occurrence).unwrap();
    assert_near(placed.apply_point([0.0, 0.0, 5.0]), [0.0; 3], "point");
    assert_near(
        placed.apply_vector([0.0, 1.0, 0.0]),
        [0.0, 0.0, 1.0],
        "direction",
    );

    let reply = run(
        &mut doc,
        json!({"cmd": "replace_component", "occurrence": occurrence.to_string(),
               "with": "New"}),
    );
    assert_eq!(reply["unmatched"], 1, "{reply}");
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        new
    );
    // The point is New's; the direction is reported lost, in words.
    assert_eq!(row(&reply, joint, "a")["matched"], "name", "{reply}");
    let direction = row(&reply, joint, "a: direction");
    assert_eq!(direction["matched"], Value::Null, "{reply}");
    let message = direction["message"].as_str().unwrap();
    assert!(
        message.contains("the replacement has no construction geometry that matches its direction"),
        "{message}"
    );
    assert!(message.contains("the direction is lost"), "{message}");
    assert!(!message.contains(&old_axis.to_string()), "{message}");
    // The joint keeps a direction, marked on a face of New no face is,
    // and fails saying so in words.
    let side = side_a(&doc, joint);
    assert_eq!(side.geometry, GeomRef::Datum(new_point));
    match side.direction.map(|d| d.geometry) {
        Some(GeomRef::Face { body, face }) => {
            assert_eq!(doc.body_component(body), Some(new));
            assert_eq!(face.role, "replaced");
        }
        other => panic!("not marked: {other:?}"),
    }
    let error = error_of(&doc, joint).expect("the joint fails");
    assert!(
        error.contains("the geometry its direction was along is gone"),
        "{error}"
    );
    assert!(!error.contains("replaced("), "{error}");
}

// A design linked with its components read again (update_link).

/// A machine: Base:1 grounded with a point at (0, 0, 5) and an axis along
/// `direction` there, and Arm:1 at x = 50, held rigidly with its origin on
/// the point and its z along the axis.
fn machine(direction: [f64; 3]) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let (_, base_occurrence) = doc
        .create_component(Some("Base"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut doc, 0.0);
    let point = point(&mut doc, [0.0, 0.0, 5.0]);
    let axis = axis(&mut doc, [0.0, 0.0, 5.0], direction);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base_occurrence, true).unwrap();
    doc.create_component(Some("Arm"), Transform::translation([50.0, 0.0, 0.0]), true)
        .unwrap();
    block(&mut doc, 0.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": point.to_string(),
                     "direction": {"geometry": axis.to_string()}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    doc
}

fn write_machine(dir: &Path, doc: &Document<MockKernel>) {
    std::fs::write(dir.join("machine.mitcad"), doc.to_json()).unwrap();
}

/// The occurrence named `name` (`Arm:1`).
fn named(doc: &Document<MockKernel>, name: &str) -> OccurrenceUid {
    let a = doc.assembly();
    a.occurrences
        .iter()
        .find(|o| a.occurrence_name(o.uid) == name)
        .unwrap_or_else(|| panic!("no occurrence {name}"))
        .uid
}

#[test]
fn a_linked_design_s_joint_follows_its_direction_when_the_file_turns_it() {
    let dir = mitcad_model::testing::unique_temp_dir("3388-update");
    write_machine(&dir, &machine([0.0, 1.0, 0.0]));
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "machine.mitcad", "base": base(&dir),
               "name": "Machine"}),
    );
    let occurrence: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    let arm = named(&doc, "Arm:1");
    let placed = doc.path_transform(&[occurrence, arm]);
    assert_near(placed.apply_point([0.0; 3]), [0.0, 0.0, 5.0], "Arm:1");
    assert_near(
        placed.apply_vector([0.0, 0.0, 1.0]),
        [0.0, 1.0, 0.0],
        "Arm:1's z",
    );

    // The file turns the axis to +X: the update turns the arm with it.
    write_machine(&dir, &machine([1.0, 0.0, 0.0]));
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "Machine", "base": base(&dir)}),
    );
    let messages = reply["messages"].to_string();
    assert!(!messages.contains("no longer has the joint"), "{messages}");
    let placed = doc.path_transform(&[occurrence, arm]);
    assert_near(placed.apply_point([0.0; 3]), [0.0, 0.0, 5.0], "Arm:1 after");
    assert_near(
        placed.apply_vector([0.0, 0.0, 1.0]),
        [1.0, 0.0, 0.0],
        "Arm:1's z after",
    );
    mitcad_model::testing::remove_temp(&dir);
}

// A link of a design's one component that comes back whole (mitcad#2441).

/// A new design (the root and Component1, active) with a block in
/// Component1, which the root places at (0, 0, 10).
fn one_component() -> Document<MockKernel> {
    let mut doc = Document::new_design(MockKernel::default());
    block(&mut doc, 0.0);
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

fn saved_part(name: &str, doc: &Document<MockKernel>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    write_part(&dir, doc);
    dir
}

#[test]
fn directions_follow_when_a_one_component_link_comes_back_whole() {
    let mut source = one_component();
    let dir = saved_part("3388-2441", &source);
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "part.mitcad", "base": base(&dir),
               "transform": {"translation": [5.0, 0.0, 0.0]}}),
    );
    let made: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let occurrence: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    doc.set_occurrence_grounded(occurrence, true).unwrap();
    let own_body = doc.component_bodies(made)[0];
    // A face of the link's body, round along +Y (Component1's
    // coordinates).
    let round = doc.body_shape(own_body).unwrap().faces[1].to_string();
    doc.kernel().surfaces.borrow_mut().insert(
        round.clone(),
        SurfaceGeometry::Cylinder {
            origin: [5.0, 5.0, 2.5],
            axis: [0.0, 1.0, 0.0],
            radius: 2.0,
        },
    );

    // Lid:1 held on a point of the link aimed along the face's axis,
    // Plate:1 on the same point aimed along its origin X axis.
    let mut joints = Vec::new();
    let mut parts = Vec::new();
    for (name, direction) in [
        ("Lid", json!({"body": own_body, "face": round})),
        ("Plate", json!("x")),
    ] {
        let (_, part) = doc
            .create_component(Some(name), Transform::translation([30.0, 0.0, 0.0]), true)
            .unwrap();
        block(&mut doc, 0.0);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let reply = run(
            &mut doc,
            json!({"cmd": "add_joint", "kind": "rigid",
                   "a": {"occurrence": part.to_string(), "geometry": {"point": [0, 0, 0]}},
                   "b": {"occurrence": occurrence.to_string(),
                         "geometry": {"point": [1, 2, 3]},
                         "direction": {"geometry": direction}}}),
        );
        assert_eq!(reply["solved"], true, "{reply}");
        joints.push(uid(&reply));
        parts.push(part);
    }
    let (lid, plate) = (parts[0], parts[1]);
    // The link's point through its occurrence at (5, 0, 10).
    let check = |doc: &Document<MockKernel>, when: &str| {
        let lid_at = doc.placement(lid).unwrap();
        assert_near(lid_at.apply_point([0.0; 3]), [6.0, 2.0, 13.0], when);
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

    // A second component in the design's root: the whole structure comes
    // in, and nothing needs to be picked again.
    source.activate_component(ComponentUid::ROOT).unwrap();
    source
        .create_component(Some("Second"), Transform::IDENTITY, true)
        .unwrap();
    block(&mut source, 0.0);
    write_part(&dir, &source);
    let reply = run(
        &mut doc,
        json!({"cmd": "update_link", "component": "part", "base": base(&dir)}),
    );
    let messages = reply["messages"].to_string();
    assert!(
        messages.contains("the references to its parts follow them"),
        "{messages}"
    );
    assert!(!messages.contains("picked again"), "{messages}");
    let first = named(&doc, "Component1:1");
    // Both joints name the point and its direction through Component1:1,
    // the face's direction by the same name, and hold where they did.
    for joint in &joints {
        assert_eq!(side_b(&doc, *joint).occurrence.0, [occurrence, first]);
        holds(&doc, *joint);
    }
    assert_eq!(
        side_b(&doc, joints[0]).direction.map(|d| d.geometry),
        Some(GeomRef::Face {
            body: own_body,
            face: round.parse().unwrap()
        })
    );
    check(&doc, "after");
    mitcad_model::testing::remove_temp(&dir);
}
