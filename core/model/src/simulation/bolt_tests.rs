// SPDX-License-Identifier: MIT
//! A study's contacts that open and slide and its bolts without a kernel
//! (mitcad#3278): their file form and checks, the solver's contacts and
//! bolts made of them, a fresh detection keeping a row's type, the key
//! following a bolt's resolution, and a bolted joint solved through the
//! study (plain-data meshes through `mitcad-fea`).

use serde_json::json;

use super::*;
use crate::simulation::contact_tests::{block, face, faces_of};
use crate::simulation::contacts::{ContactType, merge_found, solver_contacts};
use crate::simulation::problem::{BodyInput, BodyMesh};
use crate::simulation::{SimulationStudy, solve_meshed};
use mitcad_fea::contact_analysis::PRELOAD_CASE;
use mitcad_fea::{Control, Material};

/// The bolted joint of the solver's test (`core/fea/tests/contact`): a
/// bolt F1 (x ∈ [0, 2]) and a member F2 (x ∈ [6, 10]), both y ∈ [0, 4],
/// z ∈ [0, 20], fixed at z = 0, under a stiff plate F3 (z ∈ [20, 25])
/// bonded to the bolt and touching the member; symmetry plane x = 0.
fn joint_study(bolts: serde_json::Value) -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Joint",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}, {"body": "F3.b0"}],
        "supports": [
            {"name": "Bolt end", "faces": ["F1:bottom"], "type": "fixed"},
            {"name": "Member end", "faces": ["F2:bottom"], "type": "fixed"},
            {"name": "Symmetry", "faces": ["F1:left", "F3:left"], "type": "frictionless"}
        ],
        "loads": [{"name": "Pull", "faces": ["F3:top"], "type": "force", "force": [0.0, 0.0, 6000.0]}],
        "contacts": [
            {"name": "Head", "type": "bonded", "sides": [["F1:top"], ["F3:bottom"]], "tolerance": 0.01},
            {"name": "Joint", "type": "frictionless", "sides": [["F2:top"], ["F3:bottom"]], "tolerance": 0.01}
        ],
        "bolts": bolts,
        "auto_contacts": false,
    }))
    .expect("a study")
}

fn material(youngs_modulus: f64) -> Material {
    Material {
        name: "Steel".to_owned(),
        youngs_modulus: Some(youngs_modulus),
        poisson_ratio: Some(0.0),
        density: None,
        yield_strength: None,
    }
}

fn body(
    name: &str,
    feature: &str,
    origin: [f64; 3],
    size: [f64; 3],
    n: [usize; 3],
    e: f64,
) -> BodyInput {
    BodyInput {
        name: name.to_owned(),
        material: material(e),
        mesh: BodyMesh {
            mesh: block(origin, size, n),
            faces: faces_of(feature),
            face_aliases: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        },
    }
}

fn joint_bodies() -> Vec<BodyInput> {
    vec![
        body(
            "Bolt",
            "F1",
            [0.0, 0.0, 0.0],
            [2.0, 4.0, 20.0],
            [1, 2, 4],
            210_000.0,
        ),
        body(
            "Member",
            "F2",
            [6.0, 0.0, 0.0],
            [4.0, 4.0, 20.0],
            [2, 2, 4],
            210_000.0,
        ),
        body(
            "Plate",
            "F3",
            [0.0, 0.0, 20.0],
            [10.0, 4.0, 5.0],
            [5, 2, 1],
            2.1e10,
        ),
    ]
}

#[test]
fn contact_types_and_bolts_keep_their_file_form() {
    let study = joint_study(json!([
        {"name": "Bolt1", "bolt": "body", "body": "F1.b0",
         "section": {"origin": [1.0, 2.0, 10.0], "direction": [0.0, 0.0, 1.0]},
         "preload": "force", "force": 10000.0},
        {"name": "Bolt2", "bolt": "connector", "ends": [["F3:top"], ["F2:bottom"]],
         "diameter": 8.0, "preload": "shortening", "shortening": 0.05, "suppressed": true}
    ]));
    study.check().expect("a valid study");
    let value = serde_json::to_value(&study).expect("serializes");
    assert_eq!(value["bolts"][0]["bolt"], "body");
    assert_eq!(value["bolts"][0]["preload"], "force");
    assert_eq!(value["bolts"][1]["diameter"], 8.0);
    assert_eq!(value["contacts"][1]["type"], "frictionless");
    let back: SimulationStudy = serde_json::from_value(value).expect("reads back");
    assert_eq!(back, study);
    assert!(crate::simulation::bolts::needs_contact_analysis(&study));
    // A friction contact with its coefficient.
    let mut friction = study.clone();
    friction.contacts[1].kind = ContactType::Friction;
    friction.contacts[1].friction = Some(0.25);
    friction.check().expect("a valid friction contact");
    let solver = solver_contacts(&friction, |_, at| Ok(vec![0; at.faces.len()])).expect("contacts");
    assert_eq!(
        solver[1].kind,
        mitcad_fea::ContactKind::Friction { coefficient: 0.25 }
    );
}

#[test]
fn contacts_and_bolts_refuse_in_words() {
    let refused = |study: SimulationStudy| study.check().expect_err("refused");
    let mut study = joint_study(json!([]));
    study.contacts[1].kind = ContactType::Friction;
    assert!(refused(study.clone()).contains("needs its coefficient of friction"));
    study.contacts[1].friction = Some(-0.1);
    assert!(refused(study).contains("coefficient of friction must not be negative"));
    let text = refused(joint_study(json!([
        {"name": "Bolt1", "bolt": "body", "body": "F9.b0", "preload": "force", "force": 1.0}
    ])));
    assert!(text.contains("not one of the study's bodies"), "{text}");
    let text = refused(joint_study(json!([
        {"name": "Bolt1", "bolt": "connector", "ends": [["F3:top"], ["F2:bottom"]],
         "diameter": 0.0, "preload": "force", "force": 1.0}
    ])));
    assert!(text.contains("diameter must be positive"), "{text}");
    let text = refused(joint_study(json!([
        {"name": "Bolt1", "bolt": "body", "body": "F1.b0", "preload": "force", "force": 1.0},
        {"name": "Bolt1", "bolt": "body", "body": "F1.b0", "preload": "force", "force": 1.0}
    ])));
    assert!(text.contains("listed more than once"), "{text}");
    let mut steps = joint_study(json!([]));
    steps.solver.load_steps = Some(0);
    assert!(refused(steps).contains("load steps"));
}

#[test]
fn a_fresh_detection_keeps_a_contacts_type_and_friction() {
    let mut row = joint_study(json!([])).contacts[1].clone();
    row.automatic = true;
    row.kind = ContactType::Friction;
    row.friction = Some(0.3);
    let merged = merge_found(
        &[row],
        vec![[vec![face("F2:top")], vec![face("F3:bottom")]]],
    );
    assert_eq!(merged.len(), 1);
    assert_eq!(merged[0].kind, ContactType::Friction);
    assert_eq!(merged[0].friction, Some(0.3));
}

#[test]
fn bolts_key_follows_the_resolution() {
    let mut study = joint_study(json!([
        {"name": "Bolt1", "bolt": "body", "body": "F1.b0", "preload": "force", "force": 1.0}
    ]));
    let base = "0123";
    let unresolved = crate::simulation::bolts::bolts_key(base, &study);
    study.bolts[0].resolved = Some(crate::simulation::bolts::BoltResolution {
        section: Some(AxisSpec {
            origin: [1.0, 2.0, 10.0],
            direction: [0.0, 0.0, 1.0],
        }),
        ..Default::default()
    });
    let resolved = crate::simulation::bolts::bolts_key(base, &study);
    assert_ne!(unresolved, resolved);
    assert_eq!(
        crate::simulation::bolts::bolts_key(base, &joint_study(json!([]))),
        base
    );
}

#[test]
fn bolted_joint_study_preloads_then_locks_its_bolt() {
    let study = joint_study(json!([
        {"name": "Bolt1", "bolt": "body", "body": "F1.b0",
         "section": {"origin": [1.0, 2.0, 10.0], "direction": [0.0, 0.0, 1.0]},
         "preload": "force", "force": 10000.0}
    ]));
    let results = solve_meshed(
        &study,
        "joint".to_owned(),
        joint_bodies(),
        String::new(),
        &Control::none(),
    )
    .expect("solves");
    let names: Vec<&str> = results
        .solution
        .cases
        .iter()
        .map(|c| c.load_case.as_str())
        .collect();
    assert_eq!(names, [PRELOAD_CASE, "Load case 1"]);
    let contact = results.contact.as_ref().expect("the contacts' results");
    // k_b = E 8 / 20, k_j = E 16 / 20: the bolt takes a third of the pull.
    let preload = contact.cases[0].bolts[0].force;
    let loaded = contact.cases[1].bolts[0].force;
    assert!((preload - 10_000.0).abs() < 1e-6, "{preload}");
    assert!((loaded - 12_000.0).abs() < 1.2, "{loaded}");
    let joint = &contact.cases[1].contacts[0];
    assert_eq!(joint.contact, "Joint");
    assert!(
        (joint.normal_force - 6_000.0).abs() < 0.6,
        "{}",
        joint.normal_force
    );
    // The results file keeps them.
    let bytes = mitcad_fea::store::encode(&results);
    assert_eq!(
        mitcad_fea::store::decode(&bytes).expect("reads back"),
        results
    );
}

#[test]
fn a_connectors_end_is_wide_past_the_largest_washer() {
    // An M8's large washer (ISO 7093) is 24 mm across, 452 mm²; a plate's
    // side of 100 x 40 mm presses at 8 MPa where a head presses at 390.
    assert!(!crate::simulation::bolts::wider_than_a_head(452.0, 8.0));
    assert!(crate::simulation::bolts::wider_than_a_head(4000.0, 8.0));
}

#[test]
fn two_connectors_on_one_face_are_refused() {
    let connector = |name: &str, head: &str| {
        json!({"name": name, "bolt": "connector", "ends": [[head], ["F2:bottom"]],
               "diameter": 8.0, "preload": "force", "force": 1000.0})
    };
    // On both plates' whole sides the two would be one bolt twice.
    let mut study = joint_study(json!([
        connector("Bolt1", "F3:top"),
        connector("Bolt2", "F3:left")
    ]));
    let refused = |study: &SimulationStudy| {
        crate::simulation::bolts::solver_bolts(study, |_, at| Ok(vec![0; at.faces.len()]))
            .expect_err("refused")
    };
    let text = refused(&study);
    assert!(
        text.contains("Bolt1 and Bolt2 press on the same face"),
        "{text}"
    );
    // One of them suppressed: the other is a bolt as any (its material's
    // modulus is the design's to give).
    study.bolts[1].suppressed = true;
    assert!(refused(&study).contains("Young's modulus"));
}
