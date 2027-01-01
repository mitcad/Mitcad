// SPDX-License-Identifier: MIT
//! The trimmed state: the steady straight flight with its wings level in
//! which the forces and the pitching moment vanish. A search over the angle
//! of attack brackets it (and tells in words why there is none), Newton's
//! method closes it.

use crate::air::{Controls, Flow, Load};
use crate::aircraft::Aircraft;
use crate::body::{Quat, State};
use crate::error::FlightError;
use crate::linalg::solve;

/// Which steady flight is looked for.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum TrimWanted {
    /// Hands off: the elevator in the middle, at the speed that balances.
    HandsOff { throttle: f64 },
    /// At a speed, with the elevator that balances it.
    AtSpeed { speed: f64, throttle: f64 },
    /// Level at a speed, with the elevator and throttle that hold it.
    Level { speed: f64 },
}

/// A steady flight.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Trim {
    /// Through the air (m/s).
    pub speed: f64,
    /// The angle of attack of the aircraft's x axis (radians).
    pub angle_of_attack: f64,
    /// The path's angle over the horizon, negative in a glide (radians).
    pub climb: f64,
    pub elevator: f64,
    pub throttle: f64,
    /// How far the neutral point is behind the centre of mass (m); negative
    /// is unstable.
    pub neutral_point_behind: f64,
    /// The share of the lifting area that is stalled.
    pub stalled: f64,
}

impl Trim {
    pub fn controls(&self) -> Controls {
        Controls {
            elevator: self.elevator,
            throttle: self.throttle,
            ..Controls::default()
        }
    }

    /// The state in still air at a height.
    pub fn state(&self, height: f64) -> State {
        let (sin, cos) = self.angle_of_attack.sin_cos();
        State {
            position: [0.0, 0.0, -height],
            attitude: Quat::from_angles(0.0, self.climb + self.angle_of_attack, 0.0),
            velocity: [self.speed * cos, 0.0, self.speed * sin],
            turn: [0.0; 3],
        }
    }
}

/// The angles of attack searched (degrees): well past any stall.
const FIRST_ANGLE: i32 = -10;
const LAST_ANGLE: i32 = 24;

fn flow_at(aircraft: &Aircraft, speed: f64, alpha: f64, pitch: f64) -> Flow {
    let (sin, cos) = alpha.sin_cos();
    Flow {
        velocity: [speed * cos, 0.0, speed * sin],
        turn: [0.0; 3],
        down: Quat::from_angles(0.0, pitch, 0.0).to_body([0.0, 0.0, 1.0]),
        density: aircraft.density,
        viscosity: aircraft.viscosity,
    }
}

/// The load with the air's memory at rest in the flow.
fn settled_load(aircraft: &mut Aircraft, flow: &Flow, controls: &Controls) -> Load {
    aircraft.air.settle(flow, controls);
    aircraft.load(flow, controls)
}

/// The part of the load across the path, up.
fn lift(load: &Load, alpha: f64) -> f64 {
    let (sin, cos) = alpha.sin_cos();
    load.force[0] * sin - load.force[2] * cos
}

/// The speed at which the lift carries the weight at an angle of attack.
fn carrying_speed(
    aircraft: &mut Aircraft,
    alpha: f64,
    controls: &Controls,
    guess: f64,
) -> Option<f64> {
    let weight = aircraft.mass.mass() * aircraft.gravity;
    let mut speed = guess;
    for _ in 0..12 {
        let flow = flow_at(aircraft, speed, alpha, 0.0);
        let load = settled_load(aircraft, &flow, controls);
        let lift = lift(&load, alpha);
        if !(lift.is_finite() && lift > 0.0) {
            return None;
        }
        let next = (speed * (weight / lift).sqrt()).clamp(0.1 * speed, 10.0 * speed);
        let done = (next - speed).abs() < 1e-6 * speed;
        speed = next;
        if done {
            break;
        }
    }
    (0.1..1000.0).contains(&speed).then_some(speed)
}

struct Guess {
    alpha: f64,
    speed: f64,
    elevator: f64,
}

/// Where the pitching moment changes sign over the angle of attack, each
/// angle at the speed that carries the weight: the stable crossing (the
/// moment falls with the angle) when there is one. An angle at which a part
/// is stalled or the air does not come to rest tells nothing of the balance.
fn hands_off_guess(aircraft: &mut Aircraft, throttle: f64) -> Result<Guess, FlightError> {
    let controls = Controls {
        throttle,
        ..Controls::default()
    };
    let mut before: Option<(f64, f64, f64)> = None;
    let mut found: Option<(bool, Guess)> = None;
    let mut speed = 10.0;
    let mut nose = [false; 2];
    let mut lifts = false;
    // Whether another center of gravity would balance it, and steadily.
    let mut movable = false;
    for degrees in FIRST_ANGLE..=LAST_ANGLE {
        let alpha = f64::from(degrees).to_radians();
        let Some(carrying) = carrying_speed(aircraft, alpha, &controls, speed) else {
            before = None;
            continue;
        };
        speed = carrying;
        lifts = true;
        let flow = flow_at(aircraft, speed, alpha, alpha);
        let rests = aircraft.air.settle(&flow, &controls);
        if aircraft.air.stalled(&flow, &controls) > 0.0 {
            // A wing that begins to stall drops the nose, which would balance
            // any aircraft: a stalled glide is not the flight looked for.
            if nose != [false; 2] {
                break;
            }
            // A tail may be stalled at the first angles and not later.
            continue;
        }
        if !rests {
            before = None;
            continue;
        }
        // Per dynamic pressure, so that the slow and the fast compare.
        let moment = aircraft.load(&flow, &controls).moment[1] / (speed * speed);
        nose[usize::from(moment > 0.0)] = true;
        if let Some((alpha0, speed0, moment0)) = before {
            // The lift is the weight at each angle, so the center of gravity
            // that balances one is off by the moment over the weight. There
            // the balance is stable when that way falls with the angle.
            movable |= moment * speed * speed < moment0 * speed0 * speed0;
            if (moment0 > 0.0) != (moment > 0.0) {
                let share = moment0 / (moment0 - moment);
                let stable = moment < moment0;
                if found.as_ref().is_none_or(|(was, _)| stable && !was) {
                    found = Some((
                        stable,
                        Guess {
                            alpha: alpha0 + share * (alpha - alpha0),
                            speed: speed0 + share * (speed - speed0),
                            elevator: 0.0,
                        },
                    ));
                }
            }
        }
        before = Some((alpha, speed, moment));
    }
    match (found, nose, movable) {
        (Some((_, guess)), ..) => Ok(guess),
        _ if !lifts => Err(FlightError::NoTrim(
            "the wings lift at no angle: check the direction of flight".to_owned(),
        )),
        (None, [false, true], true) => Err(FlightError::NoTrim(
            "hands off, the nose rises at every speed: move the center of gravity forward, or give a speed to start from"
                .to_owned(),
        )),
        (None, [true, false], true) => Err(FlightError::NoTrim(
            "hands off, the nose drops at every speed: move the center of gravity back, or give a speed to start from"
                .to_owned(),
        )),
        _ => Err(FlightError::NoTrim(
            "no steady flight was found: give a speed to start from".to_owned(),
        )),
    }
}

/// The angle at which the wings carry the weight at a speed, before the lift
/// has its highest value, and the elevator that balances it.
fn at_speed_guess(
    aircraft: &mut Aircraft,
    speed: f64,
    throttle: f64,
) -> Result<Guess, FlightError> {
    let weight = aircraft.mass.mass() * aircraft.gravity;
    let mut elevator = 0.0;
    let mut alpha = 0.0;
    // The elevator's own lift moves the angle a little: twice is enough for
    // a start.
    for _ in 0..3 {
        let controls = Controls {
            elevator,
            throttle,
            ..Controls::default()
        };
        let mut before: Option<(f64, f64)> = None;
        let mut crossing = None;
        let mut most = 0.0_f64;
        for degrees in FIRST_ANGLE..=LAST_ANGLE {
            let angle = f64::from(degrees).to_radians();
            let flow = flow_at(aircraft, speed, angle, angle);
            let load = settled_load(aircraft, &flow, &controls);
            let excess = lift(&load, angle) - weight;
            most = most.max(excess + weight);
            if let Some((angle0, excess0)) = before
                && excess0 < 0.0
                && excess >= 0.0
            {
                crossing = Some(angle0 + (angle - angle0) * excess0 / (excess0 - excess));
                break;
            }
            before = Some((angle, excess));
        }
        let Some(angle) = crossing else {
            if most <= 0.0 {
                return Err(FlightError::NoTrim(
                    "the wings lift at no angle: check the direction of flight".to_owned(),
                ));
            }
            if most >= weight {
                return Err(FlightError::NoTrim(format!(
                    "at {speed:.1} m/s the wings lift more than the weight at every angle: give a lower speed"
                )));
            }
            return Err(FlightError::NoTrim(format!(
                "at {speed:.1} m/s the wings cannot carry the aircraft: it needs about {:.1} m/s",
                speed * (weight / most).sqrt()
            )));
        };
        alpha = angle;
        let flow = flow_at(aircraft, speed, alpha, alpha);
        let mut moment = |elevator: f64| {
            let controls = Controls {
                elevator,
                throttle,
                ..Controls::default()
            };
            settled_load(aircraft, &flow, &controls).moment[1]
        };
        // Bisection between full down and full up.
        let (mut down, mut up) = (-1.0, 1.0);
        let (at_down, at_up) = (moment(down), moment(up));
        if at_up <= at_down {
            return Err(FlightError::NoTrim(
                "the aircraft has no elevator that turns its nose: it can only be flown hands off"
                    .to_owned(),
            ));
        }
        if at_up < 0.0 {
            return Err(FlightError::NoTrim(
                "the aircraft cannot be balanced: with full up elevator the nose still drops. Move the center of gravity back"
                    .to_owned(),
            ));
        }
        if at_down > 0.0 {
            return Err(FlightError::NoTrim(
                "the aircraft cannot be balanced: with full down elevator the nose still rises. Move the center of gravity forward"
                    .to_owned(),
            ));
        }
        for _ in 0..20 {
            let middle = 0.5 * (down + up);
            if moment(middle) < 0.0 {
                down = middle;
            } else {
                up = middle;
            }
        }
        elevator = 0.5 * (down + up);
    }
    Ok(Guess {
        alpha,
        speed,
        elevator,
    })
}

/// Finds the steady flight; the air's memory is left at rest in it.
pub fn find_trim(aircraft: &mut Aircraft, wanted: TrimWanted) -> Result<Trim, FlightError> {
    let (throttle, given) = match wanted {
        TrimWanted::HandsOff { throttle } => (throttle, None),
        TrimWanted::AtSpeed { speed, throttle } => (throttle, Some(speed)),
        TrimWanted::Level { speed } => (0.5, Some(speed)),
    };
    if !(0.0..=1.0).contains(&throttle) {
        return Err(FlightError::Input(
            "the throttle must be from 0 to 1".to_owned(),
        ));
    }
    if let Some(speed) = given
        && !(speed.is_finite() && speed > 0.0)
    {
        return Err(FlightError::Input("the speed must be above 0".to_owned()));
    }
    let level = matches!(wanted, TrimWanted::Level { .. });
    if level && aircraft.engines.is_empty() {
        return Err(FlightError::NoTrim(
            "without a propeller the aircraft cannot hold its height".to_owned(),
        ));
    }
    let guess = match given {
        None => hands_off_guess(aircraft, throttle)?,
        Some(speed) => at_speed_guess(aircraft, speed, throttle)?,
    };
    let weight = aircraft.mass.mass() * aircraft.gravity;
    // The unknowns: the angle of attack, the pitch (or the throttle in level
    // flight), and the elevator (or the speed, as a share of the guess).
    let unpack = |x: &[f64; 3]| {
        let alpha = x[0];
        let (pitch, throttle) = if level {
            (alpha, x[1])
        } else {
            (x[1], throttle)
        };
        let (speed, elevator) = match given {
            Some(speed) => (speed, x[2]),
            None => (guess.speed * x[2], 0.0),
        };
        let controls = Controls {
            elevator,
            throttle,
            ..Controls::default()
        };
        (alpha, pitch, speed, controls)
    };
    let residual = |aircraft: &mut Aircraft, x: &[f64; 3]| -> [f64; 3] {
        let (alpha, pitch, speed, controls) = unpack(x);
        let flow = flow_at(aircraft, speed, alpha, pitch);
        let load = settled_load(aircraft, &flow, &controls);
        // The moment over the weight on an arm of a tenth of a metre.
        [
            load.force[0] / weight + flow.down[0],
            load.force[2] / weight + flow.down[2],
            load.moment[1] / (0.1 * weight),
        ]
    };
    let size = |r: &[f64; 3]| r.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
    let mut x = [
        guess.alpha,
        if level { 0.5 } else { guess.alpha - 0.07 },
        if given.is_some() { guess.elevator } else { 1.0 },
    ];
    let mut r = residual(aircraft, &x);
    for _ in 0..60 {
        if size(&r) < 1e-10 {
            break;
        }
        let mut jacobian = [0.0; 9];
        for j in 0..3 {
            let h = 1e-5;
            let (mut plus, mut minus) = (x, x);
            plus[j] += h;
            minus[j] -= h;
            let (rp, rm) = (residual(aircraft, &plus), residual(aircraft, &minus));
            for i in 0..3 {
                jacobian[i * 3 + j] = (rp[i] - rm[i]) / (2.0 * h);
            }
        }
        let mut dx = r.map(|v| -v);
        if !solve(&mut jacobian, &mut dx) {
            break;
        }
        // Steps that make it worse are shortened.
        let mut share = 1.0;
        let mut better = false;
        for _ in 0..12 {
            let next = std::array::from_fn(|i| {
                let largest = if i == 2 { 0.3 } else { 0.1 };
                x[i] + share * dx[i].clamp(-largest, largest)
            });
            let at_next = residual(aircraft, &next);
            if size(&at_next).is_finite() && size(&at_next) < size(&r) {
                (x, r, better) = (next, at_next, true);
                break;
            }
            share *= 0.5;
        }
        if !better {
            break;
        }
    }
    let (alpha, pitch, speed, controls) = unpack(&x);
    if size(&r) >= 1e-6 {
        return Err(FlightError::NoTrim(
            "no steady flight was found: give a speed to start from".to_owned(),
        ));
    }
    if level && !(0.0..=1.0).contains(&controls.throttle) {
        return Err(FlightError::NoTrim(format!(
            "at {speed:.1} m/s the propeller cannot hold the height at full throttle"
        )));
    }
    // How the force and the moment change with the angle at this speed.
    let mut at = |alpha: f64| {
        let flow = flow_at(aircraft, speed, alpha, pitch);
        settled_load(aircraft, &flow, &controls)
    };
    let h = 1e-4;
    let (above, below) = (at(alpha + h), at(alpha - h));
    let neutral_point_behind =
        (above.moment[1] - below.moment[1]) / (above.force[2] - below.force[2]);
    let flow = flow_at(aircraft, speed, alpha, pitch);
    aircraft.air.settle(&flow, &controls);
    Ok(Trim {
        speed,
        angle_of_attack: alpha,
        climb: pitch - alpha,
        elevator: controls.elevator,
        throttle: controls.throttle,
        neutral_point_behind,
        stalled: aircraft.air.stalled(&flow, &controls),
    })
}
