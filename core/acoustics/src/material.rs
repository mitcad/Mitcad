// SPDX-License-Identifier: MIT
//! Damping material: a fibrous or open-celled filling by its flow
//! resistivity alone (Miki, "Acoustical properties of porous materials:
//! Modifications of Delany–Bazley models", J. Acoust. Soc. Jpn. (E) 11,
//! 1990, equations 34 to 37).

use crate::Complex;
use crate::air::Air;

/// What a damping material is to a wave at one frequency, as a fluid of its
/// own (time runs as `e^{+jωt}`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EqualFluid {
    /// Its effective density, kg/m³.
    pub density: Complex,
    /// Its effective stiffness against a squeeze, Pa.
    pub stiffness: Complex,
}

/// Miki's laws give the characteristic impedance and the wave number over
/// `x = f / σ`:
///
/// - `Z = ρ c [1 + 0.070 x^−0.632 − 0.107 j x^−0.632]`
/// - `k = ω / c [1 + 0.109 x^−0.618 − 0.160 j x^−0.618]`
///
/// from `5.50, 8.43, 7.81, 11.41` with `10³ x`, `x` in SI units. They were
/// fitted for `x` from 0.01 to 1. Below it the impedance and the wave number
/// keep their signs, which is why Miki changed the older coefficients, but
/// their quotient, the stiffness, would give half a percent of its energy
/// back to the wave (felt at 20 Hz): there it has no loss of its own.
pub fn miki(air: &Air, flow_resistivity: f64, frequency: f64) -> EqualFluid {
    let x = 1e3 * frequency / flow_resistivity.max(1e-9);
    let of_impedance = x.powf(-0.632);
    let of_number = x.powf(-0.618);
    let impedance = Complex::new(1.0 + 5.50 * of_impedance, -8.43 * of_impedance)
        * (air.density * air.sound_speed);
    let slowness =
        Complex::new(1.0 + 7.81 * of_number, -11.41 * of_number) * (1.0 / air.sound_speed);
    let stiffness = impedance / slowness;
    EqualFluid {
        density: impedance * slowness,
        stiffness: Complex::new(stiffness.re, stiffness.im.max(0.0)),
    }
}

/// The flow resistivity of the usual fillings, N s/m⁴: middle values of the
/// ranges that Cox and D'Antonio, "Acoustic Absorbers and Diffusers", and
/// makers' sheets give. A product's own value is better.
pub mod usual {
    /// Loose polyester or natural wool.
    pub const WOOL: f64 = 5_000.0;
    /// Open-celled foam.
    pub const FOAM: f64 = 10_000.0;
    /// Felt.
    pub const FELT: f64 = 30_000.0;
}
