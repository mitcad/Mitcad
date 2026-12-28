// SPDX-License-Identifier: MIT
//! The flight's clock, its start, its end, its scripts, the wind and the
//! propeller.

use std::sync::atomic::AtomicBool;

use mitcad_flight::PropellerCurves;
use mitcad_flight::{
    Control, Controls, End, Engine, Event, FlightError, FlightSession, Propeller, Script, Start,
    TrimWanted, Wind, find_trim, fly,
};

use mitcad_propeller::sweep::{BrakePoint, CurvePoint, Sweep};

use crate::support::{glider, near};

/// Ahead of the neutral point by a good margin.
const FORWARD: f64 = -0.06;

fn start(height: f64) -> Start {
    Start {
        height,
        speed: Some(9.0),
        throttle: 0.0,
    }
}

fn session(height: f64) -> FlightSession {
    FlightSession::new(glider(FORWARD, 12), Wind::default(), start(height)).expect("a flight")
}

/// The same time in other frames is the same flight, bit for bit, and a
/// reset flies it again.
#[test]
fn the_frames_do_not_change_the_flight() {
    let mut one = session(50.0);
    let mut other = session(50.0);
    let input = Controls {
        elevator: 0.1,
        ailerons: 0.05,
        ..Controls::default()
    };
    for _ in 0..60 {
        one.advance(1.0 / 60.0, input);
    }
    for _ in 0..4 {
        other.advance(0.25, input);
    }
    assert_eq!(one.time(), 1.0);
    assert_eq!(one.now(), other.now());
    let first = one.now();
    one.reset();
    assert_eq!(one.time(), 0.0);
    for _ in 0..4 {
        one.advance(0.25, input);
    }
    assert_eq!(one.now(), first);
    // Paused it stays; a held-up caller does not make it jump.
    one.set_paused(true);
    one.advance(0.2, input);
    assert_eq!(one.now(), first);
    one.set_paused(false);
    one.advance(30.0, input);
    near(one.time(), 1.25, 1e-9, "one long frame");
}

/// A low glide ends on the ground, once, with its speed.
#[test]
fn the_ground_ends_the_flight() {
    let mut flight = session(2.0);
    let track = fly(&mut flight, &Script::default(), 60.0, 0.5, None, None).expect("a flight");
    let Some(End::Ground { speed }) = track.end else {
        panic!("{:?}", track.end);
    };
    near(speed, 9.0, 1.5, "speed at the ground");
    assert!(matches!(track.events.last(), Some(Event::Ground { .. })));
    let last = track.states.last().expect("states");
    assert!(last.height <= 0.0 && last.time < 60.0);
    let time = flight.time();
    flight.advance(0.25, Controls::default());
    assert_eq!(flight.time(), time);
}

/// A wing tip that reaches lower than the middle touches first.
#[test]
fn the_outline_touches_the_ground_first() {
    let mut aircraft = glider(FORWARD, 12);
    aircraft.outline = vec![[0.0, 0.8, 0.0], [0.0, -0.8, 0.0], [0.0, 0.0, 0.1]];
    let mut flight = FlightSession::new(aircraft, Wind::default(), start(2.0)).expect("a flight");
    let level = flight.now().state;
    let pitch = level.attitude.angles()[1];
    near(
        flight.aircraft().lowest(&level),
        2.0 - 0.1 * pitch.cos(),
        1e-9,
        "lowest",
    );
    // Banked to the right, the right tip is the lowest.
    let banked = mitcad_flight::State {
        attitude: mitcad_flight::Quat::from_angles(0.5, 0.0, 0.0),
        ..level
    };
    near(
        flight.aircraft().lowest(&banked),
        2.0 - 0.8 * 0.5_f64.sin(),
        1e-9,
        "the tip",
    );
    // The keel ends the flight, the centre of mass still over the ground.
    let track = fly(&mut flight, &Script::default(), 60.0, 0.5, None, None).expect("a flight");
    assert!(
        matches!(track.end, Some(End::Ground { .. })),
        "{:?}",
        track.end
    );
    let height = flight.now().height;
    assert!((0.05..=0.1).contains(&height), "{height}");
}

/// In a wind the same trimmed flight goes over the ground slower.
#[test]
fn a_head_wind_slows_it_over_the_ground() {
    let wind = Wind {
        speed: 3.0,
        from: 0.0,
    };
    let windy = FlightSession::new(glider(FORWARD, 12), wind, start(50.0)).expect("a flight");
    let still = session(50.0);
    near(
        windy.now().speed,
        still.now().speed,
        1e-9,
        "through the air",
    );
    let over = |f: &FlightSession| {
        let s = f.now().state;
        s.attitude.to_ground(s.velocity)[0]
    };
    near(over(&still) - over(&windy), -wind.at(50.0)[0], 1e-9, "wind");
}

/// Flown on, a steady wind carries the flight along and changes nothing
/// else: after two seconds it is behind the one in still air by the wind's
/// way, and as high (the wind falls by less than 1 % over the glide).
#[test]
fn a_steady_wind_only_carries_the_flight() {
    let wind = Wind {
        speed: 3.0,
        from: 0.0,
    };
    let mut windy = FlightSession::new(glider(FORWARD, 12), wind, start(50.0)).expect("a flight");
    let mut still = session(50.0);
    for _ in 0..8 {
        windy.advance(0.25, Controls::default());
        still.advance(0.25, Controls::default());
    }
    near(windy.time(), 2.0, 1e-9, "time");
    let behind = still.now().state.position[0] - windy.now().state.position[0];
    let carried = -2.0 * wind.at(50.0)[0];
    near(behind, carried, 0.02 * carried, "carried");
    near(windy.now().height, still.now().height, 0.1, "height");
}

/// The script's inputs run straight between their times.
#[test]
fn a_script_gives_its_controls_over_time() {
    let input = |time: f64, elevator: f64| Control {
        time,
        controls: Controls {
            elevator,
            ..Controls::default()
        },
    };
    let script = Script::new(vec![input(1.0, 0.0), input(3.0, 0.5)]).expect("a script");
    for (time, want) in [(0.0, 0.0), (1.0, 0.0), (2.0, 0.25), (3.0, 0.5), (9.0, 0.5)] {
        near(
            script.at(time).expect("inputs").elevator,
            want,
            1e-15,
            "input",
        );
    }
    let refused = |controls| Script::new(controls).expect_err("refused").to_string();
    assert!(refused(vec![input(2.0, 0.0), input(1.0, 0.0)]).contains("must grow"));
    assert!(refused(vec![input(0.0, 1.5)]).contains("from -1 to 1"));
}

#[test]
fn a_flight_is_cancelled_and_kept_within_its_limits() {
    let none = Script::default();
    let stop = AtomicBool::new(true);
    let cancelled = fly(&mut session(50.0), &none, 10.0, 0.1, Some(&stop), None);
    assert_eq!(cancelled, Err(FlightError::Cancelled));
    for (seconds, every) in [
        (0.0, 0.1),
        (601.0, 0.1),
        (f64::NAN, 0.1),
        (10.0, 0.0),
        (600.0, 0.01),
    ] {
        let refused = fly(&mut session(50.0), &none, seconds, every, None, None);
        assert!(
            matches!(refused, Err(FlightError::Input(_))),
            "{seconds} {every}"
        );
    }
    let track = fly(&mut session(50.0), &none, 1.0, 0.25, None, None).expect("a flight");
    let times: Vec<f64> = track.states.iter().map(|s| s.time).collect();
    assert_eq!(times, [0.0, 0.25, 0.5, 0.75, 1.0]);
    let bad = Start {
        height: 0.0,
        ..start(1.0)
    };
    let refused = FlightSession::new(glider(FORWARD, 12), Wind::default(), bad);
    assert!(matches!(refused, Err(FlightError::Input(_))));
}

/// Thrust that falls with the speed, torque in proportion.
struct Screw;

impl Propeller for Screw {
    fn thrust_and_torque(&self, along: f64, rotation: f64, _: f64) -> (f64, f64) {
        let share = (rotation / 100.0).powi(2) - 0.04 * along * rotation / 100.0;
        (3.0 * share, 0.06 * share)
    }
}

fn powered() -> mitcad_flight::Aircraft {
    let mut aircraft = glider(FORWARD, 12);
    aircraft.engines.push(Engine {
        propeller: Box::new(Screw),
        at: [0.25, 0.0, 0.0],
        axis: [1.0, 0.0, 0.0],
        full_rotation: 100.0,
        clockwise: true,
        rotor_inertia: 2e-5,
    });
    aircraft
}

/// The curves of a propeller study read at any rotation: at the rows as
/// they are, the thrust by the square of the rotation at one advance ratio.
#[test]
fn a_propellers_curves_are_read_by_the_advance_ratio() {
    let (diameter, turns, density) = (0.25_f64, 100.0_f64, 1.225);
    let point = |advance_ratio: f64, ct: f64, cp: f64| CurvePoint {
        speed: advance_ratio * turns * diameter,
        advance_ratio,
        thrust: ct * density * turns.powi(2) * diameter.powi(4),
        torque: cp * density * turns.powi(2) * diameter.powi(5) / std::f64::consts::TAU,
        power: cp * density * turns.powi(3) * diameter.powi(5),
        ct,
        cp,
        efficiency: None,
        braking: ct < 0.0,
    };
    let brake = |advance_ratio: f64, thrust: f64| BrakePoint {
        advance_ratio,
        thrust,
        torque: 0.1 * thrust,
    };
    let sweep = Sweep {
        points: vec![
            point(0.0, 0.10, 0.05),
            point(0.4, 0.06, 0.04),
            point(0.7, -0.01, 0.01),
        ],
        end: None,
        // A drag area of 0.045 of the diameter squared when it stands, that
        // of the locked propeller of NACA Report 464.
        braking: vec![brake(2.0, -0.020), brake(1000.0, -0.0225)],
    };
    let curves = PropellerCurves::new(&sweep, diameter).expect("curves");
    for p in &sweep.points {
        let (thrust, torque) = curves.thrust_and_torque(p.speed, turns, density);
        near(thrust, p.thrust, 1e-12, "thrust");
        near(torque, p.torque, 1e-12, "torque");
    }
    let (full, _) = curves.thrust_and_torque(5.0, turns, density);
    let (half, _) = curves.thrust_and_torque(2.5, 0.5 * turns, density);
    near(half, 0.25 * full, 1e-12, "half the rotation");
    // Backwards as standing still.
    let still = curves.thrust_and_torque(0.0, turns, density);
    assert_eq!(curves.thrust_and_torque(-3.0, turns, density), still);
    // Past the end it goes on without a step, and brakes the more the slower
    // it turns.
    let end = curves.thrust_and_torque(17.5, turns, density).0;
    let past = curves.thrust_and_torque(17.5001, turns, density).0;
    near(past, end, 1e-4, "past the end");
    let mut before = end;
    for speed in [20.0, 30.0, 50.0] {
        let now = curves.thrust_and_torque(speed, turns, density).0;
        assert!(now < before, "{speed} m/s: {now} N after {before} N");
        before = now;
    }
    // Stopped: the drag of its area, by the square of the flight speed.
    for speed in [9.0, 18.0] {
        let area = 0.045 * diameter * diameter;
        let (thrust, torque) = curves.thrust_and_torque(speed, 0.0, density);
        let drag = 0.5 * density * speed * speed * area;
        near(thrust, -drag, 1e-9, "a stopped propeller's drag");
        assert!(torque < 0.0);
        let slow = curves.thrust_and_torque(speed, 0.01, density).0;
        near(slow, thrust, 1e-3, "nearly stopped");
    }
    assert_eq!(curves.thrust_and_torque(0.0, 0.0, density), (0.0, 0.0));
    assert_eq!(curves.thrust_and_torque(-3.0, 0.0, density), (0.0, 0.0));
    let empty = Sweep {
        points: Vec::new(),
        ..sweep.clone()
    };
    assert!(PropellerCurves::new(&empty, diameter).is_err());
    let without = Sweep {
        braking: Vec::new(),
        ..sweep
    };
    let why = PropellerCurves::new(&without, diameter).expect_err("refused");
    assert!(why.to_string().contains("slowly or stands"), "{why}");
}

/// The throttle closed, the propeller brakes the glider: with the drag area
/// of NACA Report 464's locked propeller, 0.045 of the diameter squared, one
/// of 254 mm takes 0.14 N at 9 m/s, and the glide gets steeper by that share
/// of the weight.
#[test]
fn a_closed_throttle_steepens_the_glide() {
    let row = |advance_ratio: f64| BrakePoint {
        advance_ratio,
        thrust: -0.0225,
        torque: -0.002,
    };
    let point = |advance_ratio: f64, ct: f64| CurvePoint {
        speed: 25.4 * advance_ratio,
        advance_ratio,
        thrust: ct,
        torque: ct,
        power: ct,
        ct,
        cp: ct,
        efficiency: None,
        braking: ct < 0.0,
    };
    let sweep = Sweep {
        points: vec![point(0.0, 0.1), point(0.7, -0.01)],
        end: None,
        braking: vec![row(2.0), row(1000.0)],
    };
    let mut aircraft = glider(FORWARD, 12);
    let wanted = TrimWanted::AtSpeed {
        speed: 9.0,
        throttle: 0.0,
    };
    let alone = find_trim(&mut aircraft, wanted).expect("a glide");
    aircraft.engines.push(Engine {
        propeller: Box::new(PropellerCurves::new(&sweep, 0.254).expect("curves")),
        at: [0.25, 0.0, 0.0],
        axis: [1.0, 0.0, 0.0],
        full_rotation: 100.0,
        clockwise: true,
        rotor_inertia: 2e-5,
    });
    let braked = find_trim(&mut aircraft, wanted).expect("a glide");
    let drag = 0.5 * 1.225 * 81.0 * 0.045 * 0.254 * 0.254;
    let steeper = alone.climb.sin() - braked.climb.sin();
    near(steeper, drag / (0.6 * aircraft.gravity), 1e-3, "the glide");
}

/// Level flight: the thrust is the drag, and the throttle that gives it.
#[test]
fn a_propeller_holds_the_height() {
    let mut aircraft = powered();
    let trim = find_trim(&mut aircraft, TrimWanted::Level { speed: 9.0 }).expect("level");
    near(trim.climb, 0.0, 1e-12, "climb");
    assert!((0.1..1.0).contains(&trim.throttle), "{trim:?}");
    let state = trim.state(50.0);
    let flow = aircraft.flow(&state, &Wind::default());
    let load = aircraft.load(&flow, &trim.controls());
    let up = state.attitude.to_ground(load.force);
    near(-up[2] / (0.6 * aircraft.gravity), 1.0, 1e-8, "lift");
    near(up[0], 0.0, 1e-8, "thrust and drag");
}

/// A propeller that turns clockwise rolls the airframe to the left, and a
/// pitching rotor pushes the nose sideways.
#[test]
fn the_propellers_torque_and_spin_turn_the_airframe() {
    let aircraft = powered();
    let full = Controls {
        throttle: 1.0,
        ..Controls::default()
    };
    let engine = &aircraft.engines[0];
    let state = mitcad_flight::State {
        position: [0.0, 0.0, -50.0],
        attitude: mitcad_flight::Quat::LEVEL,
        velocity: [9.0, 0.0, 0.0],
        turn: [0.0; 3],
    };
    let flow = aircraft.flow(&state, &Wind::default());
    let load = engine.load(&flow, &full);
    assert!(load.force[0] > 0.0 && load.moment[0] < 0.0);
    near(
        engine.spin(&full)[0],
        2e-5 * std::f64::consts::TAU * 100.0,
        1e-12,
        "spin",
    );
    // Nose up at 1 rad/s: the moment -ω × h points along +z, to the right.
    let turning = mitcad_flight::State {
        turn: [0.0, 1.0, 0.0],
        ..state
    };
    let with = aircraft.rate(&turning, &full, &Wind::default()).turn[2];
    let mut still = powered();
    still.engines[0].rotor_inertia = 0.0;
    let without = still.rate(&turning, &full, &Wind::default()).turn[2];
    near(
        with - without,
        2e-5 * std::f64::consts::TAU * 100.0 / 0.075,
        1e-9,
        "yaw",
    );
    assert_eq!(
        aircraft
            .rate(&turning, &Controls::default(), &Wind::default())
            .turn[2],
        without
    );
}
