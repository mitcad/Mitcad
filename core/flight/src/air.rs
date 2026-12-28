// SPDX-License-Identifier: MIT
//! What an air model is: the forces and moments of the air on the aircraft
//! for a flow and the controls. The strips ([`crate::strips`]) are the one
//! that flies; the derivatives ([`crate::linear`]) are the one with
//! published motions.

use mitcad_vec3::{Vec3, add};

/// A force (N) and a moment (N·m) about the centre of mass, in body axes.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Load {
    pub force: Vec3,
    pub moment: Vec3,
}

impl Load {
    pub fn plus(self, other: Load) -> Load {
        Load {
            force: add(self.force, other.force),
            moment: add(self.moment, other.moment),
        }
    }
}

/// The controls: elevator, ailerons and rudder from -1 to 1, throttle from
/// 0 to 1. A positive elevator raises the nose, positive ailerons roll to
/// the right and a positive rudder turns the nose to the right.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Controls {
    pub elevator: f64,
    pub ailerons: f64,
    pub rudder: f64,
    pub throttle: f64,
}

impl Controls {
    /// Within their ranges; a value that is no number counts as the middle.
    pub fn clamped(self) -> Self {
        let within = |v: f64, low: f64| if v.is_nan() { 0.0 } else { v.clamp(low, 1.0) };
        Self {
            elevator: within(self.elevator, -1.0),
            ailerons: within(self.ailerons, -1.0),
            rudder: within(self.rudder, -1.0),
            throttle: within(self.throttle, 0.0),
        }
    }
}

/// How the aircraft moves through the air.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Flow {
    /// The centre of mass through the air, in body axes (m/s).
    pub velocity: Vec3,
    /// The turning rates in body axes (rad/s).
    pub turn: Vec3,
    /// The unit vector down, in body axes.
    pub down: Vec3,
    /// The air's density (kg/m³).
    pub density: f64,
    /// Its dynamic viscosity (Pa·s).
    pub viscosity: f64,
}

/// The air forces of an aircraft. A model may remember something of the
/// flow before (the strips' downwash follows with a lag): its memory moves
/// only in [`AirModel::follow`] and [`AirModel::settle`], so the forces
/// within one step are a plain function of the state.
pub trait AirModel: Send {
    /// The forces with the memory as it is.
    fn load(&self, flow: &Flow, controls: &Controls) -> Load;

    /// Moves the memory `dt` seconds on in this flow.
    fn follow(&mut self, _flow: &Flow, _controls: &Controls, _dt: f64) {}

    /// Moves the memory to where it stays in this flow. False when it does
    /// not come to rest (past stall).
    fn settle(&mut self, _flow: &Flow, _controls: &Controls) -> bool {
        true
    }

    /// Moves what is not behind in this flow (no lag in
    /// [`AirModel::memory_lag`]) to where it stays, the rest of the memory
    /// held.
    fn catch_up(&mut self, _flow: &Flow, _controls: &Controls) {}

    /// The memory's numbers, for the motion's linearisation.
    fn memory(&self) -> Vec<f64> {
        Vec::new()
    }

    fn set_memory(&mut self, _memory: &[f64]) {}

    /// How many seconds each number of the memory is behind in this flow.
    fn memory_lag(&self, _flow: &Flow) -> Vec<f64> {
        Vec::new()
    }

    /// The share of the lifting area that is stalled (0 to 1).
    fn stalled(&self, _flow: &Flow, _controls: &Controls) -> f64 {
        0.0
    }

    /// The mass of the air that moves with the wing up and down (kg), which
    /// the equations leave out.
    fn moved_air(&self, _density: f64) -> f64 {
        0.0
    }
}
