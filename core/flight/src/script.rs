// SPDX-License-Identifier: MIT
//! A flight flown by a list of control inputs, for agents and tests.

use std::sync::atomic::{AtomicBool, Ordering};

use crate::air::Controls;
use crate::error::FlightError;
use crate::session::{End, Event, FlightSession, FlightState, STEP};

/// The longest flight a script flies (s).
pub const LONGEST_FLIGHT: f64 = 600.0;
/// The most states a track keeps.
pub const MOST_STATES: usize = 20_000;

/// The controls at a time (s).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Control {
    pub time: f64,
    pub controls: Controls,
}

/// Control inputs over time: straight between two of them, the first before
/// it and the last after it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Script(Vec<Control>);

impl Script {
    /// The times must grow and every value be in its range.
    pub fn new(controls: Vec<Control>) -> Result<Self, FlightError> {
        for (i, c) in controls.iter().enumerate() {
            if !(c.time.is_finite() && c.time >= 0.0) || (i > 0 && c.time <= controls[i - 1].time) {
                return Err(FlightError::Input(
                    "the controls' times must grow from 0 on".to_owned(),
                ));
            }
            if c.controls != c.controls.clamped() {
                return Err(FlightError::Input(
                    "elevator, ailerons and rudder go from -1 to 1 and the throttle from 0 to 1"
                        .to_owned(),
                ));
            }
        }
        Ok(Self(controls))
    }

    /// The controls at a time; none without inputs.
    pub fn at(&self, time: f64) -> Option<Controls> {
        let next = self.0.partition_point(|c| c.time <= time);
        let Some(after) = self.0.get(next) else {
            return self.0.last().map(|c| c.controls);
        };
        if next == 0 {
            return Some(after.controls);
        }
        let before = &self.0[next - 1];
        let share = (time - before.time) / (after.time - before.time);
        let mix = |a: f64, b: f64| a + share * (b - a);
        let (a, b) = (&before.controls, &after.controls);
        Some(Controls {
            elevator: mix(a.elevator, b.elevator),
            ailerons: mix(a.ailerons, b.ailerons),
            rudder: mix(a.rudder, b.rudder),
            throttle: mix(a.throttle, b.throttle),
        })
    }
}

/// A flown flight.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    /// Every `every` seconds from the start, and the last one.
    pub states: Vec<FlightState>,
    pub events: Vec<Event>,
    /// None: the time was up.
    pub end: Option<End>,
}

/// Flies `seconds` by the script (hands off without one),
/// keeping a state every `every` seconds. `cancel` stops it within a tenth
/// of a flown second; `progress` hears the share done.
pub fn fly(
    session: &mut FlightSession,
    script: &Script,
    seconds: f64,
    every: f64,
    cancel: Option<&AtomicBool>,
    progress: Option<&dyn Fn(f64)>,
) -> Result<Track, FlightError> {
    if !(seconds > 0.0 && seconds <= LONGEST_FLIGHT) {
        return Err(FlightError::Input(format!(
            "a flight takes more than 0 and at most {LONGEST_FLIGHT:.0} seconds"
        )));
    }
    if !(every.is_finite() && every >= STEP) || seconds / every > MOST_STATES as f64 {
        return Err(FlightError::Input(format!(
            "the states are at least 1/480 s apart and at most {MOST_STATES}"
        )));
    }
    let steps = (seconds / STEP).round().max(1.0) as u64;
    let keep = (every / STEP).round().max(1.0) as u64;
    let mut states = vec![session.now()];
    let mut events = Vec::new();
    for step in 0..steps {
        if step % 48 == 0 {
            if cancel.is_some_and(|c| c.load(Ordering::Relaxed)) {
                return Err(FlightError::Cancelled);
            }
            if let Some(progress) = progress {
                progress(step as f64 / steps as f64);
            }
        }
        let controls = script
            .at(session.time())
            .unwrap_or_else(|| session.hands_off());
        session.step(controls);
        events.extend(session.take_events());
        let over = session.end().is_some();
        if (step + 1) % keep == 0 || step + 1 == steps || over {
            states.push(session.now());
        }
        if over {
            break;
        }
    }
    Ok(Track {
        states,
        events,
        end: session.end(),
    })
}
