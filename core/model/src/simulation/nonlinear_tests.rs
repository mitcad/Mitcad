// SPDX-License-Identifier: MIT
//! Nonlinear studies without a kernel (mitcad#3279): the file form of
//! their settings, the checks in words, a study of a plain-data mesh
//! solved past yield through `mitcad-fea`, and the results key following
//! the settings.

use serde_json::json;

use super::cache::{KeyBody, results_key};
use super::tests::body_input;
use super::*;
use mitcad_fea::{Control, SolverSettings};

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

/// mitcad#6762: a nonlinear study that needs more memory than the solver
/// may use says that a larger element size needs less.
#[test]
fn a_study_refused_for_its_memory_names_the_element_size() {
    let study = study();
    let body = body_input("Bar", [40.0, 10.0, 10.0]);
    let problem = problem::build_problem(&study, vec![body]).unwrap();
    let little = SolverSettings {
        memory_limit: 0,
        ..SolverSettings::default()
    };
    let error = nonlinear::solve(&study, &problem, &little, &Control::none()).expect_err("refused");
    assert!(error.starts_with("the model is too large: "), "{error}");
    assert!(
        error.ends_with(", 0 MiB allowed; a larger Element Size in Mesh Settings needs less"),
        "{error}"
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

/// mitcad#6794: a curve typed in percent is told from one in fractions by its
/// first point: 47.6 MPa at 0.44 in aluminum, whose elastic strain there is
/// 0.0007. Curves that start at yield, or at the 0.2 % proof stress of a soft
/// metal, are fractions.
#[test]
fn a_curve_in_percent_is_told_from_fractions() {
    let looks = |curve: &[[f64; 2]], youngs: Option<f64>| {
        let mut body = study().nonlinear.plastic[0].clone();
        body.tangent_modulus = None;
        nonlinear::curve_looks_like_percent(&body.with_material_curve(curve), youngs)
    };
    let aluminum = Some(68_900.0);
    assert!(looks(
        &[[0.440933, 47.592701], [1.803063, 71.368614]],
        aluminum
    ));
    assert!(!looks(
        &[[0.00440933, 47.592701], [0.01803063, 71.368614]],
        aluminum
    ));
    // Steel at yield, in percent and as a fraction.
    assert!(looks(&[[0.12, 250.0], [5.0, 330.0]], Some(210_000.0)));
    assert!(!looks(&[[0.0012, 250.0], [0.05, 330.0]], Some(210_000.0)));
    // Soft copper's proof stress: 0.2 % and the elastic strain.
    assert!(!looks(&[[0.0023, 33.0], [0.3, 210.0]], Some(117_000.0)));
    // Without a curve or a Young's modulus there is nothing to say.
    assert!(!looks(&[], aluminum));
    assert!(!looks(&[[0.44, 47.6]], None));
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

/// mitcad#6969: the load steps kept so far are seen while the study is
/// solved, one more after each, and the results are those of a solve that
/// nobody looked at, also when somebody still reads the steps at its end.
#[test]
fn the_kept_steps_are_seen_while_it_is_solved() {
    use super::live_steps::LiveSteps;
    use super::study_bodies::StudyBodies;
    use mitcad_fea::LoopProgress;
    use std::cell::{Cell, RefCell};

    let study = study();
    let solve = |control: &Control| {
        solve_meshed(
            &study,
            "key".to_owned(),
            vec![body_input("Bar", [40.0, 10.0, 10.0])],
            String::new(),
            control,
        )
        .expect("solves")
    };
    let unseen = solve(&Control::none());

    let origins = StudyBodies {
        solids: study.bodies.clone(),
        ..StudyBodies::default()
    };
    let live = LiveSteps::new(
        "key".to_owned(),
        vec!["Bar".to_owned()],
        origins.clone(),
        String::new(),
    );
    let reader = RefCell::new(None);
    let last_seen = Cell::new(0);
    let look = |progress: LoopProgress| {
        let LoopProgress::Load(at) = progress else {
            return;
        };
        // The step being solved is not kept yet, those before it are.
        let kept = at.step - 1;
        assert_eq!(live.reached().map_or(0, |(steps, _)| steps), kept);
        if kept == last_seen.get() {
            return;
        }
        last_seen.set(kept);
        // The first step was read while the second one was kept: it joins
        // once the reader is done.
        if kept == 2 {
            let before = live.results().expect("the first step");
            assert_eq!(before.solution.cases.len(), 1);
            drop(before);
            drop(reader.take());
        }
        let results = live.results().expect("the steps so far");
        assert_eq!(results.key, "key");
        assert_eq!(results.mesh, unseen.mesh);
        assert_eq!(StudyBodies::of(&results), Some(origins.clone()));
        assert_eq!(results.solution.cases, unseen.solution.cases[..kept]);
        let so_far = results.nonlinear.as_ref().expect("the steps' section");
        let whole = unseen.nonlinear.as_ref().expect("the steps' section");
        assert_eq!(so_far.summary.factors, whole.summary.factors[..kept]);
        assert_eq!(so_far.summary.increments, whole.summary.increments[..kept]);
        assert_eq!(so_far.plastic_strain, whole.plastic_strain[..kept]);
        assert_eq!(
            live.reached(),
            Some((kept, whole.summary.factors[kept - 1]))
        );
        // Read on: past the second step, and past the end.
        if kept == 1 || kept == 3 {
            *reader.borrow_mut() = Some(results);
        }
    };
    let seen = solve(&Control::none().with_loops(&look).with_steps(&live));
    assert_eq!(last_seen.get(), 3);
    assert_eq!(seen.solution.cases, unseen.solution.cases);
    assert_eq!(seen.nonlinear, unseen.nonlinear);
    // Taken back at the end; the reader keeps what it read.
    assert!(live.results().is_none() && live.reached().is_none());
    let read = reader.take().expect("read past the end");
    assert_eq!(read.solution.cases.len(), 3);
}
