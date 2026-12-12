// SPDX-License-Identifier: MIT
//! Deleting a joint never takes a part's body away without a word
//! (mitcad#4329, GitHub mitcad/Mitcad#1490), with the mock kernel's box
//! Booleans (a cut whose tool spans a body in all three axes leaves nothing
//! of it).
//!
//! The rig: a grounded Base block at x = 100, a Pin block whose stored
//! placement is the origin, joined rigidly bottom on the Base's top, and a
//! Plate component at the origin with an automatic-scope cut after the
//! joint whose tool, 12 x 12 x 5 round the origin, holds the whole Pin where
//! it is stored. While the joint places the Pin, the cut does not reach it.
//! Deleting the joint lets the Pin go back to its stored placement, inside
//! the tool: the cut finds it again and would leave nothing of it. The Pin's
//! body stays, the cut says so (a warning, or its failure when it would cut
//! nothing else), and the cut's row of the Pin gives the reason; undo
//! brings the joint back with no warning, redo the same again. Deleting
//! the Base's extrude with its dependents takes the joint along and leaves
//! the Pin where the joint put it (mitcad#1820), out of the tool.
//!
//! The mock's blocks are 10 x 10 x 5 at their component's origin.

use serde_json::{Value, json};

use mitcad_model::features::extrude_scope::{KEPT_WHOLE, KEPT_WHOLE_ONLY, KEPT_WHOLE_ROW};
use mitcad_model::features::{FeatureDef, SketchPlane};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A block in the active component, `size` x `size` x 5 from `corner`:
/// its extrude and its body.
fn block_in(doc: &mut Document<MockKernel>, corner: [f64; 2], size: f64) -> (FeatureUid, BodyUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, corner, &num(size), &num(size))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (uid, BodyUid::new(uid, 0))
}

fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .map(ToString::to_string)
        .unwrap()
}

fn joints(doc: &Document<MockKernel>) -> usize {
    doc.features()
        .filter(|e| matches!(e.def, FeatureDef::Joint(_)))
        .count()
}

/// Within 1e-6 mm (and its axes within 1e-6).
fn same(a: &Transform, b: &Transform) -> bool {
    (0..3).all(|i| (a.translation[i] - b.translation[i]).abs() < 1e-6)
        && (0..3).all(|r| (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() < 1e-6))
}

fn at(doc: &Document<MockKernel>, occurrence: OccurrenceUid, placement: &Transform) -> bool {
    same(&doc.placement(occurrence).unwrap(), placement)
}

struct Rig {
    doc: Document<MockKernel>,
    base_extrude: FeatureUid,
    pin: OccurrenceUid,
    /// Where the joint puts the Pin.
    joined_at: Transform,
    pin_component: ComponentUid,
    pin_body: BodyUid,
    joint: FeatureUid,
    /// The Plate's own body, when it has one.
    plate_body: Option<BodyUid>,
    cut: FeatureUid,
    cut_def: Value,
}

fn rig(plate_has_body: bool) -> Rig {
    let kernel = MockKernel::default();
    kernel.box_booleans.set(true);
    let mut doc = Document::new(kernel);
    let (_, base) = doc
        .create_component(
            Some("Base"),
            Transform::translation([100.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let (base_extrude, base_body) = block_in(&mut doc, [0.0, 0.0], 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.set_occurrence_grounded(base, true).unwrap();
    let (pin_component, pin) = doc
        .create_component(Some("Pin"), Transform::IDENTITY, true)
        .unwrap();
    let (_, pin_body) = block_in(&mut doc, [0.0, 0.0], 10.0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let pin_face = face(&doc, pin_body, "start");
    let base_face = face(&doc, base_body, "end");
    let answer = command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "rigid", "flip": true,
               "a": {"occurrence": "Pin:1",
                     "geometry": {"body": pin_body, "face": pin_face}},
               "b": {"occurrence": "Base:1",
                     "geometry": {"body": base_body, "face": base_face}}}),
    );
    assert_eq!(answer["error"], Value::Null, "{answer}");
    let joint: FeatureUid = answer["uid"].as_str().unwrap().parse().unwrap();
    // The joint put the Pin on the Base's top, far from the Plate's cut.
    let joined_at = doc.placement(pin).unwrap();
    assert!(
        (joined_at.translation[2] - 5.0).abs() < 1e-6 && joined_at.translation[0] > 50.0,
        "{joined_at:?}"
    );
    // The Plate, after the joint in the timeline, with its cut.
    let (plate_component, plate) = doc
        .create_component(Some("Plate"), Transform::IDENTITY, true)
        .unwrap();
    let plate_body = plate_has_body.then(|| block_in(&mut doc, [-10.0, -10.0], 30.0).1);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [-1.0, -1.0], &num(12.0), &num(12.0))
        .unwrap()
        .region;
    let cut_def = json!({"type": "extrude",
        "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": 5},
        "operation": "cut",
        "cut_scope": {"context": {"component": plate_component.to_string(),
                                  "occurrence": plate.to_string()},
                      "targets": {"type": "automatic", "excluded": []}}});
    let cut = doc.add_feature(&def(cut_def.clone()), None).unwrap().uid;
    doc.activate_component(ComponentUid::ROOT).unwrap();
    Rig {
        doc,
        base_extrude,
        pin,
        joined_at,
        pin_component,
        pin_body,
        joint,
        plate_body,
        cut,
        cut_def,
    }
}

fn is_cut(doc: &Document<MockKernel>, body: BodyUid) -> bool {
    doc.body_shape(body)
        .is_some_and(|shape| shape.history.starts_with("cut("))
}

/// The joint in place: the cut cuts the Plate only, without a word.
fn as_joined(rig: &Rig) {
    assert_eq!(joints(&rig.doc), 1);
    assert!(at(&rig.doc, rig.pin, &rig.joined_at));
    assert!(rig.doc.body_shape(rig.pin_body).is_some());
    assert!(!is_cut(&rig.doc, rig.pin_body));
    assert!(
        rig.doc.warnings(rig.cut).is_empty(),
        "{:?}",
        rig.doc.warnings(rig.cut)
    );
    match rig.plate_body {
        Some(plate) => {
            assert!(is_cut(&rig.doc, plate));
            assert_eq!(rig.doc.status(rig.cut), Some(&FeatureStatus::Ok));
        }
        // Nothing to cut: the cut's usual failure.
        None => assert!(
            matches!(rig.doc.status(rig.cut), Some(FeatureStatus::Failed(e))
                if e.starts_with("No eligible components intersect the cut")),
            "{:?}",
            rig.doc.status(rig.cut)
        ),
    }
}

/// The joint deleted: the Pin back at its stored placement, inside the
/// tool, its body kept and the cut saying why.
fn as_deleted(rig: &mut Rig) {
    assert_eq!(joints(&rig.doc), 0);
    assert!(
        at(&rig.doc, rig.pin, &Transform::IDENTITY),
        "{:?}",
        rig.doc.placement(rig.pin)
    );
    let body = rig.doc.body_shape(rig.pin_body);
    assert!(body.is_some(), "the Pin's body went");
    assert!(!is_cut(&rig.doc, rig.pin_body));
    match rig.plate_body {
        Some(plate) => {
            assert!(is_cut(&rig.doc, plate));
            assert_eq!(rig.doc.status(rig.cut), Some(&FeatureStatus::Ok));
            assert_eq!(rig.doc.warnings(rig.cut), [KEPT_WHOLE.to_owned()]);
        }
        None => assert!(
            matches!(rig.doc.status(rig.cut), Some(FeatureStatus::Failed(e)) if *e == KEPT_WHOLE_ONLY),
            "{:?}",
            rig.doc.status(rig.cut)
        ),
    }
    // The cut's row of the Pin: reached, its body unchecked, the reason.
    let cut_def = def(rig.cut_def.clone());
    let report = rig.doc.preview_edit(rig.cut, &cut_def).unwrap();
    let targets = report.cut_targets.unwrap();
    let row = targets
        .rows
        .iter()
        .find(|r| r.component == rig.pin_component)
        .expect("a row of the Pin");
    assert!(row.intersects && !row.checked, "{row:?}");
    assert_eq!(row.reason.as_deref(), Some(KEPT_WHOLE_ROW));
    assert!(
        row.bodies
            .iter()
            .any(|b| b.body == rig.pin_body && !b.checked),
        "{row:?}"
    );
    assert_eq!(
        targets.selected_bodies,
        usize::from(rig.plate_body.is_some())
    );
}

#[test]
fn deleting_a_joint_keeps_the_body_its_part_brings_into_a_cut() {
    for plate_has_body in [true, false] {
        let mut rig = rig(plate_has_body);
        as_joined(&rig);
        command(
            &mut rig.doc,
            json!({"cmd": "delete_feature", "uid": rig.joint, "dependents": true}),
        );
        as_deleted(&mut rig);
        // Undo brings the joint back as it was; redo deletes it again.
        command(&mut rig.doc, json!({"cmd": "undo"}));
        assert!(rig.doc.feature(rig.joint).is_some());
        as_joined(&rig);
        command(&mut rig.doc, json!({"cmd": "redo"}));
        as_deleted(&mut rig);
    }
}

#[test]
fn a_joint_deleted_with_what_it_joins_leaves_the_part_out_of_the_cut() {
    let mut rig = rig(true);
    let base_extrude = rig.base_extrude;
    let deleted = command(
        &mut rig.doc,
        json!({"cmd": "delete_feature", "uid": base_extrude, "dependents": true}),
    );
    let deleted = deleted["deleted"].as_array().unwrap().clone();
    assert!(
        deleted.contains(&json!(rig.joint.to_string())),
        "{deleted:?}"
    );
    assert_eq!(joints(&rig.doc), 0);
    // The Pin stays where the joint put it (mitcad#1820): the cut does not
    // reach it.
    assert!(at(&rig.doc, rig.pin, &rig.joined_at));
    assert!(rig.doc.body_shape(rig.pin_body).is_some());
    assert!(!is_cut(&rig.doc, rig.pin_body));
    assert_eq!(rig.doc.status(rig.cut), Some(&FeatureStatus::Ok));
    assert!(
        rig.doc.warnings(rig.cut).is_empty(),
        "{:?}",
        rig.doc.warnings(rig.cut)
    );
}

#[test]
fn an_explicit_scope_still_takes_a_body_it_names_whole() {
    // What the user names is cut as before, whole or not: only the
    // automatic scope's own finds are left as they are.
    let mut rig = rig(true);
    command(
        &mut rig.doc,
        json!({"cmd": "delete_feature", "uid": rig.joint, "dependents": true}),
    );
    let mut explicit = rig.cut_def.clone();
    let context = explicit["cut_scope"]["context"].clone();
    explicit["cut_scope"]["targets"] = json!({"type": "explicit",
        "included": [context,
                     {"component": rig.pin_component.to_string(),
                      "occurrence": rig.pin.to_string()}]});
    rig.doc.edit_feature(rig.cut, &def(explicit)).unwrap();
    assert_eq!(rig.doc.status(rig.cut), Some(&FeatureStatus::Ok));
    assert!(rig.doc.body_shape(rig.pin_body).is_none());
    assert!(
        rig.doc.warnings(rig.cut).is_empty(),
        "{:?}",
        rig.doc.warnings(rig.cut)
    );
}
