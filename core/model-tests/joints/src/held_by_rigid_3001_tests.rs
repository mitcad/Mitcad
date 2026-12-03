// SPDX-License-Identifier: MIT
//! A unit that a rigid joint holds to the component's own geometry stops a
//! joint solve as a grounded unit does (mitcad#3001).
//!
//! The case of the reported assembly package's top design, reduced: its
//! shell is grounded and freed again, and held by a rigid joint to the
//! origin; the wheel's joint on the shell holds no longer after a captured
//! position places the wheel elsewhere; a later joint from another part to
//! the shell then pulled the wheel back onto the shell (106 mm), because the
//! solve went on through the free shell into the wheel's joint. Now the
//! shell, which its rigid joint keeps where it is, stops the solve: the new
//! joint moves only its other side, as when the shell is grounded.
//!
//! Links are components without bodies: their joints are on points of
//! their coordinates.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::OccurrenceUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

/// Where the wheel's joint is on the shell.
const WHEEL_AT: Vec3 = [90.0, 20.0, 30.0];
/// Where the captured position puts the wheel afterwards.
const WHEEL_CAPTURED: Vec3 = [90.0, -10.0, 30.0];
/// Where the blade's joint is on the shell.
const BLADE_AT: Vec3 = [-40.0, 0.0, 60.0];
/// Where the shell is before anything holds it.
const SHELL_FROM: Vec3 = [5.0, 6.0, 7.0];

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

/// An origin on a point of an occurrence's component.
fn pin(occurrence: OccurrenceUid, p: Vec3) -> Value {
    json!({"occurrence": occurrence.to_string(), "geometry": {"point": p}})
}

fn add_feature(doc: &mut Document<MockKernel>, def: Value) -> Value {
    let result = run(doc, json!({"cmd": "add_feature", "def": def}));
    assert_eq!(result["error"], Value::Null, "{result}");
    result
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

/// How the shell is kept where it is.
#[derive(Clone, Copy, Debug)]
enum Kept {
    /// Grounded.
    Grounded,
    /// Grounded and freed again, held by a rigid joint to the root's
    /// origin (the reported design).
    RigidToOrigin,
}

/// The shell, the wheel joined to it and moved off that joint by a
/// captured position, and the blade joined to the shell last: the
/// placements of the shell, the wheel and the blade after it.
fn design(kept: Kept) -> (Vec3, Vec3, Vec3) {
    let mut doc = Document::new(MockKernel::default());
    let shell = link(&mut doc, "Shell", SHELL_FROM);
    let wheel = link(&mut doc, "Wheel", [300.0, 0.0, 0.0]);
    let blade = link(&mut doc, "Blade", [0.0, 300.0, 0.0]);
    match kept {
        Kept::Grounded => {
            doc.set_occurrence_grounded(shell, true).unwrap();
        }
        Kept::RigidToOrigin => {
            doc.set_occurrence_grounded(shell, true).unwrap();
            doc.set_occurrence_grounded(shell, false).unwrap();
            add_feature(
                &mut doc,
                json!({"type": "joint", "kind": "rigid", "a": pin(shell, [0.0; 3]),
                       "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}}),
            );
        }
    }
    let shell_at = translation(&doc, shell);
    add_feature(
        &mut doc,
        json!({"type": "joint", "kind": "rigid", "a": pin(wheel, [0.0; 3]),
               "b": pin(shell, WHEEL_AT)}),
    );
    let on_shell = [0, 1, 2].map(|i| shell_at[i] + WHEEL_AT[i]);
    assert_at(translation(&doc, wheel), on_shell, "the wheel on the shell");
    let captured = [0, 1, 2].map(|i| shell_at[i] + WHEEL_CAPTURED[i]);
    let rows = |t: Vec3| {
        json!([
            [1.0, 0.0, 0.0, t[0]],
            [0.0, 1.0, 0.0, t[1]],
            [0.0, 0.0, 1.0, t[2]]
        ])
    };
    add_feature(
        &mut doc,
        json!({"type": "capture_position",
               "positions": [{"occurrence": wheel.to_string(), "transform": rows(captured)}]}),
    );
    assert_at(translation(&doc, wheel), captured, "the captured wheel");
    let result = add_feature(
        &mut doc,
        json!({"type": "joint", "kind": "rigid", "a": pin(blade, [0.0; 3]),
               "b": pin(shell, BLADE_AT)}),
    );
    let q: Value = serde_json::from_str(&doc.query(r#"{"query": "joints"}"#).unwrap()).unwrap();
    for joint in q["joints"].as_array().unwrap() {
        assert!(
            joint["error"].is_null() && joint["state"] != "failed",
            "{kept:?}: {result} {q}"
        );
    }
    (
        translation(&doc, shell),
        translation(&doc, wheel),
        translation(&doc, blade),
    )
}

/// The blade's joint on a shell that its rigid joint to the origin keeps
/// where it is moves the blade alone: the wheel stays where the captured
/// position put it, as with a grounded shell.
#[test]
fn a_shell_held_by_a_rigid_joint_stops_the_solve_as_a_grounded_one() {
    for kept in [Kept::Grounded, Kept::RigidToOrigin] {
        let (shell, wheel, blade) = design(kept);
        let shell_at = match kept {
            Kept::Grounded => SHELL_FROM,
            Kept::RigidToOrigin => [0.0; 3],
        };
        assert_at(shell, shell_at, &format!("{kept:?}: the shell"));
        let captured = [0, 1, 2].map(|i| shell_at[i] + WHEEL_CAPTURED[i]);
        assert_at(wheel, captured, &format!("{kept:?}: the wheel"));
        let on_shell = [0, 1, 2].map(|i| shell_at[i] + BLADE_AT[i]);
        assert_at(blade, on_shell, &format!("{kept:?}: the blade"));
    }
}

/// A rigid joint to the origin that does not hold where the shell is keeps
/// nothing: the solve moves the shell back onto the origin as before.
#[test]
fn a_rigid_joint_that_does_not_hold_holds_nothing_back() {
    let mut doc = Document::new(MockKernel::default());
    let shell = link(&mut doc, "Shell", SHELL_FROM);
    let blade = link(&mut doc, "Blade", [0.0, 300.0, 0.0]);
    add_feature(
        &mut doc,
        json!({"type": "joint", "kind": "rigid", "a": pin(shell, [0.0; 3]),
               "b": {"geometry": {"point": [0.0, 0.0, 0.0]}}}),
    );
    // The shell placed off its joint by a captured position.
    add_feature(
        &mut doc,
        json!({"type": "capture_position",
               "positions": [{"occurrence": shell.to_string(),
                              "transform": [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 25.0],
                                            [0.0, 0.0, 1.0, 0.0]]}]}),
    );
    assert_at(
        translation(&doc, shell),
        [0.0, 25.0, 0.0],
        "the captured shell",
    );
    add_feature(
        &mut doc,
        json!({"type": "joint", "kind": "rigid", "a": pin(blade, [0.0; 3]),
               "b": pin(shell, BLADE_AT)}),
    );
    assert_at(translation(&doc, shell), [0.0; 3], "the shell");
    assert_at(translation(&doc, blade), BLADE_AT, "the blade");
}
