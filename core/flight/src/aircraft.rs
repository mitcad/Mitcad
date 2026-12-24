// SPDX-License-Identifier: MIT
//! The aircraft: its mass, its air model and its propellers in one place,
//! and the rates of its motion.

use mitcad_airfoil::Air;
use mitcad_vec3::{Vec3, add, sub};

use crate::air::{AirModel, Controls, Flow, Load};
use crate::body::{self, Mass, Rate, State};
use crate::thrust::Engine;
use crate::wind::Wind;

/// The standard gravity (m/s²).
pub const GRAVITY: f64 = 9.80665;

pub struct Aircraft {
    pub mass: Mass,
    pub air: Box<dyn AirModel>,
    pub engines: Vec<Engine>,
    /// Points of its outline from the centre of mass, in body axes (m): the
    /// first that touches the ground ends a flight.
    pub outline: Vec<Vec3>,
    /// The air's density (kg/m³).
    pub density: f64,
    /// Its dynamic viscosity (Pa·s).
    pub viscosity: f64,
    /// m/s², down.
    pub gravity: f64,
}

impl Aircraft {
    /// A glider in air of a height and temperature.
    pub fn new(mass: Mass, model: Box<dyn AirModel>, air: Air) -> Self {
        Self {
            mass,
            air: model,
            engines: Vec::new(),
            outline: Vec::new(),
            density: air.density,
            viscosity: air.viscosity,
            gravity: GRAVITY,
        }
    }

    /// How a state moves through the air.
    pub fn flow(&self, state: &State, wind: &Wind) -> Flow {
        let wind = state.attitude.to_body(wind.at(state.height()));
        Flow {
            velocity: sub(state.velocity, wind),
            turn: state.turn,
            down: state.attitude.to_body([0.0, 0.0, 1.0]),
            density: self.density,
            viscosity: self.viscosity,
        }
    }

    /// The air's and the propellers' forces.
    pub fn load(&self, flow: &Flow, controls: &Controls) -> Load {
        self.engines
            .iter()
            .fold(self.air.load(flow, controls), |sum, engine| {
                sum.plus(engine.load(flow, controls))
            })
    }

    fn spin(&self, controls: &Controls) -> Vec3 {
        self.engines
            .iter()
            .fold([0.0; 3], |sum, engine| add(sum, engine.spin(controls)))
    }

    /// The rates of a state, with the air's memory as it is.
    pub fn rate(&self, state: &State, controls: &Controls, wind: &Wind) -> Rate {
        let load = self.load(&self.flow(state, wind), controls);
        body::rate(state, &self.mass, &load, self.gravity, self.spin(controls))
    }

    /// One step of `dt` seconds: the motion with the air's memory held, then
    /// the memory in the flow it arrives in.
    pub fn step(&mut self, state: &State, controls: &Controls, wind: &Wind, dt: f64) -> State {
        let next = body::step(state, dt, |s| self.rate(s, controls, wind));
        if next.is_finite() {
            let flow = self.flow(&next, wind);
            self.air.follow(&flow, controls, dt);
        }
        next
    }
}
