// SPDX-License-Identifier: MIT
//! Pump studies without a kernel (mitcad#6075): the file form, the checks
//! and the keys; a built impeller's triangles read, calculated and kept in
//! the results folder; and the document's side with the mock kernel, whose
//! bodies are no impeller.

use mitcad_pump::Control;
use mitcad_tetmesh::Triangulation;
use mitcad_vec3 as v3;
use serde_json::json;

use super::blades::BladeSurface;
use super::cache::ResultsFolder;
use super::pump::*;
use super::tests::study;
use super::*;
use crate::Document;
use crate::document::PreparedPump;
use crate::testing::{MockKernel, unique_temp_dir};
use crate::transform::Transform;

/// The pump crate's own built impellers.
#[path = "../../../pump/tests/pump/support.rs"]
#[allow(dead_code)]
mod built;

fn pump_study() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Pump1", "kind": "pump", "bodies": [{"body": "F3.b0"}],
        "pump": {"rotation_speed": 2950}
    }))
    .unwrap()
}

/// The impeller of the pump crate's first measured pump (62 and 213 mm, 5
/// blades from 25° to 30°), its axis moved to x = 30, y = −20.
fn surface(open: bool) -> BladeSurface {
    let mut impeller = built::Built::new(5, [62.0, 16.0, 25.0], [213.0, 7.5, 30.0], 5.0);
    impeller.open = open;
    let bodies: Vec<Triangulation> = impeller
        .bodies()
        .into_iter()
        .map(|body| Triangulation {
            faces: vec![0; body.triangles.len()],
            points: body
                .points
                .iter()
                .map(|p| [p[0] + 30.0, p[1] - 20.0, p[2]])
                .collect(),
            triangles: body.triangles,
        })
        .collect();
    BladeSurface::of(&bodies, &[])
}

pub(super) fn solved(values: &StudyPump, open: bool) -> PumpResults {
    let impeller =
        read_study_impeller(values, &surface(open), &Control::none()).expect("an impeller");
    solve_pump(values, "0a1b".to_owned(), &impeller, &Control::none()).expect("solved")
}

#[track_caller]
fn near(got: f64, want: f64, tolerance: f64) {
    assert!((got - want).abs() <= tolerance, "{got} instead of {want}");
}

#[test]
fn the_file_form_keeps_what_is_set() {
    let study = pump_study();
    study.check().unwrap();
    let written = serde_json::to_value(&study).unwrap();
    assert_eq!(
        written["pump"],
        json!({"rotation_speed": 2950.0, "liquid": {"type": "water", "temperature": 20.0},
               "ring_gap": 0.25, "roughness": 0.05})
    );
    assert_eq!(
        serde_json::from_value::<SimulationStudy>(written).unwrap(),
        study
    );
    let other: StudyPump = serde_json::from_value(json!({
        "liquid": {"type": "other", "density": 0.8772, "viscosity": 45}, "throat_area": 642
    }))
    .unwrap();
    let liquid = other.liquid().unwrap();
    near(liquid.density, 877.2, 1e-9);
    near(liquid.viscosity, 45e-6, 1e-15);
    // A study of another kind is written as before.
    let plain = serde_json::to_value(super::tests::study()).unwrap();
    assert!(plain.get("pump").is_none());
}

#[test]
fn checks_refuse_in_words() {
    let refused = |values: serde_json::Value| {
        let mut study = pump_study();
        study.pump = serde_json::from_value(values).unwrap();
        study.check().unwrap_err()
    };
    assert_eq!(
        refused(json!({"rotation_speed": -1})),
        "Pump1: the rotation speed must be from 0 to 100000 rpm"
    );
    assert_eq!(
        refused(json!({"ring_gap": 0})),
        "Pump1: the ring gap must be positive"
    );
    assert_eq!(
        refused(json!({"roughness": -0.1})),
        "Pump1: the roughness must not be negative"
    );
    assert_eq!(
        refused(json!({"throat_area": 0})),
        "Pump1: the throat area must be positive"
    );
    // Ice, steam and an oil thicker than the method was compared with.
    refused(json!({"liquid": {"type": "water", "temperature": -5}}));
    refused(json!({"liquid": {"type": "water", "temperature": 120}}));
    refused(json!({"liquid": {"type": "other", "density": 0.9, "viscosity": 500}}));
    assert!(
        refused(json!({"axis": {"origin": [0, 0, 0], "direction": [0, 0, 0]}}))
            .contains("its axis needs")
    );
    let mut plain = study();
    plain.pump.rotation_speed = 100.0;
    assert_eq!(
        plain.check().unwrap_err(),
        "Bracket: only a pump study takes a pump's operating point"
    );
}

#[test]
fn the_keys_follow_what_changes_the_numbers() {
    let values = pump_study().pump;
    let still = Transform::IDENTITY;
    let mut moved = still;
    moved.translation[0] = 1.0;
    let key = |values: &StudyPump, body| pump_key(values, &[body]);
    let first = key(&values, (7, still));
    assert_eq!(first, key(&values, (7, still)));
    assert_ne!(first, key(&values, (8, still)));
    assert_ne!(first, key(&values, (7, moved)));
    let mut other = values.clone();
    other.throat_area = Some(642.0);
    assert_ne!(first, key(&other, (7, still)));
    // The impeller is read once for every operating point.
    let read = |values: &StudyPump| impeller_key(values, &[(7, still)]);
    assert_eq!(read(&values), read(&other));
    other.axis = Some(AxisSpec {
        origin: [0.0; 3],
        direction: [0.0, 0.0, 1.0],
    });
    assert_ne!(read(&values), read(&other));
}

/// Bodies without round faces: the axis found, the impeller's numbers as it
/// was built, the results as those numbers give them, kept in the folder.
#[test]
fn an_impeller_is_read_calculated_and_kept() {
    let values = pump_study().pump;
    let results = solved(&values, false);
    let i = &results.impeller;
    assert_eq!(i.blades, 5);
    assert_eq!(i.shroud, Shroud::Closed);
    // The blades trail as they go out: seen from the suction side (+Z) it
    // turns clockwise.
    assert_eq!(i.rotation, Some(Rotation::Clockwise));
    assert!(v3::dot(i.suction, [0.0, 0.0, 1.0]) > 0.999_99);
    let off = v3::cross(v3::sub(i.axis.origin, [30.0, -20.0, 0.0]), i.axis.direction);
    assert!(v3::norm(off) < 0.05, "{:?}", i.axis);
    for (edge, [diameter, width, angle]) in [
        (i.inlet, [62.0, 16.0, 25.0]),
        (i.outlet, [213.0, 7.5, 30.0]),
    ] {
        near(edge.diameter, diameter, 0.01 * diameter);
        near(edge.width, width, 0.02 * width);
        near(edge.angle, angle, 1.0);
        near(edge.thickness, 5.0, 0.15);
    }

    // The same as the numbers it was built with give.
    let impeller = mitcad_pump::Impeller {
        blades: 5,
        inlet: built::edge(62.0, 16.0, 25.0, 5.0),
        outlet: built::edge(213.0, 7.5, 30.0, 5.0),
        eye_diameter: 63.24e-3,
        hub_diameter: 0.0,
        blade_length: None,
        blade_start: None,
    };
    let pump = mitcad_pump::Pump::of_impeller(
        impeller,
        built::rpm(2950.0),
        values.liquid().unwrap(),
        i.ring_diameter * 1e-3,
        0.25e-3,
        0.05e-3,
    );
    let known = mitcad_pump::solve(&pump, &Control::none()).unwrap();
    let best = &results.best;
    near(
        best.flow,
        3600.0 * known.best.flow,
        0.06 * 3600.0 * known.best.flow,
    );
    near(best.head, known.best.head, 0.03 * known.best.head);
    near(best.efficiency, 100.0 * known.best.efficiency, 1.5);
    // Its own numbers agree: P = ρ g Q H / η = ω T.
    let useful = results.density * 1e3 * mitcad_pump::GRAVITY * best.flow / 3600.0 * best.head;
    near(useful / best.shaft_power, best.efficiency / 100.0, 1e-9);
    near(
        best.torque * built::rpm(2950.0),
        best.shaft_power,
        1e-9 * best.shaft_power,
    );
    assert!(best.flow_low < best.flow && best.flow < best.flow_high);
    assert!(results.npsh.low < results.npsh.high);
    assert_eq!(results.casing.from, CasingSource::Assumed);

    // The arrows: straight in and 2° flatter than the blade, out with the
    // rotation.
    let (inlet, outlet) = (&results.inlet, &results.outlet);
    near(inlet.absolute_angle, 90.0, 1e-9);
    near(inlet.blade_angle - inlet.relative_angle, 2.0, 1e-3);
    near(v3::norm(outlet.absolute), outlet.absolute_speed, 1e-9);
    assert!(outlet.absolute_speed < outlet.blade_speed);
    let radius = |at: v3::Vec3| (at[0] - 30.0).hypot(at[1] + 20.0);
    assert!(radius(inlet.at) < 45.0 && radius(outlet.at) > 95.0);
    // Clockwise seen from +Z: against the right hand about it.
    let turn = v3::cross(
        v3::sub(outlet.at, [30.0, -20.0, outlet.at[2]]),
        outlet.absolute,
    );
    assert!(turn[2] < 0.0, "{turn:?}");

    let folder = ResultsFolder::new(unique_temp_dir("pump-cache"));
    assert_eq!(folder.read_light::<PumpResults>("0a1b").unwrap(), None);
    let path = folder.write_light(&results).unwrap();
    assert!(path.ends_with("0a1b.pump.json"));
    assert_eq!(
        folder.read_light::<PumpResults>("0a1b").unwrap(),
        Some(results)
    );
    assert_eq!(folder.files().unwrap().len(), 1);
    assert_eq!(folder.clear().unwrap(), 1);
}

#[test]
fn doubtful_numbers_are_told() {
    let mut values = pump_study().pump;
    let told =
        |results: &PumpResults, words: &str| results.warnings.iter().any(|w| w.contains(words));
    let results = solved(&values, true);
    assert_eq!(results.impeller.shroud, Shroud::Open);
    assert!(told(&results, "no shroud"), "{:?}", results.warnings);
    assert!(told(&results, "casing is assumed"));
    assert!(results.impeller.notes[0].starts_with("No wear ring"));
    values.throat_area = Some(642.0);
    values.liquid = StudyLiquid::Other {
        density: 0.8772,
        viscosity: 45.0,
    };
    let results = solved(&values, false);
    assert_eq!(results.casing.from, CasingSource::Given);
    near(results.casing.throat_area, 642.0, 1e-9);
    assert!(!told(&results, "casing is assumed"));
    assert!(told(&results, "Liquids thicker than water"));
    assert!(!told(&results, "far from the"));
    // Four times the suiting throat (486 mm² for this impeller).
    values.liquid = StudyLiquid::default();
    values.throat_area = Some(2000.0);
    let results = solved(&values, false);
    assert!(
        told(&results, "mm² that suits this impeller"),
        "{:?}",
        results.warnings
    );
}

/// The accuracy told is that of the numbers shown, the shaft power's with
/// it: pump D with 7 blades comes out 12.7 points and 32 % too low, pump F
/// without its throat 25.5 points and 27 % too high (the pump crate's
/// `measured.rs` holds these ranges).
#[test]
fn the_accuracy_told_is_that_of_the_numbers_shown() {
    let limits = LIMITS.join(" ");
    for told in [
        "between 13 points too low and 9 points too high",
        "26 points too high",
        "shaft power at the best flow came out between a third too low and a quarter too high",
        "still grows at larger flows",
        // Pumps D, E and G toward low flow; G's own table 11 % at 0.64.
        "head was up to 20 % lower than the curve",
        // A second ring like the first: pumps G, I and D with 6 blades.
        "balance holes has another behind it",
    ] {
        assert!(limits.contains(told), "{told}");
    }
}

/// The document's side: a study named by its type, its problem, a body that
/// is no impeller refused in words, a cancelled job.
#[test]
fn the_document_keeps_a_pump_study() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 100, "width": 20, "height": 10, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let body = StudyBody {
        body: doc.bodies()[0].uid,
        occurrence: Default::default(),
    };
    let mut study = SimulationStudy::new("", vec![body]);
    study.kind = StudyKind::Pump;
    let name = doc.add_simulation_study(study).unwrap();
    assert_eq!(name, "Pump1");
    assert_eq!(
        doc.simulation_check(&name).unwrap(),
        ["the rotation speed is not set"]
    );
    let before = doc.simulation_key(&name).unwrap();
    let mut faster = doc.simulation_study(&name).unwrap().clone();
    faster.pump.rotation_speed = 2950.0;
    doc.edit_simulation_study(&name, faster).unwrap();
    assert!(doc.simulation_check(&name).unwrap().is_empty());
    assert_ne!(doc.simulation_key(&name).unwrap(), before);
    let why = doc.simulation_impeller(&name).unwrap_err().to_string();
    // The bodies are read in the job (mitcad#6426), refused as here.
    doc.kernel().mesh_tolerances.borrow_mut().clear();
    let prepare = || match doc.prepare_pump_solve(&name, None) {
        Ok(PreparedPump::Job(job)) => job,
        _ => panic!("a job"),
    };
    assert_eq!(prepare().run().unwrap_err(), why);
    let job = prepare();
    assert!(doc.kernel().mesh_tolerances.borrow().is_empty());
    assert_eq!(job.progress(), None);
    job.cancel();
    assert_eq!(
        job.run().unwrap_err(),
        format!("{name}: {}", mitcad_pump::PumpError::Cancelled)
    );
    assert!(doc.pump_results(&name).is_none());
    // The finite element solve is not for it.
    assert!(matches!(
        doc.prepare_simulation_solve(&name, None),
        Err(e) if e.to_string().contains("without a mesh")
    ));
    assert!(doc.simulation_impeller("Pump2").is_err());
}
