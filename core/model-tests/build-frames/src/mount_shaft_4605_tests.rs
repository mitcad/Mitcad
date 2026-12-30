// SPDX-License-Identifier: MIT
//! A shaft mounted into a hole (mitcad#4605), with the mock kernel:
//! Mount Component with a round mount face puts the component coaxially
//! into a hole of any body (here a plain component, no Build part).
//!
//! - the tip goes into a blind hole from its open side, flush with the
//!   mouth by default, its axis along the hole's into it; one Revolute
//!   joint, nothing cut, the mount listed by `build_mounts` with `kind`
//!   `shaft` and nothing added;
//! - Depth moves the tip in (and out); the same command on the mounted
//!   component edits the mount (one undo step `Edit Rod`, the same joint);
//! - a hole open at both ends opens at the end nearer the click;
//! - a shaft larger than the hole, or smaller by more than the clearance,
//!   and a shaft deeper than a blind hole are warnings in words;
//! - Rigid with an angle; a hole of the shaft's own component is refused;
//! - the preview's ghost follows the pointer when no hole is under it;
//! - the setup refuses a round face in words that name the shaft mount;
//! - the mount is removed and dissolved as any mount (mitcad#4578).
//!
//! Rod: a cylinder Ø8 x 50 along its z from its origin (its tip the end at
//! z = 50), placed at (100, 0, 0). Block: a box 30 x 30 x 20 (z = 0 to 20)
//! with its hole on its axis (the mock's cylinder given to one of its face
//! names), placed at (0, 200, 0) turned so that its z is the world's x: the
//! block's top (z = 20) is at world x = 20, its bottom at x = 0.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_tests_support::test_library::*;

const EPS: f64 = 1e-6;

/// The design: Rod and Block (see the module documentation) with the hole
/// `(z from, length, diameter)` in the block; the rod's and the block's
/// components and occurrences, the rod's round face and the hole's wall as
/// picks.
struct Setup {
    doc: Document<MockKernel>,
    rod: ComponentUid,
    rod_occurrence: OccurrenceUid,
    block: ComponentUid,
    block_occurrence: OccurrenceUid,
    shaft: Value,
    wall: Value,
}

fn new_component(doc: &mut Document<MockKernel>, name: &str, transform: Value) -> ComponentUid {
    let root = doc.active_component();
    command(
        doc,
        json!({"cmd": "create_component", "name": name, "transform": transform}),
    )
    .unwrap();
    let made = doc.active_component();
    command(
        doc,
        json!({"cmd": "activate_component", "component": root.to_string()}),
    )
    .unwrap();
    made
}

fn add_in(doc: &mut Document<MockKernel>, component: ComponentUid, def: Value) -> FeatureUid {
    let root = doc.active_component();
    command(
        doc,
        json!({"cmd": "activate_component", "component": component.to_string()}),
    )
    .unwrap();
    let added = command(doc, json!({"cmd": "add_feature", "def": def})).unwrap();
    command(
        doc,
        json!({"cmd": "activate_component", "component": root.to_string()}),
    )
    .unwrap();
    added["uid"].as_str().unwrap().parse().unwrap()
}

fn occurrence_of(doc: &Document<MockKernel>, component: ComponentUid) -> OccurrenceUid {
    doc.assembly()
        .occurrences_of(component)
        .next()
        .expect("an occurrence")
        .uid
}

fn setup(hole_from: f64, hole_length: f64, hole_diameter: f64) -> Setup {
    let mut doc = design();
    doc.kernel().copies_by_bounds.set(true);
    let rod = new_component(
        &mut doc,
        "Rod",
        json!([[1, 0, 0, 100], [0, 1, 0, 0], [0, 0, 1, 0]]),
    );
    let cylinder = add_in(
        &mut doc,
        rod,
        json!({"type": "cylinder", "plane": "xy", "center": [0, 0], "diameter": 8,
               "height": 50, "operation": "new_body"}),
    );
    let block = new_component(
        &mut doc,
        "Block",
        json!([[0, 0, 1, 0], [0, 1, 0, 200], [-1, 0, 0, 0]]),
    );
    let cube = add_in(
        &mut doc,
        block,
        json!({"type": "box", "plane": "xy", "corner": [-15, -15],
               "length": 30, "width": 30, "height": 20, "operation": "new_body"}),
    );
    // The rod's round face on its own axis (the mock's cylinder primitive
    // has its bounds from its origin, its axis off it by half a radius).
    doc.kernel().face_cylinders.borrow_mut().insert(
        format!("{cylinder}:side0"),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, 0.0],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 4.0,
            length: 50.0,
            internal: false,
        },
    );
    // The hole: a round wall on the block's axis (internal: the material
    // around it), given to one of the box's face names.
    let wall_name = format!("{cube}:side0");
    doc.kernel().face_cylinders.borrow_mut().insert(
        wall_name.clone(),
        Cylinder {
            axis: Axis {
                origin: [0.0, 0.0, hole_from],
                direction: [0.0, 0.0, 1.0],
            },
            radius: hole_diameter / 2.0,
            length: hole_length,
            internal: true,
        },
    );
    doc.recompute();
    let rod_occurrence = occurrence_of(&doc, rod);
    let block_occurrence = occurrence_of(&doc, block);
    Setup {
        shaft: json!({"body": format!("{cylinder}.b0"), "face": format!("{cylinder}:side0")}),
        wall: json!({"body": format!("{cube}.b0"), "face": wall_name}),
        doc,
        rod,
        rod_occurrence,
        block,
        block_occurrence,
    }
}

impl Setup {
    /// `build_mount_shaft` (or with `query` its preview) of the rod into
    /// the block's hole, with `more` fields over it.
    fn fields(&self, more: Value) -> Value {
        let mut fields = json!({"cmd": "build_mount_shaft", "component": self.rod.to_string(),
            "shaft": self.shaft,
            "hole": {"occurrence": self.block_occurrence.to_string(), "geometry": self.wall}});
        if let (Some(into), Some(over)) = (fields.as_object_mut(), more.as_object()) {
            for (key, value) in over {
                into.insert(key.clone(), value.clone());
            }
        }
        fields
    }

    fn mount(&mut self, more: Value) -> Value {
        let fields = self.fields(more);
        command(&mut self.doc, fields).unwrap_or_else(|e| panic!("build_mount_shaft: {e}"))
    }

    fn preview(&self, more: Value) -> Value {
        let mut fields = self.fields(more);
        fields.as_object_mut().unwrap().remove("cmd");
        fields["query"] = json!("build_mount_shaft_preview");
        query(&self.doc, fields)
    }

    /// The rod's placement in the design.
    fn rod_at(&self) -> Transform {
        placed(&self.doc, self.rod_occurrence)
    }

    /// The rod's tip (its round face's end at z = 50) and the way it
    /// points, in the design.
    fn tip(&self) -> ([f64; 3], [f64; 3]) {
        let at = self.rod_at();
        let tip = at.apply_point([0.0, 0.0, 50.0]);
        let base = at.apply_point([0.0, 0.0, 0.0]);
        let way = [0, 1, 2].map(|i| (tip[i] - base[i]) / 50.0);
        (tip, way)
    }
}

fn near(a: [f64; 3], b: [f64; 3]) -> bool {
    (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6)
}

fn warnings(value: &Value) -> Vec<String> {
    value["warnings"]
        .as_array()
        .map(|a| {
            a.iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn joint_of(doc: &Document<MockKernel>, uid: &Value) -> mitcad_model::features::JointDef {
    let uid: FeatureUid = uid.as_str().unwrap().parse().unwrap();
    match &doc.feature(uid).expect("the joint").def {
        FeatureDef::Joint(j) => j.clone(),
        other => panic!("not a joint: {}", other.type_name()),
    }
}

#[test]
fn a_shaft_goes_into_a_blind_hole_from_its_open_side_flush() {
    // A blind hole Ø8.05 from z = 5 to 20: open at the block's top (world
    // x = 20), into the block along the world's -x.
    let mut s = setup(5.0, 15.0, 8.05);
    let features_before = s.doc.state().features.len();
    let mounted = s.mount(json!({}));
    all_ok(&s.doc);
    assert!(warnings(&mounted).is_empty(), "{mounted}");
    // One joint and nothing else; the block is not changed.
    assert_eq!(s.doc.state().features.len(), features_before + 1);
    let joint = joint_of(&s.doc, &mounted["joint"]);
    assert_eq!(joint.kind, mitcad_model::joints::JointKind::Revolute);
    let (tip, way) = s.tip();
    assert!(near(tip, [20.0, 200.0, 0.0]), "{tip:?}");
    assert!(near(way, [-1.0, 0.0, 0.0]), "{way:?}");
    // Listed as a mount of its own kind, nothing added.
    let mounts = query(&s.doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 1, "{mounts}");
    let entry = &mounts["mounts"][0];
    assert_eq!(entry["component"], json!(s.rod.to_string()), "{entry}");
    assert_eq!(entry["joint"], mounted["joint"], "{entry}");
    assert_eq!(entry["mount"]["kind"], "shaft", "{entry}");
    assert_eq!(entry["features"], json!([]), "{entry}");
    assert_eq!(entry["adds"], json!([]), "{entry}");
    // The block is no Build part and stays none.
    assert!(
        s.doc
            .assembly()
            .component(s.block)
            .is_some_and(|c| c.build.is_none())
    );
}

#[test]
fn depth_moves_the_tip_and_the_command_again_edits_the_mount() {
    let mut s = setup(5.0, 15.0, 8.05);
    let mounted = s.mount(json!({"depth": 12}));
    all_ok(&s.doc);
    let (tip, _) = s.tip();
    assert!(near(tip, [8.0, 200.0, 0.0]), "{tip:?}");
    // The same command on the mounted rod: its edit, hole and shaft kept.
    let edited = command(
        &mut s.doc,
        json!({"cmd": "build_mount_shaft", "component": s.rod.to_string(), "depth": "-3 mm"}),
    )
    .unwrap();
    all_ok(&s.doc);
    assert_eq!(edited["joint"], mounted["joint"], "{edited}");
    assert_eq!(s.doc.undo_label(), Some("Edit Rod"));
    let (tip, way) = s.tip();
    assert!(near(tip, [23.0, 200.0, 0.0]), "{tip:?}");
    assert!(near(way, [-1.0, 0.0, 0.0]), "{way:?}");
    // build_mount_edit edits it too (its hole and flip).
    command(
        &mut s.doc,
        json!({"cmd": "build_mount_edit", "component": s.rod.to_string(), "flip": true}),
    )
    .unwrap();
    all_ok(&s.doc);
    // Flipped: the rod's other end (z = 0) at the mouth, 3 mm out.
    let at = s.rod_at();
    assert!(
        near(at.apply_point([0.0, 0.0, 0.0]), [23.0, 200.0, 0.0]),
        "{:?}",
        at.apply_point([0.0, 0.0, 0.0])
    );
    // A profile mount's field is refused in words.
    let refused = command(
        &mut s.doc,
        json!({"cmd": "build_mount_edit", "component": s.rod.to_string(), "across": 5}),
    )
    .unwrap_err();
    assert!(refused.contains("a shaft mount is changed by"), "{refused}");
    // One undo takes the flip back, the next the depth.
    command(&mut s.doc, json!({"cmd": "undo"})).unwrap();
    command(&mut s.doc, json!({"cmd": "undo"})).unwrap();
    let (tip, _) = s.tip();
    assert!(near(tip, [8.0, 200.0, 0.0]), "{tip:?}");
}

#[test]
fn a_hole_open_at_both_ends_opens_at_the_end_nearer_the_click() {
    // Through the block: z = 0 to 20 (world x = 0 to 20).
    let mut s = setup(0.0, 20.0, 8.05);
    // The click near the block's bottom (world x = 0).
    s.mount(
        json!({"hole": {"occurrence": s.block_occurrence.to_string(),
                            "geometry": s.wall, "point": [-2.0, 203.0, 1.0]}}),
    );
    all_ok(&s.doc);
    let (tip, way) = s.tip();
    assert!(near(tip, [0.0, 200.0, 0.0]), "{tip:?}");
    assert!(near(way, [1.0, 0.0, 0.0]), "{way:?}");
    // Near the top: from there.
    let mut s = setup(0.0, 20.0, 8.05);
    s.mount(
        json!({"hole": {"occurrence": s.block_occurrence.to_string(),
                            "geometry": s.wall, "point": [22.0, 203.0, 1.0]}}),
    );
    let (tip, way) = s.tip();
    assert!(near(tip, [20.0, 200.0, 0.0]), "{tip:?}");
    assert!(near(way, [-1.0, 0.0, 0.0]), "{way:?}");
}

#[test]
fn the_diameters_are_checked_in_words() {
    // Ø7.8: the Ø8 shaft does not fit.
    let mut s = setup(5.0, 15.0, 7.8);
    let preview = s.preview(json!({}));
    let told = warnings(&preview);
    assert_eq!(told.len(), 1, "{preview}");
    assert!(told[0].contains("larger than the hole"), "{preview}");
    assert!(
        told[0].contains("Ø8 mm") && told[0].contains("Ø7.8 mm"),
        "{preview}"
    );
    // A warning, not a refusal: it is mounted, and says so.
    let mounted = s.mount(json!({}));
    assert_eq!(warnings(&mounted), told, "{mounted}");
    // Ø10: 2 mm loose, more than the 0.5 mm clearance.
    let s = setup(5.0, 15.0, 10.0);
    let preview = s.preview(json!({}));
    let told = warnings(&preview);
    assert_eq!(told.len(), 1, "{preview}");
    assert!(told[0].contains("2 mm smaller than the hole"), "{preview}");
    assert!(told[0].contains("clearance of 0.5 mm"), "{preview}");
    // Within a clearance of 3 mm: nothing to tell.
    let preview = s.preview(json!({"clearance": 3}));
    assert!(warnings(&preview).is_empty(), "{preview}");
    assert_eq!(preview["shaft_diameter"], json!(8.0), "{preview}");
    assert_eq!(preview["hole_diameter"], json!(10.0), "{preview}");
    assert_eq!(preview["blind"], json!(true), "{preview}");
    // Deeper than the blind hole (15 mm deep).
    let s = setup(5.0, 15.0, 8.05);
    let preview = s.preview(json!({"depth": 20}));
    let told = warnings(&preview);
    assert_eq!(told.len(), 1, "{preview}");
    assert!(told[0].contains("5 mm deeper than the hole"), "{preview}");
}

#[test]
fn a_rigid_shaft_keeps_its_angle_and_a_hole_of_its_own_is_refused() {
    let mut s = setup(5.0, 15.0, 8.05);
    let mounted = s.mount(json!({"joint": "rigid", "angle": "30 deg"}));
    all_ok(&s.doc);
    let joint = joint_of(&s.doc, &mounted["joint"]);
    assert_eq!(joint.kind, mitcad_model::joints::JointKind::Rigid);
    let angle = joint
        .angle
        .and_then(|id| s.doc.parameters().value(id))
        .expect("the joint's angle");
    assert!((angle.abs() - 30f64.to_radians()).abs() < EPS, "{angle}");
    let mounts = query(&s.doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["mounts"][0]["mount"]["joint"], "rigid", "{mounts}");
    // The rod's own face as the hole.
    let s = setup(5.0, 15.0, 8.05);
    let mut fields = s.fields(json!({}));
    fields["hole"] = json!({"occurrence": s.rod_occurrence.to_string(), "geometry": s.shaft});
    let mut doc = s.doc;
    let refused = command(&mut doc, fields).unwrap_err();
    assert!(
        refused.contains("click a hole of another component"),
        "{refused}"
    );
}

#[test]
fn a_shaft_mount_is_removed_and_dissolved_as_any_mount() {
    let mut s = setup(5.0, 15.0, 8.05);
    let features_before = s.doc.state().features.len();
    let mounted = s.mount(json!({"depth": 4}));
    let (tip, _) = s.tip();
    // Removed: the joint goes, the rod stays where it is, unmounted.
    let removed = command(
        &mut s.doc,
        json!({"cmd": "build_mount_remove", "component": s.rod.to_string()}),
    )
    .unwrap();
    assert_eq!(
        removed["removed"]["features"],
        json!([mounted["joint"]]),
        "{removed}"
    );
    assert_eq!(s.doc.state().features.len(), features_before);
    let mounts = query(&s.doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 0, "{mounts}");
    assert!(near(s.tip().0, tip), "{:?}", s.tip().0);
    command(&mut s.doc, json!({"cmd": "undo"})).unwrap();
    // Dissolved: the record goes, the joint stays.
    let dissolved = command(
        &mut s.doc,
        json!({"cmd": "build_mount_dissolve", "component": s.rod.to_string()}),
    )
    .unwrap();
    assert_eq!(
        dissolved["features"],
        json!([mounted["joint"]]),
        "{dissolved}"
    );
    let mounts = query(&s.doc, json!({"query": "build_mounts"}));
    assert_eq!(mounts["count"], 0, "{mounts}");
    assert_eq!(s.doc.state().features.len(), features_before + 1);
    all_ok(&s.doc);
    // No longer a shaft mount to edit.
    let refused = command(
        &mut s.doc,
        json!({"cmd": "build_mount_edit", "component": s.rod.to_string(), "flip": true}),
    )
    .unwrap_err();
    assert!(refused.contains("no mounted component"), "{refused}");
}

/// A rod out of a flexible cylinder goes in by its shaft frame where its
/// joint has it (mitcad#7891): the ghost, the bodies as shown moved by
/// `moved`, has the tip in the hole's mouth.
#[test]
fn a_rod_driven_out_of_its_cylinder_goes_in_where_it_stands() {
    let mut s = setup(5.0, 15.0, 8.05);
    let root = s.doc.active_component();
    let cylinder = new_component(
        &mut s.doc,
        "Cylinder",
        json!([[1, 0, 0, 300], [0, 1, 0, 0], [0, 0, 1, 0]]),
    );
    s.doc.activate_component(cylinder).unwrap();
    let ram = new_component(
        &mut s.doc,
        "Ram",
        json!([[1, 0, 0, 0], [0, 1, 0, 0], [0, 0, 1, 0]]),
    );
    add_in(
        &mut s.doc,
        ram,
        json!({"type": "box", "plane": "xy", "corner": [-4, -4],
               "length": 8, "width": 8, "height": 50, "operation": "new_body"}),
    );
    add_in(
        &mut s.doc,
        ram,
        json!({"type": "joint_origin",
               "geometry": {"origin": [0, 0, 50], "normal": [0, 0, 1], "x_axis": [1, 0, 0]},
               "mount": {"name": "tip", "kind": "shaft", "diameter": 8}}),
    );
    let stroke = command(
        &mut s.doc,
        json!({"cmd": "add_joint", "kind": "slider",
               "a": {"occurrence": "Ram:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    )
    .unwrap();
    s.doc.activate_component(root).unwrap();
    let occurrence = occurrence_of(&s.doc, cylinder);
    let inner = occurrence_of(&s.doc, ram);
    s.doc.set_occurrence_flexible(occurrence, true).unwrap();
    command(
        &mut s.doc,
        json!({"cmd": "drive_joint", "joint": stroke["uid"],
               "occurrence": occurrence.to_string(), "values": {"tz": 40}}),
    )
    .unwrap();
    let out = s.doc.path_transform_in(&[occurrence], &[inner]);
    assert!(near(out.translation, [0.0, 0.0, 40.0]), "{out:?}");

    let preview = query(
        &s.doc,
        json!({"query": "build_mount_shaft_preview", "component": cylinder.to_string(),
               "hole": {"occurrence": s.block_occurrence.to_string(), "geometry": s.wall}}),
    );
    let moved: [[f64; 4]; 3] = serde_json::from_value(preview["moved"].clone())
        .unwrap_or_else(|e| panic!("{preview}: {e}"));
    let shown = s
        .doc
        .path_transform(&[occurrence, inner])
        .apply_point([0.0, 0.0, 50.0]);
    let tip = moved.map(|r| r[0] * shown[0] + r[1] * shown[1] + r[2] * shown[2] + r[3]);
    assert!(near(tip, [20.0, 200.0, 0.0]), "{tip:?}: {preview}");
}
