// SPDX-License-Identifier: MIT
//! Assembly Pose (mitcad#3494, GitHub mitcad/Mitcad#1184): occurrences
//! posed for the session, apart from the design.
//!
//! The reported case: two unjoined occurrences (Arm and Base) and a third
//! (Slide) held by a slider to the root's origin with its slide free.
//!
//! - An unjoined occurrence's Assembly Pose is off: it shows where it is
//!   built. Posed, it shows moved, its Assembly Pose on, with no timeline
//!   feature, no undo step and the design not modified; its own
//!   placement (what the file keeps) stays. Off shows it as built again,
//!   on brings the pose back, Reset takes the pose away. Undo keeps it.
//! - A joined occurrence is not posed (a drag moves it along its joints);
//!   neither is a grounded one. Its Assembly Pose is on; off, it shows
//!   where it was before the slider placed it, on where the slider places
//!   it.
//! - A slider added to a posed occurrence turns its Assembly Pose on and
//!   starts from the pose: its free slide stays where the pose put it, and
//!   a drag moves it along the slide as for any joined occurrence. The
//!   drag's undo brings the pose back, and a drag released where it started
//!   makes no step (mitcad#7378).
//! - Pose Component (`pose_by_move`) poses where a Move would put it,
//!   without adding the Move.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => panic!("{text} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

fn translation(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

fn assert_at(found: Vec3, wanted: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (found[i] - wanted[i]).abs() < 1e-6),
        "{what}: {found:?}, not {wanted:?}"
    );
}

/// The `components` query's tree entry of an occurrence by uid.
fn tree_entry(doc: &Document<MockKernel>, o: OccurrenceUid) -> Value {
    fn find(level: &Value, uid: &str) -> Option<Value> {
        for entry in level.as_array()? {
            if entry["uid"] == uid {
                return Some(entry.clone());
            }
            if let Some(found) = find(&entry["children"], uid) {
                return Some(found);
            }
        }
        None
    }
    let components = query(doc, json!({"query": "components"}));
    let tree = components
        .get("occurrences")
        .or_else(|| components.get("tree"))
        .cloned()
        .unwrap_or(Value::Null);
    find(&tree, &o.to_string()).unwrap_or_else(|| panic!("{o} in {components}"))
}

struct Rig {
    doc: Document<MockKernel>,
    arm: OccurrenceUid,
    base: OccurrenceUid,
    slide: OccurrenceUid,
}

/// Arm at x 20, Base at x -20, both unjoined; Slide built at x 10 and
/// held by a slider at the root's origin along z, which places it at the
/// origin.
fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::translation([20.0, 0.0, 0.0]), false)
        .unwrap();
    let (_, base) = doc
        .create_component(
            Some("Base"),
            Transform::translation([-20.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    let (_, slide) = doc
        .create_component(
            Some("Slide"),
            Transform::translation([10.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    let added = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider",
               "a": {"occurrence": "Slide:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}}),
    );
    assert_eq!(added["error"], Value::Null, "{added}");
    doc.mark_saved();
    let rig = Rig {
        doc,
        arm,
        base,
        slide,
    };
    assert_at(
        translation(&rig.doc, slide),
        [0.0; 3],
        "the slide on its slider",
    );
    rig
}

#[test]
fn an_unjoined_occurrence_is_posed_for_the_session_without_a_timeline_feature() {
    let mut rig = rig();
    let arm = rig.arm;
    let features = rig.doc.features().count();
    let depth = rig.doc.undo_depth();
    let state = rig.doc.assembly_pose(arm);
    assert!(!state.on && !state.posed && !state.joined, "{state:?}");
    assert_eq!(tree_entry(&rig.doc, arm).get("assembly_pose"), None);

    let answer = run(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": "Arm:1",
               "by": {"translation": [0.0, 40.0, 0.0]}}),
    );
    assert_eq!(
        answer["assembly_pose"],
        json!({"on": true, "posed": true, "joined": false})
    );
    assert_at(
        translation(&rig.doc, arm),
        [20.0, 40.0, 0.0],
        "the posed arm",
    );
    // No feature, no undo step, the design as saved: its own placement
    // stays where it is built.
    assert_eq!(rig.doc.features().count(), features);
    assert_eq!(rig.doc.undo_depth(), depth);
    assert!(!rig.doc.is_modified());
    assert_eq!(
        rig.doc.assembly().occurrence(arm).unwrap().transform,
        Transform::translation([20.0, 0.0, 0.0])
    );
    assert_eq!(
        tree_entry(&rig.doc, arm)["assembly_pose"],
        json!({"on": true, "posed": true, "joined": false})
    );
    // The other unjoined occurrence and the slide stay.
    assert_at(
        translation(&rig.doc, rig.base),
        [-20.0, 0.0, 0.0],
        "the base",
    );
    assert_at(translation(&rig.doc, rig.slide), [0.0; 3], "the slide");

    // Off: as built; on: the pose again.
    run(
        &mut rig.doc,
        json!({"cmd": "set_assembly_pose", "occurrence": "Arm:1", "on": false}),
    );
    assert_at(
        translation(&rig.doc, arm),
        [20.0, 0.0, 0.0],
        "the arm as built",
    );
    run(
        &mut rig.doc,
        json!({"cmd": "set_assembly_pose", "occurrence": "Arm:1", "on": true}),
    );
    assert_at(
        translation(&rig.doc, arm),
        [20.0, 40.0, 0.0],
        "the arm posed again",
    );
    assert_eq!(rig.doc.undo_depth(), depth);

    // A second pose moves on from where it is shown.
    run(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": "Arm:1",
               "by": {"rotation": {"axis": [0.0, 0.0, 1.0], "angle": std::f64::consts::FRAC_PI_2}}}),
    );
    assert_at(
        translation(&rig.doc, arm),
        [-40.0, 20.0, 0.0],
        "the arm turned about z",
    );

    // An undoable change and its undo keep the pose.
    run(
        &mut rig.doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1", "grounded": true}),
    );
    rig.doc.undo();
    assert_at(
        translation(&rig.doc, arm),
        [-40.0, 20.0, 0.0],
        "the pose after an undo",
    );

    // Reset: as built, its Assembly Pose still on.
    let reset = run(
        &mut rig.doc,
        json!({"cmd": "reset_assembly_pose", "occurrence": "Arm:1"}),
    );
    assert_eq!(reset["reset"], true, "{reset}");
    assert_at(
        translation(&rig.doc, arm),
        [20.0, 0.0, 0.0],
        "the arm reset",
    );
    assert!(rig.doc.assembly_pose(arm).on);
    assert_eq!(rig.doc.features().count(), features);
}

#[test]
fn joined_and_grounded_occurrences_are_not_posed() {
    let mut rig = rig();
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": "Slide:1",
               "by": {"translation": [5.0, 0.0, 0.0]}}),
    );
    assert!(
        error.contains("joints or constraints hold is not posed"),
        "{error}"
    );
    run(
        &mut rig.doc,
        json!({"cmd": "ground_occurrence", "occurrence": "Base:1", "grounded": true}),
    );
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": "Base:1",
               "by": {"translation": [5.0, 0.0, 0.0]}}),
    );
    assert!(
        error.contains("a grounded component is not posed"),
        "{error}"
    );
    assert_at(
        translation(&rig.doc, rig.slide),
        [0.0; 3],
        "the slide stays",
    );
    assert_at(
        translation(&rig.doc, rig.base),
        [-20.0, 0.0, 0.0],
        "the base stays",
    );
}

#[test]
fn a_joined_occurrence_shows_where_it_is_built_while_its_assembly_pose_is_off() {
    let mut rig = rig();
    let slide = rig.slide;
    let state = rig.doc.assembly_pose(slide);
    assert!(state.on && state.joined && !state.posed, "{state:?}");
    let depth = rig.doc.undo_depth();
    run(
        &mut rig.doc,
        json!({"cmd": "set_assembly_pose", "occurrence": "Slide:1", "on": false}),
    );
    assert_at(
        translation(&rig.doc, slide),
        [10.0, 0.0, 0.0],
        "the slide as built",
    );
    assert_eq!(
        tree_entry(&rig.doc, slide)["assembly_pose"],
        json!({"on": false, "posed": false, "joined": true})
    );
    run(
        &mut rig.doc,
        json!({"cmd": "set_assembly_pose", "occurrence": "Slide:1", "on": true}),
    );
    assert_at(
        translation(&rig.doc, slide),
        [0.0; 3],
        "the slide on its slider",
    );
    assert_eq!(rig.doc.undo_depth(), depth);
    assert!(!rig.doc.is_modified());
}

#[test]
fn a_joint_added_to_a_posed_occurrence_starts_from_the_pose_and_its_motion_drags() {
    let mut rig = rig();
    let base = rig.base;
    // Staged up and away, out of the slide's way.
    run(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": "Base:1",
               "by": {"translation": [0.0, 0.0, 7.0]}}),
    );
    assert_at(
        translation(&rig.doc, base),
        [-20.0, 0.0, 7.0],
        "the posed base",
    );
    let added = run(
        &mut rig.doc,
        json!({"cmd": "add_joint", "kind": "slider",
               "a": {"occurrence": "Base:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}}),
    );
    assert_eq!(added["error"], Value::Null, "{added}");
    // The slider places it; its free slide stays where the pose put it.
    let state = rig.doc.assembly_pose(base);
    assert!(state.on && state.joined, "{state:?}");
    assert_at(
        translation(&rig.doc, base),
        [0.0, 0.0, 7.0],
        "the base on its slider",
    );

    // Its remaining motion drags as any joined occurrence's: one undo step,
    // kept as its own placement, the pose gone.
    let depth = rig.doc.undo_depth();
    run(
        &mut rig.doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Base:1",
               "point": [0.0, 0.0, 7.0], "target": [0.0, 0.0, 3.0]}),
    );
    assert_eq!(rig.doc.undo_depth(), depth + 1);
    assert_at(
        translation(&rig.doc, base),
        [0.0, 0.0, 3.0],
        "the dragged base",
    );
    assert!(!rig.doc.assembly_pose(base).posed);

    // Undo puts it back where the drag took it from: the pose the drag took
    // into the design comes back with its step (mitcad#7378).
    rig.doc.undo();
    assert_at(
        translation(&rig.doc, base),
        [0.0, 0.0, 7.0],
        "the base after the drag's undo",
    );
    assert!(rig.doc.assembly_pose(base).posed);
    rig.doc.redo();
    assert_at(
        translation(&rig.doc, base),
        [0.0, 0.0, 3.0],
        "the base dragged again",
    );
    assert!(!rig.doc.assembly_pose(base).posed);

    // Released where it started: no step.
    let depth = rig.doc.undo_depth();
    run(
        &mut rig.doc,
        json!({"cmd": "drag_occurrence", "occurrence": "Base:1",
               "point": [0.0, 0.0, 3.0], "target": [0.0, 0.0, 3.0]}),
    );
    assert_eq!(rig.doc.undo_depth(), depth);
}

#[test]
fn pose_component_poses_where_a_move_would_put_it_without_the_move() {
    let mut rig = rig();
    let arm = rig.arm;
    let features = rig.doc.features().count();
    let depth = rig.doc.undo_depth();
    let def = json!({"type": "move_occurrence", "occurrences": [arm.to_string()],
                     "transform": {"type": "translate_xyz", "x": 5, "y": 0, "z": 0}});
    // Its preview is the Move's: the arm 5 further along x.
    let preview: Value = serde_json::from_str(
        &rig.doc
            .preview(&json!({"cmd": "pose_by_move", "def": def}).to_string())
            .unwrap(),
    )
    .unwrap();
    let shown = preview["placements"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["path"] == arm.to_string())
        .unwrap_or_else(|| panic!("the preview does not place the arm: {preview}"));
    let x = shown["transform"][0][3].as_f64().unwrap();
    assert!((x - 25.0).abs() < 1e-6, "{preview}");
    let posed = run(&mut rig.doc, json!({"cmd": "pose_by_move", "def": def}));
    assert_eq!(posed["posed"], json!([arm.to_string()]), "{posed}");
    assert_at(
        translation(&rig.doc, arm),
        [25.0, 0.0, 0.0],
        "the arm posed by the move",
    );
    assert_eq!(rig.doc.features().count(), features);
    assert_eq!(rig.doc.undo_depth(), depth);
    assert!(rig.doc.assembly_pose(arm).posed);
    // A body is no component.
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "pose_by_move", "def": {"type": "move", "bodies": [],
               "transform": {"type": "translate_xyz", "x": 5, "y": 0, "z": 0}}}),
    );
    assert!(error.contains("pick a component, not a body"), "{error}");
}
