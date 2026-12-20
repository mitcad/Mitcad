// SPDX-License-Identifier: MIT
//! A drag along joints keeps the results of the dragged component's own
//! features (mitcad#5464): a pinion whose own cut (a saved explicit scope
//! naming only its own occurrence, made through the open command's
//! preview) and fillet come after the joints in the timeline. The release
//! of a drag, its undo and redo, and a Drive Joint edit only move
//! occurrences and change joint values, which none of those features
//! reads: none of them is evaluated again, also right after the design is
//! opened with its results from the result store.
//!
//! With the mock kernel: the base (Base:1, grounded) is a 10 x 10 x 5
//! block at the origin; the rack (Rack:1) slides along x on its top; the
//! pinion (Pinion:1) turns about z on its top, about (5, 5); a rack and
//! pinion motion link (radius 2) moves the rack with the pinion.

use std::time::Duration;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::joints::Motion;
use mitcad_model::store::ResultStore;
use mitcad_model::test_support::{corner, def, extrude, num};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_path};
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

/// A 10 x 10 x 5 block in the active component, and the extrude that
/// makes it (its sketch's rectangle is c1..c4).
fn block_in(doc: &mut Document<MockKernel>) -> (BodyUid, FeatureUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (BodyUid::new(uid, 0), uid)
}

fn face(doc: &Document<MockKernel>, body: BodyUid, role: &str) -> String {
    doc.body_shape(body)
        .unwrap()
        .faces
        .iter()
        .find(|f| f.role == role)
        .unwrap()
        .to_string()
}

struct Rig {
    doc: Document<MockKernel>,
    rack_joint: FeatureUid,
    pinion_joint: FeatureUid,
    /// The pinion's own features after the joints: its sketch, its cut
    /// and its fillet.
    own: [FeatureUid; 3],
    /// The cut's definition.
    cut: Value,
    /// The pinion's body, which its cut and fillet change.
    body: BodyUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let part = |doc: &mut Document<MockKernel>, name: &str, at: [f64; 3]| {
        let (component, o) = doc
            .create_component(Some(name), Transform::translation(at), true)
            .unwrap();
        let (body, block) = block_in(doc);
        doc.activate_component(ComponentUid::ROOT).unwrap();
        (component, o, body, block)
    };
    let (_, base, base_body, _) = part(&mut doc, "Base", [0.0; 3]);
    let (_, _, rack_body, _) = part(&mut doc, "Rack", [100.0, 0.0, 0.0]);
    let (pinion_c, pinion_o, pinion_body, pinion_block) =
        part(&mut doc, "Pinion", [0.0, 100.0, 0.0]);
    doc.set_occurrence_grounded(base, true).unwrap();
    let top = json!({"occurrence": "Base:1",
                     "geometry": {"body": base_body, "face": face(&doc, base_body, "end")}});
    let bottom = |doc: &Document<MockKernel>, o: &str, body: BodyUid| json!({"occurrence": o, "geometry": {"body": body, "face": face(doc, body, "start")}});
    let rack_bottom = bottom(&doc, "Rack:1", rack_body);
    let pinion_bottom = bottom(&doc, "Pinion:1", pinion_body);
    let uid = |v: &Value| v["uid"].as_str().unwrap().parse().unwrap();
    let rack_joint = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider", "slide_axis": "x", "flip": true,
               "a": rack_bottom, "b": top, "position": {"tx": 0}}),
    ));
    let pinion_joint = uid(&command(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute", "flip": true,
               "a": pinion_bottom, "b": top, "position": {"rz": 0}}),
    ));
    let linked = command(
        &mut doc,
        json!({"cmd": "add_motion_link",
               "a": {"joint": "Joint2", "motion": "rz"},
               "b": {"joint": "Joint1", "motion": "tx"},
               "coupling": {"type": "rack_pinion", "radius": 2}}),
    );
    assert_eq!(linked["solved"], true, "{linked}");

    // The pinion's own features, after the joints: a cut whose saved
    // explicit scope names only its own occurrence, made as its command
    // makes it (previewed, then added), and a fillet of its block.
    doc.activate_component(pinion_c).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [3.0, 3.0], &num(4.0), &num(4.0))
        .unwrap()
        .region;
    let own = json!({"component": pinion_c, "occurrence": pinion_o.to_string()});
    let cut_value = json!({"type": "extrude",
        "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": 5}, "operation": "cut",
        "cut_scope": {"context": own, "targets": {"type": "explicit", "included": [own]}}});
    let previewed = doc.preview_add(&def(cut_value.clone()), None).unwrap();
    assert_eq!(previewed.status, FeatureStatus::Ok);
    let cut = doc.add_feature(&def(cut_value.clone()), None).unwrap().uid;
    let fillet = doc
        .add_feature(
            &def(json!({"type": "fillet", "body": pinion_body,
                        "edges": [corner(pinion_block, 1, 0), corner(pinion_block, 1, 1)],
                        "radius": 1})),
            None,
        )
        .unwrap()
        .uid;
    for uid in [sketch, cut, fillet] {
        assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{uid}");
    }
    Rig {
        doc,
        rack_joint,
        pinion_joint,
        own: [sketch, cut, fillet],
        cut: cut_value,
        body: pinion_body,
    }
}

/// The pinion's side at x = 10 (z 7.5, half way up the pinion) turned by
/// `angle` about its axis.
fn on_pinion(angle: f64) -> [f64; 3] {
    [5.0 + 5.0 * angle.cos(), 5.0 + 5.0 * angle.sin(), 7.5]
}

fn near(a: f64, b: f64, tol: f64) -> bool {
    (a - b).abs() < tol
}

/// The pinion's own features the last recompute of `doc` evaluated.
fn own_evaluated(doc: &Document<MockKernel>, own: &[FeatureUid; 3]) -> Vec<FeatureUid> {
    let evaluated = doc.stats().evaluated;
    own.iter()
        .filter(|uid| evaluated.contains(uid))
        .copied()
        .collect()
}

/// Drags the pinion from `from` to `to` (angles about its axis) and
/// checks that the rack followed, in one undo step, that none of the
/// pinion's own features was evaluated again, nor by the drag's undo and
/// redo.
fn drag_keeps_results(
    doc: &mut Document<MockKernel>,
    joints: [FeatureUid; 2],
    own: &[FeatureUid; 3],
    from: f64,
    to: f64,
) {
    let [rack_joint, pinion_joint] = joints;
    let before = (
        doc.joint_value(pinion_joint, Motion::Rz),
        doc.joint_value(rack_joint, Motion::Tx),
    );
    let released = command(
        doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Pinion:1",
               "point": on_pinion(from), "target": on_pinion(to)}),
    );
    assert!(released.get("contact").is_none(), "{released}");
    let turned = doc.joint_value(pinion_joint, Motion::Rz);
    let slid = doc.joint_value(rack_joint, Motion::Tx);
    assert!(
        (turned - before.0).abs() > 0.1,
        "the pinion turned: {released}"
    );
    assert!(
        near(
            (slid - before.1).abs(),
            2.0 * (turned - before.0).abs(),
            1e-6
        ),
        "the rack followed: {turned} {slid}"
    );
    assert_eq!(doc.undo_label(), Some("Drag Pinion:1"));
    assert_eq!(own_evaluated(doc, own), Vec::<FeatureUid>::new(), "release");
    doc.undo();
    assert!(near(
        doc.joint_value(pinion_joint, Motion::Rz),
        before.0,
        1e-9
    ));
    assert!(near(
        doc.joint_value(rack_joint, Motion::Tx),
        before.1,
        1e-9
    ));
    assert_eq!(own_evaluated(doc, own), Vec::<FeatureUid>::new(), "undo");
    doc.redo();
    assert!(near(
        doc.joint_value(pinion_joint, Motion::Rz),
        turned,
        1e-9
    ));
    assert_eq!(own_evaluated(doc, own), Vec::<FeatureUid>::new(), "redo");
    for uid in own {
        assert_eq!(doc.status(*uid), Some(&FeatureStatus::Ok), "{uid}");
    }
}

#[test]
fn a_drag_its_undo_and_a_drive_keep_the_dragged_parts_own_results() {
    let mut rig = rig();
    let joints = [rig.rack_joint, rig.pinion_joint];
    let cut_history = rig.doc.body_shape(rig.body).unwrap().history.clone();
    drag_keeps_results(&mut rig.doc, joints, &rig.own, 0.0, 0.5);
    // On from there.
    drag_keeps_results(&mut rig.doc, joints, &rig.own, 0.5, 1.0);
    // Drive Joint edits the values the same way.
    command(
        &mut rig.doc,
        json!({"cmd": "drive_joint", "joint": "Joint2", "values": {"rz": "30 deg"}}),
    );
    assert!(near(
        rig.doc.joint_value(rig.pinion_joint, Motion::Rz).abs(),
        30f64.to_radians(),
        1e-9
    ));
    assert_eq!(own_evaluated(&rig.doc, &rig.own), Vec::<FeatureUid>::new());
    rig.doc.undo();
    assert_eq!(own_evaluated(&rig.doc, &rig.own), Vec::<FeatureUid>::new());
    // The same cut as before: the pinion's body as it was.
    assert_eq!(rig.doc.body_shape(rig.body).unwrap().history, cut_history);

    // The cut's editor previews it again (listing every component it
    // reaches); closed, a drag still takes the cut's own result.
    let [_, cut, _] = rig.own;
    let report = rig.doc.preview_edit(cut, &def(rig.cut.clone())).unwrap();
    assert_eq!(report.status, FeatureStatus::Ok);
    rig.doc.clear_preview();
    drag_keeps_results(&mut rig.doc, joints, &rig.own, 0.0, -0.5);
}

#[test]
fn a_drag_right_after_opening_keeps_the_stored_results() {
    let mut rig = rig();
    let dir = unique_temp_path("drag-keeps-part-results");
    rig.doc
        .set_result_store(Some(ResultStore::new(&dir, "drag-keeps-part-results")));
    let persisted = rig.doc.persist_results(Duration::ZERO);
    assert_eq!(persisted.failed, 0);
    let mut opened = Document::from_json(&rig.doc.to_json(), MockKernel::default()).unwrap();
    opened.set_result_store(Some(ResultStore::new(&dir, "drag-keeps-part-results")));
    opened.recompute();
    let [_, cut, fillet] = rig.own;
    let restored = opened.stats().restored;
    assert!(
        restored.contains(&cut) && restored.contains(&fillet),
        "restored {restored:?}"
    );
    drag_keeps_results(
        &mut opened,
        [rig.rack_joint, rig.pinion_joint],
        &rig.own,
        0.0,
        0.5,
    );
    remove_temp(&dir);
}
