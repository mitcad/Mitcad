// SPDX-License-Identifier: MIT
//! Occurrences placed together (mitcad#4857): `set_occurrence_transforms`
//! places each as `set_occurrence_transform` without a capture would, in
//! the order given, in one undo step with one recompute; those it cannot
//! place come back with why (a grounded one, one a rigid group holds with a
//! grounded one), the others are placed; a rigid group's other members
//! move with a member, and a later move of one of them in the same list
//! wins, as one at a time.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(result) => serde_json::from_str(&result).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

/// A component without bodies, its occurrence at `at` in the root.
fn link(doc: &mut Document<MockKernel>, name: &str, at: Vec3) -> OccurrenceUid {
    let (_, o) = doc
        .create_component(Some(name), Transform::translation(at), false)
        .unwrap();
    o
}

fn at(doc: &Document<MockKernel>, o: OccurrenceUid) -> Vec3 {
    doc.placement(o).unwrap().translation
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-9),
        "{what}: {a:?} != {b:?}"
    );
}

/// Base:1 grounded at the origin, Arm:1 at the origin and Tool:1 at
/// (0, 50, 10) held with Arm:1 by a rigid group, Free:1 at (5, 0, 0).
struct Rig {
    doc: Document<MockKernel>,
    base: OccurrenceUid,
    arm: OccurrenceUid,
    tool: OccurrenceUid,
    free: OccurrenceUid,
}

fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let base = link(&mut doc, "Base", [0.0; 3]);
    doc.set_occurrence_grounded(base, true).unwrap();
    let arm = link(&mut doc, "Arm", [0.0; 3]);
    let tool = link(&mut doc, "Tool", [0.0, 50.0, 10.0]);
    let free = link(&mut doc, "Free", [5.0, 0.0, 0.0]);
    let group = run(
        &mut doc,
        json!({"cmd": "add_rigid_group", "occurrences": ["Arm:1", "Tool:1"]}),
    );
    assert_eq!(group["error"], Value::Null, "{group}");
    Rig {
        doc,
        base,
        arm,
        tool,
        free,
    }
}

#[test]
fn occurrences_placed_together_in_one_step() {
    let Rig {
        mut doc,
        base,
        arm,
        tool,
        free,
    } = rig();
    let depth = doc.undo_depth();
    let refused = doc.set_occurrence_transforms(&[
        (free, Transform::translation([7.0, 1.0, 2.0])),
        (base, Transform::translation([1.0, 0.0, 0.0])),
        (arm, Transform::translation([10.0, 0.0, 0.0])),
    ]);
    // The grounded one is refused with why; the others are placed.
    assert_eq!(refused.len(), 1, "{refused:?}");
    assert_eq!(refused[0].0, base);
    assert!(
        refused[0].1.to_string().contains("is grounded"),
        "{}",
        refused[0].1
    );
    assert_near(at(&doc, free), [7.0, 1.0, 2.0], "Free:1");
    assert_near(at(&doc, base), [0.0; 3], "Base:1 stays");
    assert_near(at(&doc, arm), [10.0, 0.0, 0.0], "Arm:1");
    // Tool:1 moves with Arm:1, as Arm:1's own move takes it along.
    assert_near(at(&doc, tool), [10.0, 50.0, 10.0], "Tool:1 with Arm:1");
    // One undo step for all of them.
    assert_eq!(doc.undo_depth(), depth + 1);
    doc.undo();
    assert_near(at(&doc, free), [5.0, 0.0, 0.0], "Free:1 undone");
    assert_near(at(&doc, arm), [0.0; 3], "Arm:1 undone");
    assert_near(at(&doc, tool), [0.0, 50.0, 10.0], "Tool:1 undone");
}

#[test]
fn occurrences_placed_together_as_one_at_a_time() {
    let moves = |r: &Rig| {
        vec![
            (r.arm, Transform::translation([10.0, 0.0, 0.0])),
            // Tool:1's own placement after Arm:1 took it along: it wins.
            (r.tool, Transform::translation([3.0, 4.0, 5.0])),
            (r.free, Transform::translation([-2.0, 0.0, 1.0])),
            (r.base, Transform::translation([1.0, 1.0, 1.0])),
        ]
    };
    let mut together = rig();
    let refused: Vec<OccurrenceUid> = together
        .doc
        .set_occurrence_transforms(&moves(&together))
        .into_iter()
        .map(|(o, _)| o)
        .collect();
    let mut single = rig();
    let mut single_refused = Vec::new();
    for (o, t) in moves(&single) {
        if single.doc.set_occurrence_transform(o, t, false).is_err() {
            single_refused.push(o);
        }
    }
    assert_eq!(refused, single_refused);
    for (o, name) in [
        (together.arm, "Arm:1"),
        (together.tool, "Tool:1"),
        (together.free, "Free:1"),
        (together.base, "Base:1"),
    ] {
        assert_near(at(&together.doc, o), at(&single.doc, o), name);
    }
    assert_near(at(&together.doc, together.tool), [3.0, 4.0, 5.0], "Tool:1");
}

#[test]
fn nothing_to_place_together_changes_nothing() {
    let Rig { mut doc, base, .. } = rig();
    let depth = doc.undo_depth();
    let refused = doc.set_occurrence_transforms(&[
        (base, Transform::translation([1.0, 0.0, 0.0])),
        (base, Transform::translation([2.0, 0.0, 0.0])),
    ]);
    assert_eq!(refused.len(), 2, "{refused:?}");
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.set_occurrence_transforms(&[]).is_empty());
    assert_eq!(doc.undo_depth(), depth);
}

#[test]
fn a_large_rigid_group_placed_together_stays_one_step() {
    // (mitcad#5920) Forty members of one rigid group, each with a placement
    // of its own by one common motion whose matrix is a hair off a rotation,
    // as a design file's numbers are. Each member's move takes the others
    // along, and what they are off by doubled with every one: the step was
    // refused as a whole and every member placed in a step of its own.
    const MEMBERS: u32 = 40;
    let mut doc = Document::new(MockKernel::default());
    link(&mut doc, "Base", [0.0; 3]);
    let members: Vec<OccurrenceUid> = (0..MEMBERS)
        .map(|i| {
            let x = 10.0 * f64::from(i);
            link(&mut doc, &format!("P{i}"), [x, 0.0, 0.0])
        })
        .collect();
    let names: Vec<String> = (0..MEMBERS).map(|i| format!("P{i}:1")).collect();
    let group = run(
        &mut doc,
        json!({"cmd": "add_rigid_group", "occurrences": names}),
    );
    assert_eq!(group["error"], Value::Null, "{group}");

    let mut motion = Transform::rotation([0.0; 3], [0.0, 0.0, 1.0], 0.3).unwrap();
    motion.translation = [5.0, 0.0, 0.0];
    for row in &mut motion.linear {
        for value in row {
            *value *= 1.0 + 2e-10;
        }
    }
    let moves: Vec<(OccurrenceUid, Transform)> = members
        .iter()
        .map(|o| (*o, motion.after(&doc.placement(*o).unwrap())))
        .collect();
    let (depth, recomputes) = (doc.undo_depth(), doc.recompute_count());
    let refused = doc.set_occurrence_transforms(&moves);
    assert!(refused.is_empty(), "{refused:?}");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.recompute_count(), recomputes + 1);
    for (o, there) in &moves {
        let placed = at(&doc, *o);
        assert!(
            (0..3).all(|i| (placed[i] - there.translation[i]).abs() < 1e-3),
            "{placed:?} != {there:?}"
        );
    }
}
