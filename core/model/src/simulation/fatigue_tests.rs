// SPDX-License-Identifier: MIT
//! Fatigue studies without a kernel (mitcad#6150): the file form and the
//! checks, a bar in tension by hand calculation, the materials' curves and
//! the refusals, and the document's side with the mock kernel.

use std::sync::Arc;

use mitcad_fea::Control;
use mitcad_fea::store::StoredResults;
use serde_json::{Value, json};

use super::fatigue::*;
use super::problem::{BodyInput, BodyMesh};
use super::tests::{FACES, block, steel, study};
use super::*;
use crate::Document;
use crate::document::{FatigueProgress, PreparedFatigue, SimulationResults};
use crate::kernel::Kernel;
use crate::material::{Material, MaterialChange, MaterialClass};
use crate::testing::MockKernel;

#[track_caller]
fn close(found: f64, wanted: f64, share: f64) {
    assert!(
        (found - wanted).abs() <= share * wanted.abs(),
        "{found} is not {wanted}"
    );
}

/// A bar pulled evenly along X with 100 MPa in the case Pull and pressed
/// with 50 MPa in the case Press.
fn bar(key: &str, cases: Value) -> Arc<StoredResults> {
    let slide =
        |name: &str, face: &str| json!({"name": name, "faces": [face], "type": "frictionless"});
    let push = |name: &str, pressure: f64| json!({"name": name, "faces": [FACES[1]], "type": "pressure", "pressure": pressure});
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Static1", "bodies": [{"body": "F1.b0"}],
        "supports": [slide("X", FACES[0]), slide("Y", FACES[2]), slide("Z", FACES[4])],
        "loads": [push("Tension", -100.0), push("Pressing", 50.0)],
        "load_cases": cases
    }))
    .unwrap();
    let body = BodyInput {
        name: "Bar".to_owned(),
        material: steel(),
        mesh: BodyMesh {
            mesh: block([50.0, 10.0, 10.0], [2, 1, 1]),
            faces: FACES.iter().map(|f| f.parse().unwrap()).collect(),
            face_aliases: Vec::new(),
            edges: Vec::new(),
            vertices: Vec::new(),
        },
    };
    Arc::new(
        solve_meshed(
            &study,
            key.to_owned(),
            vec![body],
            String::new(),
            &Control::none(),
        )
        .expect("solves"),
    )
}

fn pull_and_press() -> Value {
    json!([{"name": "Pull", "loads": [["Tension", 1.0]]},
           {"name": "Press", "loads": [["Pressing", 1.0]]}])
}

/// A metal with a round S-N curve: 400 MPa at 10³ cycles, 200 MPa at 10⁶,
/// its endurance limit.
fn metal(properties: Value) -> Material {
    let mut all = json!({
        "youngs_modulus": 210_000, "poissons_ratio": 0.3, "yield_strength": 450,
        "tensile_strength": 600, "endurance_limit": 200,
        "sn_curve": [[1000, 400], [1_000_000, 200]]
    });
    for (key, value) in properties.as_object().unwrap() {
        if value.is_null() {
            all.as_object_mut().unwrap().remove(key);
        } else {
            all[key] = value.clone();
        }
    }
    serde_json::from_value(json!({
        "id": "own", "name": "Shop metal", "class": "metal", "density": 7.85, "properties": all
    }))
    .unwrap()
}

/// The part as the specimen, with these load cycles.
fn plain(events: Value) -> StudyFatigue {
    serde_json::from_value(json!({
        "study": "Static1", "events": events, "finish": "polished", "loading": "bending",
        "reliability": 50
    }))
    .unwrap()
}

fn solved(values: &StudyFatigue, material: &Material, cases: Value) -> FatigueResults {
    let curve = body_curve(values, material).unwrap();
    solve_fatigue(values, "k".to_owned(), bar("s", cases), &[curve], None).unwrap()
}

#[test]
fn the_file_form_keeps_what_is_set() {
    let study: SimulationStudy = serde_json::from_value(json!({
        "name": "Fatigue1", "kind": "fatigue",
        "fatigue": {"study": "Static1", "events": [
            {"name": "Start", "cycles": 1e5, "type": "zero_to_full"},
            {"cycles": 20, "type": "history", "load_case": "Pull", "factors": [0, 1, -0.5, 0],
             "file": "road.csv"}
        ]}
    }))
    .unwrap();
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(
        written["fatigue"],
        json!({
            "study": "Static1",
            "events": [
                {"name": "Start", "cycles": 1e5, "type": "zero_to_full"},
                {"cycles": 20.0, "type": "history", "load_case": "Pull",
                 "factors": [0.0, 1.0, -0.5, 0.0], "file": "road.csv"}
            ],
            "criterion": "signed_von_mises", "mean_stress": "goodman", "finish": "machined",
            "loading": "axial", "reliability": 99.0, "notch": 1.0
        })
    );
    assert_eq!(
        serde_json::from_value::<SimulationStudy>(written).unwrap(),
        study
    );
    // A study of another kind is written as before.
    let other = serde_json::to_value(super::tests::study()).unwrap();
    assert!(other.get("fatigue").is_none());
    assert!(serde_json::from_value::<StudyFatigue>(json!({"reliability": 97})).is_err());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |values: Value| {
        let mut study = SimulationStudy::new("Fatigue1", Vec::new());
        study.kind = StudyKind::Fatigue;
        study.fatigue = serde_json::from_value(values).unwrap();
        study.check().unwrap_err()
    };
    let event = |event: Value| refused(json!({"study": "Static1", "events": [event]}));
    assert_eq!(
        event(json!({"cycles": 0, "type": "reversed"})),
        "Fatigue1: load cycles 1: the number of cycles must be above zero"
    );
    assert!(event(json!({"cycles": 9, "type": "ratio", "ratio": 1})).contains("under 1"));
    assert!(
        event(json!({"cycles": 9, "type": "between", "load_case": "A", "other": "A"}))
            .contains("two different")
    );
    assert!(
        event(json!({"cycles": 9, "type": "history", "factors": [1, 1]})).contains("never changes")
    );
    assert!(refused(json!({"study": "Fatigue1"})).contains("cannot name itself"));
    assert!(refused(json!({"diameter": 300})).contains("at most 254 mm"));
    assert!(refused(json!({"notch": 0.5})).contains("the notch factor"));
    let mut plain = study();
    plain.fatigue.study = "Static1".to_owned();
    assert_eq!(
        plain.check().unwrap_err(),
        "Bracket: only a fatigue study takes load cycles"
    );
    let mut bodies = study();
    bodies.kind = StudyKind::Fatigue;
    assert!(
        bodies
            .check()
            .unwrap_err()
            .contains("from its static study")
    );
}

/// The bar pulled evenly from 0 to 1300 MPa, its tensile strength 600 MPa:
/// the mean stress of 650 MPa alone breaks it, and the equivalent
/// alternating stress says the strength or more everywhere, not 0.
#[test]
fn a_bar_its_mean_stress_breaks_shows_its_strength_or_more() {
    let pull = |times: f64| json!([{"name": "Pull", "loads": [["Tension", times]]}]);
    let values = plain(json!([{"cycles": 1e4, "type": "zero_to_full"}]));
    let broken = solved(&values, &metal(json!({})), pull(13.0));
    let quantity = FatigueQuantity::EquivalentAlternatingStress;
    // On the surface: inside the bar nothing is counted.
    let shown = |results: &FatigueResults| -> Vec<f64> {
        let nodes = &results.source.mesh.nodes;
        let within = |p: &[f64; 3]| {
            [(p[0], 50.0), (p[1], 10.0), (p[2], 10.0)]
                .iter()
                .all(|(x, size)| *x > 1e-6 && *x < size - 1e-6)
        };
        let values = results.values(quantity).into_iter().zip(nodes);
        values
            .filter(|(_, p)| !within(p))
            .map(|(stress, _)| stress)
            .collect()
    };
    let everywhere = shown(&broken);
    assert!(everywhere.iter().all(|s| *s == 600.0), "{everywhere:?}");
    assert_eq!(broken.breaking_stress(), Some(600.0));
    assert_eq!(broken.numbers.verdict, "Breaks at the first load");
    // From 0 to 100 MPa: 50 / (1 - 50/600) by Goodman's line.
    let sound = solved(&values, &metal(json!({})), pull(1.0));
    assert_eq!(sound.breaking_stress(), None);
    for stress in shown(&sound) {
        close(stress, 50.0 / (1.0 - 50.0 / 600.0), 1e-6);
    }
}

/// The bar's stress is 100 MPa all over; the curve is scaled so that it is
/// over, on and under the endurance limit.
#[test]
fn a_bar_over_on_and_under_its_endurance_limit() {
    let reversed = |cycles: f64| plain(json!([{"cycles": cycles, "type": "reversed"}]));
    let scaled = |limit: f64| {
        metal(json!({"endurance_limit": limit,
                     "sn_curve": [[1000, 2.0 * limit], [1_000_000, limit]]}))
    };
    let only = || json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]);
    // 100 MPa on a curve from 400/3 to 200/3 MPa: N = 10³ (4/3)^(3/log 2).
    let life = 1e3 * (4.0f64 / 3.0).powf(3.0 / 2f64.log10());
    let over = solved(&reversed(1e5), &scaled(200.0 / 3.0), only());
    close(over.numbers.life.unwrap(), life, 0.01);
    close(over.numbers.damage, 1e5 / life, 0.01);
    assert_eq!(
        over.numbers.verdict,
        "Cracks after about 18 000 cycles, before the 100 000 asked for"
    );
    // The strength at 10⁵ cycles over the stress.
    close(
        over.numbers.safety_factor,
        (400.0 / 3.0) * 2f64.powf(-2.0 / 3.0) / 100.0,
        0.01,
    );
    let event = &over.numbers.bodies[0].events[0];
    close(event.amplitude, 100.0, 1e-6);
    assert!(event.mean.abs() < 1e-9);
    let life_field = over.values(FatigueQuantity::Life);
    assert_eq!(life_field.len(), over.source.mesh.nodes.len());
    close(
        life_field.iter().copied().fold(f64::INFINITY, f64::min),
        life,
        0.01,
    );
    // Asked for less than it lasts.
    let enough = solved(&reversed(5e3), &scaled(200.0 / 3.0), only());
    assert_eq!(
        enough.numbers.verdict,
        "Lasts the 5 000 cycles 3.5 times: a crack starts after about 18 000"
    );
    // On the limit (a hair over the solver's rounding) and under it.
    for limit in [100.0 * (1.0 + 1e-6), 150.0] {
        let stood = solved(&reversed(1e5), &scaled(limit), only());
        assert_eq!((stood.numbers.life, stood.numbers.damage), (None, 0.0));
        assert_eq!(
            stood.numbers.verdict,
            "Lasts the 100 000 cycles, and any number of them"
        );
        assert!(
            stood
                .values(FatigueQuantity::Life)
                .iter()
                .all(|life| *life == MOST_LIFE)
        );
        assert!(stood.numbers.safety_factor > 1.0);
    }
}

#[test]
fn the_mean_stress_lines_on_the_bar() {
    let only = || json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]);
    // From nothing to 100 MPa: 50 about 50.
    for (line, reversed) in [
        ("goodman", 50.0 / (1.0 - 50.0 / 600.0)),
        ("gerber", 50.0 / (1.0 - (50.0f64 / 600.0).powi(2))),
        ("soderberg", 50.0 / (1.0 - 50.0 / 450.0)),
        ("none", 50.0),
    ] {
        let mut values = plain(json!([{"cycles": 1e7, "type": "zero_to_full"}]));
        let line = json!({"study": "Static1", "mean_stress": line});
        values.mean_stress = serde_json::from_value::<StudyFatigue>(line)
            .unwrap()
            .mean_stress;
        let found = solved(&values, &metal(json!({})), only());
        let event = &found.numbers.bodies[0].events[0];
        close(event.reversed.unwrap(), reversed, 0.01);
        close(event.mean, 50.0, 0.01);
    }
}

/// A shear stress read by the largest principal stress counts against the
/// strengths in shear: 0.67 of the tensile strength and 0.577 of the yield
/// strength (Shigley, eqs. 6-58 and 5-21).
#[test]
fn a_twisting_load_counts_by_the_strengths_in_shear() {
    let only = || json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]);
    for (criterion, line, strength) in [
        ("largest_principal", "goodman", 0.67 * 600.0),
        ("largest_principal", "soderberg", 0.577 * 450.0),
        ("signed_von_mises", "goodman", 600.0),
    ] {
        let mut values = plain(json!([{"cycles": 1e7, "type": "zero_to_full"}]));
        let set: StudyFatigue = serde_json::from_value(json!({
            "study": "Static1", "mean_stress": line, "criterion": criterion, "loading": "torsion"
        }))
        .unwrap();
        (values.criterion, values.mean_stress) = (set.criterion, set.mean_stress);
        values.loading = set.loading;
        let found = solved(&values, &metal(json!({})), only());
        let event = &found.numbers.bodies[0].events[0];
        close(
            event.reversed.unwrap(),
            50.0 / (1.0 - 50.0 / strength),
            0.01,
        );
    }
}

#[test]
fn events_between_cases_and_from_a_history_add_up() {
    // Pulled with 100 MPa and pressed with 50: 75 about 25. The history
    // goes the same way by factors of the pull, twice each pass.
    let values = plain(json!([
        {"name": "Both ways", "cycles": 1000, "type": "between", "load_case": "Pull",
         "other": "Press"},
        {"name": "Road", "cycles": 500, "type": "history", "load_case": "Pull",
         "factors": [1, -0.5, 1, -0.5, 1]}
    ]));
    let weak = metal(json!({"endurance_limit": 50, "sn_curve": [[1000, 100], [1_000_000, 50]]}));
    let found = solved(&values, &weak, pull_and_press());
    let events = &found.numbers.bodies[0].events;
    let reversed = 75.0 / (1.0 - 25.0 / 600.0);
    let life = 1e3 * (100.0f64 / reversed).powf(3.0 / 2f64.log10());
    for event in events {
        close(event.amplitude, 75.0, 0.01);
        close(event.mean, 25.0, 0.01);
        close(event.damage, 1000.0 / life, 0.01);
    }
    close(found.numbers.damage, 2000.0 / life, 0.01);
    assert_eq!(found.numbers.cycles, 1500.0);
    // One event's case is not there; which one repeats is not said.
    let lost = plain(json!([{"cycles": 1, "type": "reversed", "load_case": "Twist"}]));
    let cases = ["Pull".to_owned(), "Press".to_owned()];
    assert!(
        lost.events_of(&cases)
            .unwrap_err()
            .contains("no load case Twist")
    );
    let unsaid = plain(json!([{"cycles": 1, "type": "reversed"}]));
    assert!(unsaid.events_of(&cases).unwrap_err().contains("choose"));
    assert!(unsaid.events_of(&cases[..1]).is_ok());
}

/// A curve measured from 250 MPa at 10⁵ cycles to 200 at 10⁷: by hand 290
/// MPa is stood for 4675 cycles, 20 times outside what was measured, though
/// the curve drawn on to 10³ cycles is at 312 MPa there.
#[test]
fn a_stress_over_the_first_measured_point_is_said() {
    let reversed = plain(json!([{"cycles": 100, "type": "reversed"}]));
    let said = |stress: f64| {
        // The bar has 100 MPa: the curve is scaled instead.
        let scale = 100.0 / stress;
        let own = metal(json!({"endurance_limit": null,
            "sn_curve": [[1e5, 250.0 * scale], [1e7, 200.0 * scale]]}));
        let only = json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]);
        let numbers = solved(&reversed, &own, only).numbers;
        let warned = numbers
            .warnings
            .iter()
            .any(|w| w.contains("over the first point of the S-N curve"));
        (numbers.life.unwrap(), warned)
    };
    let (life, warned) = said(290.0);
    close(life, 4675.0, 0.01);
    assert!(warned);
    assert!(!said(240.0).1);
}

/// What the results leave out names the load that stays on and the choice
/// for it, as the Load Cycles panel does.
#[test]
fn a_load_that_stays_on_is_said() {
    assert!(LIMITS.iter().any(|limit| {
        limit.contains("one that stays on in use") && limit.contains("Between Two Load Cases")
    }));
}

/// Pulled to 100 MPa and let go, pressed to 50 MPa and let go: taking turns
/// it is one cycle of 75 MPa about 25, by hand, and it is said.
#[test]
fn rows_that_take_turns_make_one_cycle_and_it_is_said() {
    let weak = metal(json!({"endurance_limit": 50, "sn_curve": [[1000, 100], [1_000_000, 50]]}));
    let rows = plain(json!([
        {"name": "Start", "cycles": 1000, "type": "zero_to_full", "load_case": "Pull"},
        {"name": "Brake", "cycles": 1000, "type": "zero_to_full", "load_case": "Press"}
    ]));
    let found = solved(&rows, &weak, pull_and_press());
    let life = 1e3 * (100.0f64 / (75.0 / (1.0 - 25.0 / 600.0))).powf(3.0 / 2f64.log10());
    close(found.numbers.damage, 1000.0 / life, 0.01);
    let body = &found.numbers.bodies[0];
    let together = body.together.as_ref().unwrap();
    assert_eq!(together.names, ["Start", "Brake"]);
    close(together.amplitude, 75.0, 0.01);
    close(together.mean, 25.0, 0.01);
    close(body.events[0].amplitude, 50.0, 0.01);
    let shares: f64 = body.events.iter().map(|e| e.damage).sum();
    close(shares, found.numbers.damage, 1e-9);
    assert!(
        found.numbers.warnings[0]
            .contains("Start and Brake count as taking turns. The stress amplitude from one to the other is 75 MPa"),
        "{:?}",
        found.numbers.warnings
    );
    // One row says nothing of turns.
    let mut one = rows.clone();
    one.events.truncate(1);
    let alone = solved(&one, &weak, pull_and_press());
    assert!(alone.numbers.bodies[0].together.is_none() && alone.numbers.warnings.is_empty());
}

#[test]
fn a_steels_curve_is_estimated_and_marked() {
    let values = StudyFatigue {
        study: "Static1".to_owned(),
        events: plain(json!([{"cycles": 1e6, "type": "reversed"}])).events,
        ..StudyFatigue::default()
    };
    let bare = json!({"sn_curve": null, "endurance_limit": null});
    let curve = body_curve(&values, &metal(bare.clone())).unwrap();
    assert!(curve.curve.estimated());
    // 0.5 · 600 MPa, machined 0.759, axial 0.85, 99 % 0.814.
    assert_eq!(curve.curve.limit(), Some(300.0));
    close(curve.part.limit().unwrap(), 157.4, 0.005);
    let found = solved(
        &values,
        &metal(bare),
        json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]),
    );
    assert!(found.numbers.warnings[0].contains("estimated"));
    // Iowa State University's ME 325, lecture 24: 0.75 of the
    // tensile strength at 10³ cycles for 0.9 to 0.77, and 0.70 for 0.85 at
    // the limit.
    let lower = |w: &String| w.contains("pulled and pushed") && w.contains("17 % less");
    assert!(found.numbers.warnings.iter().any(lower));
    // Measured austenitic stainless steels: 0.45 ± 0.04 of the tensile
    // strength (Total Materia, "Fatigue of Metals: Part Three").
    let austenitic = |w: &String| w.contains("austenitic");
    assert!(!found.numbers.warnings.iter().any(austenitic));
    let mut stainless =
        metal(json!({"sn_curve": null, "endurance_limit": null, "youngs_modulus": 193_000}));
    stainless.density = 8.0;
    let pull = json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]);
    let found = solved(&values, &stainless, pull.clone());
    assert!(found.numbers.warnings.iter().any(austenitic));
    // Not with a measured limit.
    stainless.properties.endurance_limit = Some(240.0);
    let found = solved(&values, &stainless, pull);
    assert!(!found.numbers.warnings.iter().any(austenitic));
    // The material's own curve is not estimated; the finish is told to be
    // a steel's.
    let own = solved(
        &values,
        &metal(json!({})),
        json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]),
    );
    assert!(!own.numbers.bodies[0].curve.estimated);
    assert!(!own.numbers.warnings.iter().any(lower));
    assert!(own.numbers.warnings[0].contains("surface finish"));
    // Its own endurance limit with an estimated line.
    let limited = metal(json!({"sn_curve": null}));
    let curve = body_curve(&values, &limited).unwrap();
    assert_eq!(
        (curve.curve.limit(), curve.curve.estimated()),
        (Some(200.0), true)
    );
}

#[test]
fn a_body_without_a_curve_is_refused_in_words() {
    let values = StudyFatigue::default();
    let refused = |material: &Material| body_curve(&values, material).unwrap_err();
    let mut light = metal(json!({"sn_curve": null, "youngs_modulus": 69_000}));
    light.density = 2.7;
    assert!(refused(&light).contains("estimated for steels only"));
    let mut plastic = metal(json!({}));
    plastic.class = Some(MaterialClass::Plastic);
    assert!(refused(&plastic).contains("is not a metal"));
    let bare = metal(json!({"sn_curve": null, "tensile_strength": null}));
    assert!(refused(&bare).contains("no tensile strength"));
    let short = metal(json!({"sn_curve": [[1000, 400]]}));
    assert!(refused(&short).contains("two points"));
    // A measured curve still needs what the finish and the mean stress
    // count by.
    let measured = metal(json!({"tensile_strength": null}));
    assert!(refused(&measured).contains("surface finish"));
    let polished = StudyFatigue {
        finish: mitcad_fea::fatigue::Finish::Polished,
        ..StudyFatigue::default()
    };
    assert!(
        body_curve(&polished, &measured)
            .unwrap_err()
            .contains("mean stress")
    );
}

#[test]
fn a_stress_over_the_yield_strength_is_said() {
    let values = plain(json!([{"cycles": 10, "type": "reversed"}]));
    let soft = metal(json!({"yield_strength": 80}));
    let found = solved(
        &values,
        &soft,
        json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]),
    );
    assert!(
        found
            .numbers
            .warnings
            .iter()
            .any(|w| w.contains("over the yield strength of 80 MPa")),
        "{:?}",
        found.numbers.warnings
    );
}

/// First-cycle yielding beside the fatigue (Shigley, eq. 6-43: Sy over
/// σa + σm): a soft steel pulled from nothing to 100 MPa yields at 207/100
/// of the load, long before its fatigue factor of
/// 1 / (50/317.5 + 50/517); a hard one is limited by the fatigue.
#[test]
fn a_part_that_yields_before_its_fatigue_factor_says_so() {
    let values = plain(json!([{"cycles": 10_000, "type": "zero_to_full"}]));
    let cases = || json!([{"name": "Pull", "loads": [["Tension", 1.0]]}]);
    let soft = metal(json!({"yield_strength": 207, "tensile_strength": 517}));
    let found = solved(&values, &soft, cases()).numbers;
    let strength = 400.0 * 2f64.powf(-1.0 / 3.0);
    close(
        found.safety_factor,
        1.0 / (50.0 / strength + 50.0 / 517.0),
        0.01,
    );
    close(found.bodies[0].yield_safety_factor.unwrap(), 2.07, 0.01);
    let yields = |numbers: &FatigueNumbers| {
        numbers
            .warnings
            .iter()
            .any(|w| w.contains("yields when the loads grow 2.1 times"))
    };
    assert!(yields(&found), "{:?}", found.warnings);
    let hard = solved(&values, &metal(json!({})), cases()).numbers;
    close(hard.bodies[0].yield_safety_factor.unwrap(), 4.5, 0.01);
    assert!(hard.warnings.is_empty(), "{:?}", hard.warnings);
}

/// The document's side: a study named by its type, its problems, its
/// results from the static study's, and out of date with it.
#[test]
fn the_document_keeps_a_fatigue_study() {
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

    let mut fatigue = SimulationStudy::new("", Vec::new());
    fatigue.kind = StudyKind::Fatigue;
    let name = doc.add_simulation_study(fatigue).unwrap();
    assert_eq!(name, "Fatigue1");
    assert_eq!(
        doc.simulation_check(&name).unwrap(),
        [
            "the study has no load cycles",
            "choose the static study whose loads repeat"
        ]
    );
    let mut lost = doc.simulation_study(&name).unwrap().clone();
    lost.fatigue.study = "Static1".to_owned();
    assert_eq!(
        doc.edit_simulation_study(&name, lost)
            .unwrap_err()
            .to_string(),
        "Fatigue1: there is no static study Static1"
    );

    let source: SimulationStudy = serde_json::from_value(json!({
        "name": "Static1", "bodies": [{"body": body}],
        "supports": [{"name": "Wall", "faces": [faces[0]], "type": "fixed"}],
        "loads": [{"name": "Tension", "faces": [faces[1]], "type": "pressure", "pressure": -100}]
    }))
    .unwrap();
    doc.add_simulation_study(source).unwrap();
    let mut set = doc.simulation_study(&name).unwrap().clone();
    set.fatigue.study = "Static1".to_owned();
    set.fatigue.events = plain(json!([{"cycles": 1e5, "type": "reversed"}])).events;
    doc.edit_simulation_study(&name, set).unwrap();
    // Its bodies are the default steel's, whose curve is estimated.
    assert!(doc.simulation_check(&name).unwrap().is_empty());
    assert!(doc.current_fatigue_results(&name, None).unwrap().is_none());
    assert!(matches!(
        doc.prepare_simulation_solve(&name, None),
        Err(e) if e.to_string().contains("static study's results")
    ));

    // The static study solved: the fatigue study counts on its results.
    let key = doc.simulation_key("Static1").unwrap();
    let solved = doc.simulation_study("Static1").unwrap().identity.id();
    doc.side_cache::<SimulationResults>()
        .put(solved, bar(&key, json!([])));
    // Not before its own Solve (mitcad#7414).
    assert!(doc.current_fatigue_results(&name, None).unwrap().is_none());
    let Ok(PreparedFatigue::Job(job)) = doc.prepare_fatigue_solve(&name, None) else {
        panic!("a job");
    };
    assert_eq!(job.progress(), FatigueProgress::Fatigue);
    let report = job.run().unwrap();
    assert_eq!(job.progress(), FatigueProgress::Done);
    assert_eq!(report.results.numbers.source, "Static1");
    assert!(report.results.numbers.bodies[0].curve.estimated);
    assert!(matches!(
        doc.prepare_fatigue_solve(&name, None),
        Ok(PreparedFatigue::Current(_))
    ));
    let fatigue_key = doc.simulation_key(&name).unwrap();
    assert_eq!(report.results.numbers.key, fatigue_key);

    // A renamed static study is followed.
    let mut renamed = doc.simulation_study("Static1").unwrap().clone();
    renamed.name = "Bracket load".to_owned();
    doc.edit_simulation_study("Static1", renamed).unwrap();
    assert_eq!(
        doc.simulation_study(&name).unwrap().fatigue.study,
        "Bracket load"
    );

    // Another load, or another curve of the material, and they are not.
    let before = doc.simulation_key(&name).unwrap();
    let mut heavier = doc.simulation_study("Bracket load").unwrap().clone();
    heavier.loads[0].kind = LoadSpec::Pressure {
        pressure: -120.0,
        liquid: None,
    };
    doc.edit_simulation_study("Bracket load", heavier).unwrap();
    let changed = doc.simulation_key(&name).unwrap();
    assert_ne!(changed, before);
    let curve: MaterialChange = serde_json::from_value(json!({
        "id": "steel", "based_on": "steel",
        "properties": {"sn_curve": [[1000, 300], [1_000_000, 150]]}
    }))
    .unwrap();
    doc.create_material(&curve).unwrap();
    assert_ne!(doc.simulation_key(&name).unwrap(), changed);

    // A static study that is gone is told.
    doc.delete_simulation_study("Bracket load").unwrap();
    assert_eq!(
        doc.simulation_check(&name).unwrap(),
        ["there is no static study Bracket load"]
    );
    assert!(doc.simulation_key(&name).is_err());
}
