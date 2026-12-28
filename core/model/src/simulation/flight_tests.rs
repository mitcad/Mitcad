// SPDX-License-Identifier: MIT
//! Flight settings and what a flight's result says of its limits.

use mitcad_aero::Control as Cancel;
use mitcad_aero::reader::Frame;
use mitcad_flight::{
    Air, AirModel, Aircraft, Control, Controls, Event, Flow, Load, Mass, ModeKind, Script, Trim,
    TrimWanted, find_modes, find_trim, fly, from_aerodynamics,
};

use super::aerodynamics::{aircraft_model, balance, read_aircraft};
use super::aerodynamics_tests::{bodies, estimated, glider};
use super::flight::{StudyFlight, flight_notes, propeller_engine};
use super::propeller_tests::{propeller_study, solved};
use super::{SimulationStudy, StudyBody, StudyKind};
use crate::Document;
use crate::testing::MockKernel;

fn study(flight: StudyFlight) -> SimulationStudy {
    let mut study = SimulationStudy::new("Flight", Vec::new());
    study.flight = flight;
    study
}

/// An older study reads with the defaults, and the defaults are not written.
#[test]
fn the_settings_read_and_write_with_the_study() {
    let plain = study(StudyFlight::default());
    let mut text = serde_json::to_value(&plain).expect("written");
    assert!(text.get("flight").is_none(), "{text}");
    text["flight"] = serde_json::json!({"speed": 9.5, "wind_speed": 2.0});
    let read: SimulationStudy = serde_json::from_value(text).expect("read");
    assert_eq!(read.flight.height, 30.0);
    assert_eq!(read.flight.speed, Some(9.5));
    let again = serde_json::to_value(&read).expect("written");
    assert_eq!(
        again["flight"],
        serde_json::json!({"height": 30.0, "speed": 9.5, "wind_speed": 2.0})
    );
    // A flight reads the results: its settings do not make them out of date.
    assert!(read.solved_part().flight.is_default());
}

#[test]
fn settings_out_of_range_are_refused() {
    let check = |flight: StudyFlight| flight.check_values().expect_err("refused");
    let good = StudyFlight::default();
    assert!(
        check(StudyFlight {
            height: 0.0,
            ..good.clone()
        })
        .contains("start height")
    );
    assert!(
        check(StudyFlight {
            speed: Some(-1.0),
            ..good.clone()
        })
        .contains("start speed")
    );
    assert!(
        check(StudyFlight {
            wind_speed: f64::NAN,
            ..good.clone()
        })
        .contains("wind speed")
    );
    assert!(
        check(StudyFlight {
            throttle: 1.5,
            ..good.clone()
        })
        .contains("throttle")
    );
    // Only an aerodynamics study has the air forces of a flight.
    let settings = StudyFlight {
        height: 50.0,
        ..good.clone()
    };
    for kind in [StudyKind::Static, StudyKind::PrintStrength] {
        let mut kept = study(settings.clone());
        kept.kind = kind;
        assert_eq!(
            settings.check(&kept),
            Err("Flight: only an aircraft study takes flight settings".to_owned())
        );
        assert_eq!(good.check(&kept), Ok(()));
    }
    let mut kept = study(settings.clone());
    kept.kind = StudyKind::Aerodynamics;
    assert_eq!(settings.check(&kept), Ok(()));
}

/// Air of a wing that moves this much air with it, and nothing else.
struct Still {
    moved: f64,
}

impl AirModel for Still {
    fn load(&self, _: &Flow, _: &Controls) -> Load {
        Load::default()
    }

    fn moved_air(&self, _: f64) -> f64 {
        self.moved
    }
}

#[test]
fn the_notes_tell_the_limits_a_light_and_an_unstable_aircraft() {
    let aircraft = |moved: f64| {
        let inertia = [[0.04, 0.0, 0.0], [0.0, 0.03, 0.0], [0.0, 0.0, 0.07]];
        let mass = Mass::new(0.5, inertia).expect("a mass");
        let air = Air::at(0.0, 15.0).expect("air");
        Aircraft::new(mass, Box::new(Still { moved }), air)
    };
    let trim = |neutral_point_behind: f64, stalled: f64| Trim {
        speed: 9.0,
        angle_of_attack: 0.05,
        climb: -0.08,
        elevator: 0.0,
        throttle: 0.0,
        neutral_point_behind,
        stalled,
    };
    let notes = flight_notes(&aircraft(0.03), Some(&trim(0.01, 0.0)));
    assert_eq!(notes.len(), 3, "{notes:?}");
    assert!(notes[0].contains("indicative"));
    assert!(
        notes[2].contains("as dense at every height"),
        "{}",
        notes[2]
    );
    let notes = flight_notes(&aircraft(0.06), Some(&trim(-0.012, 0.25)));
    assert_eq!(notes.len(), 6, "{notes:?}");
    assert!(notes[3].contains("about 12 % of its mass"), "{}", notes[3]);
    assert_eq!(
        notes[4],
        "Unstable: the center of gravity is 12 mm behind the neutral point."
    );
    assert!(notes[5].contains("25 % of the wing and tail area is stalled"));
}

/// The glider modelled as bodies (1.6 m, 0.6 kg) at a speed: read off its
/// triangles and weighed, it balances as its study says (the angle of
/// attack within 0.3°, the elevator within 1°, the glide within 0.4°, the
/// neutral point within 4 mm), glides on by itself, and stalls when the nose
/// is pulled up hard. By the estimate, whose smooth curves have one slope for
/// both calculations' steps.
#[test]
fn a_modelled_glider_flies_as_its_study_says() {
    let study = estimated(glider());
    let none = Cancel::none();
    let read = read_aircraft(&study, &bodies(), &none).expect("an aircraft");
    let mass = balance(&study, &bodies(), &read.frame, 1.6).mass;
    let model = aircraft_model(&study.aerodynamics, &read, mass, &none).expect("a model");
    let speed = 9.0;
    let results = model.results(Some(speed), &none).expect("results");
    let level = results.level.expect("level flight");
    let aircraft = from_aerodynamics(model).expect("it flies");
    let start = StudyFlight {
        speed: Some(speed),
        ..StudyFlight::default()
    };
    let mut session = start.session(aircraft).expect("a flight");
    let trim = *session.trim().expect("balanced");
    let near = |got: f64, want: f64, within: f64, what: &str| {
        assert!((got - want).abs() < within, "{what}: {got}, not {want}");
    };
    near(trim.angle_of_attack.to_degrees(), level.angle, 0.3, "angle");
    let full = mitcad_aero::aircraft::LARGEST_DEFLECTION.to_degrees();
    near(-full * trim.elevator, level.elevator, 1.0, "elevator");
    near(-trim.climb.to_degrees(), level.glide_angle, 0.4, "glide");
    let center = mass.expect("a mass").center[0];
    let behind = results.neutral_point.expect("a neutral point") - center;
    near(trim.neutral_point_behind, behind, 0.004, "neutral point");
    assert_eq!(trim.stalled, 0.0);

    let mut flown = |controls: Vec<Control>, seconds: f64| {
        session.reset();
        let script = Script::new(controls).expect("inputs");
        fly(&mut session, &script, seconds, 0.5, None, None).expect("a flight")
    };
    // Untouched for 4 s it goes on as it began.
    let track = flown(Vec::new(), 4.0);
    assert!(track.end.is_none() && track.events.is_empty());
    let last = track.states.last().expect("states");
    near(last.speed, speed, 0.01, "speed");
    let sunk = -4.0 * speed * trim.climb.sin();
    near(last.height, 30.0 - sunk, 0.05, "height");
    let pull = Control {
        time: 0.0,
        controls: Controls {
            elevator: 1.0,
            ..Controls::default()
        },
    };
    let track = flown(vec![pull], 2.0);
    let stalls = |e: &Event| matches!(e, Event::StallBegins { .. });
    assert!(track.events.iter().any(stalls), "{:?}", track.events);
}

/// The document's side: how a flight starts makes no result out of date, and
/// an aircraft that cannot be read is refused as the study refuses it.
#[test]
fn the_document_prepares_only_an_aircrafts_flight() {
    let mut doc = Document::new(MockKernel::default());
    let block: crate::features::FeatureDef<crate::ValueInput> =
        serde_json::from_value(serde_json::json!({
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [0, 0], "length": 200, "width": 1000, "height": 20, "operation": "new_body"
        }))
        .expect("a box");
    doc.add_feature(&block, None).expect("added");
    let body = StudyBody {
        body: doc.bodies()[0].uid,
        occurrence: Default::default(),
    };
    let mut study = SimulationStudy::new("", vec![body.clone()]);
    study.kind = StudyKind::Aerodynamics;
    let name = doc.add_simulation_study(study).expect("added");
    let key = doc.simulation_key(&name).expect("a key");
    let mut edited = doc.simulation_study(&name).expect("the study").clone();
    edited.flight.height = 50.0;
    doc.edit_simulation_study(&name, edited).expect("edited");
    assert_eq!(doc.simulation_key(&name).expect("a key"), key);
    let refused = |doc: &Document<MockKernel>, start: Option<&StudyFlight>| {
        let why = doc.prepare_flight(&name, start).err().expect("refused");
        why.to_string()
    };
    let why = refused(&doc, None);
    assert!(why.contains("no wing is chosen"), "{why}");
    // Its propeller is another study's, and that one's results.
    let with = |study: &str| StudyFlight {
        propeller: Some(study.to_owned()),
        ..StudyFlight::default()
    };
    let why = refused(&doc, Some(&with("Propeller1")));
    assert_eq!(why, "there is no simulation study Propeller1");
    let why = refused(&doc, Some(&with(&name)));
    assert!(why.contains("is not a propeller study"), "{why}");
    let mut study = propeller_study();
    study.bodies = vec![body];
    doc.add_simulation_study(study).expect("added");
    let why = refused(&doc, Some(&with("Propeller1")));
    assert_eq!(
        why,
        "Aircraft1: solve the propeller study Propeller1 first: its propeller pulls the aircraft"
    );
}

/// A propeller study's propeller on the aircraft: at full throttle standing
/// still it gives the study's thrust and torque at its place, with a
/// throttle the glider climbs, and one that pulls backwards is refused.
#[test]
fn a_studys_propeller_pulls_the_aircraft() {
    let values = propeller_study().propeller;
    let results = solved(&values);
    let rpm = values.rotation_speed;
    // It pulls along z, its axis 10 mm over the aircraft's x axis.
    let frame = |forward: [f64; 3]| Frame::new([127.0, 0.0, 0.0], forward, [0.0, 1.0, 0.0]);
    let ahead = frame([0.0, 0.0, 1.0]).expect("axes");
    let engine = propeller_engine(&results, rpm, &ahead, [0.05, 0.0, 0.0], 2e-5).expect("it pulls");
    assert_eq!(engine.full_rotation, 100.0);
    let air = Air::at(0.0, 15.0).expect("air");
    let still = Flow {
        velocity: [0.0; 3],
        turn: [0.0; 3],
        down: [0.0, 0.0, 1.0],
        density: air.density,
        viscosity: air.viscosity,
    };
    let full = Controls {
        throttle: 1.0,
        ..Controls::default()
    };
    let load = engine.load(&still, &full);
    let (thrust, torque) = (results.performance.thrust, results.performance.torque);
    assert!((load.force[0] / thrust - 1.0).abs() < 1e-3, "{load:?}");
    // Over the center of gravity it pushes the nose down, and the airframe
    // takes the torque against the rotor's turning.
    let nose = load.moment[1] / (-0.01 * thrust);
    assert!((nose - 1.0).abs() < 2e-2, "{load:?}");
    let against = if results.shape.clockwise { -1.0 } else { 1.0 };
    let roll = load.moment[0] / (against * torque);
    assert!((roll - 1.0).abs() < 1e-3, "{load:?} {torque}");
    let spin = engine.spin(&full)[0];
    assert!((spin.abs() / (2e-5 * 200.0 * std::f64::consts::PI) - 1.0).abs() < 1e-6);
    let back = frame([0.0, 0.0, -1.0]).expect("axes");
    let refused = propeller_engine(&results, rpm, &back, [0.0; 3], 0.0);
    assert!(refused.is_err_and(|e| e.contains("backwards")));

    let (study, none) = (glider(), Cancel::none());
    let read = read_aircraft(&study, &bodies(), &none).expect("an aircraft");
    let mass = balance(&study, &bodies(), &read.frame, 1.6).mass;
    let model = aircraft_model(&study.aerodynamics, &read, mass, &none).expect("a model");
    let mut aircraft = from_aerodynamics(model).expect("it flies");
    aircraft.engines.push(engine);
    let mut climb = |throttle: f64| {
        let wanted = TrimWanted::AtSpeed {
            speed: 9.0,
            throttle,
        };
        find_trim(&mut aircraft, wanted).expect("balanced").climb
    };
    let (glide, pulled) = (climb(0.0), climb(0.8));
    assert!(glide < 0.0 && pulled > 0.0, "{glide} {pulled}");
    // With the motor off it brakes, and the flight says so.
    let notes = flight_notes(&aircraft, None);
    assert!(notes.iter().any(|n| n.contains("stands still and brakes")));
    // The start balances no roll: the airframe takes the torque against the
    // propeller's turning, which is told once it runs.
    let mut torque_told = |throttle: f64| {
        let wanted = TrimWanted::AtSpeed {
            speed: 9.0,
            throttle,
        };
        let trim = find_trim(&mut aircraft, wanted).expect("balanced");
        let notes = flight_notes(&aircraft, Some(&trim));
        notes
            .into_iter()
            .find(|n| n.contains("torque slowly rolls"))
    };
    assert_eq!(torque_told(0.0), None);
    let side = if results.shape.clockwise {
        "left"
    } else {
        "right"
    };
    let told = torque_told(0.8).expect("told");
    assert!(told.contains(&format!("to the {side}.")), "{told}");
    aircraft.engines.clear();
    let mut alone = |throttle: f64| {
        let wanted = TrimWanted::AtSpeed {
            speed: 9.0,
            throttle,
        };
        find_trim(&mut aircraft, wanted).expect("balanced").climb
    };
    let without = alone(0.0);
    assert!(glide < without - 0.01, "{glide} {without}");
}

/// The same glider with its center of gravity 20 mm behind the study's
/// neutral point: told unstable, and its pitching grows by itself. In front
/// of it, as modelled, it dies out. By the estimate, whose neutral point
/// stays when the center of gravity moves.
#[test]
fn a_badly_balanced_glider_is_told_and_diverges() {
    let none = Cancel::none();
    let flown = |study: &SimulationStudy| {
        let read = read_aircraft(study, &bodies(), &none).expect("an aircraft");
        let mass = balance(study, &bodies(), &read.frame, 1.6).mass;
        let model = aircraft_model(&study.aerodynamics, &read, mass, &none).expect("a model");
        let results = model.results(Some(9.0), &none).expect("results");
        let mut aircraft = from_aerodynamics(model).expect("it flies");
        let wanted = TrimWanted::AtSpeed {
            speed: 9.0,
            throttle: 0.0,
        };
        let trim = find_trim(&mut aircraft, wanted).expect("balanced");
        let modes = find_modes(&mut aircraft, &trim).expect("motions").modes;
        let fastest = modes
            .iter()
            .filter(|m| matches!(m.kind, ModeKind::FastPitching | ModeKind::SlowPitching))
            .map(|m| m.growth)
            .fold(f64::NEG_INFINITY, f64::max);
        let notes = flight_notes(&aircraft, Some(&trim));
        (results.neutral_point.expect("a point"), fastest, notes)
    };
    let mut study = estimated(glider());
    let (neutral, growth, notes) = flown(&study);
    assert!(growth < 0.0, "{growth}");
    assert!(!notes.iter().any(|n| n.starts_with("Unstable")));
    study.aerodynamics.center_of_gravity = Some([1000.0 * neutral + 20.0, 50.0, 0.0]);
    let (_, growth, notes) = flown(&study);
    assert!(growth > 0.1, "{growth}");
    assert!(notes.iter().any(|n| n.starts_with("Unstable")), "{notes:?}");
}
