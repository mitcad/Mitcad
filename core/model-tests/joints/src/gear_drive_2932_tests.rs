// SPDX-License-Identifier: MIT
//! Gear Drive's driven values kept by an edit in place and the worm's
//! turn direction (mitcad#2932), with the mock kernel: an edit keeping the driven
//! value of each joint it keeps (an expression too), the output where it
//! was and the input scaled by the new ratio when the driven joint is held
//! or gone; a right- and a left-handed worm turning the wheel the way its
//! thread pushes the wheel's teeth.

use std::f64::consts::{PI, TAU};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::gear::MOUNT;
use mitcad_model::ids::{FeatureUid, OccurrenceUid};
use mitcad_model::joints::Motion;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_vec3::{add_scaled, cross, dot, norm, scale, sub};

use crate::gear_drive_2827_tests::{command, joint, member, near, query, uids};

/// The names of what the drive made in a list of its result.
fn names(added: &Value, list: &str) -> Vec<String> {
    uids(added, list)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

fn occurrence(added: &Value, name: &str) -> OccurrenceUid {
    member(added, name)["occurrence"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

fn feature(added: &Value, name: &str) -> FeatureUid {
    member(added, name)["feature"]
        .as_str()
        .unwrap()
        .parse()
        .unwrap()
}

fn drive(doc: &mut Document<MockKernel>, joint: FeatureUid, values: Value) {
    command(
        doc,
        json!({"cmd": "drive_joint", "joint": joint.to_string(), "values": values}),
    );
}

/// The motions a joint is driven to (its definition's position).
fn driven_motions(doc: &Document<MockKernel>, joint: FeatureUid) -> Vec<Motion> {
    match doc.feature(joint).map(|entry| &entry.def) {
        Some(FeatureDef::Joint(j)) => j.position.keys().copied().collect(),
        _ => panic!("{joint} is no joint"),
    }
}

/// A gear's frame where it is built (its mount), in the drive's
/// coordinates: origin, x axis, axis.
fn gear_frame(doc: &Document<MockKernel>, gear: FeatureUid) -> ([f64; 3], [f64; 3], [f64; 3]) {
    let t = doc
        .last_result()
        .result(gear)
        .and_then(|r| r.output.as_ref())
        .and_then(|o| o.extras.mounts.as_ref())
        .and_then(|m| m.get(MOUNT).copied())
        .unwrap_or_else(|| panic!("{gear} has no mount"));
    let column = |c: usize| -> [f64; 3] { std::array::from_fn(|r| t.linear[r][c]) };
    (t.translation, column(0), column(2))
}

/// A member's placement in the drive's component.
fn placed(doc: &Document<MockKernel>, occurrence: OccurrenceUid) -> Transform {
    doc.placement(occurrence)
        .unwrap_or_else(|| panic!("{occurrence} is not placed"))
}

#[test]
fn an_edit_keeps_the_driven_values_of_the_joints_it_keeps() {
    let mut doc = Document::new(MockKernel::default());
    let planetary = |sun: u32, fixed: &str| {
        json!({"type": "planetary", "module": 1, "face_width": 8, "sun_teeth": sun,
               "planet_teeth": 30, "planets": 3, "fixed": fixed})
    };
    let added = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": planetary(18, "ring"), "name": "Hub Drive"}),
    );
    let sun = joint(&added, "Sun Joint");
    let carrier = joint(&added, "Carrier Joint");
    let ring = joint(&added, "Ring Joint");
    // The sun driven 1.6 radians: the carrier at 1.6 / (1 + 78/18).
    drive(&mut doc, sun, json!({"rz": 1.6}));
    assert!(near(doc.joint_value(carrier, Motion::Rz), 0.3));

    // 24 sun teeth: the sun stays at 1.6, the carrier follows by the new
    // ratio 4.5.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Hub Drive", "drive": planetary(24, "ring")}),
    );
    assert_eq!(doc.undo_label(), Some("Edit Gear Drive"));
    assert_eq!(joint(&edited, "Sun Joint"), sun);
    assert_eq!(driven_motions(&doc, sun), [Motion::Rz]);
    assert!(near(doc.joint_value(sun, Motion::Rz), 1.6));
    assert!(near(doc.joint_value(carrier, Motion::Rz), 1.6 / 4.5));

    // Driven by a parameter: the edit keeps the expression.
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "sun_angle", "expression": "90 deg"}),
    );
    drive(&mut doc, sun, json!({"rz": "sun_angle"}));
    command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Hub Drive", "drive": planetary(18, "ring")}),
    );
    assert!(near(doc.joint_value(sun, Motion::Rz), PI / 2.0));
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "sun_angle", "expression": "45 deg"}),
    );
    assert!(near(doc.joint_value(sun, Motion::Rz), PI / 4.0));
    let carrier_at = doc.joint_value(carrier, Motion::Rz);
    assert!(near(carrier_at, PI / 4.0 / (1.0 + 78.0 / 18.0)));

    // The sun held still now: its value no longer fits. The carrier (the
    // output) stays where it was, the ring (the new input) is driven where
    // that puts it: scaled by the new ratio 1 + 18/78.
    command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Hub Drive", "drive": planetary(18, "sun")}),
    );
    assert!(driven_motions(&doc, sun).is_empty());
    assert_eq!(driven_motions(&doc, ring), [Motion::Rz]);
    assert!(near(doc.joint_value(carrier, Motion::Rz), carrier_at));
    assert!(near(
        doc.joint_value(ring, Motion::Rz),
        carrier_at * (1.0 + 18.0 / 78.0)
    ));

    // A train of three gears driven from its last shaft, made a train of
    // two: the driven shaft is gone, the new last shaft (the output) stays
    // where the old one was, the first is driven twice as far back.
    let train = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "name": "Train",
               "drive": {"type": "gear_train", "module": 2, "face_width": 10,
                         "teeth": [20, 40, 30]},
               "transform": {"translation": [300, 0, 0]}}),
    );
    drive(&mut doc, joint(&train, "Shaft 3 Joint"), json!({"rz": 0.6}));
    let shorter = command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Train",
               "drive": {"type": "gear_train", "module": 2, "face_width": 10,
                         "teeth": [20, 40]}}),
    );
    assert_eq!(
        names(&shorter, "joints"),
        ["Shaft 1 Joint", "Shaft 2 Joint"]
    );
    let (first, second) = (
        joint(&shorter, "Shaft 1 Joint"),
        joint(&shorter, "Shaft 2 Joint"),
    );
    assert_eq!(first, joint(&train, "Shaft 1 Joint"));
    assert_eq!(driven_motions(&doc, first), [Motion::Rz]);
    assert!(driven_motions(&doc, second).is_empty());
    assert!(near(doc.joint_value(second, Motion::Rz), 0.6));
    assert!(near(doc.joint_value(first, Motion::Rz), -1.2));

    // A rack driven along its length keeps its place when its pinion gets
    // more teeth; the pinion turns by the new pitch radius.
    let rack = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "name": "Slide",
               "drive": {"type": "rack_pinion", "module": 2, "face_width": 10,
                         "pinion_teeth": 20, "rack_teeth": 30},
               "transform": {"translation": [0, 300, 0]}}),
    );
    let slide = joint(&rack, "Rack Joint");
    drive(&mut doc, slide, json!({"tx": 30.0}));
    command(
        &mut doc,
        json!({"cmd": "edit_gear_drive", "component": "Slide",
               "drive": {"type": "rack_pinion", "module": 2, "face_width": 10,
                         "pinion_teeth": 25, "rack_teeth": 30}}),
    );
    assert!(near(doc.joint_value(slide, Motion::Tx), 30.0));
    let pinion = doc.joint_value(joint(&rack, "Pinion Joint"), Motion::Rz);
    assert!(near(pinion, 30.0 / 25.0), "{pinion}");

    // Undone (the rack's edit, its drive and the rack, the train's edit):
    // the train of three, driven from its last shaft again.
    for _ in 0..4 {
        doc.undo();
    }
    let last = joint(&train, "Shaft 3 Joint");
    assert!(near(doc.joint_value(last, Motion::Rz), 0.6));
    assert_eq!(driven_motions(&doc, last), [Motion::Rz]);
}

/// A worm drive's worm turned forward by `angle`: how far the wheel's
/// pitch point at the mesh moves along the worm's axis, and how far the
/// worm's thread pushes the wheel's teeth there: its helix (the twist the
/// worm's sweep gives the kernel per length, right-handed about the worm's
/// axis) carries the thread back along the axis by its turn over that
/// twist, at any fixed place round the worm.
fn worm_push(drive_def: Value, at: [f64; 3], angle: f64) -> (f64, f64) {
    let mut doc = Document::new(MockKernel::default());
    let added = command(
        &mut doc,
        json!({"cmd": "add_gear_drive", "drive": drive_def,
               "transform": {"translation": at}}),
    );
    let worm = feature(&added, "Worm");
    let wheel = feature(&added, "Wheel");
    // The worm's thread: the twist per length of its sweep.
    let sweep = doc
        .kernel()
        .specs
        .borrow()
        .iter()
        .rev()
        .find(|line| line.starts_with(&format!("gear_sweep {worm} at ")))
        .cloned()
        .expect("the worm's sweep");
    let number = |key: &str| -> f64 {
        sweep
            .split(&format!(" {key} "))
            .nth(1)
            .and_then(|rest| rest.split(' ').next())
            .and_then(|text| text.parse().ok())
            .unwrap_or_else(|| panic!("no {key} in {sweep}"))
    };
    let twist_per_mm = number("twist") / number("length");
    // Its lead from its values: the twist is a full turn per lead, of the
    // worm's hand.
    let values = query(&doc, json!({"query": "gear_values", "uid": worm}));
    let lead = values["lead"].as_f64().unwrap();
    assert!(near(twist_per_mm.abs(), TAU / lead), "{sweep} {values}");

    let (worm_origin, worm_x, worm_axis) = gear_frame(&doc, worm);
    let (wheel_origin, _, wheel_axis) = gear_frame(&doc, wheel);
    // The wheel's pitch point nearest the worm's axis: towards the foot
    // of the square from the wheel's centre to that axis.
    let r2 = query(&doc, json!({"query": "gear_values", "uid": wheel}))["pitch_diameter"]
        .as_f64()
        .unwrap()
        / 2.0;
    let foot = add_scaled(
        worm_origin,
        worm_axis,
        dot(sub(wheel_origin, worm_origin), worm_axis),
    );
    let d = sub(foot, wheel_origin);
    let up = dot(d, wheel_axis);
    let across = sub(d, scale(wheel_axis, up));
    let toward = scale(across, 1.0 / norm(across));
    let pitch = add_scaled(add_scaled(wheel_origin, wheel_axis, up), toward, r2);

    drive(&mut doc, joint(&added, "Worm Joint"), json!({"rz": angle}));
    // The worm turned forward about its own axis.
    let turned = placed(&doc, occurrence(&added, "Worm")).apply_vector(worm_x);
    assert!(
        near(dot(turned, cross(worm_axis, worm_x)), angle.sin()),
        "{turned:?}"
    );
    let moved = sub(
        placed(&doc, occurrence(&added, "Wheel")).apply_point(pitch),
        pitch,
    );
    (dot(moved, worm_axis), -angle / twist_per_mm)
}

#[test]
fn a_worm_turns_its_wheel_the_way_its_thread_pushes_the_teeth() {
    // Right-handed, one start: a twentieth of a radian carries the thread
    // 0.05 lead / 2 pi back along the worm's axis; the wheel's teeth go
    // with it, not against it.
    let (moved, pushed) = worm_push(
        json!({"type": "worm_drive", "module": 2, "face_width": 10, "wheel_teeth": 30}),
        [0.0, 0.0, 0.0],
        0.05,
    );
    assert!(pushed < -0.04, "{pushed}");
    assert!((moved - pushed).abs() < 1.0e-5, "{moved} {pushed}");
    // Left-handed, two starts, elsewhere: the thread goes forward, twice as
    // far, and the wheel's teeth with it.
    let (moved, pushed) = worm_push(
        json!({"type": "worm_drive", "module": 2, "face_width": 10, "starts": 2,
               "wheel_teeth": 30, "left_handed": true}),
        [200.0, 0.0, 0.0],
        0.05,
    );
    assert!(pushed > 0.09, "{pushed}");
    assert!((moved - pushed).abs() < 1.0e-5, "{moved} {pushed}");
}
