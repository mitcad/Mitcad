// SPDX-License-Identifier: MIT
//! Vibration studies without a kernel (mitcad#6433): the file form, the
//! checks and the notes in words, a block shaken at its support by hand
//! calculation, the stress swing given to a fatigue study, and the
//! document's side with the mock kernel. The response itself is tested in
//! `core/fea/tests/solver/vibration.rs`.

use std::sync::Arc;

use mitcad_fea::Control;
use mitcad_fea::store::StoredResults;
use serde_json::{Value, json};

use super::fatigue::{StudyFatigue, body_curve, solve_fatigue};
use super::tests::{FACES, body_input, study};
use super::vibration::*;
use super::*;
use crate::Document;
use crate::kernel::Kernel;
use crate::material::Material;
use crate::testing::MockKernel;

#[track_caller]
fn close(found: f64, wanted: f64, share: f64) {
    assert!(
        (found - wanted).abs() <= share * wanted.abs(),
        "{found} is not {wanted}"
    );
}

/// A block on the wall at x = 0, pulled at its other end.
fn shaken(vibration: Value) -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Vibration1", "kind": "vibration", "bodies": [{"body": "F1.b0"}],
        "supports": [{"name": "Wall", "faces": [FACES[0]], "type": "fixed"}],
        "loads": [
            {"name": "Pull", "faces": [FACES[1]], "type": "force", "force": [100, 0, 0]},
            {"name": "Lift", "faces": [FACES[1]], "type": "force", "force": [0, 0, 50]}
        ],
        "vibration": vibration
    }))
    .unwrap()
}

fn solved(study: &SimulationStudy) -> Arc<StoredResults> {
    study.check().unwrap();
    let body = body_input("Block", [50.0, 10.0, 10.0]);
    let key = "v".to_owned();
    let solved = solve_meshed(study, key, vec![body], String::new(), &Control::none());
    Arc::new(solved.expect("solves"))
}

#[test]
fn the_file_form_keeps_what_is_set() {
    let plain = shaken(json!({}));
    assert_eq!(plain.vibration, StudyVibration::default());
    assert_eq!(plain.vibration.range(), [10.0, 1000.0]);
    assert_eq!(plain.vibration.damping, 0.02);
    for (given, range) in [
        (
            json!({"shaking": {"type": "loads", "phases": [{"load": "Lift", "phase": 90.0}]},
                   "from": 20.0, "to": 2000.0, "damping": 0.01}),
            [20.0, 2000.0],
        ),
        (
            json!({"shaking": {"type": "supports", "direction": [0.0, 0.0, 1.0],
                               "motion": "speed", "size": 40.0},
                   "from": 5.0, "to": 500.0, "damping": 0.03,
                   "mode_damping": [{"mode": 2, "damping": 0.005}]}),
            [5.0, 500.0],
        ),
        // A random shaking's range is its spectrum's.
        (
            json!({"shaking": {"type": "random", "direction": [1.0, 0.0, 0.0],
                               "spectrum": [[30.0, 0.01], [300.0, 0.04], [900.0, 0.01]]},
                   "from": 10.0, "to": 1000.0, "damping": 0.02}),
            [30.0, 900.0],
        ),
    ] {
        let study = shaken(given.clone());
        study.check().unwrap();
        assert_eq!(study.vibration.range(), range);
        let written = serde_json::to_value(&study).unwrap();
        assert_eq!(written["vibration"], given);
        assert_eq!(
            serde_json::from_value::<SimulationStudy>(written).unwrap(),
            study
        );
    }
    // The supports' size is in g when nothing else is said.
    let base = json!({"shaking": {"type": "supports", "direction": [1, 0, 0], "size": 2}});
    assert!(matches!(
        shaken(base).vibration.shaking,
        Shaking::Supports {
            motion: Motion::Acceleration,
            ..
        }
    ));
    // A study of another kind is written as before.
    let other = serde_json::to_value(study()).unwrap();
    assert!(other.get("vibration").is_none());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |vibration: Value| shaken(vibration).check().unwrap_err();
    let random = |spectrum: Value| json!({"shaking": {"type": "random", "direction": [1, 0, 0], "spectrum": spectrum}});
    let supports = |direction: Value, size: f64| json!({"shaking": {"type": "supports", "direction": direction, "size": size}});
    for (vibration, words) in [
        (json!({"from": 0}), "above 0 and below its highest"),
        (
            json!({"from": 500, "to": 400}),
            "above 0 and below its highest",
        ),
        (json!({"damping": 0}), "from 0.01 % to 50 %"),
        (
            json!({"mode_damping": [{"mode": 1, "damping": 0.9}]}),
            "from 0.01 % to 50 %",
        ),
        (
            json!({"mode_damping": [{"mode": 0, "damping": 0.1}]}),
            "counted from 1",
        ),
        (
            json!({"mode_damping": [{"mode": 3, "damping": 0.1}, {"mode": 3, "damping": 0.2}]}),
            "mode 3 has two dampings",
        ),
        (
            json!({"shaking": {"type": "loads", "phases": [
                {"load": "Lift", "phase": 1}, {"load": "Lift", "phase": 2}]}}),
            "load Lift has two phases",
        ),
        (supports(json!([0, 0, 0]), 1.0), "needs a direction"),
        (supports(json!([0, 0, 1]), 0.0), "must be above 0"),
        (random(json!([[10, 1]])), "two points or more"),
        (random(json!([[20, 1], [10, 1]])), "must rise"),
        (random(json!([[10, 1], [20, 0]])), "must be above 0"),
    ] {
        let said = refused(vibration);
        assert!(
            said.starts_with("Vibration1: ") && said.contains(words),
            "{said}"
        );
    }
    let mut other = shaken(json!({"damping": 0.05}));
    other.kind = StudyKind::Static;
    assert_eq!(
        other.check().unwrap_err(),
        "Vibration1: only a vibration study takes a shaking"
    );
}

#[test]
fn what_is_missing_and_what_is_not_used_is_said() {
    let ready = shaken(json!({}));
    assert!(problems(&ready).is_empty() && notes(&ready).is_empty());
    let mut bare = ready.clone();
    bare.supports.clear();
    bare.loads.clear();
    let said = problems(&bare);
    assert_eq!(said[0], "the study has no supports");
    assert!(said[1].contains("no load that swings"), "{said:?}");
    // Gravity is steady, and a phase of a load that is gone is told.
    let mut heavy = shaken(json!({"shaking": {"type": "loads", "phases": [
        {"load": "Lift", "phase": 90}]}}));
    heavy.loads[1] = serde_json::from_value(json!({"name": "Weight", "type": "gravity"})).unwrap();
    let said = problems(&heavy);
    assert!(said[0].starts_with("load Weight: "), "{said:?}");
    assert!(said[1].contains("load Lift, which is gone"), "{said:?}");
    // The loads wait while the supports shake.
    let base = shaken(json!({"shaking": {"type": "supports", "direction": [1, 0, 0], "size": 2}}));
    assert!(problems(&base).is_empty());
    assert_eq!(
        notes(&base),
        ["the supports shake the bodies, so these loads are not used: Pull, Lift"]
    );
}

#[test]
fn a_renamed_load_keeps_its_phase() {
    let before = shaken(json!({"shaking": {"type": "loads", "phases": [
        {"load": "Lift", "phase": 90}, {"load": "Pull", "phase": 45}]}}));
    let mut after = before.clone();
    after.loads[1].name = "Raise".to_owned();
    super::load_cases::follow(&before, &mut after);
    let phases = |study: &SimulationStudy| match &study.vibration.shaking {
        Shaking::Loads { phases } => phases
            .iter()
            .map(|own| (own.load.clone(), own.phase))
            .collect::<Vec<_>>(),
        other => panic!("{other:?}"),
    };
    assert_eq!(
        phases(&after),
        [("Raise".to_owned(), 90.0), ("Pull".to_owned(), 45.0)]
    );
    let mut fewer = before.clone();
    fewer.loads.remove(1);
    super::load_cases::follow(&before, &mut fewer);
    assert_eq!(phases(&fewer), [("Pull".to_owned(), 45.0)]);
}

/// A flat spectrum's root mean square is `√(S (f₁ − f₀))`; one that grows
/// with the frequency `√(S₀ (f₁² − f₀²) / 2 f₀)`, one that falls with it
/// `√(S₀ f₀ ln(f₁ / f₀))`.
#[test]
fn a_spectrums_own_strength() {
    let rms = |spectrum: Value| {
        shaken(json!({"shaking": {"type": "random", "direction": [1, 0, 0], "spectrum": spectrum}}))
            .vibration
            .shaking
            .rms()
            .unwrap()
    };
    close(
        rms(json!([[100, 0.04], [1100, 0.04]])),
        40.0_f64.sqrt(),
        1e-12,
    );
    close(rms(json!([[10, 0.01], [100, 0.1]])), 4.95_f64.sqrt(), 1e-12);
    close(
        rms(json!([[10, 0.1], [100, 0.01]])),
        10.0_f64.ln().sqrt(),
        1e-12,
    );
    assert_eq!(StudyVibration::default().shaking.rms(), None);
}

/// Far below its natural frequencies the block follows slowly swinging
/// loads as a static study does, and shaken by its support it is pressed
/// by its own mass.
#[test]
fn slow_shaking_is_the_static_answer() {
    let slow = json!({"from": 1, "to": 50});
    let results = solved(&shaken(slow));
    let vibration = results.vibration.as_ref().unwrap();
    assert!(results.solution.cases.is_empty());
    // The first natural frequency is over twice the range's end.
    assert!(vibration.modes.is_empty());
    let swinging = vibration.swing(1.0);
    let end = |axis: usize| {
        let on_end = results.mesh.nodes.iter().zip(&swinging.re);
        let moved: Vec<f64> = on_end
            .filter(|(p, _)| p[0] > 49.99)
            .map(|(_, u)| u[axis])
            .collect();
        moved.iter().sum::<f64>() / moved.len() as f64
    };
    let mut still = shaken(json!({}));
    still.kind = StudyKind::Static;
    let body = body_input("Block", [50.0, 10.0, 10.0]);
    let statics = solve_meshed(
        &still,
        "s".to_owned(),
        vec![body],
        String::new(),
        &Control::none(),
    )
    .unwrap();
    let case = &statics.solution.cases[0];
    let static_end = |axis: usize| {
        let on_end = statics.mesh.nodes.iter().zip(&case.displacement);
        let moved: Vec<f64> = on_end
            .filter(|(p, _)| p[0] > 49.99)
            .map(|(_, u)| u[axis])
            .collect();
        moved.iter().sum::<f64>() / moved.len() as f64
    };
    close(end(0), static_end(0), 1e-3);
    close(end(2), static_end(2), 1e-3);
    // 2 g along X: ρ a L² / 2 E at the end.
    let base = json!({"shaking": {"type": "supports", "direction": [1, 0, 0], "size": 2},
                      "from": 1, "to": 50});
    let results = solved(&shaken(base));
    let vibration = results.vibration.as_ref().unwrap();
    let (moved, accelerated) = vibration.amplitudes(1.0);
    let most = moved.iter().copied().fold(0.0, f64::max);
    let stretched = 7.85e-9 * 2.0 * STANDARD_GRAVITY * 50.0 * 50.0 / (2.0 * 210_000.0);
    close(most, stretched, 0.05);
    // The whole block goes along with its support.
    close(accelerated[0], 2.0 * STANDARD_GRAVITY, 1e-3);
}

fn hard_metal() -> Material {
    serde_json::from_value(json!({
        "id": "own", "name": "Shop metal", "class": "metal", "density": 7.85, "properties": {
            "youngs_modulus": 210_000, "poissons_ratio": 0.3, "yield_strength": 450,
            "tensile_strength": 600, "endurance_limit": 200,
            "sn_curve": [[1000, 400], [1_000_000, 200]]}
    }))
    .unwrap()
}

/// A fatigue study takes the stress at the frequency of the largest one, or
/// at the one it gives, as a load case that is reversed: its amplitude is
/// the vibration's largest stress.
#[test]
fn the_stress_swing_goes_to_a_fatigue_study() {
    // Forces a quarter of a period apart, so that no single moment has every
    // place's largest stress.
    let results = solved(&shaken(json!({
        "shaking": {"type": "loads", "phases": [{"load": "Lift", "phase": 90}]},
        "from": 100, "to": 20_000
    })));
    let vibration = results.vibration.as_ref().unwrap();
    let worst = vibration.worst().unwrap();
    assert_eq!(worst_frequency(vibration), worst.frequency);
    let case = swinging_case(&results, None).unwrap();
    assert_eq!(case.solution.cases[0].load_case, SWING_CASE);
    let (_, largest) = case.solution.cases[0].max_von_mises(&case.mesh);
    close(largest, worst.stress.value, 1e-9);

    let values = |frequency: Option<f64>| -> StudyFatigue {
        serde_json::from_value(json!({
            "study": "Vibration1", "frequency": frequency, "finish": "polished",
            "loading": "bending", "reliability": 50,
            "events": [{"cycles": 1e5, "type": "reversed"}]
        }))
        .unwrap()
    };
    let material = hard_metal();
    let counted = |frequency: Option<f64>| {
        let values = values(frequency);
        let curve = body_curve(&values, &material).unwrap();
        let found = solve_fatigue(&values, "k".to_owned(), results.clone(), &[curve], None);
        found.unwrap().numbers.bodies[0].largest_stress
    };
    close(counted(None), worst.stress.value, 1e-6);
    // Away from the resonance, less.
    let slow = vibration.points[0];
    close(counted(Some(slow.frequency)), slow.stress.value, 1e-6);
    assert!(slow.stress.value < 0.5 * worst.stress.value);
    // The results of another study are not a vibration's.
    let mut other = (*results).clone();
    other.vibration = None;
    assert!(swinging_case(&other, None).is_err());
}

/// The document's side: a study named by its type, its problems, and the
/// fatigue study that takes its stress.
#[test]
fn the_document_keeps_a_vibration_study() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 50, "width": 10, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let body = doc.bodies()[0].uid;
    let faces: Vec<String> = doc
        .kernel()
        .faces(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .flat_map(|f| f.names)
        .collect();
    let bare: SimulationStudy = serde_json::from_value(json!({
        "name": "", "kind": "vibration", "bodies": [{"body": body}]
    }))
    .unwrap();
    let name = doc.add_simulation_study(bare).unwrap();
    assert_eq!(name, "Vibration1");
    let said = doc.simulation_check(&name).unwrap();
    assert!(
        said.contains(&"the study has no supports".to_owned()),
        "{said:?}"
    );
    let mut set = doc.simulation_study(&name).unwrap().clone();
    set.supports = serde_json::from_value(json!([
        {"name": "Wall", "faces": [faces[0]], "type": "fixed"}
    ]))
    .unwrap();
    set.vibration = serde_json::from_value(json!({
        "shaking": {"type": "supports", "direction": [0, 0, 1], "size": 1}
    }))
    .unwrap();
    doc.edit_simulation_study(&name, set).unwrap();
    assert!(doc.simulation_check(&name).unwrap().is_empty());
    // Its results are of the damping they were solved with.
    let key = doc.simulation_key(&name).unwrap();
    let mut damped = doc.simulation_study(&name).unwrap().clone();
    damped.vibration.damping = 0.04;
    doc.edit_simulation_study(&name, damped).unwrap();
    assert_ne!(doc.simulation_key(&name).unwrap(), key);

    let fatigue = |values: Value| -> SimulationStudy {
        serde_json::from_value(json!({"name": "Life", "kind": "fatigue", "fatigue": values}))
            .unwrap()
    };
    let reversed = json!([{"cycles": 1e5, "type": "reversed"}]);
    let life = fatigue(json!({"study": name, "events": reversed, "frequency": 120}));
    doc.add_simulation_study(life).unwrap();
    assert!(doc.simulation_check("Life").unwrap().is_empty());
    let said = |doc: &mut Document<MockKernel>, values: Value| {
        doc.edit_simulation_study("Life", fatigue(values)).unwrap();
        doc.simulation_check("Life").unwrap().join("; ")
    };
    let far = said(
        &mut doc,
        json!({"study": name, "events": reversed, "frequency": 5000}),
    );
    assert_eq!(far, "the frequency is outside the range of Vibration1");
    let pulsing = said(
        &mut doc,
        json!({"study": name, "events": [{"cycles": 1e5, "type": "zero_to_full"}]}),
    );
    assert!(pulsing.contains("must be fully reversed"), "{pulsing}");
    let mut random = doc.simulation_study(&name).unwrap().clone();
    random.vibration = serde_json::from_value(json!({
        "shaking": {"type": "random", "direction": [0, 0, 1], "spectrum": [[20, 0.01], [500, 0.01]]}
    }))
    .unwrap();
    doc.edit_simulation_study(&name, random).unwrap();
    let shaken = said(&mut doc, json!({"study": name, "events": reversed}));
    assert!(shaken.contains("Vibration1 shakes at random"), "{shaken}");
}
