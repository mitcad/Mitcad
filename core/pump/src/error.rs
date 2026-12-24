// SPDX-License-Identifier: MIT
//! Why a pump cannot be calculated, in words.

use std::fmt;
use std::ops::RangeInclusive;

/// The blade counts the slip factor is used for.
pub const BLADES: RangeInclusive<u32> = 3..=12;
/// The specific speeds (rpm, m³/s, m) of radial impellers the losses hold
/// for.
pub const SPECIFIC_SPEEDS: RangeInclusive<f64> = 10.0..=60.0;

/// Why a calculation refused or stopped.
#[derive(Clone, Debug, PartialEq)]
pub enum PumpError {
    /// A value is missing, not finite or out of its range: what and how.
    Value(String),
    /// Fewer than 3 or more than 12 blades.
    Blades(u32),
    /// The blades lean forward at the outlet (their angle, degrees).
    ForwardBlades(f64),
    /// The liquid is thicker than the calculation was checked for (its
    /// viscosity and the limit, mm²/s).
    TooThick { viscosity: f64, limit: f64 },
    /// The losses eat the whole head (the speed, rpm).
    NoHead { speed: f64 },
    /// The specific speed is not a radial impeller's.
    SpecificSpeed(f64),
    /// The given casing's throat is far from one that suits the impeller,
    /// and the pump cannot be calculated with it (both m²).
    Throat { given: f64, suiting: f64 },
    /// The rounds between the leakage and the head did not settle.
    NotSettled,
    /// The caller cancelled the calculation.
    Cancelled,
}

impl fmt::Display for PumpError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PumpError::Value(text) => f.write_str(text),
            PumpError::Blades(count) => write!(
                f,
                "the impeller has {count} blades; the calculation holds for {} to {}",
                BLADES.start(),
                BLADES.end()
            ),
            PumpError::ForwardBlades(angle) => write!(
                f,
                "the blades lean forward at the outlet ({angle:.0}°); the calculation holds for blades that lean back"
            ),
            PumpError::TooThick { viscosity, limit } => write!(
                f,
                "the liquid's viscosity is {viscosity:.0} mm²/s; the calculation holds up to {limit:.0} mm²/s"
            ),
            PumpError::NoHead { speed } => write!(
                f,
                "at {speed:.0} rpm this impeller gives no head: the losses are larger than the head its blades give"
            ),
            PumpError::SpecificSpeed(value) => write!(
                f,
                "the impeller's specific speed is {value:.0}; the calculation holds for radial impellers, {:.0} to {:.0}",
                SPECIFIC_SPEEDS.start(),
                SPECIFIC_SPEEDS.end()
            ),
            PumpError::Throat { given, suiting } => write!(
                f,
                "the casing's throat area of {:.0} mm² is far from the {:.0} mm² that suits this impeller: check that it is the volute's smallest section",
                given * 1e6,
                suiting * 1e6
            ),
            PumpError::NotSettled => {
                f.write_str("the leakage and the head did not settle on common values")
            }
            PumpError::Cancelled => f.write_str("the analysis was cancelled"),
        }
    }
}

impl std::error::Error for PumpError {}
