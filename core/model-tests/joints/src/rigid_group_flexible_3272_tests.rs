// SPDX-License-Identifier: MIT
//! Rigid Groups hold their members in a flexible occurrence's own solve
//! too (mitcad#3272, follow-up of mitcad#2946): a Hinge whose Arm turns
//! on a pin at its origin (Joint1, the Hinge's own) and whose Tool, free,
//! is joined to the Arm by a Rigid Group made after Joint1. Placed twice
//! in the root, Hinge:1 flexible: Joint1 driven for Hinge:1 alone turns
//! its Arm, and the group brings its Tool along; Hinge:2 and the Hinge's
//! design stay as they are.
//!
//! The components have no bodies: the joint is on fixed points of their
//! coordinates.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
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

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// The Arm's tip in its coordinates.
const TIP: Vec3 = [50.0, 0.0, 0.0];

struct Hinges {
    doc: Document<MockKernel>,
    /// Hinge:1 at the origin (flexible), Hinge:2 200 along x.
    h1: OccurrenceUid,
    h2: OccurrenceUid,
    /// Arm:1 and Tool:1, placed in the Hinge.
    arm: OccurrenceUid,
    tool: OccurrenceUid,
    group: FeatureUid,
}

impl Hinges {
    /// Where an occurrence path puts the Arm's tip in the design.
    fn tip(&self, outer: OccurrenceUid) -> Vec3 {
        self.doc.path_transform(&[outer, self.arm]).apply_point(TIP)
    }

    /// Where an occurrence path puts the Tool's origin in the design.
    fn tool_at(&self, outer: OccurrenceUid) -> Vec3 {
        self.doc
            .path_transform(&[outer, self.tool])
            .apply_point([0.0; 3])
    }
}

/// The Hinge with its Arm, Joint1, its Tool 60 along x and the Rigid
/// Group of the Arm and the Tool made after Joint1; placed twice in the
/// root, Hinge:1 flexible.
fn hinges() -> Hinges {
    let mut doc = Document::new(MockKernel::default());
    let (hinge, h1) = doc
        .create_component(Some("Hinge"), Transform::IDENTITY, true)
        .unwrap();
    let (_, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    let (_, tool) = doc
        .create_component(
            Some("Tool"),
            Transform::translation([60.0, 0.0, 0.0]),
            false,
        )
        .unwrap();
    doc.activate_component(hinge).unwrap();
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    let group = run(
        &mut doc,
        json!({"cmd": "add_rigid_group", "occurrences": ["Arm:1", "Tool:1"]}),
    );
    assert_eq!(group["error"], Value::Null, "{group}");
    let group: FeatureUid = group["uid"].as_str().unwrap().parse().unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let h2 = doc
        .copy_occurrence(h1, Some(Transform::translation([200.0, 0.0, 0.0])))
        .unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1"}),
    );
    let hinges = Hinges {
        doc,
        h1,
        h2,
        arm,
        tool,
        group,
    };
    assert_near(hinges.tip(h1), [50.0, 0.0, 0.0], "Hinge:1's arm");
    assert_near(hinges.tool_at(h1), [60.0, 0.0, 0.0], "Hinge:1's tool");
    assert_near(hinges.tip(h2), [250.0, 0.0, 0.0], "Hinge:2's arm");
    assert_near(hinges.tool_at(h2), [260.0, 0.0, 0.0], "Hinge:2's tool");
    hinges
}

fn drive(doc: &mut Document<MockKernel>, rz: Value) {
    run(
        doc,
        json!({"cmd": "drive_joint", "joint": "Joint1", "occurrence": "Hinge:1",
               "values": {"rz": rz}}),
    );
}

#[test]
fn a_group_made_after_the_joint_holds_its_members_in_a_flexible_occurrence() {
    let mut h = hinges();

    // Joint1 driven for Hinge:1 alone: its Arm turns, and the group made
    // after Joint1 brings its Tool along, still 60 from the pin along the
    // Arm.
    drive(&mut h.doc, json!("90 deg"));
    assert!(
        h.doc.status(h.group).unwrap().is_ok(),
        "{:?}",
        h.doc.status(h.group)
    );
    assert!(
        h.doc.warnings(h.group).is_empty(),
        "{:?}",
        h.doc.warnings(h.group)
    );
    assert_near(h.tip(h.h1), [0.0, 50.0, 0.0], "Hinge:1's arm turned");
    assert_near(h.tool_at(h.h1), [0.0, 60.0, 0.0], "Hinge:1's tool with it");
    let turned = h.doc.path_transform(&[h.h1, h.tool]);
    assert_near(
        turned.apply_point([1.0, 0.0, 0.0]),
        [0.0, 61.0, 0.0],
        "Hinge:1's tool turned with the arm",
    );
    // Hinge:2 and the Hinge's design stay as they are.
    assert_near(h.tip(h.h2), [250.0, 0.0, 0.0], "Hinge:2's arm stayed");
    assert_near(h.tool_at(h.h2), [260.0, 0.0, 0.0], "Hinge:2's tool stayed");
    assert_near(
        h.doc.placement(h.tool).unwrap().apply_point([0.0; 3]),
        [60.0, 0.0, 0.0],
        "the Tool's own placement",
    );

    // Driven on, the Tool follows again.
    drive(&mut h.doc, json!("-90 deg"));
    assert_near(h.tip(h.h1), [0.0, -50.0, 0.0], "Hinge:1's arm turned back");
    assert_near(h.tool_at(h.h1), [0.0, -60.0, 0.0], "Hinge:1's tool with it");

    // The design file keeps it: reopened, the same.
    let text = h.doc.to_json();
    let mut copy = Document::from_json(&text, MockKernel::default()).unwrap();
    copy.recompute();
    assert_near(
        copy.path_transform(&[h.h1, h.tool]).apply_point([0.0; 3]),
        [0.0, -60.0, 0.0],
        "reopened: Hinge:1's tool",
    );

    // The drive taken away: both where the Hinge has them.
    drive(&mut h.doc, Value::Null);
    assert_near(h.tip(h.h1), [50.0, 0.0, 0.0], "Hinge:1's arm back");
    assert_near(h.tool_at(h.h1), [60.0, 0.0, 0.0], "Hinge:1's tool back");
}
