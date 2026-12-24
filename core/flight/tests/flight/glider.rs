// SPDX-License-Identifier: MIT
//! A modelled glider: its glide, its balance and its own motions.

use mitcad_flight::{
    Aircraft, Controls, Event, FlightError, FlightSession, ModeKind, Start, Trim, TrimWanted, Wind,
    find_modes, find_trim,
};

use crate::support::{glider, near};

const CHORD: f64 = 0.16;

/// The glider with its centre of mass this share of the chord ahead of the
/// neutral point.
fn balanced(margin: f64) -> Aircraft {
    let mut middle = glider(-0.05, 20);
    let wanted = TrimWanted::AtSpeed {
        speed: 9.0,
        throttle: 0.0,
    };
    let trim = find_trim(&mut middle, wanted).expect("a trimmed glider");
    let neutral = -0.05 - trim.neutral_point_behind;
    glider(neutral + margin * CHORD, 20)
}

fn hands_off(aircraft: &mut Aircraft) -> Trim {
    find_trim(aircraft, TrimWanted::HandsOff { throttle: 0.0 }).expect("a balanced glider")
}

/// `tan γ = CD / CL`: drag over lift in the trimmed state.
#[test]
fn the_glide_angle_is_drag_over_lift() {
    let mut aircraft = balanced(0.05);
    let trim = hands_off(&mut aircraft);
    let state = trim.state(50.0);
    let flow = aircraft.flow(&state, &Wind::default());
    let [x, _, z] = aircraft.load(&flow, &trim.controls()).force;
    let (sin, cos) = trim.angle_of_attack.sin_cos();
    let (lift, drag) = (x * sin - z * cos, -(x * cos + z * sin));
    near(-trim.climb.tan() / (drag / lift), 1.0, 1e-3, "glide angle");
    let weight = 0.6 * aircraft.gravity;
    near(
        lift.hypot(drag) / weight,
        1.0,
        1e-8,
        "the air carries the weight",
    );
    assert!((8.0..10.0).contains(&trim.speed), "{trim:?}");
    near(trim.neutral_point_behind / CHORD, 0.05, 0.02, "margin");
    assert_eq!(trim.stalled, 0.0);
}

/// The largest departure from the trimmed speed over a time.
fn departures(flight: &mut FlightSession, trimmed: f64, seconds: f64) -> f64 {
    let end = flight.time() + seconds;
    let mut most = 0.0_f64;
    while flight.time() < end - 1e-9 && flight.end().is_none() {
        flight.advance(0.05, flight.hands_off());
        most = most.max((flight.now().speed - trimmed).abs());
    }
    most
}

fn disturbed(aircraft: Aircraft, trim: &Trim) -> FlightSession {
    let mut state = trim.state(200.0);
    state.velocity[0] *= 1.05;
    FlightSession::from_state(aircraft, Wind::default(), state, trim.controls())
}

/// The ticket's glider: the centre of gravity 5 % of the chord ahead of the
/// neutral point, a disturbance has died to a tenth in 30 s, hands off.
#[test]
fn a_balanced_glider_flies_level_hands_off() {
    let mut aircraft = balanced(0.05);
    let trim = hands_off(&mut aircraft);
    let mut flight = disturbed(aircraft, &trim);
    let first = departures(&mut flight, trim.speed, 5.0);
    departures(&mut flight, trim.speed, 25.0);
    let last = departures(&mut flight, trim.speed, 5.0);
    assert!(first > 0.3 && last < 0.1 * first, "{first} {last}");
    assert_eq!(flight.end(), None);
}

/// 5 % behind it, the same disturbance grows.
#[test]
fn a_tail_heavy_glider_does_not() {
    let mut aircraft = balanced(-0.05);
    let refused = find_trim(&mut aircraft, TrimWanted::HandsOff { throttle: 0.0 });
    let Err(FlightError::NoTrim(text)) = refused else {
        panic!("hands off it finds no balance: {refused:?}");
    };
    assert!(text.contains("the nose rises"), "{text}");
    let wanted = TrimWanted::AtSpeed {
        speed: 9.0,
        throttle: 0.0,
    };
    let trim = find_trim(&mut aircraft, wanted).expect("the elevator balances it");
    assert!(trim.neutral_point_behind < 0.0);
    let found = find_modes(&mut aircraft, &trim).expect("modes");
    assert!(
        found
            .modes
            .iter()
            .any(|m| m.kind != ModeKind::Spiral && m.growth > 0.05),
        "{found:?}"
    );
    let mut flight = disturbed(aircraft, &trim);
    let first = departures(&mut flight, trim.speed, 2.0);
    let last = departures(&mut flight, trim.speed, 12.0);
    assert!(last > 4.0 * first, "{first} {last}");
}

/// The strips' own motions: the simulated flight after a small disturbance
/// is the linear motion of the matrix the modes come from, downwash lag
/// included.
#[test]
fn a_small_disturbance_moves_as_the_linear_motion() {
    let mut aircraft = balanced(0.05);
    let trim = hands_off(&mut aircraft);
    let along = find_modes(&mut aircraft, &trim).expect("modes").along;
    let base = trim.state(200.0);
    let push = 0.01 * trim.speed;
    let mut state = base;
    state.velocity[0] += push;
    let mut flight = FlightSession::from_state(aircraft, Wind::default(), state, trim.controls());
    let mut x = [push, 0.0, 0.0, 0.0];
    let dt = 1.0 / 480.0;
    for step in 1..=9600 {
        // The midpoint rule is plenty for a step this short.
        let rate = |x: &[f64; 4]| -> [f64; 4] {
            std::array::from_fn(|i| (0..4).map(|j| along[i][j] * x[j]).sum())
        };
        let half = rate(&x);
        let middle = std::array::from_fn(|i| x[i] + 0.5 * dt * half[i]);
        let whole = rate(&middle);
        x = std::array::from_fn(|i| x[i] + dt * whole[i]);
        flight.step(Controls::default());
        if step % 480 == 0 {
            let moved = flight.now().state.velocity[0] - base.velocity[0];
            near(moved / push, x[0] / push, 0.05, "forward speed");
        }
    }
}

/// Full up elevator: the wing stalls, and the flight says so.
#[test]
fn a_pulled_glider_stalls() {
    let mut aircraft = balanced(0.05);
    let trim = hands_off(&mut aircraft);
    let state = trim.state(200.0);
    let mut flight = FlightSession::from_state(aircraft, Wind::default(), state, trim.controls());
    let pull = Controls {
        elevator: 1.0,
        ..Controls::default()
    };
    while flight.time() < 3.0 {
        flight.step(pull);
    }
    let events = flight.take_events();
    assert!(
        matches!(events.first(), Some(Event::StallBegins { time }) if (0.1..1.5).contains(time)),
        "{events:?}"
    );
}

/// Right stick and right rudder go right.
#[test]
fn the_controls_turn_the_right_way() {
    let fly = |input: Controls| {
        let mut aircraft = balanced(0.05);
        let trim = hands_off(&mut aircraft);
        let state = trim.state(200.0);
        let mut flight =
            FlightSession::from_state(aircraft, Wind::default(), state, trim.controls());
        for _ in 0..96 {
            flight.step(input);
        }
        flight.now().state
    };
    let still = Controls::default();
    let rolled = fly(Controls {
        ailerons: 0.5,
        ..still
    });
    assert!(rolled.attitude.angles()[0] > 0.02, "{rolled:?}");
    let turned = fly(Controls {
        rudder: 0.5,
        ..still
    });
    assert!(turned.attitude.angles()[2] > 0.005, "{turned:?}");
    let raised = fly(Controls {
        elevator: 0.3,
        ..still
    });
    let lowered = fly(Controls {
        elevator: -0.3,
        ..still
    });
    assert!(raised.attitude.angles()[1] > lowered.attitude.angles()[1] + 0.02);
}

/// A nose-heavy glider whose elevator is too small is refused in words, and
/// flies all the same from a typed speed.
#[test]
fn an_unbalanced_glider_is_refused_in_words_and_still_flies() {
    let refused = |speed: Option<f64>| {
        let mut aircraft = glider(0.25, 20);
        let wanted = match speed {
            Some(speed) => TrimWanted::AtSpeed {
                speed,
                throttle: 0.0,
            },
            None => TrimWanted::Level { speed: 9.0 },
        };
        find_trim(&mut aircraft, wanted)
            .expect_err("no balance")
            .to_string()
    };
    let text = refused(Some(9.0));
    assert!(
        text.contains("with full up elevator the nose still drops"),
        "{text}"
    );
    let text = refused(Some(3.0));
    assert!(text.contains("the wings cannot carry"), "{text}");
    assert!(refused(None).contains("without a propeller"));
    let start = Start {
        height: 30.0,
        speed: Some(9.0),
        throttle: 0.0,
    };
    let mut flight =
        FlightSession::new(glider(0.25, 20), Wind::default(), start).expect("it flies");
    assert!(flight.trim().is_err());
    flight.advance(0.25, Controls::default());
    assert!((0.249..0.251).contains(&flight.time()));
}
