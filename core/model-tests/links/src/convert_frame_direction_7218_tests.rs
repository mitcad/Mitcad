// SPDX-License-Identifier: MIT
//! Convert to Features of a part whose mount frame a joint on a fixed point
//! is aimed along (mitcad#7218), with the mock kernel. A fitting inserted
//! with options, placed away from the origin and turned, and a component held
//! on the fitting's point (1, 2, 3), its z against the fitting's own frame
//! `end_b`. Converted, the joint is aimed along the joint origin that stands
//! for the frame: the component is where it was, turned as it was, and
//! follows the fitting when that is moved and turned, in the design opened
//! from its file too. Undo gives the old state back. Both kinds of source,
//! as in `convert_frame_links_6940_tests`.
//!
//! A joint made on the converted part takes the direction as well: the
//! joint origin is the design's own, not a linked design's
//! (`origin_direction_3480_tests`).

use serde_json::{Value, json};

use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use mitcad_model_commands::prelude::ConvertDerivedCommands;

use super::convert_frame_links_6940_tests::{FILE, add, fitting, run, turned, written};
use super::purchased_inserted_tests::base;

fn assert_near(got: Vec3, want: Vec3, what: &str) {
    assert!(
        (0..3).all(|k| (got[k] - want[k]).abs() < 1e-6),
        "{what}: {got:?}, not {want:?}"
    );
}

/// A component with a box, at the origin.
fn component(doc: &mut Document<MockKernel>, name: &str) -> OccurrenceUid {
    let (_, occurrence) = doc
        .create_component(Some(name), Transform::IDENTITY, true)
        .unwrap();
    add(
        doc,
        json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10, "width": 10,
               "height": 10, "operation": "new_body"}),
    );
    doc.activate_component(ComponentUid::ROOT).unwrap();
    occurrence
}

/// `held` on the fitting's point (1, 2, 3), its z against `frame`.
fn aimed(
    doc: &mut Document<MockKernel>,
    held: OccurrenceUid,
    fitting: OccurrenceUid,
    frame: &Value,
) -> FeatureUid {
    let made = run(
        doc,
        json!({"cmd": "add_joint", "kind": "rigid",
               "a": {"occurrence": held.to_string(), "geometry": {"point": [0, 0, 0]}},
               "b": {"occurrence": fitting.to_string(), "geometry": {"point": [1, 2, 3]},
                     "direction": {"geometry": frame, "reverse": true}}}),
    );
    made["uid"].as_str().unwrap().parse().unwrap()
}

/// The joint is well and `held` is at `at`, its z along `z`.
fn held_at(
    doc: &Document<MockKernel>,
    joint: FeatureUid,
    held: OccurrenceUid,
    [at, z]: [Vec3; 2],
    what: &str,
) {
    assert_eq!(doc.status(joint), Some(&FeatureStatus::Ok), "{what}");
    let placed = doc.placement(held).unwrap();
    assert_near(placed.apply_point([0.0; 3]), at, what);
    assert_near(placed.apply_vector([0.0, 0.0, 1.0]), z, what);
}

/// With the fitting [`turned`]: its z is the design's x.
const TURNED: [Vec3; 2] = [[103.0, 22.0, -1.0], [-1.0, 0.0, 0.0]];
/// With the fitting upright at (50, 60, 70).
const UPRIGHT: [Vec3; 2] = [[51.0, 62.0, 73.0], [0.0, 0.0, -1.0]];

fn a_direction_stays_and_follows(extruded: bool) {
    let what = if extruded { "extruded" } else { "box" };
    let dir = mitcad_model::testing::unique_temp_dir(&format!("7218-convert-{what}"));
    std::fs::write(dir.join(FILE), fitting(extruded).to_json()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let reply = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": FILE, "link": true,
               "base": base(&dir), "parameters": {"Height": "41 mm"}}),
    );
    let converted: ComponentUid = reply["component"].as_str().unwrap().parse().unwrap();
    let at: OccurrenceUid = doc.assembly().occurrences_of(converted).next().unwrap().uid;
    let part = doc.derived_part_of(converted).expect("a derived part");
    doc.set_occurrence_transform(at, turned(), false).unwrap();
    doc.set_occurrence_grounded(at, true).unwrap();
    let held = component(&mut doc, "Held");
    let frame = json!({"mount": format!("{part}:mount(end_b)")});
    let joint = aimed(&mut doc, held, at, &frame);
    held_at(&doc, joint, held, TURNED, &format!("{what}, before"));
    let before = doc.to_json();
    let placed = doc.placement(held);
    let mut want = written(&doc, joint);
    assert_eq!(want["b"]["direction"]["geometry"], frame, "{want}");

    let answer = run(
        &mut doc,
        json!({"cmd": "convert_derived_part", "component": converted.to_string()}),
    );
    assert_eq!(answer["history"], extruded, "{answer}");
    assert!(doc.feature(part).is_none(), "{answer}");
    held_at(&doc, joint, held, TURNED, &format!("{what}, converted"));
    // Turned about its z as it was, too.
    let x = |at: Option<Transform>| at.unwrap().apply_vector([1.0, 0.0, 0.0]);
    assert_near(x(doc.placement(held)), x(placed), what);

    // Only what it is aimed along has another name: the new joint origin.
    let def = written(&doc, joint);
    let origin = def["b"]["direction"]["geometry"].clone();
    let made = answer["features"].as_array().unwrap();
    assert!(made.iter().any(|f| f["uid"] == origin), "{answer}");
    want["b"]["direction"]["geometry"] = origin.clone();
    assert_eq!(def, want, "{what}");

    // Moved and turned, in the design as it is and in the one opened from
    // its file.
    let mut opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    opened.recompute();
    held_at(&opened, joint, held, TURNED, &format!("{what}, opened"));
    for doc in [&mut doc, &mut opened] {
        doc.set_occurrence_grounded(at, false).unwrap();
        doc.set_occurrence_transform(at, Transform::translation([50.0, 60.0, 70.0]), false)
            .unwrap();
        doc.set_occurrence_grounded(at, true).unwrap();
        held_at(doc, joint, held, UPRIGHT, &format!("{what}, moved"));
    }

    // A new joint is aimed along it too.
    let other = component(&mut opened, "Other");
    let second = aimed(&mut opened, other, at, &origin);
    held_at(&opened, second, other, UPRIGHT, &format!("{what}, new"));

    // Back to before the move and the conversion.
    while doc.undo().expect("a step to undo") != "Convert to Features" {}
    assert_eq!(doc.to_json(), before);
    held_at(&doc, joint, held, TURNED, &format!("{what}, undone"));
    assert_eq!(written(&doc, joint)["b"]["direction"]["geometry"], frame);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn a_joint_aimed_along_the_frame_of_an_extruded_part_stays_and_follows_when_it_is_converted() {
    a_direction_stays_and_follows(true);
}

#[test]
fn a_joint_aimed_along_the_frame_of_a_plain_part_stays_and_follows_when_it_is_converted() {
    a_direction_stays_and_follows(false);
}
