// SPDX-License-Identifier: MIT
//! Air forces by stability derivatives about a trimmed state (Etkin and
//! Reid, Dynamics of Flight, 3rd ed., 1996, chapter 4). Lift grows without a
//! limit here, so this model is not for flying: its use is that published
//! aircraft and their motions are given this way, and hold the equations,
//! the modes and the integration to account.

use mitcad_vec3::{Vec3, dot, scale};

use crate::air::{AirModel, Controls, Flow, Load};

/// Dimensional derivatives in stability axes (x along the trimmed flight,
/// level), in SI units: forces and moments per m/s and per rad/s, and per
/// m/s² for the ones to the rate of `w`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Derivatives {
    pub x_u: f64,
    pub x_w: f64,
    pub x_q: f64,
    pub z_u: f64,
    pub z_w: f64,
    pub z_q: f64,
    pub z_w_rate: f64,
    pub m_u: f64,
    pub m_w: f64,
    pub m_q: f64,
    pub m_w_rate: f64,
    pub y_v: f64,
    pub y_p: f64,
    pub y_r: f64,
    pub l_v: f64,
    pub l_p: f64,
    pub l_r: f64,
    pub n_v: f64,
    pub n_p: f64,
    pub n_r: f64,
}

/// An aircraft in level flight at `speed` with its derivatives.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LinearModel {
    pub derivatives: Derivatives,
    /// The trimmed speed (m/s).
    pub speed: f64,
    /// Its weight (N) and mass (kg).
    pub weight: f64,
    pub mass: f64,
}

impl AirModel for LinearModel {
    fn load(&self, flow: &Flow, _controls: &Controls) -> Load {
        let d = &self.derivatives;
        let [u, v, w] = [
            flow.velocity[0] - self.speed,
            flow.velocity[1],
            flow.velocity[2],
        ];
        let [p, q, r] = flow.turn;
        // The part of the weight that is not along the trimmed z turns with
        // the attitude; the trimmed lift stays with the body.
        let z = d.z_u * u + d.z_w * w + d.z_q * q;
        // The rate of w from its own equation, as the derivatives to it are
        // forces that depend on what they cause.
        let gravity: Vec3 = scale(flow.down, self.weight);
        let turned = dot(gravity, [0.0, 0.0, 1.0]) - self.weight;
        let w_rate =
            (z + turned + self.mass * (q * flow.velocity[0] - p * v)) / (self.mass - d.z_w_rate);
        Load {
            force: [
                d.x_u * u + d.x_w * w + d.x_q * q,
                d.y_v * v + d.y_p * p + d.y_r * r,
                -self.weight + z + d.z_w_rate * w_rate,
            ],
            moment: [
                d.l_v * v + d.l_p * p + d.l_r * r,
                d.m_u * u + d.m_w * w + d.m_q * q + d.m_w_rate * w_rate,
                d.n_v * v + d.n_p * p + d.n_r * r,
            ],
        }
    }
}
