// SPDX-License-Identifier: MIT
//! The power the impeller's outer faces lose to the liquid beside them
//! (Zhang and Li, Physics of Fluids 35, 2023, 077104, eq. A36 to A42).

use std::f64::consts::PI;

use crate::liquid::Liquid;

/// One outer face of the impeller.
#[derive(Clone, Copy, Debug)]
pub struct Side {
    /// The impeller's outer radius and the radius the face begins at.
    pub outer: f64,
    pub inner: f64,
    /// The gap between the face and the casing.
    pub gap: f64,
    /// The volute's width.
    pub volute_width: f64,
    /// The face's equivalent sand roughness.
    pub roughness: f64,
    /// The liquid leaking inward along the face.
    pub leakage: f64,
}

/// The shape factor of closed impellers (A36).
const SHAPE: f64 = 1.22;
/// The seals' and bearings' share and the real flow beside the impeller
/// (A42).
const REAL_FLOW: f64 = 1.75;

/// The torque coefficient of one face: the largest of the laminar ones,
/// the smooth turbulent and the rough one (A39 to A41), which leaves no step
/// between the ranges. The source chooses otherwise at two places: it takes
/// the rough one only above a roughness of 100 ν/(ω r) (A38), so very smooth
/// faces in water (under 0.012 mm on the README's pump D) come out up to 64 %
/// too high here, and its smooth rule falls at a Reynolds number of 2·10⁴,
/// where it misses pump A's thick oils by 20 points and the largest does not.
pub fn torque_coefficient(side: &Side, reynolds: f64) -> f64 {
    let close = 2.0 * PI * side.outer / (side.gap * reynolds);
    let laminar = 2.67 / reynolds.sqrt();
    let smooth = 0.0622 / reynolds.powf(0.2);
    let rough = (side.roughness / side.outer).powf(0.25)
        * (side.gap / side.outer).powf(0.1)
        * (side.volute_width / side.gap).powf(0.2)
        / reynolds.powf(0.2);
    0.5 * close.max(laminar).max(smooth).max(rough)
}

/// The power lost at one face with its share of the seals and bearings.
pub fn power(side: &Side, omega: f64, liquid: &Liquid) -> f64 {
    let reynolds = omega * side.outer * side.outer / liquid.viscosity;
    let leaking = (-300.0 * side.leakage / (PI * side.outer.powi(3) * omega)
        * (side.outer / side.inner - 1.0))
        .exp();
    REAL_FLOW
        * 0.5
        * torque_coefficient(side, reynolds)
        * SHAPE
        * leaking
        * liquid.density
        * omega.powi(3)
        * (side.outer.powi(5) - side.inner.powi(5))
}
