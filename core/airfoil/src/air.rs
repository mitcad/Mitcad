// SPDX-License-Identifier: MIT
//! Air by height and temperature: the pressure of the standard atmosphere
//! at the height, the density of dry air at the given temperature there,
//! Sutherland's viscosity and the speed of sound.
//!
//! Source: U.S. Standard Atmosphere, 1976 (NOAA, NASA, USAF): the
//! constants, the troposphere's lapse rate and the layer above it. Its layers
//! and altimeters count heights in geopotential metres, and so does this:
//! 11,000 of them are 11,019 m of length, where the air is 0.24 % thinner than
//! at 11,000 m of length.

use serde::{Deserialize, Serialize};

/// The gas constant of dry air, J/(kg·K).
const GAS_CONSTANT: f64 = 287.052_87;
/// The ratio of the specific heats.
const HEAT_RATIO: f64 = 1.4;
/// Sea level pressure, Pa.
const SEA_LEVEL_PRESSURE: f64 = 101_325.0;
/// Sea level temperature, K.
const SEA_LEVEL_TEMPERATURE: f64 = 288.15;
/// The troposphere's lapse rate, K/m.
const LAPSE_RATE: f64 = 0.0065;
/// The top of the troposphere, m.
const TROPOPAUSE: f64 = 11_000.0;
/// The standard gravity, m/s².
const GRAVITY: f64 = 9.806_65;
/// 0 °C in K.
const ZERO_CELSIUS: f64 = 273.15;
/// The lowest and highest height taken, m.
pub const HEIGHTS: (f64, f64) = (-500.0, 20_000.0);
/// The lowest and highest temperature taken, °C.
pub const TEMPERATURES: (f64, f64) = (-90.0, 60.0);

/// The air a study moves through.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Air {
    /// kg/m³.
    pub density: f64,
    /// Dynamic viscosity, Pa·s.
    pub viscosity: f64,
    /// Speed of sound, m/s.
    pub sound: f64,
}

impl Air {
    /// The air at `height` (geopotential m above the sea) and `temperature` (°C there).
    pub fn at(height: f64, temperature: f64) -> Result<Air, String> {
        if !(height >= HEIGHTS.0 && height <= HEIGHTS.1) {
            return Err(format!(
                "the height must be from {} to {} m",
                HEIGHTS.0, HEIGHTS.1
            ));
        }
        if !(temperature >= TEMPERATURES.0 && temperature <= TEMPERATURES.1) {
            return Err(format!(
                "the air's temperature must be from {} to {} °C",
                TEMPERATURES.0, TEMPERATURES.1
            ));
        }
        let kelvin = temperature + ZERO_CELSIUS;
        Ok(Air {
            density: standard_pressure(height) / (GAS_CONSTANT * kelvin),
            viscosity: 1.458e-6 * kelvin.powf(1.5) / (kelvin + 110.4),
            sound: (HEAT_RATIO * GAS_CONSTANT * kelvin).sqrt(),
        })
    }

    /// The Reynolds number of a chord (m) at a speed (m/s).
    pub fn reynolds(&self, speed: f64, chord: f64) -> f64 {
        self.density * speed * chord / self.viscosity
    }
}

/// The standard atmosphere's temperature at a height, °C.
pub fn standard_temperature(height: f64) -> f64 {
    SEA_LEVEL_TEMPERATURE - LAPSE_RATE * height.min(TROPOPAUSE) - ZERO_CELSIUS
}

/// The standard atmosphere's pressure at a height, Pa.
fn standard_pressure(height: f64) -> f64 {
    let low = height.min(TROPOPAUSE);
    let kelvin = SEA_LEVEL_TEMPERATURE - LAPSE_RATE * low;
    let at_low = SEA_LEVEL_PRESSURE
        * (kelvin / SEA_LEVEL_TEMPERATURE).powf(GRAVITY / (GAS_CONSTANT * LAPSE_RATE));
    if height <= TROPOPAUSE {
        return at_low;
    }
    at_low * (-GRAVITY * (height - TROPOPAUSE) / (GAS_CONSTANT * kelvin)).exp()
}

/// The lowest and highest temperature water is taken at, °C.
pub const WATER_TEMPERATURES: (f64, f64) = (0.0, 100.0);

/// Fresh water at a temperature (°C) and atmospheric pressure, for the
/// studies of a body in a stream (mitcad#6076). The density after Kell, "Density,
/// thermal expansivity, and compressibility of liquid water from 0 to 150
/// °C", J. Chem. Eng. Data 20 (1975) 97-105, the viscosity by the
/// exponential fit `2.414e-5 · 10^(247.8 / (T - 140))` (T in K, within 2.5 %
/// to 370 °C), the speed of sound after Lubbers and Graaff, "A simple and
/// accurate formula for the sound velocity in water", Ultrasound Med. Biol.
/// 24 (1998) 1065-1068 (their fit for 10 to 40 °C; 4 % low at 100 °C, where it
/// only tells how far below it a speed is).
pub fn water(temperature: f64) -> Result<Air, String> {
    if !(temperature >= WATER_TEMPERATURES.0 && temperature <= WATER_TEMPERATURES.1) {
        return Err(format!(
            "the water's temperature must be from {} to {} °C",
            WATER_TEMPERATURES.0, WATER_TEMPERATURES.1
        ));
    }
    let t = temperature;
    let numerator = 999.839_52
        + t * (16.945_176
            + t * (-7.987_040_1e-3
                + t * (-46.170_461e-6 + t * (105.563_02e-9 - t * 280.542_53e-12))));
    Ok(Air {
        density: numerator / (1.0 + 16.879_85e-3 * t),
        viscosity: 2.414e-5 * 10f64.powf(247.8 / (t + ZERO_CELSIUS - 140.0)),
        sound: 1405.03 + t * (4.624 - 0.0383 * t),
    })
}
