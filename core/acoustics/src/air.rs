// SPDX-License-Identifier: MIT
//! The air, levels in decibels, and the frequencies of a chart.

use crate::Complex;

/// The pressure of 0 dB, Pa (rms).
pub const REFERENCE_PRESSURE: f64 = 20e-6;

/// Dry air at rest.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Air {
    /// Density, kg/m³.
    pub density: f64,
    /// Speed of sound, m/s.
    pub sound_speed: f64,
}

impl Default for Air {
    /// At 20 °C and 101.325 kPa, its speed of sound rounded to 343 m/s.
    fn default() -> Self {
        Self {
            density: 1.204,
            sound_speed: 343.0,
        }
    }
}

impl Air {
    /// Dry air at a temperature (°C) and 101.325 kPa, an ideal gas:
    /// `ρ = p / (R T)` with R = 287.05 J/(kg K), `c = √(1.4 R T)`.
    pub fn at(celsius: f64) -> Self {
        let kelvin = celsius + 273.15;
        Self {
            density: 101_325.0 / (287.05 * kelvin),
            sound_speed: (1.4 * 287.05 * kelvin).sqrt(),
        }
    }

    /// Its stiffness against a quick squeeze, `ρ c²`, Pa.
    pub fn stiffness(&self) -> f64 {
        self.density * self.sound_speed * self.sound_speed
    }

    /// The wave number `2 π f / c`, 1/m.
    pub fn wave_number(&self, frequency: f64) -> f64 {
        std::f64::consts::TAU * frequency / self.sound_speed
    }

    /// The length of a wave, m.
    pub fn wavelength(&self, frequency: f64) -> f64 {
        self.sound_speed / frequency
    }
}

/// The level of a pressure (rms, Pa) in dB over 20 µPa.
pub fn level(pressure: Complex) -> f64 {
    decibels(pressure.norm() / REFERENCE_PRESSURE)
}

/// `20 log₁₀` of a ratio of pressures or voltages; −400 dB for none.
pub fn decibels(ratio: f64) -> f64 {
    20.0 * ratio.max(1e-20).log10()
}

/// The ratio of pressures or voltages of so many decibels.
pub fn ratio(decibels: f64) -> f64 {
    10f64.powf(decibels / 20.0)
}

/// Frequencies from `from` to `to` (both among them), `per_octave` to an
/// octave, evenly on a logarithmic axis.
pub fn frequencies(from: f64, to: f64, per_octave: usize) -> Vec<f64> {
    if !(from > 0.0 && to > from && to.is_finite()) {
        return vec![from.max(0.0)];
    }
    let octaves = (to / from).log2();
    let steps = (octaves * per_octave.max(1) as f64).ceil().max(1.0) as usize;
    (0..=steps)
        .map(|step| match step {
            0 => from,
            _ if step == steps => to,
            _ => from * (to / from).powf(step as f64 / steps as f64),
        })
        .collect()
}

/// The phases of `values` in degrees without jumps of 360°, the first
/// between −180° and 180°.
pub fn unwrapped_phase(values: &[Complex]) -> Vec<f64> {
    let mut last: Option<f64> = None;
    values
        .iter()
        .map(|value| {
            let phase = value.arg().to_degrees();
            let phase = match last {
                Some(last) => phase + 360.0 * ((last - phase) / 360.0).round(),
                None => phase,
            };
            last = Some(phase);
            phase
        })
        .collect()
}
