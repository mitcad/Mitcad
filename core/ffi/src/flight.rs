// SPDX-License-Identifier: MIT
//! Test flights for the application (mitcad#6077): the flight of the 3D
//! view, advanced frame by frame with plain numbers, and a flight by
//! control inputs over time, flown on any thread.

use mitcad_flight::{Controls, End, FlightSession, FlightState};
use mitcad_model_api::ApiError;

use crate::Document;
use crate::ffi;

/// A flight of the 3D view. It holds copies of what it needs, so the
/// document stays free and is never changed by it.
pub struct ViewFlight(FlightSession);

/// A `simulation_flight` query prepared for another thread.
pub struct ScriptedFlight(mitcad_model_api::PreparedFlight);

impl Document {
    pub(crate) fn prepare_flight(&self, study: &str) -> Result<Box<ViewFlight>, ApiError> {
        Ok(Box::new(ViewFlight(mitcad_ffi_queries::prepare_flight(
            &self.0, study,
        )?)))
    }

    pub(crate) fn prepare_simulation_flight(
        &self,
        request: &str,
    ) -> Result<Box<ScriptedFlight>, ApiError> {
        Ok(Box::new(ScriptedFlight(
            mitcad_ffi_queries::prepare_simulation_flight(&self.0, request)?,
        )))
    }
}

fn frame(state: &FlightState, end: Option<End>) -> ffi::FlightFrame {
    let (over, ground_speed) = match end {
        None => (false, -1.0),
        Some(End::Ground { speed }) => (true, speed),
        Some(End::Broken) => (true, -1.0),
    };
    ffi::FlightFrame {
        time: state.time,
        position: state.state.position,
        attitude: state.state.attitude.0,
        speed: state.speed,
        height: state.height,
        climb_rate: state.climb_rate,
        angle_of_attack: state.angle_of_attack,
        stalled: state.stalled,
        throttle: state.controls.throttle,
        over,
        ground_speed,
    }
}

impl ViewFlight {
    pub(crate) fn advance(
        &mut self,
        seconds: f64,
        elevator: f64,
        ailerons: f64,
        rudder: f64,
        throttle: f64,
    ) -> ffi::FlightFrame {
        let state = self.0.advance(
            seconds,
            Controls {
                elevator,
                ailerons,
                rudder,
                throttle,
            },
        );
        frame(&state, self.0.end())
    }

    pub(crate) fn now(&self) -> ffi::FlightFrame {
        frame(&self.0.now(), self.0.end())
    }

    pub(crate) fn reset(&mut self) {
        self.0.reset();
    }

    pub(crate) fn set_paused(&mut self, paused: bool) {
        self.0.set_paused(paused);
    }

    pub(crate) fn start_throttle(&self) -> f64 {
        self.0.hands_off().throttle
    }

    pub(crate) fn has_propeller(&self) -> bool {
        !self.0.aircraft().engines.is_empty()
    }

    pub(crate) fn no_balance(&self) -> String {
        self.0
            .trim()
            .err()
            .map(ToString::to_string)
            .unwrap_or_default()
    }
}

impl ScriptedFlight {
    pub(crate) fn run(&self) -> Result<String, ApiError> {
        Ok(self.0.run()?.to_string())
    }

    pub(crate) fn cancel(&self) {
        self.0.cancel();
    }

    pub(crate) fn progress(&self) -> f64 {
        self.0.progress()
    }
}
