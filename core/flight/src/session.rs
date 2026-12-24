// SPDX-License-Identifier: MIT
//! A flight: the aircraft, its start, the clock, the controls and what
//! happens on the way. The motion advances in steps of 1/480 s whatever the
//! caller's frames are, so the same inputs give the same flight.

use mitcad_vec3::{Vec3, add, norm};

use crate::air::{Controls, Load};
use crate::aircraft::Aircraft;
use crate::body::{Quat, State};
use crate::error::FlightError;
use crate::trim::{Trim, TrimWanted, find_trim};
use crate::wind::Wind;

/// Seconds of one step.
pub const STEP: f64 = 1.0 / 480.0;
/// The longest time one [`FlightSession::advance`] flies (s): a caller that
/// was held up does not make the flight jump.
pub const LONGEST_FRAME: f64 = 0.25;
/// Damping rate times step above which the step is divided. The method
/// itself is stable to 2.785; the accuracy asks for less.
const LARGEST_DAMPING: f64 = 0.5;
/// The most parts of a step.
const MOST_PARTS: usize = 64;
/// The share of the lifting area that counts as a stall, and the share under
/// which it has ended.
const STALL_BEGINS: f64 = 0.3;
const STALL_ENDS: f64 = 0.1;

/// How a flight starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Start {
    /// Of the centre of mass over the ground (m).
    pub height: f64,
    /// Through the air (m/s); none: the speed it balances at hands off.
    pub speed: Option<f64>,
    /// 0 to 1.
    pub throttle: f64,
}

/// What happened, and when (s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Event {
    StallBegins {
        time: f64,
    },
    StallEnds {
        time: f64,
    },
    /// The ground was touched at this speed over it (m/s).
    Ground {
        time: f64,
        speed: f64,
    },
}

/// Why a flight is over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum End {
    /// It touched the ground at this speed over it (m/s).
    Ground { speed: f64 },
    /// The motion is no longer a number or too fast for the steps.
    Broken,
}

/// The aircraft at a moment, for a display or a table.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FlightState {
    pub time: f64,
    pub state: State,
    /// Through the air (m/s).
    pub speed: f64,
    /// Of the centre of mass over the ground (m).
    pub height: f64,
    /// Radians.
    pub angle_of_attack: f64,
    /// From the right positive (radians).
    pub sideslip: f64,
    /// Upward (m/s).
    pub climb_rate: f64,
    /// The air's and the propellers' force up from the aircraft, in weights.
    pub load_factor: f64,
    /// The share of the lifting area that is stalled.
    pub stalled: f64,
    pub controls: Controls,
}

/// A flight.
pub struct FlightSession {
    aircraft: Aircraft,
    wind: Wind,
    trim: Result<Trim, FlightError>,
    first: State,
    first_controls: Controls,
    first_memory: Vec<f64>,
    /// The fastest damping (1/s) per m/s of speed.
    damping: f64,
    state: State,
    controls: Controls,
    steps: u64,
    left_over: f64,
    paused: bool,
    stalled: bool,
    events: Vec<Event>,
    end: Option<End>,
}

impl FlightSession {
    /// A flight from its trimmed state. An aircraft that cannot be balanced
    /// still flies when a speed is given, from level wings at an angle that
    /// carries it if there is one; [`FlightSession::trim`] says why it is
    /// not balanced.
    pub fn new(mut aircraft: Aircraft, wind: Wind, start: Start) -> Result<Self, FlightError> {
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !positive(start.height) {
            return Err(FlightError::Input(
                "the start height must be above 0".to_owned(),
            ));
        }
        if !(wind.speed.is_finite() && wind.speed >= 0.0 && wind.from.is_finite()) {
            return Err(FlightError::Input(
                "the wind's speed must not be negative".to_owned(),
            ));
        }
        let wanted = match start.speed {
            Some(speed) => TrimWanted::AtSpeed {
                speed,
                throttle: start.throttle,
            },
            None => TrimWanted::HandsOff {
                throttle: start.throttle,
            },
        };
        let trim = find_trim(&mut aircraft, wanted);
        let (state, controls) = match (&trim, start.speed) {
            (Ok(trim), _) => (trim.state(start.height), trim.controls()),
            (Err(FlightError::NoTrim(_)), Some(speed)) => {
                let alpha = 3.0_f64.to_radians();
                let state = State {
                    position: [0.0, 0.0, -start.height],
                    attitude: Quat::from_angles(0.0, alpha, 0.0),
                    velocity: [speed * alpha.cos(), 0.0, speed * alpha.sin()],
                    turn: [0.0; 3],
                };
                let controls = Controls {
                    throttle: start.throttle,
                    ..Controls::default()
                };
                (state, controls)
            }
            (Err(why), _) => return Err(why.clone()),
        };
        let mut session = Self::from_state(aircraft, wind, state, controls);
        session.trim = trim;
        Ok(session)
    }

    /// A flight from any state, its velocity through the air (the wind is
    /// added to it).
    pub fn from_state(
        mut aircraft: Aircraft,
        wind: Wind,
        mut state: State,
        controls: Controls,
    ) -> Self {
        let blown = state.attitude.to_body(wind.at(state.height()));
        state.velocity = add(state.velocity, blown);
        let flow = aircraft.flow(&state, &wind);
        aircraft.air.settle(&flow, &controls);
        let damping = fastest_damping(&aircraft, &state, &controls, &wind);
        let first_memory = aircraft.air.memory();
        Self {
            aircraft,
            wind,
            trim: Err(FlightError::NoTrim(
                "the flight starts from a given state".to_owned(),
            )),
            first: state,
            first_controls: controls,
            first_memory,
            damping,
            state,
            controls,
            steps: 0,
            left_over: 0.0,
            paused: false,
            stalled: false,
            events: Vec::new(),
            end: None,
        }
    }

    /// The trimmed state the flight starts from, or why there is none.
    pub fn trim(&self) -> Result<&Trim, &FlightError> {
        self.trim.as_ref()
    }

    pub fn aircraft(&self) -> &Aircraft {
        &self.aircraft
    }

    /// The controls the flight starts with. Its elevator, ailerons and
    /// rudder are the trim: an input's are added to them, so that a trimmed
    /// flight goes on when the stick is let go.
    pub fn first_controls(&self) -> Controls {
        self.first_controls
    }

    /// An input that changes nothing: the stick in the middle, the throttle
    /// of the start.
    pub fn hands_off(&self) -> Controls {
        Controls {
            throttle: self.first_controls.throttle,
            ..Controls::default()
        }
    }

    /// Back to the start, not paused.
    pub fn reset(&mut self) {
        self.state = self.first;
        self.controls = self.first_controls;
        self.aircraft.air.set_memory(&self.first_memory);
        self.steps = 0;
        self.left_over = 0.0;
        self.paused = false;
        self.stalled = false;
        self.events.clear();
        self.end = None;
    }

    pub fn set_paused(&mut self, paused: bool) {
        self.paused = paused;
    }

    pub fn paused(&self) -> bool {
        self.paused
    }

    /// Why the flight is over, when it is.
    pub fn end(&self) -> Option<End> {
        self.end
    }

    /// What has happened since it was last asked.
    pub fn take_events(&mut self) -> Vec<Event> {
        std::mem::take(&mut self.events)
    }

    /// Seconds flown.
    pub fn time(&self) -> f64 {
        self.steps as f64 * STEP
    }

    /// Flies on by `seconds` (at most [`LONGEST_FRAME`]) with the input
    /// held; what is less than a step is kept for the next call. A paused or
    /// ended flight stays where it is.
    pub fn advance(&mut self, seconds: f64, controls: Controls) -> FlightState {
        if !self.paused && self.end.is_none() && seconds > 0.0 {
            self.left_over += seconds.min(LONGEST_FRAME);
            // A frame that is a whole number of steps but for rounding.
            while self.left_over >= STEP * (1.0 - 1e-9) && self.end.is_none() {
                self.left_over -= STEP;
                self.step(controls);
            }
        }
        self.now()
    }

    /// One step of [`STEP`] seconds with an input (over the trim, see
    /// [`FlightSession::first_controls`]).
    pub fn step(&mut self, input: Controls) {
        if self.end.is_some() {
            return;
        }
        let (input, trim) = (input.clamped(), self.first_controls);
        self.controls = Controls {
            elevator: input.elevator + trim.elevator,
            ailerons: input.ailerons + trim.ailerons,
            rudder: input.rudder + trim.rudder,
            throttle: input.throttle,
        }
        .clamped();
        let flow = self.aircraft.flow(&self.state, &self.wind);
        let mut parts = 1;
        while self.damping * norm(flow.velocity) * STEP > LARGEST_DAMPING * parts as f64 {
            parts *= 2;
            if parts > MOST_PARTS {
                self.end = Some(End::Broken);
                return;
            }
        }
        for _ in 0..parts {
            let next =
                self.aircraft
                    .step(&self.state, &self.controls, &self.wind, STEP / parts as f64);
            if !next.is_finite() {
                self.end = Some(End::Broken);
                return;
            }
            self.state = next;
        }
        self.steps += 1;
        let time = self.time();
        let flow = self.aircraft.flow(&self.state, &self.wind);
        let share = self.aircraft.air.stalled(&flow, &self.controls);
        if !self.stalled && share >= STALL_BEGINS {
            self.stalled = true;
            self.events.push(Event::StallBegins { time });
        } else if self.stalled && share <= STALL_ENDS {
            self.stalled = false;
            self.events.push(Event::StallEnds { time });
        }
        if self.aircraft.lowest(&self.state) <= 0.0 {
            let speed = norm(self.state.velocity);
            self.events.push(Event::Ground { time, speed });
            self.end = Some(End::Ground { speed });
        }
    }

    /// The aircraft now.
    pub fn now(&self) -> FlightState {
        let state = self.state;
        let flow = self.aircraft.flow(&state, &self.wind);
        let [u, v, w] = flow.velocity;
        let speed = norm(flow.velocity);
        let load: Load = self.aircraft.load(&flow, &self.controls);
        FlightState {
            time: self.time(),
            state,
            speed,
            height: state.height(),
            angle_of_attack: w.atan2(u),
            sideslip: if speed > 0.0 { (v / speed).asin() } else { 0.0 },
            climb_rate: -state.attitude.to_ground(state.velocity)[2],
            load_factor: -load.force[2] / (self.aircraft.mass.mass() * self.aircraft.gravity),
            stalled: self.aircraft.air.stalled(&flow, &self.controls),
            controls: self.controls,
        }
    }
}

/// The fastest rate at which a turn or a sinking dies out (1/s), per m/s of
/// speed: it sets the step. It grows with the speed.
fn fastest_damping(aircraft: &Aircraft, state: &State, controls: &Controls, wind: &Wind) -> f64 {
    let speed = norm(aircraft.flow(state, wind).velocity);
    if speed < 1e-6 {
        return 0.0;
    }
    let mut fastest = 0.0_f64;
    for axis in 0..4 {
        let h = if axis < 3 { 1e-3 } else { 1e-3 * speed };
        let at = |by: f64| -> f64 {
            let mut moved = *state;
            if axis < 3 {
                moved.turn[axis] += by;
                aircraft.rate(&moved, controls, wind).turn[axis]
            } else {
                moved.velocity[2] += by;
                aircraft.rate(&moved, controls, wind).velocity[2]
            }
        };
        fastest = fastest.max((at(-h) - at(h)) / (2.0 * h));
    }
    if fastest.is_finite() {
        fastest / speed
    } else {
        0.0
    }
}

impl Aircraft {
    /// The height of the lowest of the outline's points over the ground, the
    /// centre of mass's when it has none (m).
    pub fn lowest(&self, state: &State) -> f64 {
        let over = |p: &Vec3| state.height() - state.attitude.to_ground(*p)[2];
        self.outline
            .iter()
            .map(over)
            .fold(None, |least: Option<f64>, h| {
                Some(least.map_or(h, |l| l.min(h)))
            })
            .unwrap_or_else(|| state.height())
    }
}
