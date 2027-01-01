// SPDX-License-Identifier: MIT
//! Aerodynamics studies without a kernel (mitcad#6073): the file form, the
//! checks and the keys; a modelled glider's triangles read, balanced,
//! calculated and kept in the results folder; the values typed over the
//! ones read; and the document's side with the mock kernel, whose bodies
//! are no aircraft.

use mitcad_aero::{Control, ControlKind, Role};
use mitcad_airfoil::Outline;
use mitcad_vec3::{self as v3, Vec3};
use serde_json::json;

use super::aerodynamics::*;
use super::aircraft_load::{self, AppliedAircraft, SharedSurface};
use super::cache::ResultsFolder;
use super::*;
use crate::Document;
use crate::analysis::PhysicalProperties;
use crate::document::{AircraftSkin, PreparedAerodynamics};
use crate::testing::{MockKernel, unique_temp_dir};
use crate::transform::Transform;

/// The aerodynamics crate's own modelled wings.
#[path = "../../../aero/tests/aero/loft.rs"]
#[allow(dead_code)]
mod modelled;

use modelled::{Rib, loft, rib};

/// A glider of 1.6 m: a wing in two halves, a tailplane with its elevator
/// as a body behind a gap, a fin, and a box as its battery. In the
/// design it flies along -x, its middle at y = 50.
pub(super) fn glider() -> SimulationStudy {
    serde_json::from_value(json!({
        "name": "Aerodynamics1", "kind": "aerodynamics",
        "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}, {"body": "F3.b0"},
                   {"body": "F4.b0"}, {"body": "F5.b0"}, {"body": "F6.b0"}],
        "aerodynamics": {
            "surfaces": [
                {"name": "Wing", "role": "wing", "bodies": [{"body": "F1.b0"}, {"body": "F2.b0"}]},
                {"name": "Tailplane", "role": "tailplane", "bodies": [{"body": "F3.b0"}]},
                {"name": "Fin", "role": "fin", "bodies": [{"body": "F5.b0"}]}
            ],
            "controls": [
                {"name": "Elevator", "kind": "elevator", "surface": "Tailplane",
                 "bodies": [{"body": "F4.b0"}]},
                {"name": "Ailerons", "kind": "aileron", "surface": "Wing",
                 "from": 0.55, "to": 0.95, "hinge": 0.75}
            ]
        }
    }))
    .unwrap()
}

/// The same study with every section by one source.
fn all_by(source: Source, mut study: SimulationStudy) -> SimulationStudy {
    for surface in &mut study.aerodynamics.surfaces {
        surface.section_source = Some(source);
    }
    study
}

/// All by the estimate, whose curves are smooth: for what holds whatever
/// the sections are.
pub(super) fn estimated(study: SimulationStudy) -> SimulationStudy {
    all_by(Source::Estimate, study)
}

fn weight(mass: f64, center: Vec3, moment: f64) -> Option<PhysicalProperties> {
    Some(PhysicalProperties {
        volume: 1.0,
        area: 1.0,
        mass,
        center_of_mass: center,
        inertia: [[moment, 0.0, 0.0], [0.0, moment, 0.0], [0.0, 0.0, moment]],
        principal_moments: [moment; 3],
        principal_axes: GLOBAL_AXES,
    })
}

/// The bodies of [`glider`].
pub(super) fn bodies() -> Vec<AircraftBody> {
    let wing = Outline::naca4(0.04, 0.4, 0.10);
    let thin = Outline::naca4(0.0, 0.4, 0.09);
    let rise = 5.0_f64.to_radians();
    let ribs = [
        rib([0.0, 0.0, 0.0], 200.0, 2.0),
        rib([0.0, 400.0, 400.0 * rise.tan()], 200.0, 2.0),
        rib([30.0, 800.0, 800.0 * rise.tan()], 140.0, 2.0),
    ];
    let right = loft(&wing, &ribs, rise, false);
    let left = modelled::mirrored(&right);
    let piece = |from: f64, to: f64| {
        let ribs = [-250.0, 250.0].map(|y| Rib {
            from,
            to,
            ..rib([650.0, y, 20.0], 100.0, 0.0)
        });
        loft(&thin, &ribs, 0.0, false)
    };
    let fin = [
        rib([630.0, 0.0, 20.0], 130.0, 0.0),
        rib([690.0, 0.0, 200.0], 80.0, 0.0),
    ];
    let fin = loft(&thin, &fin, 0.0, true);
    let body = |name: &str, solid, properties| AircraftBody {
        name: name.to_owned(),
        solid,
        properties,
        has_material: true,
        reference: false,
    };
    let mut all = vec![
        body("Left", left, weight(0.12, [85.0, -370.0, 32.0], 6000.0)),
        body("Right", right, weight(0.12, [85.0, 370.0, 32.0], 6000.0)),
        body(
            "Tail",
            piece(0.0, 0.69),
            weight(0.02, [685.0, 0.0, 20.0], 400.0),
        ),
        body(
            "Elevator",
            piece(0.71, 1.0),
            weight(0.01, [735.0, 0.0, 20.0], 200.0),
        ),
        body("Fin", fin, weight(0.01, [710.0, 0.0, 90.0], 30.0)),
        body(
            "Battery",
            Default::default(),
            weight(0.32, [-10.0, 0.0, 0.0], 100.0),
        ),
    ];
    for body in &mut all {
        for p in &mut body.solid.points {
            p[1] += 50.0;
        }
        if let Some(p) = &mut body.properties {
            p.center_of_mass[1] += 50.0;
        }
    }
    all
}

fn read(study: &SimulationStudy) -> ReadAircraft {
    read_aircraft(study, &bodies(), &Control::none()).expect("an aircraft")
}

fn solved(study: &SimulationStudy) -> AerodynamicsResults {
    let aircraft = read(study);
    let balance = balance(study, &bodies(), &aircraft.frame, 1.6);
    solve_aerodynamics(
        &study.aerodynamics,
        "0a1b".to_owned(),
        &aircraft,
        &balance,
        &Control::none(),
    )
    .expect("solved")
    .0
}

#[test]
fn checks_refuse_in_words() {
    let refused = |change: &dyn Fn(&mut StudyAerodynamics)| {
        let mut study = glider();
        change(&mut study.aerodynamics);
        study.check().unwrap_err()
    };
    let told = |change: &dyn Fn(&mut StudyAerodynamics), wanted: &str| {
        assert_eq!(refused(change), format!("Aerodynamics1: {wanted}"));
    };
    told(
        &|a| a.fuselage = a.surfaces[0].bodies.clone(),
        "the fuselage: body F1.b0 is already another part of the aircraft",
    );
    told(
        &|a| a.fuselage = serde_json::from_value(json!([{"body": "F9.b0"}])).unwrap(),
        "the fuselage: body F9.b0: its body is not one of the study's bodies",
    );
    told(
        &|a| a.surfaces[1].name = "Wing".to_owned(),
        "Wing is listed more than once",
    );
    told(
        &|a| a.controls[1].surface = "Canard".to_owned(),
        "Ailerons: there is no surface Canard",
    );
    told(
        &|a| a.controls[1].hinge = None,
        "Ailerons: it needs a body, or its two ends and its hinge",
    );
    told(
        &|a| a.controls[1].to = Some(0.5),
        "Ailerons: it must end farther out than it begins",
    );
    told(
        &|a| a.controls[0].kind = ControlKind::Rudder,
        "Elevator: a rudder is on a fin",
    );
    told(
        &|a| a.speed = Some(150.0),
        "the speed must be above 0 and at most 100 m/s",
    );
    told(
        &|a| a.target_margin = 0.6,
        "the wanted stability margin must be from 0 to 0.5 of the mean chord",
    );
    told(
        &|a| a.up = Some([0.0; 3]),
        "the direction up must not be zero",
    );
    told(
        &|a| {
            a.mass = Some(0.1);
            a.added_masses = vec![AddedMass {
                name: "Battery".to_owned(),
                mass: 0.2,
                at: [0.0; 3],
            }];
        },
        "the added masses weigh 0.2 kg, more than the whole aircraft's 0.1 kg",
    );
    let row = |angle: f64, lift: f64| StudySectionRow {
        reynolds: 1e5,
        angle,
        lift,
        drag: 0.02,
        moment: 0.0,
    };
    assert!(
        refused(&|a| a.surfaces[0].section = vec![row(0.0, 0.2)])
            .starts_with("Aerodynamics1: Wing: its section's table: "),
    );
    let mut plain = super::tests::study();
    plain.aerodynamics.speed = Some(10.0);
    assert_eq!(
        plain.check().unwrap_err(),
        "Bracket: only an aircraft study takes an aircraft's surfaces, flight and mass"
    );
    // Kept, but not to be solved yet.
    let mut empty = glider();
    empty.aerodynamics.controls.clear();
    empty.aerodynamics.surfaces.remove(0);
    empty.aerodynamics.surfaces[0].bodies.clear();
    empty.check().unwrap();
    assert_eq!(
        empty.aerodynamics.problems(),
        ["no wing is chosen", "Tailplane has no body"]
    );
}

#[test]
fn the_keys_follow_what_changes_the_results() {
    let values = glider().aerodynamics;
    let body = KeyedBody {
        version: 7,
        placement: Transform::IDENTITY,
        density: 1.24,
        has_material: true,
    };
    let (key, read) = (
        aerodynamics_key(&values, &[body]),
        surfaces_key(&values, &[body]),
    );
    assert_eq!(key.len(), 32);
    let heavier = KeyedBody {
        density: 2.7,
        ..body
    };
    assert_ne!(aerodynamics_key(&values, &[heavier]), key);
    // The outside stays.
    assert_eq!(surfaces_key(&values, &[heavier]), read);
    let mut faster = values.clone();
    faster.speed = Some(12.0);
    assert_ne!(aerodynamics_key(&faster, &[body]), key);
    let other = all_by(Source::Model, glider()).aerodynamics;
    assert_ne!(aerodynamics_key(&other, &[body]), key);
    assert_eq!(surfaces_key(&faster, &[body]), read);
    // The wanted margin only reads the results.
    let mut steadier = values.clone();
    steadier.target_margin = 0.2;
    assert_eq!(aerodynamics_key(&steadier, &[body]), key);
    let changed = KeyedBody { version: 8, ..body };
    assert_ne!(surfaces_key(&values, &[changed]), read);
}

/// The directions, the middle, the controls and the masses of the
/// modelled glider.
#[test]
fn a_glider_is_read_and_balanced() {
    let study = glider();
    let aircraft = read(&study);
    assert_eq!(aircraft.frame.aft, [1.0, 0.0, 0.0]);
    assert_eq!(aircraft.frame.up, [0.0, 0.0, 1.0]);
    assert!((v3::dot(aircraft.frame.origin, [0.0, 1.0, 0.0]) - 50.0).abs() < 1e-6);
    let wing = &aircraft.surfaces[0].surface;
    assert_eq!((wing.role, wing.mirrored), (Role::Wing, true));
    assert!((wing.span() - 1.6).abs() < 0.02, "{}", wing.span());
    assert!((wing.area() - 0.2975).abs() < 0.004, "{}", wing.area());
    // In the study's order.
    let [elevator, ailerons] = &aircraft.controls[..] else {
        panic!("{:?}", aircraft.controls);
    };
    assert_eq!((elevator.surface, ailerons.surface), (1, 0));
    assert!((elevator.hinge - 0.70).abs() < 0.01, "{elevator:?}");
    assert!(elevator.from < 1e-6 && (elevator.to - 1.0).abs() < 1e-6);
    assert_eq!((ailerons.from, ailerons.hinge), (0.55, 0.75));

    // By hand: 0.6 kg, Σ m x = 0.12·85·2 + 0.02·685 + 0.01·735 + 0.01·710
    // − 0.32·10 = 45.35 g·m.
    let found = balance(&study, &bodies(), &aircraft.frame, 1.6);
    assert!(found.notes.is_empty(), "{:?}", found.notes);
    let mass = found.mass.expect("a mass");
    assert!((mass.mass - 0.6).abs() < 1e-12);
    assert!(
        (mass.center[0] - 0.04535 / 0.6).abs() < 1e-9,
        "{:?}",
        mass.center
    );
    assert!(mass.center[1].abs() < 1e-9);
    // The wings' part of the roll inertia: 2 · 0.12 · 0.37².
    assert!(mass.inertia[0][0] > 0.0329 && mass.inertia[0][0] < 0.05);

    // A typed mass is spread as the bodies are, a typed center taken.
    let mut typed = study.clone();
    typed.aerodynamics.mass = Some(1.2);
    let twice = balance(&typed, &bodies(), &aircraft.frame, 1.6);
    let heavy = twice.mass.expect("a mass");
    assert!((heavy.center[0] - mass.center[0]).abs() < 1e-12);
    assert!((heavy.inertia[1][1] / mass.inertia[1][1] - 2.0).abs() < 1e-9);
    assert_eq!(
        twice.notes,
        [
            "The bodies weigh 0.6 kg by their materials. They are counted 2.00 times as heavy, so that the aircraft weighs 1.2 kg."
        ]
    );
    typed.aerodynamics.center_of_gravity = Some([70.0, 80.0, 10.0]);
    let moved = balance(&typed, &bodies(), &aircraft.frame, 1.6);
    assert!((moved.mass.expect("a mass").center[1] - 0.03).abs() < 1e-12);
    assert!(moved.notes[1].starts_with("The center of gravity lies 30 mm to the right"));

    // Added masses move the center; bodies without a mass need a typed one.
    let mut added = study.clone();
    added.aerodynamics.added_masses = vec![AddedMass {
        name: "Motor".to_owned(),
        mass: 0.2,
        at: [-124.65, 50.0, 0.0],
    }];
    let with = balance(&added, &bodies(), &aircraft.frame, 1.6);
    let center = with.mass.expect("a mass").center[0];
    assert!(
        (center - (0.04535 - 0.02493) / 0.8).abs() < 1e-9,
        "{center}"
    );
    let mut light = bodies();
    for body in &mut light {
        body.properties = None;
    }
    assert_eq!(balance(&study, &light, &aircraft.frame, 1.6).mass, None);
    typed.aerodynamics.center_of_gravity = None;
    assert_eq!(balance(&typed, &light, &aircraft.frame, 1.6).mass, None);
}

/// Half the wing modelled: its image counts in the mass.
#[test]
fn a_mirrored_half_weighs_twice() {
    let mut study = glider();
    let wing = &mut study.aerodynamics.surfaces[0];
    wing.bodies.remove(0);
    wing.mirror = true;
    let aircraft = read(&study);
    assert!(aircraft.surfaces[0].surface.mirrored);
    let mut all = bodies();
    // The left half stands in the study for nothing now.
    all[0].properties = None;
    let found = balance(&study, &all, &aircraft.frame, 1.6);
    let mass = found.mass.expect("a mass");
    assert!((mass.mass - 0.6).abs() < 1e-12);
    assert!(mass.center[1].abs() < 0.001, "{:?}", mass.center);
    assert!(mass.inertia[0][1].abs() < 1e-4);
}

/// Half the wing modelled: the pictures have the other half too, its outside
/// outside.
#[test]
fn a_mirrored_half_is_shown_whole() {
    let mut study = glider();
    let wing = &mut study.aerodynamics.surfaces[0];
    wing.bodies.remove(0);
    wing.mirror = true;
    let mirrored = study.aerodynamics.mirrored_bodies(&study);
    assert_eq!(mirrored, [&study.bodies[1]]);
    let frame = read(&study).frame;
    // The design's middle is at y = 50.
    let half = AircraftSkin {
        surface: Some("Wing".to_owned()),
        points: vec![[0.0, 50.0, 0.0], [10.0, 450.0, 35.0], [200.0, 450.0, 35.0]],
        triangles: vec![[0, 1, 2]],
    };
    let other = half.mirrored(&frame);
    let near = |a: Vec3, b: Vec3| assert!(v3::distance(a, b) < 1e-3, "{a:?} {b:?}");
    near(other.points[0], [0.0, 50.0, 0.0]);
    near(other.points[1], [10.0, -350.0, 35.0]);
    assert_eq!(other.triangles, [[0, 2, 1]]);
    assert_eq!(other.surface, half.surface);
    // A wing with both halves modelled has no image.
    let whole = glider();
    assert!(whole.aerodynamics.mirrored_bodies(&whole).is_empty());
}

#[test]
fn typed_values_take_the_read_ones_places() {
    let mut study = glider();
    study.aerodynamics.surfaces[0].stations = vec![
        StudyStation {
            at: 1.0,
            chord: Some(120.0),
            twist: Some(0.5),
        },
        StudyStation {
            at: 0.3,
            chord: None,
            twist: Some(3.0),
        },
    ];
    let before = read(&glider());
    let after = read(&study);
    let (old, new) = (
        &before.surfaces[0].surface.stations,
        &after.surfaces[0].surface.stations,
    );
    assert_eq!(new.len(), old.len() + 1);
    let (last, own) = (old[old.len() - 1], new[new.len() - 1]);
    assert!((own.chord - 0.12).abs() < 1e-12);
    assert!((own.twist.to_degrees() - 0.5).abs() < 1e-9);
    // The quarter chord stays.
    let quarter = |s: &mitcad_aero::Station| s.leading[0] + 0.25 * s.chord;
    assert!((quarter(&own) - quarter(&last)).abs() < 1e-12);
    assert_eq!(after.typed[0].iter().filter(|t| t[1]).count(), 2);
    assert_eq!(after.typed[0].last(), Some(&[true, true]));
}

/// An outline the trained section model does not know, bent by a fifth of
/// its chord, is told; not when its data come from the estimate or a table.
#[test]
fn an_unknown_section_is_told() {
    let mut all = bodies();
    let ribs = [
        rib([0.0, -750.0, 0.0], 200.0, 0.0),
        rib([0.0, 850.0, 0.0], 200.0, 0.0),
    ];
    all[0].solid = loft(&Outline::naca4(0.2, 0.4, 0.10), &ribs, 0.0, false);
    let mut study = glider();
    study.aerodynamics.surfaces[0].bodies.remove(1);
    let notes = |study: &SimulationStudy| {
        read_aircraft(study, &all, &Control::none())
            .expect("an aircraft")
            .notes()
    };
    let told = notes(&study);
    assert_eq!(told.len(), 1, "{told:?}");
    assert!(
        told[0].starts_with("Wing: the trained section model does not know"),
        "{told:?}"
    );
    assert!(notes(&estimated(study)).is_empty());
}

/// The neutral point by the usual sources, by the trained model alone and by
/// the estimate alone, worked out apart: 100, 80 and 112 mm. Whichever a
/// study uses, its results give the spread, say so, and advise from the
/// foremost one.
#[test]
fn the_neutral_point_is_given_with_its_spread() {
    let near = |found: f64, wanted: f64, within: f64| {
        assert!((1000.0 * found - wanted).abs() < within, "{found} {wanted}");
    };
    for (study, own, highest) in [
        (glider(), 100.0, 1.29),
        (all_by(Source::Model, glider()), 80.0, 1.29),
        (estimated(glider()), 112.5, 1.17),
    ] {
        let results = solved(&study);
        let aero = &results.aero;
        let stall = aero.stall.as_ref().expect("a stall speed").lift;
        let neutral = aero.neutral_point.expect("a neutral point");
        println!("{stall:.3} {neutral} {:?}", results.neutral_spread);
        assert!((stall - highest).abs() < 0.06, "{stall}");
        near(neutral, own, 9.0);
        let spread = results.neutral_spread.expect("a spread");
        near(spread.by_model, 80.0, 10.0);
        near(spread.by_estimate, 112.5, 6.0);
        assert!(spread.front <= neutral && neutral <= spread.rear);
        assert!(spread.front <= spread.by_model && spread.by_estimate <= spread.rear);
        let told = |start: &str| aero.warnings.iter().any(|w| w.starts_with(start));
        assert!(told(
            "The trained section model and the estimate put the neutral point"
        ));
        let chord = aero.reference.chord;
        let [foremost, rearmost] = aero.usual_center.expect("usual centers");
        assert!((foremost - (spread.front - 0.15 * chord)).abs() < 1e-12);
        assert!((rearmost - (spread.front - 0.05 * chord)).abs() < 1e-12);
        let advice = balance_advice(&study.aerodynamics, &results).expect("an advice");
        let wanted = 1000.0 * (spread.front - 0.1 * chord);
        assert!((advice.center_of_gravity[0] - wanted).abs() < 1e-6);
        let note = advice.note.expect("a sentence");
        assert!(note.starts_with("Counted from the foremost neutral point"));
        let used: Vec<SectionsBy> = results.section_data.iter().map(|s| s.source).collect();
        let named: Vec<SectionsBy> = study
            .aerodynamics
            .surfaces
            .iter()
            .map(StudySurface::sections_by)
            .collect();
        assert_eq!(used, named);
    }
}

/// Solved, kept in the folder, and colored along the span.
#[test]
fn a_glider_is_calculated_and_kept() {
    let results = solved(&glider());
    let aero = &results.aero;
    // Weight over ½ ρ S CLmax, with a highest lift between 1.0 and 1.4.
    let stall = aero.stall.as_ref().expect("a stall speed");
    assert!((1.0..1.4).contains(&stall.lift), "{stall:?}");
    let speed = (2.0 * 0.6 * 9.80665 / (aero.density * aero.reference.area * stall.lift)).sqrt();
    assert!(
        (stall.speed / speed - 1.0).abs() < 0.03,
        "{stall:?} {speed}"
    );
    let level = aero.level.expect("level flight");
    assert!(level.speed > stall.speed && level.lift_to_drag > 8.0);
    // Its center of gravity lies in front of the neutral point.
    let margin = aero.stability_margin.expect("a margin");
    let behind = aero.neutral_point.expect("a neutral point") - 0.04535 / 0.6;
    assert!((margin * aero.reference.chord - behind).abs() < 1e-9);
    assert!((0.05..0.2).contains(&margin), "{margin}");
    let place = results.design_place(0.1);
    assert!((place[0] - 100.0).abs() < 1e-9 && (place[1] - 50.0).abs() < 1e-6);
    assert!(aero.warnings.iter().any(|w| w.contains("No fuselage")));

    // Along the wing: alike on both sides, less at the tips.
    let along = |points: &[Vec3]| {
        let places = results.between_strips("Wing", points).expect("a wing");
        let strips = aero.strips.len();
        assert!(
            places
                .iter()
                .all(|&(one, other, t)| one < strips && other < strips && (0.0..=1.0).contains(&t)),
            "{places:?}"
        );
        results.along_span(&aero.in_flight, AlongSpan::LiftPerSpan, &places)
    };
    let values = along(&[
        [50.0, 50.0, 0.0],
        [50.0, 450.0, 35.0],
        [50.0, -350.0, 35.0],
        [60.0, 845.0, 70.0],
    ]);
    assert!(
        (values[1] - values[2]).abs() < 1e-6 * values[1],
        "{values:?}"
    );
    assert!(values[3] < 0.5 * values[0], "{values:?}");
    assert!(results.between_strips("Canard", &[]).is_none());

    let folder = ResultsFolder::new(unique_temp_dir("aerodynamics-cache"));
    let path = folder.write_light(&results).unwrap();
    assert!(path.ends_with("0a1b.aero.json"));
    let kept = folder.read_light::<AerodynamicsResults>("0a1b").unwrap();
    assert_eq!(kept, Some(results));
    assert_eq!(folder.files().unwrap().len(), 1);
    assert_eq!(folder.clear().unwrap(), 1);
}

/// The document's side: a study named by its type, its problems, a body
/// that is no wing refused in words, and a cancelled solve.
#[test]
fn the_document_keeps_an_aerodynamics_study() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 200, "width": 1000, "height": 20, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let body = StudyBody {
        body: doc.bodies()[0].uid,
        occurrence: Default::default(),
    };
    let mut study = SimulationStudy::new("", vec![body.clone()]);
    study.kind = StudyKind::Aerodynamics;
    let name = doc.add_simulation_study(study).unwrap();
    assert_eq!(name, "Aircraft1");
    assert_eq!(doc.simulation_check(&name).unwrap(), ["no wing is chosen"]);
    let why = doc.simulation_surfaces(&name).err().unwrap().to_string();
    assert!(why.contains("no wing is chosen"), "{why}");
    let key = doc.simulation_key(&name).unwrap();
    let mut with = doc.simulation_study(&name).unwrap().clone();
    with.aerodynamics.surfaces = vec![StudySurface {
        name: "Wing".to_owned(),
        role: Role::Wing,
        bodies: vec![body],
        wing: None,
        mirror: false,
        stations: Vec::new(),
        section: Vec::new(),
        section_source: None,
    }];
    with.aerodynamics.forward = Some([-1.0, 0.0, 0.0]);
    with.aerodynamics.up = Some([0.0, 0.0, 1.0]);
    doc.edit_simulation_study(&name, with).unwrap();
    assert!(doc.simulation_check(&name).unwrap().is_empty());
    assert_ne!(doc.simulation_key(&name).unwrap(), key);
    // A box is no wing.
    let why = doc.simulation_surfaces(&name).err().unwrap().to_string();
    assert!(why.starts_with("Aircraft1: Wing: "), "{why}");
    // The bodies are read in the job (mitcad#6426), refused as here.
    doc.kernel().mesh_tolerances.borrow_mut().clear();
    let prepare = || match doc.prepare_aerodynamics_solve(&name, None) {
        Ok(PreparedAerodynamics::Job(job)) => job,
        _ => panic!("a job"),
    };
    assert_eq!(prepare().run().unwrap_err(), why);
    let job = prepare();
    assert!(doc.kernel().mesh_tolerances.borrow().is_empty());
    assert_eq!(job.progress(), None);
    job.cancel();
    assert_eq!(
        job.run().unwrap_err(),
        "Aircraft1: the analysis was canceled"
    );
    assert!(doc.aerodynamics_results(&name).is_none());
    // Another flight needs a solve.
    let why = doc.live_aerodynamics(&name).err().unwrap().to_string();
    assert_eq!(why, "Aircraft1: solve it first");
    assert!(matches!(
        doc.prepare_simulation_solve(&name, None),
        Err(e) if e.to_string().contains("without a mesh")
    ));
}

/// A new study is named as the app calls its kind (mitcad#7166), as New Study
/// offers it (the unit test study_names).
#[test]
fn new_studies_are_named_as_the_app_calls_them() {
    let doc = Document::new(MockKernel::default());
    for (kind, name) in [
        ("static", "Static1"),
        ("modal", "Modal1"),
        ("buckling", "Buckling1"),
        ("thermal", "Thermal1"),
        ("thermal_stress", "ThermalStress1"),
        ("nonlinear", "Nonlinear1"),
        ("topology", "Topology1"),
        ("print_strength", "PrintStrength1"),
        ("propeller", "Propeller1"),
        ("pump", "Pump1"),
        ("aerodynamics", "Aircraft1"),
        ("fatigue", "Fatigue1"),
        ("vibration", "Vibration1"),
        ("drop", "DropTest1"),
        ("cooling", "Cooling1"),
    ] {
        let kind: StudyKind = serde_json::from_value(json!(kind)).expect("a kind");
        assert_eq!(doc.next_simulation_name(kind), name);
    }
}

/// A design saved with an Aerodynamics1 (mitcad#7166) opens with that name, its
/// file form unchanged and its results current; a new study beside it is
/// Aircraft1.
#[test]
fn a_study_with_the_former_name_opens_with_its_results() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
        "type": "box", "plane": {"type": "origin", "plane": "xy"},
        "corner": [0, 0], "length": 200, "width": 1000, "height": 20, "operation": "new_body"
    }))
    .unwrap();
    doc.add_feature(&block, None).unwrap();
    let body = StudyBody {
        body: doc.bodies()[0].uid,
        occurrence: Default::default(),
    };
    let mut study = SimulationStudy::new("Aerodynamics1", vec![body]);
    study.kind = StudyKind::Aerodynamics;
    study.aerodynamics.speed = Some(9.0);
    doc.add_simulation_study(study).unwrap();
    // The results as a solve leaves them in the folder, by the study's key.
    let folder = ResultsFolder::new(unique_temp_dir("aerodynamics-former-name"));
    let mut results = solved(&glider());
    results.key = doc.simulation_key("Aerodynamics1").unwrap();
    folder.write_light(&results).unwrap();
    // The study made here waits for its Solve (mitcad#7414); the one opened
    // below has them.
    let early = doc.current_aerodynamics_results("Aerodynamics1", Some(&folder));
    assert!(early.unwrap().is_none());

    let saved = doc.to_json();
    assert!(saved.contains("Aerodynamics1") && saved.contains("\"aerodynamics\""));
    let mut opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    opened.recompute();
    let found = opened
        .current_aerodynamics_results("Aerodynamics1", Some(&folder))
        .unwrap();
    assert_eq!(found.as_deref(), Some(&results));
    assert_eq!(
        opened.next_simulation_name(StudyKind::Aerodynamics),
        "Aircraft1"
    );
}

/// The sections read are cut along the flight; the air across a wing swept
/// by 25° meets them thicker and more bent by 1/cos 25°, so without lift at
/// 1.103 times the cut's angle (thin airfoil theory; seen along the flight
/// that is the cut's own angle again). A straight wing keeps its cut. And a
/// swept wing without a tailplane is told to fly faster than the numbers.
#[test]
fn a_swept_wings_sections_are_those_across_the_sweep() {
    let study = estimated(glider());
    let tan = 25.0_f64.to_radians().tan();
    let mut aircraft = read(&study);
    let across = |aircraft: &ReadAircraft, values: &StudyAerodynamics, times: f64| {
        let model = aircraft_model(values, aircraft, None, &Control::none()).expect("a model");
        let zero = aircraft.surfaces[0].outlines[0].zero_lift();
        assert!(zero.to_degrees() < -3.5, "{zero}");
        let found = model.aircraft.sections[0].at(times * zero, 2.0e5, 0.0);
        assert!(found.attached_lift.abs() < 0.004, "{found:?}");
    };
    across(&aircraft, &study.aerodynamics, 1.0);
    for station in &mut aircraft.surfaces[0].surface.stations {
        let quarter = tan * station.leading[1].abs();
        station.leading[0] = quarter - 0.25 * station.chord;
    }
    across(
        &aircraft,
        &study.aerodynamics,
        1.0 / 25.0_f64.to_radians().cos(),
    );

    // The tailplane's own balance hides the camber's.
    assert_eq!(swept_alone(&aircraft), None);
    aircraft.surfaces.remove(1);
    let told = swept_alone(&aircraft).expect("told");
    assert!(told.contains("swept and has no tailplane"), "{told}");
    // Among the warnings, which the Results panel shows, not the notes.
    let mut alone = study.aerodynamics.clone();
    alone.surfaces.remove(1);
    // Without a mass the flight is the one at the speed given.
    alone.speed = Some(15.0);
    aircraft.controls.retain(|c| c.surface == 0);
    let nothing = Balance {
        mass: None,
        notes: Vec::new(),
    };
    let key = "0a1b".to_owned();
    let (results, _) =
        solve_aerodynamics(&alone, key, &aircraft, &nothing, &Control::none()).expect("solved");
    assert!(results.aero.warnings.contains(&told), "{:?}", results.aero);
    assert!(!results.notes.contains(&told));
    let mut straight = read(&study);
    straight.surfaces.remove(1);
    assert_eq!(swept_alone(&straight), None);
}

/// The air on the glider's wing as a load (mitcad#8144): in the solved flight
/// and in one of its own the strips `Live` gives, both halves or the modeled
/// one, nothing without a body, and a flight out of range in its words.
#[test]
fn an_aircraft_load_has_the_strips_of_its_flight() {
    let study = estimated(glider());
    let aircraft = read(&study);
    let weights = balance(&study, &bodies(), &aircraft.frame, 1.6);
    let (results, model) = solve_aerodynamics(
        &study.aerodynamics,
        "0a1b".to_owned(),
        &aircraft,
        &weights,
        &Control::none(),
    )
    .expect("solved");
    let live = live_aircraft(model, &results).expect("a solved aircraft");
    let load = |speed, angle| aircraft_load("Aerodynamics1", speed, angle);
    // The wing's strips on the sides asked for, summed.
    let sum = |load: &StudyLoad, sides: &[bool]| {
        let found = live
            .at(&aircraft_load::flight(&live, load), &Control::none())
            .unwrap();
        let strips = results.aero.strips.iter().zip(&found.strips.rows);
        strips
            .filter(|(s, _)| s.surface == 0 && sides.contains(&s.mirrored))
            .fold([0.0; 3], |sum, (_, row)| {
                v3::add(sum, results.frame.design_direction(row.force))
            })
    };
    let shared = |ends: [f64; 2], half| SharedSurface {
        surface: 0,
        bodies: vec![0],
        half,
        corners: ends.map(|y| [60.0, y, 10.0]).to_vec(),
    };
    let on = |load: &StudyLoad, shared: &[SharedSurface]| {
        AppliedAircraft::of(load, &results, &live, shared).unwrap()
    };
    let near = |got: Vec3, want: Vec3| {
        assert!(
            v3::distance(got, want) < 1e-9 * v3::norm(want),
            "{got:?} instead of {want:?}"
        );
    };
    let solved = load(None, None);
    let own = load(Some(12.0), Some(5.0));
    for load in [&solved, &own] {
        // A spar through both halves.
        let whole = on(load, &[shared([-700.0, 800.0], false)]);
        assert_eq!(whole.surfaces[0].lines.len(), 2);
        near(whole.air.force, sum(load, &[false, true]));
        // One in the right half that reaches a little into the other.
        let right = on(load, &[shared([20.0, 800.0], false)]);
        near(right.air.force, sum(load, &[false]));
        // Half modeled, on the left: the mirror image carries its own.
        let left = on(load, &[shared([-700.0, 50.0], true)]);
        near(left.air.force, sum(load, &[true]));
        assert_eq!(left.air.surfaces, ["Wing"]);
        // The same lift each way round, and it lifts.
        assert!((left.air.force[2] / right.air.force[2] - 1.0).abs() < 1e-6);
        assert!(whole.air.force[2] > 0.0);
    }
    let whole = on(&own, &[]);
    assert!(whole.surfaces.is_empty() && whole.air.force == [0.0; 3]);
    assert_eq!((whole.air.speed, whole.air.angle), (12.0, 5.0));
    let far = load(None, Some(80.0));
    let words = live
        .at(&aircraft_load::flight(&live, &far), &Control::none())
        .unwrap_err()
        .to_string();
    let refused = AppliedAircraft::of(&far, &results, &live, &[]).unwrap_err();
    assert_eq!(refused, words);
}

fn aircraft_load(study: &str, speed: Option<f64>, angle: Option<f64>) -> StudyLoad {
    StudyLoad {
        name: "Air".to_owned(),
        at: Entities::default(),
        kind: LoadSpec::Aircraft {
            study: study.to_owned(),
            speed,
            angle,
            applied: None,
        },
        frame: None,
        direction: None,
        axis_reference: None,
        area: None,
    }
}

/// A strength study that names an aircraft study (mitcad#8144): what is
/// refused, its key, and what its check says.
#[test]
fn a_strength_study_follows_its_aircraft_study() {
    let mut doc = Document::new(MockKernel::default());
    for corner in [0, 300] {
        let block: crate::features::FeatureDef<crate::ValueInput> = serde_json::from_value(json!({
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [corner, 0], "length": 200, "width": 1000, "height": 20, "operation": "new_body"
        }))
        .unwrap();
        doc.add_feature(&block, None).unwrap();
    }
    let [wing, beside] = [0, 1].map(|place| StudyBody {
        body: doc.bodies()[place].uid,
        occurrence: Default::default(),
    });
    let mut aircraft = SimulationStudy::new("Glider", vec![wing.clone()]);
    aircraft.kind = StudyKind::Aerodynamics;
    aircraft.aerodynamics = serde_json::from_value(json!({
        "surfaces": [{"name": "Wing", "role": "wing", "bodies": [serde_json::to_value(&wing).unwrap()]}],
        "forward": [-1, 0, 0], "up": [0, 0, 1], "speed": 10
    }))
    .unwrap();
    doc.add_simulation_study(aircraft).unwrap();

    let mut spar = SimulationStudy::new("Spar", vec![wing]);
    let mut refused = |load: StudyLoad| {
        spar.loads = vec![load];
        doc.add_simulation_study(spar.clone())
            .unwrap_err()
            .to_string()
    };
    assert_eq!(
        refused(aircraft_load("Bird", None, None)),
        "Spar: load Air: there is no aircraft study Bird"
    );
    let still = refused(aircraft_load("Glider", Some(0.0), None));
    assert!(still.contains("its speed must be above 0"), "{still}");
    let mut picked = aircraft_load("Glider", None, None);
    picked.at = serde_json::from_value(json!({"faces": ["F1:top"]})).unwrap();
    let picked = refused(picked);
    assert!(picked.contains("names no entity"), "{picked}");

    spar.loads = vec![aircraft_load("Glider", None, None)];
    doc.add_simulation_study(spar.clone()).unwrap();
    let key = doc.simulation_key("Spar").unwrap();
    // Its own flight is part of the key, its name none.
    let mut edited = |change: &dyn Fn(&mut SimulationStudy), study: &str| {
        let mut own = doc.simulation_study(study).unwrap().clone();
        change(&mut own);
        doc.edit_simulation_study(study, own).unwrap();
        let key = doc.simulation_key("Spar").unwrap();
        doc.undo().unwrap();
        key
    };
    let slower = |s: &mut SimulationStudy| s.aerodynamics.speed = Some(9.0);
    assert_ne!(edited(&slower, "Glider"), key);
    let own = |s: &mut SimulationStudy| s.loads = vec![aircraft_load("Glider", None, Some(4.0))];
    assert_ne!(edited(&own, "Spar"), key);
    assert_eq!(edited(&|s| "Kite".clone_into(&mut s.name), "Glider"), key);

    // Renamed it is followed; without a shared body, or gone, the check tells.
    let mut kite = doc.simulation_study("Glider").unwrap().clone();
    "Kite".clone_into(&mut kite.name);
    doc.edit_simulation_study("Glider", kite).unwrap();
    let own = &doc.simulation_study("Spar").unwrap().loads;
    assert_eq!(*own, [aircraft_load("Kite", None, None)]);
    let mut other = SimulationStudy::new("Tray", vec![beside]);
    other.loads = vec![aircraft_load("Kite", None, None)];
    doc.add_simulation_study(other).unwrap();
    let told = |doc: &Document<MockKernel>, study: &str, wanted: &str| {
        let problems = doc.simulation_check(study).unwrap();
        assert!(problems.iter().any(|p| p == wanted), "{problems:?}");
    };
    told(
        &doc,
        "Tray",
        "load Air: the study has no body of Kite's wings, tailplanes or fins",
    );
    doc.delete_simulation_study("Kite").unwrap();
    told(&doc, "Spar", "load Air: there is no aircraft study Kite");
}
