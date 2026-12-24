// SPDX-License-Identifier: MIT
//! Nonlinear studies without a kernel (mitcad#3279): the file form of
//! their settings, the checks in words, a study of a plain-data mesh
//! solved past yield through `mitcad-fea`, and the results key following
//! the settings.

use serde_json::json;

use super::cache::{KeyBody, results_key};
use super::tests::body_input;
use super::*;
use mitcad_fea::Control;

/// A bar pulled 1 % past its length, held on three symmetry planes, plastic
/// with bilinear hardening, in its file form.
fn study_json() -> serde_json::Value {
    json!({
        "name": "Bar",
        "kind": "nonlinear",
        "bodies": [{"body": "F1.b0"}],
        "supports": [
            {"name": "End", "faces": ["F1:left"], "type": "frictionless"},
            {"name": "Side Y", "faces": ["F1:front"], "type": "frictionless"},
            {"name": "Side Z", "faces": ["F1:bottom"], "type": "frictionless"},
            {"name": "Pull", "faces": ["F1:right"], "type": "displacement", "x": 0.4}
        ],
        "nonlinear": {
            "large_displacements": false,
            "steps": 4,
            "plastic": [{"body": "F1.b0", "tangent_modulus": 2100.0}]
        }
    })
}

fn study() -> SimulationStudy {
    serde_json::from_value(study_json()).unwrap()
}

#[test]
fn the_file_form_reads_and_writes_back() {
    let study = study();
    assert_eq!(study.kind, StudyKind::Nonlinear);
    assert!(!study.nonlinear.large_displacements);
    assert_eq!(study.nonlinear.steps, Some(4));
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(written["nonlinear"], study_json()["nonlinear"]);
    let again: SimulationStudy = serde_json::from_value(written).unwrap();
    assert_eq!(again, study);
    // The defaults are left out: large displacements, ten steps.
    let plain = SimulationStudy::new("Plain", study.bodies.clone());
    assert!(
        serde_json::to_value(&plain)
            .unwrap()
            .get("nonlinear")
            .is_none()
    );
    let settings = plain.nonlinear.solver_settings(&plain).unwrap();
    assert!(settings.large_displacements);
    assert_eq!(settings.steps, nonlinear::DEFAULT_STEPS);
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut SimulationStudy)| {
        let mut study = study();
        change(&mut study);
        study.check().unwrap_err()
    };
    // Neither a tangent modulus nor a curve: the material's curve
    // (mitcad#3354), which a yield strength of the study's cannot start.
    let mut from_material = study();
    from_material.nonlinear.plastic[0].tangent_modulus = None;
    from_material.check().unwrap();
    assert!(from_material.nonlinear.plastic[0].takes_material_law());
    assert_eq!(
        refused(&|s| {
            s.nonlinear.plastic[0].tangent_modulus = None;
            s.nonlinear.plastic[0].yield_strength = Some(240.0);
        }),
        "Bar: plastic body F1.b0: a yield strength of its own goes with a tangent modulus; without one it takes its material's stress–strain curve"
    );
    assert_eq!(
        refused(&|s| s.nonlinear.plastic[0].curve = vec![[0.002, 250.0]]),
        "Bar: plastic body F1.b0 takes a tangent modulus or a stress–strain curve, not both"
    );
    assert_eq!(
        refused(&|s| s.nonlinear.plastic.push(s.nonlinear.plastic[0].clone())),
        "Bar: plastic body F1.b0 is listed more than once"
    );
    assert_eq!(
        refused(&|s| s.nonlinear.steps = Some(0)),
        "Bar: a nonlinear study takes 1 to 100 load steps"
    );
    assert_eq!(
        refused(&|s| s.nonlinear.load_case = Some("Wind".to_owned())),
        "Bar: there is no load case Wind"
    );
    assert_eq!(
        refused(&|s| s.nonlinear.plastic[0].body = "F1.b7".parse().unwrap()),
        "Bar: plastic body F1.b7 is not one of the study's bodies"
    );
    // Nothing loads a study without loads or a prescribed displacement.
    let mut unloaded = study();
    unloaded.supports.pop();
    assert_eq!(
        nonlinear::problems(&unloaded),
        vec!["the study has no loads and no prescribed displacement".to_owned()]
    );
    assert!(nonlinear::problems(&study()).is_empty());
}

#[test]
fn a_bar_is_solved_past_yield() {
    let study = study();
    let results = solve_meshed(
        &study,
        "key".to_owned(),
        vec![body_input("Bar", [40.0, 10.0, 10.0])],
        String::new(),
        &Control::none(),
    )
    .expect("solves");
    let nonlinear = results.nonlinear.as_ref().expect("the steps' section");
    assert!(nonlinear.summary.stopped.is_none());
    assert_eq!(nonlinear.summary.factors, vec![0.25, 0.5, 0.75, 1.0]);
    assert_eq!(results.solution.cases.len(), 4);
    assert_eq!(results.solution.cases[0].load_case, "Step 1");
    // The bilinear law at 1 % strain: σ = σy + Et (ε − σy / E), the
    // material's E = 210 000 MPa and σy = 250 MPa.
    let (youngs, strength, tangent) = (210_000.0, 250.0, 2100.0);
    let stress = strength + tangent * (0.01 - strength / youngs);
    let last = results.solution.cases.last().unwrap();
    let pull = last.reactions.iter().find(|r| r.support == "Pull").unwrap();
    assert!(
        (pull.force[0] - stress * 100.0).abs() < 1e-4 * stress * 100.0,
        "{:?}, expected {}",
        pull.force,
        stress * 100.0
    );
    let plastic = nonlinear
        .nodal_plastic_strain(&results.mesh, 3)
        .expect("a plastic body");
    let expected = 0.01 - stress / youngs;
    assert!(
        plastic.iter().all(|p| (p - expected).abs() < 1e-6),
        "{plastic:?}"
    );
}

#[test]
fn the_key_follows_the_settings() {
    let study = study();
    let bodies = [KeyBody {
        body: "F1.b0".parse().unwrap(),
        version: 1,
        material: body_input("Bar", [40.0, 10.0, 10.0]).material,
    }];
    let mut more_steps = study.clone();
    more_steps.nonlinear.steps = Some(8);
    assert_ne!(
        results_key(&study, &bodies),
        results_key(&more_steps, &bodies)
    );
}

/// mitcad#3354: a plastic body's law from its material. The study's own
/// tangent modulus or curve wins; without one the material's stress–strain
/// curve is taken; a material without a curve leaves the body without a
/// law, said in words.
#[test]
fn a_plastic_body_takes_its_materials_law() {
    use crate::material::MaterialProperties;
    let curve = vec![[0.002, 250.0], [0.05, 330.0]];
    let with_curve = MaterialProperties {
        youngs_modulus: Some(210_000.0),
        yield_strength: Some(250.0),
        tensile_strength: Some(400.0),
        stress_strain_curve: curve.clone(),
        ..MaterialProperties::default()
    };
    let without_curve = MaterialProperties {
        stress_strain_curve: Vec::new(),
        ..with_curve.clone()
    };
    let own = study().nonlinear.plastic[0].clone();
    let mut bare = own.clone();
    bare.tangent_modulus = None;

    // The study's own bilinear law, its yield strength the material's.
    assert_eq!(own.with_material_curve(&curve), own);
    let law = nonlinear::law_of(&own, &with_curve);
    assert_eq!(
        (law.law, law.from_material, law.problem),
        ("bilinear", true, None)
    );
    let mut typed = own.clone();
    typed.yield_strength = Some(240.0);
    assert!(!nonlinear::law_of(&typed, &with_curve).from_material);

    // The material's curve.
    let resolved = bare.with_material_curve(&curve);
    assert_eq!(resolved.curve, curve);
    assert_eq!(
        nonlinear::hardening_of(&resolved, Some(250.0)).unwrap(),
        mitcad_fea::Hardening::Curve(curve.clone())
    );
    let law = nonlinear::law_of(&bare, &with_curve);
    assert_eq!(
        (law.law, law.from_material, law.problem),
        ("curve", true, None)
    );

    // No law: neither the study nor the material gives one.
    assert_eq!(
        nonlinear::hardening_of(&bare.with_material_curve(&[]), Some(250.0)).unwrap_err(),
        nonlinear::NO_LAW
    );
    let law = nonlinear::law_of(&bare, &without_curve);
    assert_eq!(law.law, "none");
    assert_eq!(law.problem.as_deref(), Some(nonlinear::NO_LAW));
    assert_eq!(
        serde_json::to_value(&law).unwrap(),
        json!({"body": "F1.b0", "law": "none", "from_material": false,
               "problem": nonlinear::NO_LAW})
    );

    // A material curve the analysis refuses: its second point's strain
    // grows by less than its stress over Young's modulus.
    let steep = MaterialProperties {
        stress_strain_curve: vec![[0.002, 250.0], [0.0021, 300.0]],
        ..with_curve.clone()
    };
    let law = nonlinear::law_of(&bare, &steep);
    assert_eq!((law.law, law.from_material), ("curve", true));
    assert!(
        law.problem
            .as_deref()
            .is_some_and(|p| p.contains("growing plastic strain")),
        "{law:?}"
    );
}

/// mitcad#3354: the bar of `a_bar_is_solved_past_yield` along its
/// material's stress–strain curve instead of a law of the study's: at 1 %
/// strain the curve (250 MPa at yield, a hardening slope over the plastic
/// strain of 80 / (0.05 − 330 / E − (0.002 − 250 / E)) = 1680 MPa) gives
/// σ = (0.01 E + 125 · 250) / 126 = 264.6825 MPa.
#[test]
fn a_bar_is_solved_along_its_materials_curve() {
    let mut study = study();
    study.nonlinear.plastic[0].tangent_modulus = None;
    let curve = [[0.002, 250.0], [0.05, 330.0]];
    study.nonlinear.plastic[0] = study.nonlinear.plastic[0].with_material_curve(&curve);
    let results = solve_meshed(
        &study,
        "key".to_owned(),
        vec![body_input("Bar", [40.0, 10.0, 10.0])],
        String::new(),
        &Control::none(),
    )
    .expect("solves");
    let youngs = 210_000.0;
    let stress = (0.01 * youngs + 125.0 * 250.0) / 126.0;
    let last = results.solution.cases.last().unwrap();
    let pull = last.reactions.iter().find(|r| r.support == "Pull").unwrap();
    assert!(
        (pull.force[0] - stress * 100.0).abs() < 1e-4 * stress * 100.0,
        "{:?}, expected {}",
        pull.force,
        stress * 100.0
    );
    let nonlinear = results.nonlinear.as_ref().expect("the steps' section");
    let plastic = nonlinear
        .nodal_plastic_strain(&results.mesh, 3)
        .expect("a plastic body");
    let expected = 0.01 - stress / youngs;
    assert!(
        plastic.iter().all(|p| (p - expected).abs() < 1e-6),
        "{plastic:?}"
    );
    // The material's curve is in the key: another curve, other results.
    let bodies = [KeyBody {
        body: "F1.b0".parse().unwrap(),
        version: 1,
        material: body_input("Bar", [40.0, 10.0, 10.0]).material,
    }];
    let mut other = study.clone();
    other.nonlinear.plastic[0].curve[1][1] = 340.0;
    assert_ne!(results_key(&study, &bodies), results_key(&other, &bodies));
}
