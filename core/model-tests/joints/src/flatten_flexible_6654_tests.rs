// SPDX-License-Identifier: MIT
//! Discard History with Flatten of a frame that holds a sub-assembly twice,
//! with a linked, flexible hinge in it (mitcad#6654), with the mock kernel:
//! each of the hinges that stand for it afterwards has its arm where that
//! placement had it, and a motion study turns each as it did.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::{MockKernel, remove_temp, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A part of the active component with a block, at its origin.
fn part(doc: &mut Doc, name: &str) -> OccurrenceUid {
    let active = doc.active_component();
    let (_, placed) = doc
        .create_component(Some(name), Transform::IDENTITY, true)
        .unwrap();
    run(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": "xy", "corner": [0, 0], "length": 50, "width": 10,
            "height": 5, "operation": "new_body"}}),
    );
    doc.activate_component(active).unwrap();
    placed
}

/// The hinge's design: an arm that turns on a grounded base.
fn hinge_design() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    let base = part(&mut doc, "Base");
    doc.set_occurrence_grounded(base, true).unwrap();
    part(&mut doc, "Arm");
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": "Base:1", "geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    doc
}

/// The arm's tip where a path from the root has it.
fn tip(doc: &Doc, path: &[OccurrenceUid]) -> Vec3 {
    doc.path_transform(path).apply_point([50.0, 0.0, 0.0])
}

fn near(a: Vec3, b: Vec3) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

#[test]
fn each_placement_of_a_flexible_linked_component_keeps_its_pose() {
    let dir = unique_temp_dir("6654-hinge");
    std::fs::write(dir.join("hinge.mitcad"), hinge_design().to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let (frame, frame_at) = doc
        .create_component(Some("Frame"), Transform::IDENTITY, true)
        .unwrap();
    let (sub, first) = doc
        .create_component(Some("Sub"), Transform::IDENTITY, true)
        .unwrap();
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": "hinge.mitcad", "base": dir,
               "name": "Hinge"}),
    );
    let hinge_component: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let hinge: OccurrenceUid = reply["occurrence"].as_str().unwrap().parse().unwrap();
    assert!(doc.is_flexible(hinge), "it can move: it comes in flexible");
    assert_eq!(doc.assembly().occurrence(hinge).unwrap().parent, sub);
    doc.set_occurrence_grounded(hinge, true).unwrap();
    let arm = {
        let a = doc.assembly();
        let named = |o: &OccurrenceUid| a.occurrence_name(*o) == "Arm:1";
        let mut inside = a.children(hinge_component).map(|o| o.uid);
        inside.find(named).expect("the hinge's arm")
    };
    let joint: FeatureUid = doc
        .features()
        .find(|f| f.component == hinge_component && f.def.type_name() == "joint")
        .expect("the hinge's joint")
        .uid;
    doc.activate_component(frame).unwrap();
    doc.set_occurrence_flexible(first, true).unwrap();
    doc.set_occurrence_grounded(first, true).unwrap();
    let aside = Transform::translation([200.0, 0.0, 0.0]);
    let second = doc.copy_occurrence(first, Some(aside)).unwrap();
    doc.set_occurrence_grounded(second, true).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // The hinge's own value, and another in the second sub-assembly.
    for (occurrence, angle) in [(hinge, "30 deg"), (second, "90 deg")] {
        run(
            &mut doc,
            json!({"cmd": "drive_joint", "joint": joint, "occurrence": occurrence,
                   "values": {"rz": angle}}),
        );
    }
    let key = |occurrence: OccurrenceUid, to: &str| {
        json!({"joint": joint, "occurrence": occurrence, "motion": "rz",
               "points": [[0, 0], [10, to]]})
    };
    let keys = [key(hinge, "45 deg"), key(second, "120 deg")];
    run(
        &mut doc,
        json!({"cmd": "add_motion_study", "name": "Swing", "steps": 10, "keys": keys}),
    );
    let play = |doc: &mut Doc, paths: [Vec<OccurrenceUid>; 2]| {
        run(
            doc,
            json!({"cmd": "play_study", "study": "Swing", "step": 10}),
        );
        let tips = paths.map(|path| tip(doc, &path));
        doc.undo().unwrap();
        tips
    };
    let paths = [first, second].map(|sub| vec![frame_at, sub, hinge, arm]);
    let was = paths.clone().map(|path| tip(&doc, &path));
    assert!(near(was[1], [200.0, 50.0, 0.0]), "{was:?}");
    assert!(!near(was[0], [50.0, 0.0, 0.0]), "{was:?}");
    let played = play(&mut doc, paths);

    run(
        &mut doc,
        json!({"cmd": "discard_history", "component": "Frame", "flatten": true}),
    );
    let hinges: Vec<OccurrenceUid> = doc.assembly().children(frame).map(|o| o.uid).collect();
    assert_eq!(hinges.len(), 2, "{hinges:?}");
    assert_eq!(hinges[0], hinge, "the first is the occurrence it was");
    assert!(hinges.iter().all(|o| doc.is_flexible(*o)));
    let paths = [hinges[0], hinges[1]].map(|hinge| vec![frame_at, hinge, arm]);
    let now = paths.clone().map(|path| tip(&doc, &path));
    assert!(
        near(now[0], was[0]) && near(now[1], was[1]),
        "{now:?} {was:?}"
    );
    let study = &doc.motion_studies()[0];
    let keyed: Vec<_> = study.keys.iter().map(|k| k.occurrence).collect();
    assert_eq!(keyed, [Some(hinges[0]), Some(hinges[1])]);
    let after = play(&mut doc, paths);
    assert!(
        near(after[0], played[0]) && near(after[1], played[1]),
        "{after:?} {played:?}"
    );
    remove_temp(&dir);
}
