// SPDX-License-Identifier: MIT
//! Movement levels of components (mitcad#5279, GitHub mitcad/Mitcad#1701):
//! the design policy's `movement` and the window's level
//! (`set_movement_level`) limit kept moves of components.
//!
//! A stem slides on a fixed point of the root along z (between -3.6 and
//! 0 mm); a loose component next to it has no joints.
//!
//! - `free` (the default): every move as before.
//! - `joints`: a drag along the slider and Drive Joint are kept;
//!   Move/Copy of the loose component (new or an edit), a placement set,
//!   Capture Position and a drag that would write a placement no joint
//!   gives are refused with the reason; a pose is not.
//! - `play`: no kept move at all, also not along the slider; a pose still
//!   works and leaves the design unmodified.
//! - The component that holds the moved occurrence decides; the window's
//!   level is the stricter limit beside it, and names the Mode.
//! - A component placed by the step just before (an insertion or a paste
//!   followed by its placement) is still being placed, not moved.
//! - Moves the owner holds already are listed and counted, never removed.
//! - The presets ignore `movement`, the JSON leaves it out while free, and
//!   a project's enforced policy holds it for the root.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::{Movement, Policy};
use mitcad_model::project_policy::{ProjectPolicy, presets_from_json, presets_to_json, within};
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

/// The refusal of a command, which must be refused.
fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => panic!("{text} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

/// The stem on its slider and the loose component beside it.
struct Rig {
    doc: Document<MockKernel>,
    stem: OccurrenceUid,
    loose: OccurrenceUid,
    slider: String,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (_, stem) = doc
        .create_component(Some("Stem"), Transform::translation([0.0; 3]), false)
        .unwrap();
    let (_, loose) = doc
        .create_component(
            Some("Loose"),
            Transform::translation([20.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    let added = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "slider",
               "a": {"occurrence": "Stem:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}},
               "limits": {"tz": {"min": -3.6, "max": 0.0}}}),
    );
    assert_eq!(added["error"], Value::Null, "{added}");
    let slider = added["uid"].as_str().unwrap().to_owned();
    Rig {
        doc,
        stem,
        loose,
        slider,
    }
}

fn set_movement(doc: &mut Document<MockKernel>, component: &str, movement: &str) {
    run(
        doc,
        json!({"cmd": "set_policy", "component": component,
               "policy": {"movement": movement}}),
    );
}

fn place(o: OccurrenceUid, x: f64) -> Value {
    json!({"cmd": "set_occurrence_transform", "occurrence": o.to_string(),
           "transform": {"translation": [x, 0.0, 0.0]}})
}

fn move_feature(o: OccurrenceUid, y: f64) -> Value {
    json!({"cmd": "add_feature", "def": {"type": "move_occurrence",
           "occurrences": [o.to_string()],
           "transform": {"type": "translate_xyz", "x": 0, "y": y, "z": 0}}})
}

fn capture(o: OccurrenceUid) -> Value {
    json!({"cmd": "add_feature", "def": {"type": "capture_position",
           "positions": [{"occurrence": o.to_string(),
                          "transform": [[1.0, 0.0, 0.0, 30.0], [0.0, 1.0, 0.0, 0.0],
                                        [0.0, 0.0, 1.0, 0.0]]}]}})
}

fn drag_stem(doc: &mut Document<MockKernel>, to: f64) -> Result<String, String> {
    doc.command(
        &json!({"cmd": "drag_occurrence", "occurrence": "Stem:1",
                "point": [0.0, 0.0, 0.0], "target": [0.0, 0.0, to]})
        .to_string(),
    )
    .map_err(|e| e.to_string())
}

fn drive(slider: &str, value: &str) -> Value {
    json!({"cmd": "drive_joint", "joint": slider, "values": {"tz": value}})
}

fn x_of(doc: &Document<MockKernel>, o: OccurrenceUid) -> f64 {
    doc.placement(o).unwrap().translation[0]
}

fn z_of(doc: &Document<MockKernel>, o: OccurrenceUid) -> f64 {
    doc.placement(o).unwrap().translation[2]
}

#[test]
fn free_movement_moves_as_before() {
    let mut rig = rig();
    let loose = rig.loose;
    run(&mut rig.doc, place(loose, 25.0));
    assert!((x_of(&rig.doc, loose) - 25.0).abs() < 1e-9);
    run(&mut rig.doc, move_feature(loose, 5.0));
    let y = rig.doc.placement(loose).unwrap().translation[1];
    assert!((y - 5.0).abs() < 1e-6, "{y}");
    drag_stem(&mut rig.doc, -1.0).unwrap();
    assert!((z_of(&rig.doc, rig.stem) + 1.0).abs() < 1e-6);
    run(&mut rig.doc, drive(&rig.slider, "-2 mm"));
    assert!((z_of(&rig.doc, rig.stem) + 2.0).abs() < 1e-6);
    let level = query(&rig.doc, json!({"query": "movement_level"}));
    assert_eq!(
        level,
        json!({"level": "full", "movement": "free", "highest": "full"})
    );
}

#[test]
fn joints_keeps_moves_along_joints_and_refuses_free_ones() {
    let mut rig = rig();
    let loose = rig.loose;
    set_movement(&mut rig.doc, "C0", "joints");
    let answer = query(&rig.doc, json!({"query": "policy", "component": "C0"}));
    assert_eq!(answer["policy"]["movement"], "joints", "{answer}");
    // The preset ignores movement: the root is still Hybrid.
    assert_eq!(answer["policy"]["preset"], "hybrid", "{answer}");
    // A built-in preset applied leaves the movement as it is.
    run(
        &mut rig.doc,
        json!({"cmd": "set_policy", "component": "C0", "preset": "hybrid"}),
    );
    let answer = query(&rig.doc, json!({"query": "policy", "component": "C0"}));
    assert_eq!(answer["policy"]["movement"], "joints", "{answer}");

    // Free moves of the loose component: refused with the reason, nothing
    // changed.
    let depth = rig.doc.undo_depth();
    for command in [place(loose, 25.0), move_feature(loose, 5.0), capture(loose)] {
        let why = refused(&mut rig.doc, command);
        assert!(why.contains("only along their joints"), "{why}");
        assert!(why.contains("Design Policy"), "{why}");
    }
    assert_eq!(rig.doc.undo_depth(), depth);
    assert!((x_of(&rig.doc, loose) - 20.0).abs() < 1e-9);

    // Along the slider: kept, one undo step each.
    drag_stem(&mut rig.doc, -1.0).unwrap();
    assert_eq!(rig.doc.undo_depth(), depth + 1);
    assert!((z_of(&rig.doc, rig.stem) + 1.0).abs() < 1e-6);
    run(&mut rig.doc, drive(&rig.slider, "-2 mm"));
    assert_eq!(rig.doc.undo_depth(), depth + 2);
    assert!((z_of(&rig.doc, rig.stem) + 2.0).abs() < 1e-6);

    // A pose keeps nothing: never refused.
    run(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": loose.to_string(),
               "by": {"translation": [0.0, 10.0, 0.0]}}),
    );
    assert_eq!(rig.doc.undo_depth(), depth + 2);
}

#[test]
fn joints_refuses_an_edit_of_a_move_made_before() {
    let mut rig = rig();
    let loose = rig.loose;
    let added = run(&mut rig.doc, move_feature(loose, 5.0));
    let uid = added["uid"].as_str().unwrap().to_owned();
    set_movement(&mut rig.doc, "C0", "joints");
    // Listed and counted, never removed.
    let answer = query(&rig.doc, json!({"query": "policy", "component": "C0"}));
    assert_eq!(answer["movement"]["value"], "joints", "{answer}");
    assert_eq!(answer["movement"]["count"], 1, "{answer}");
    assert_eq!(
        answer["movement"]["items"][0]["uid"],
        uid.as_str(),
        "{answer}"
    );
    let policies = query(&rig.doc, json!({"query": "policies"}));
    let root = policies
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["component"] == "C0")
        .unwrap();
    assert_eq!(root["violations"], 1, "{policies}");
    assert!(rig.doc.feature(uid.parse().unwrap()).is_some());
    // Its edit is a move.
    let why = refused(
        &mut rig.doc,
        json!({"cmd": "edit_feature", "uid": uid, "def": {"type": "move_occurrence",
               "occurrences": [loose.to_string()],
               "transform": {"type": "translate_xyz", "x": 0, "y": 9, "z": 0}}}),
    );
    assert!(why.contains("only along their joints"), "{why}");
}

#[test]
fn play_keeps_no_move_but_poses() {
    let mut rig = rig();
    let loose = rig.loose;
    set_movement(&mut rig.doc, "C0", "play");
    let depth = rig.doc.undo_depth();
    let why = drag_stem(&mut rig.doc, -1.0).unwrap_err();
    assert!(why.contains("keeps no moves"), "{why}");
    let why = refused(&mut rig.doc, drive(&rig.slider, "-2 mm"));
    assert!(why.contains("keeps no moves"), "{why}");
    let why = refused(&mut rig.doc, place(loose, 25.0));
    assert!(why.contains("keeps no moves"), "{why}");
    assert_eq!(rig.doc.undo_depth(), depth);

    // A pose: no undo step, the design not modified.
    rig.doc.mark_saved();
    run(
        &mut rig.doc,
        json!({"cmd": "pose_occurrence", "occurrence": loose.to_string(),
               "by": {"translation": [0.0, 10.0, 0.0]}}),
    );
    assert!(!rig.doc.is_modified());
    assert_eq!(rig.doc.undo_depth(), depth);
    let level = query(&rig.doc, json!({"query": "movement_level"}));
    assert_eq!(level["movement"], "play");
    assert_eq!(level["highest"], "play");
}

#[test]
fn the_component_that_holds_the_moved_one_decides() {
    let mut doc = Document::new(MockKernel::default());
    let (sub, _) = doc
        .create_component(Some("Sub"), Transform::translation([0.0; 3]), false)
        .unwrap();
    let (_, outer) = doc
        .create_component(
            Some("Outer"),
            Transform::translation([10.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    doc.activate_component(sub).unwrap();
    let (_, inner) = doc
        .create_component(
            Some("Inner"),
            Transform::translation([5.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    // The root keeps moves only along joints; Sub has its own policy.
    set_movement(&mut doc, "C0", "joints");
    let why = refused(&mut doc, place(outer, 12.0));
    assert!(why.contains("The design's policy"), "{why}");
    run(&mut doc, place(inner, 6.0));
    // And the other way round.
    set_movement(&mut doc, "C0", "free");
    set_movement(&mut doc, &sub.to_string(), "joints");
    run(&mut doc, place(outer, 12.0));
    let why = refused(&mut doc, place(inner, 7.0));
    assert!(why.contains("component that holds it"), "{why}");
}

#[test]
fn the_window_level_is_the_stricter_limit_and_names_the_mode() {
    let mut rig = rig();
    let loose = rig.loose;
    let answer = run(
        &mut rig.doc,
        json!({"cmd": "set_movement_level", "level": "joints"}),
    );
    assert_eq!(answer["level"], "joints");
    let why = refused(&mut rig.doc, place(loose, 25.0));
    assert!(why.contains("The Mode is Joints"), "{why}");
    drag_stem(&mut rig.doc, -1.0).unwrap();
    // Play: not even along joints.
    run(
        &mut rig.doc,
        json!({"cmd": "set_movement_level", "level": "play"}),
    );
    let why = drag_stem(&mut rig.doc, -2.0).unwrap_err();
    assert!(why.contains("The Mode is Play"), "{why}");
    // Full: as before; nothing of it is saved or an undo step.
    let depth = rig.doc.undo_depth();
    run(
        &mut rig.doc,
        json!({"cmd": "set_movement_level", "level": "full"}),
    );
    assert_eq!(rig.doc.undo_depth(), depth);
    run(&mut rig.doc, place(loose, 25.0));
    assert!(
        refused(
            &mut rig.doc,
            json!({"cmd": "set_movement_level", "level": "fast"})
        )
        .contains("play, joints or full")
    );
}

#[test]
fn a_component_just_placed_is_still_being_placed() {
    let mut rig = rig();
    set_movement(&mut rig.doc, "C0", "joints");
    let made = run(
        &mut rig.doc,
        json!({"cmd": "create_component", "name": "Fresh", "activate": false}),
    );
    let fresh: OccurrenceUid = made["occurrence"].as_str().unwrap().parse().unwrap();
    // The step just before placed it: its placement is part of placing it.
    run(&mut rig.doc, place(fresh, 40.0));
    assert!((x_of(&rig.doc, fresh) - 40.0).abs() < 1e-6);
    // A later step moves it.
    let why = refused(&mut rig.doc, place(fresh, 45.0));
    assert!(why.contains("only along their joints"), "{why}");
}

#[test]
fn movement_is_left_out_of_the_json_while_free_and_the_presets_ignore_it() {
    let free = serde_json::to_value(Policy::GENERAL).unwrap();
    assert!(free.get("movement").is_none(), "{free}");
    let joints = Policy {
        movement: Movement::Joints,
        ..Policy::ASSEMBLY
    };
    let value = serde_json::to_value(joints).unwrap();
    assert_eq!(value["movement"], "joints");
    let read: Policy = serde_json::from_value(value).unwrap();
    assert_eq!(read, joints);
    let old: Policy = serde_json::from_value(json!({"sketches": false})).unwrap();
    assert_eq!(old.movement, Movement::Free);
    assert_eq!(joints.preset_name(), Some("assembly"));
    // Stricter is play, then joints, then free.
    assert!(Movement::Free.looser_than(Movement::Joints));
    assert!(Movement::Joints.looser_than(Movement::Play));
    assert!(Movement::Joints.allows(Movement::Joints));
    assert!(!Movement::Joints.allows(Movement::Free));
    assert!(within(&joints, &Policy::ASSEMBLY));
    assert!(!within(&Policy::ASSEMBLY, &joints));
    // Own presets keep it, and leave it out while free.
    let presets = presets_from_json(&json!([
        {"name": "Moving by joints", "policy": {"movement": "joints"}},
        {"name": "Open", "policy": {}}
    ]))
    .unwrap();
    assert_eq!(presets[0].policy.movement, Movement::Joints);
    let back = presets_to_json(&presets);
    assert_eq!(back[0]["policy"]["movement"], "joints");
    assert!(back[1]["policy"].get("movement").is_none(), "{back}");
    let error =
        presets_from_json(&json!([{"name": "Bad", "policy": {"movement": "fast"}}])).unwrap_err();
    assert!(
        error.contains("`movement` must be free, joints or play"),
        "{error}"
    );
}

#[test]
fn a_projects_enforced_policy_holds_the_roots_movement() {
    let mut rig = rig();
    let project = ProjectPolicy::from_json(&json!({
        "default": "Moving by joints", "enforced": true,
        "presets": [{"name": "Moving by joints", "policy": {"movement": "joints"}}]
    }))
    .unwrap();
    rig.doc.set_project_policy(Some(project));
    // A root that moves freely does not match yet: only toward the policy.
    let fits = query(&rig.doc, json!({"query": "project_policy"}));
    assert_eq!(fits["fits"], false, "{fits}");
    set_movement(&mut rig.doc, "C0", "joints");
    let fits = query(&rig.doc, json!({"query": "project_policy"}));
    assert_eq!(fits["fits"], true, "{fits}");
    // Stricter is accepted, looser refused with the reason.
    set_movement(&mut rig.doc, "C0", "play");
    set_movement(&mut rig.doc, "C0", "joints");
    let why = refused(
        &mut rig.doc,
        json!({"cmd": "set_policy", "component": "C0", "policy": {"movement": "free"}}),
    );
    assert!(why.contains("moved freely"), "{why}");
    // Subassemblies are not governed by the project.
    let (comp, _) = rig
        .doc
        .create_component(Some("Sub"), Transform::translation([0.0; 3]), false)
        .unwrap();
    set_movement(&mut rig.doc, &comp.to_string(), "free");
}
