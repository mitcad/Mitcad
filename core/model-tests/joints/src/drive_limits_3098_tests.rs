// SPDX-License-Identifier: MIT
//! A turn's limits as Drive Joint's ring stops at them (mitcad#3098,
//! GitHub mitcad/Mitcad#1048): the `joints` query gives each motion's
//! limits evaluated (radians for a turn, whatever expression they were
//! written as; a one-sided limit only its own end), and a drive to the
//! bound as the ring writes it into the Angle field ("180°", "179.996°")
//! is taken, while a value past the bound is still refused.
//!
//! A link without bodies turns on a revolute joint about a fixed point of
//! the root.

use std::f64::consts::PI;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::ids::FeatureUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn joint_json(doc: &Document<MockKernel>, uid: FeatureUid) -> Value {
    query(doc, json!({"query": "joints"}))["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j["uid"] == uid.to_string())
        .unwrap()
        .clone()
}

/// A link on a revolute joint with `limits` for its turn: the document
/// and the joint.
fn link(limits: Value) -> (Document<MockKernel>, FeatureUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.create_component(Some("Link"), Transform::translation([0.0; 3]), false)
        .unwrap();
    let command = json!({"cmd": "add_joint", "kind": "revolute",
           "a": {"occurrence": "Link:1", "geometry": {"point": [0.0, 0.0, 0.0]}},
           "b": {"geometry": {"point": [0.0, 0.0, 0.0]}},
           "limits": {"rz": limits}});
    let added: Value = serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap();
    assert_eq!(added["error"], Value::Null, "{added}");
    let joint = added["uid"].as_str().unwrap().parse().unwrap();
    (doc, joint)
}

/// Drives the turn to `angle` (an expression, as the Angle field holds
/// it): the error, if refused.
fn drive(doc: &mut Document<MockKernel>, joint: FeatureUid, angle: &str) -> Result<(), String> {
    let command = json!({"cmd": "drive_joint", "joint": joint, "values": {"rz": angle}});
    doc.command(&command.to_string())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

fn assert_close(what: &str, value: f64, wanted: f64) {
    assert!(
        (value - wanted).abs() <= 1e-12,
        "{what}: {value} instead of {wanted}"
    );
}

#[test]
fn the_joints_query_gives_a_turns_limits_in_radians() {
    let (doc, joint) = link(json!({"min": "-90 deg", "max": "PI * 1 rad", "rest": "30 deg"}));
    let limits = &joint_json(&doc, joint)["limits"]["rz"];
    assert_close("min", limits["min"].as_f64().unwrap(), -PI / 2.0);
    assert_close("max", limits["max"].as_f64().unwrap(), PI);
    assert_close("rest", limits["rest"].as_f64().unwrap(), PI / 6.0);
    // One-sided: only the end it has.
    let (doc, joint) = link(json!({"max": "45 deg"}));
    let limits = &joint_json(&doc, joint)["limits"]["rz"];
    assert_eq!(limits["min"], Value::Null, "{limits}");
    assert_close("max", limits["max"].as_f64().unwrap(), PI / 4.0);
    // None: no entry for the motion.
    let (doc, joint) = link(json!({}));
    let limits = &joint_json(&doc, joint)["limits"]["rz"];
    assert!(
        limits.get("min").is_none() && limits.get("max").is_none(),
        "{limits}"
    );
}

#[test]
fn a_drive_to_a_bound_as_the_ring_writes_it_is_taken() {
    let (mut doc, joint) = link(json!({"min": "0 deg", "max": "180 deg", "rest": "90 deg"}));
    // Both ends, as the ring parked there writes them.
    drive(&mut doc, joint, "180°").unwrap();
    assert_close(
        "at the maximum",
        joint_json(&doc, joint)["values"]["rz"].as_f64().unwrap(),
        PI,
    );
    drive(&mut doc, joint, "0°").unwrap();
    assert_close(
        "at the minimum",
        joint_json(&doc, joint)["values"]["rz"].as_f64().unwrap(),
        0.0,
    );
    // Past either end: refused, as a typed value is.
    for past in ["182°", "180.01°", "-0.01°"] {
        let refused = drive(&mut doc, joint, past).expect_err(past);
        assert!(refused.contains("outside its limits"), "{past}: {refused}");
    }
    // A bound that is no whole number of hundredths: the ring writes its
    // decimals (179.996°, not 180°, which is past it).
    let (mut doc, joint) = link(json!({"min": "-0.004 deg", "max": "179.996 deg"}));
    drive(&mut doc, joint, "179.996°").unwrap();
    drive(&mut doc, joint, "-0.004°").unwrap();
    drive(&mut doc, joint, "180°").expect_err("rounded past the maximum");
}

#[test]
fn a_one_sided_limit_stops_one_way_only() {
    let (mut doc, joint) = link(json!({"max": "45 deg", "rest": "0 deg"}));
    drive(&mut doc, joint, "45°").unwrap();
    drive(&mut doc, joint, "-135°").unwrap();
    assert_close(
        "free below",
        joint_json(&doc, joint)["values"]["rz"].as_f64().unwrap(),
        -0.75 * PI,
    );
    drive(&mut doc, joint, "46°").expect_err("past the maximum");
}
