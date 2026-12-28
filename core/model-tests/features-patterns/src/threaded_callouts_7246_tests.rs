// SPDX-License-Identifier: MIT
//! Hole callouts on tapped holes whose modelled thread took all or a part of
//! the drilled wall (mitcad#7246), with the mock kernel: they are written by
//! the wall as the hole measured it before the thread. A hole to the next
//! face is as deep as it was drilled, not as the piece of wall left; a copy
//! of a body scaled across only finds the hole's axis with no wall left.

use serde_json::{Value, json};

use mitcad_model::kernel::{Axis, Cylinder};
use mitcad_model::test_support::block;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

/// The block's top face (z = 20).
const TOP: &str = "F2:end(r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]})";
const WALL: &str = "F3:hole0.wall";

#[track_caller]
fn add(doc: &mut Document<MockKernel>, def: &Value) {
    let command = json!({"cmd": "add_feature", "def": def});
    doc.command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let uid = doc.features().last().expect("the feature").uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{def}");
}

/// The hole's wall between two heights, 10 mm across: wider than the
/// thread's crests, so a modelled thread takes it along its part.
fn wall_between(doc: &Document<MockKernel>, low: f64, high: f64) {
    doc.kernel().face_cylinders.borrow_mut().insert(
        WALL.into(),
        Cylinder {
            axis: Axis {
                origin: [8.0, 20.0, low],
                direction: [0.0, 0.0, 1.0],
            },
            radius: 5.0,
            length: high - low,
            internal: true,
        },
    );
}

/// The 60 × 40 × 20 block with an M10 hole (F3) into its top at (8, 20),
/// its thread with `extra`'s fields.
fn tapped(extent: &str, extra: &Value) -> Document<MockKernel> {
    let mut doc = block().doc;
    doc.kernel().measures_selections.set(true);
    wall_between(&doc, 0.0, 20.0);
    let mut thread = json!({"designation": "M10", "class": "6H"});
    for (key, value) in extra.as_object().unwrap() {
        thread[key] = value.clone();
    }
    add(
        &mut doc,
        &json!({"type": "hole",
            "placement": {"type": "face", "body": "F2.b0", "face": TOP, "points": [[8, 20, 20]]},
            "diameter": 10, "extent": {"type": extent}, "thread": thread}),
    );
    doc
}

/// The lines of a hole callout on `face` of `body`, picked at `at`: the mock
/// kernel has no point of a thread's face for the arrow.
#[track_caller]
fn lines(doc: &mut Document<MockKernel>, body: &str, face: &str, at: [f64; 3]) -> Value {
    let command = json!({"cmd": "add_annotation", "kind": "hole_callout",
                         "a": {"body": body, "face": face}, "at": at});
    let added = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    let added: Value = serde_json::from_str(&added).unwrap();
    let all = doc
        .query(&json!({"query": "annotations"}).to_string())
        .unwrap();
    let all: Value = serde_json::from_str(&all).unwrap();
    all.as_array()
        .unwrap()
        .iter()
        .find(|a| a["name"] == added["name"])
        .unwrap_or_else(|| panic!("no annotation {added}"))["label"]["lines"]
        .clone()
}

/// A modelled thread 5 long leaves the lower 15 mm of the wall: the callout
/// is the one of the same hole with a cosmetic thread, which leaves it all.
#[test]
fn a_hole_to_the_next_face_is_as_deep_as_it_was_drilled() {
    let mut cosmetic = tapped("to_next", &json!({"length": 5}));
    let at = [13.0, 20.0, 10.0];
    let drilled = lines(&mut cosmetic, "F2.b0", WALL, at);
    assert!(drilled.to_string().contains("↧ 20"), "{drilled}");

    let mut modelled = tapped("to_next", &json!({"length": 5, "modeled": true}));
    wall_between(&modelled, 0.0, 15.0);
    assert_eq!(lines(&mut modelled, "F2.b0", WALL, at), drilled);
}

/// 64 % across the pattern only: M6 for the M10, which needs the axis of a
/// hole whose thread left nothing of its wall.
#[test]
fn a_copy_scaled_across_finds_the_axis_of_a_whole_threaded_wall() {
    let mut doc = tapped("through_all", &json!({"modeled": true}));
    doc.kernel().measures.set(true);
    add(
        &mut doc,
        &json!({"type": "rectangular_pattern",
            "objects": {"type": "bodies", "bodies": ["F2.b0"]},
            "direction1": {"axis": "x", "quantity": 2, "distance": 100, "size_step": 64},
            "direction2": {"axis": "y", "quantity": 2, "distance": 100},
            "distance_type": "spacing", "size_step_mode": "in_plane"}),
    );
    let thread = format!("F4:inst1(F3:thread({WALL}))");
    // (On the copy's wall: its axis is at x = 30 - 0.64 * 22 + 100.)
    let at = [119.12, 20.0, 10.0];
    assert_eq!(
        lines(&mut doc, "F4.b0", &thread, at),
        json!(["M6x1 - 6H THRU"])
    );
}
