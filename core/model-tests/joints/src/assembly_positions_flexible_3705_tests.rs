// SPDX-License-Identifier: MIT
//! Positions of an assembly with flexible occurrences (mitcad#3705, a
//! follow-up of mitcad#3395): a Position captures the values the joints
//! have inside a flexible occurrence, for that occurrence alone, and gives
//! them back when it is shown and when a projection sees geometry in it.
//!
//! The rig, as `flexible_tests.rs` has it: a Hinge whose Arm turns on a pin
//! at its origin (a revolute joint of the Hinge's own), placed twice in the
//! root, Hinge:1 flexible. The Arm has a 10 x 10 x 5 block at its origin;
//! the mock's projection of a face gives its `curves` (a square on the
//! block's top in the Arm's coordinates) moved by the link, so the
//! projected square's corners in a root sketch tell how the Arm is turned.

use std::f64::consts::{FRAC_PI_2, FRAC_PI_6};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::datum::Vec3;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::{allow_attachments, extrude, num};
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
    doc.command(&command.to_string()).unwrap_err().to_string()
}

fn assert_near(a: Vec3, b: Vec3, what: &str) {
    assert!(
        (0..3).all(|i| (a[i] - b[i]).abs() < 1e-6),
        "{what}: {a:?} != {b:?}"
    );
}

/// The Arm's tip in its coordinates.
const TIP: Vec3 = [50.0, 0.0, 0.0];

/// The mock's projected face: a 10 mm square on the block's top, in the
/// Arm's coordinates.
fn square() -> Vec<Curve3> {
    let corners = [[0.0, 0.0], [10.0, 0.0], [10.0, 10.0], [0.0, 10.0]];
    (0..4)
        .map(|i| {
            let (a, b) = (corners[i], corners[(i + 1) % 4]);
            Curve3::Line {
                start: [a[0], a[1], 5.0],
                end: [b[0], b[1], 5.0],
            }
        })
        .collect()
}

/// The square as the Arm has it turned a quarter.
const TURNED: [[f64; 2]; 4] = [[-10.0, 0.0], [-10.0, 10.0], [0.0, 0.0], [0.0, 10.0]];

struct Rig {
    doc: Document<MockKernel>,
    h1: OccurrenceUid,
    h2: OccurrenceUid,
    arm: OccurrenceUid,
    arm_body: BodyUid,
    /// Joint1, the Hinge's.
    joint: String,
    /// A sketch of the root.
    sketch: FeatureUid,
}

impl Rig {
    fn tip(&self, outer: OccurrenceUid) -> Vec3 {
        self.doc.path_transform(&[outer, self.arm]).apply_point(TIP)
    }

    /// Joint1's value for Hinge:1 alone, from the `joints` query.
    fn flexible_rz(&self) -> f64 {
        let joints = query(&self.doc, json!({"query": "joints"}));
        let entry = joints["flexible"]
            .as_array()
            .unwrap()
            .iter()
            .find(|f| f["occurrence"] == self.h1.to_string())
            .cloned()
            .unwrap_or_else(|| panic!("Hinge:1 is flexible: {joints}"));
        entry["values"][&self.joint]["rz"]
            .as_f64()
            .unwrap_or_else(|| panic!("Joint1's value in Hinge:1: {entry}"))
    }

    /// Joint1's own value, the Hinge's design's.
    fn own_rz(&self) -> f64 {
        let joints = query(&self.doc, json!({"query": "joints"}));
        joints["joints"][0]["values"]["rz"].as_f64().unwrap()
    }

    fn drive_in_h1(&mut self, rz: &str) {
        let joint = self.joint.clone();
        run(
            &mut self.doc,
            json!({"cmd": "drive_joint", "joint": joint, "occurrence": "Hinge:1",
                   "values": {"rz": rz}}),
        );
    }

    /// Projects the top face of Hinge:1's Arm into the root's sketch, in a
    /// Position or as the design is now.
    fn project(&mut self, position: Option<&str>) {
        let top = self
            .doc
            .body_shape(self.arm_body)
            .unwrap()
            .faces
            .iter()
            .find(|f| f.role == "end")
            .unwrap()
            .to_string();
        let mut cmd = json!({"cmd": "sketch.project", "sketch": self.sketch.to_string(),
                             "source": top, "body": self.arm_body, "linked": true,
                             "occurrence": format!("{}/{}", self.h1, self.arm)});
        if let Some(position) = position {
            cmd["position"] = json!(position);
        }
        run(&mut self.doc, cmd);
    }

    /// The corners of the sketch's projection `index`, rounded and sorted.
    fn points(&self, index: usize) -> Vec<[f64; 2]> {
        let s = query(
            &self.doc,
            json!({"query": "sketch", "uid": self.sketch.to_string()}),
        );
        let ids: Vec<String> = s["projections"][index]["entities"]
            .as_array()
            .unwrap_or_else(|| panic!("no projection {index}: {s}"))
            .iter()
            .filter_map(|e| e.as_str().map(str::to_owned))
            .collect();
        let round = |v: &Value| (v.as_f64().unwrap() * 1e6).round() / 1e6 + 0.0;
        let mut at: Vec<[f64; 2]> = Vec::new();
        for e in s["entities"].as_array().unwrap() {
            if e["type"] != "line" || !ids.iter().any(|id| e["id"] == id.as_str()) {
                continue;
            }
            for end in ["start", "end"] {
                let p = &e["geometry"][end];
                at.push([round(&p[0]), round(&p[1])]);
            }
        }
        at.sort_by(|a, b| a.partial_cmp(b).unwrap());
        at.dedup();
        at
    }

    fn warnings(&self) -> String {
        let s = query(
            &self.doc,
            json!({"query": "sketch", "uid": self.sketch.to_string()}),
        );
        s["warnings"]
            .as_array()
            .map(|w| {
                w.iter()
                    .filter_map(Value::as_str)
                    .collect::<Vec<_>>()
                    .join("\n")
            })
            .unwrap_or_default()
    }
}

fn assert_points(found: &[[f64; 2]], wanted: &[[f64; 2]], what: &str) {
    let close = found.len() == wanted.len()
        && found
            .iter()
            .zip(wanted)
            .all(|(a, b)| (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6);
    assert!(close, "{what}: {found:?}, not {wanted:?}");
}

/// The Hinge with its Arm (a block at its origin) and Joint1, placed twice
/// in the root, Hinge:1 flexible; a sketch of the root.
fn rig() -> Rig {
    let mut doc = Document::new(MockKernel::default());
    let (hinge, h1) = doc
        .create_component(Some("Hinge"), Transform::IDENTITY, true)
        .unwrap();
    let (arm_component, arm) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    doc.activate_component(arm_component).unwrap();
    let block = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(block, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let extruded = doc
        .add_feature(&extrude(block, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    let arm_body = BodyUid::new(extruded, 0);
    doc.activate_component(hinge).unwrap();
    let joint = run(
        &mut doc,
        json!({"cmd": "add_joint", "kind": "revolute",
               "a": {"occurrence": "Arm:1", "geometry": {"point": [0, 0, 0]}},
               "b": {"geometry": {"point": [0, 0, 0]}}}),
    );
    assert_eq!(joint["solved"], true, "{joint}");
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let h2 = doc
        .copy_occurrence(h1, Some(Transform::translation([200.0, 0.0, 0.0])))
        .unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1"}),
    );
    allow_attachments(&mut doc);
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    *doc.kernel().curves.borrow_mut() = square();
    let rig = Rig {
        doc,
        h1,
        h2,
        arm,
        arm_body,
        joint: joint["uid"].as_str().unwrap().to_owned(),
        sketch,
    };
    assert_near(rig.tip(h1), [50.0, 0.0, 0.0], "Hinge:1's arm");
    assert_near(rig.tip(h2), [250.0, 0.0, 0.0], "Hinge:2's arm");
    rig
}

/// A Position keeps Joint1's value in Hinge:1 (driven there alone) beside
/// the joint's own value, Show Position gives it back to Hinge:1 alone, a
/// projection made in the Position sees the Arm turned as the Position has
/// it while Hinge:1 moves on, the file keeps it, and a Hinge:1 made rigid
/// again is told in words.
#[test]
fn a_position_keeps_the_joint_values_of_a_flexible_occurrence() {
    let mut rig = rig();
    rig.drive_in_h1("90 deg");
    assert_near(rig.tip(rig.h1), [0.0, 50.0, 0.0], "Hinge:1's arm turned");
    let up = run(
        &mut rig.doc,
        json!({"cmd": "capture_assembly_position", "name": "Up"}),
    );
    let joints = up["joints"].as_array().unwrap();
    let inside: Vec<&Value> = joints
        .iter()
        .filter(|j| j.get("occurrence").is_some())
        .collect();
    assert_eq!(inside.len(), 1, "{up}");
    assert_eq!(inside[0]["occurrence"], rig.h1.to_string(), "{up}");
    assert_eq!(inside[0]["occurrence_name"], "Hinge:1", "{up}");
    assert_eq!(inside[0]["joint"], rig.joint.as_str(), "{up}");
    assert_eq!(inside[0]["motion"], "rz", "{up}");
    assert!(
        (inside[0]["value"].as_f64().unwrap() - FRAC_PI_2).abs() < 1e-9,
        "{up}"
    );
    // The joint's own value, the Hinge's design's, beside it.
    let own: Vec<&Value> = joints
        .iter()
        .filter(|j| j.get("occurrence").is_none())
        .collect();
    assert_eq!(own.len(), 1, "{up}");
    assert!(own[0]["value"].as_f64().unwrap().abs() < 1e-9, "{up}");

    // Hinge:1 turned on to 30 degrees; Up shown: back to 90 for Hinge:1
    // alone, the Hinge's own design and Hinge:2 as they were.
    rig.drive_in_h1("30 deg");
    assert!((rig.flexible_rz() - FRAC_PI_6).abs() < 1e-9);
    run(
        &mut rig.doc,
        json!({"cmd": "show_assembly_position", "position": "Up"}),
    );
    assert_eq!(rig.doc.undo_label(), Some("Show Up"));
    assert!((rig.flexible_rz() - FRAC_PI_2).abs() < 1e-9);
    assert_near(rig.tip(rig.h1), [0.0, 50.0, 0.0], "Up shown: Hinge:1's arm");
    assert_near(
        rig.tip(rig.h2),
        [250.0, 0.0, 0.0],
        "Up shown: Hinge:2's arm",
    );
    assert!(rig.own_rz().abs() < 1e-9, "Joint1's own value");
    rig.doc.undo();
    assert!((rig.flexible_rz() - FRAC_PI_6).abs() < 1e-9, "undone");

    // Hinge:1 straight; the Arm's top projected in Up: turned as Up has
    // it. (The sketch holds this projection alone: one made as the design
    // is would share two of its corners.)
    rig.drive_in_h1("0 deg");
    assert_near(rig.tip(rig.h1), [50.0, 0.0, 0.0], "Hinge:1's arm straight");
    rig.project(Some("Up"));
    assert_points(&rig.points(0), &TURNED, "in Up");
    // Hinge:1 driven on and back: Up's projection stays.
    rig.drive_in_h1("30 deg");
    assert_points(&rig.points(0), &TURNED, "Up stays at 30 degrees");
    rig.drive_in_h1("0 deg");
    assert_near(
        rig.tip(rig.h1),
        [50.0, 0.0, 0.0],
        "Hinge:1's arm straight again",
    );
    assert_points(&rig.points(0), &TURNED, "Up stays");
    assert!(!rig.warnings().contains("position"), "{}", rig.warnings());

    // Saved and reopened: the Position keeps the occurrence's value.
    let text = rig.doc.to_json();
    let mut copy = Document::from_json(&text, MockKernel::default()).unwrap();
    copy.recompute();
    let listed = query(&copy, json!({"query": "assembly_positions"}));
    let reopened = listed["positions"][0]["joints"]
        .as_array()
        .unwrap()
        .iter()
        .find(|j| j.get("occurrence").is_some())
        .cloned()
        .unwrap_or_else(|| panic!("reopened: {listed}"));
    assert_eq!(reopened["occurrence"], rig.h1.to_string(), "{listed}");
    assert_eq!(copy.to_json(), text);

    // Hinge:1 made rigid again: Show Up is refused in words, and the
    // projection keeps its geometry and says why.
    run(
        &mut rig.doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1", "flexible": false}),
    );
    let error = refused(
        &mut rig.doc,
        json!({"cmd": "show_assembly_position", "position": "Up"}),
    );
    assert!(error.contains("no longer flexible"), "{error}");
    assert_points(&rig.points(0), &TURNED, "kept");
    let said = rig.warnings();
    assert!(said.contains("no longer flexible"), "{said}");
    rig.doc.undo();
    assert!(!rig.warnings().contains("position"), "{}", rig.warnings());
}

/// Without flexible occurrences a Position keeps what it kept before: no
/// value has an occurrence.
#[test]
fn a_rigid_occurrence_adds_nothing() {
    let mut rig = rig();
    run(
        &mut rig.doc,
        json!({"cmd": "set_occurrence_flexible", "occurrence": "Hinge:1", "flexible": false}),
    );
    let position = run(&mut rig.doc, json!({"cmd": "capture_assembly_position"}));
    let joints = position["joints"].as_array().unwrap();
    assert_eq!(joints.len(), 1, "{position}");
    assert!(joints[0].get("occurrence").is_none(), "{position}");
}
