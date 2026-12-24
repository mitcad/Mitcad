// SPDX-License-Identifier: MIT
//! The liquid pumped.

use crate::error::PumpError;

/// The thickest liquid the calculation answers for, m²/s: the thickest oil
/// its losses were compared with a measurement in (the crate's README).
pub const THICKEST: f64 = 255e-6;

/// A liquid.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Liquid {
    /// kg/m³.
    pub density: f64,
    /// Kinematic, m²/s.
    pub viscosity: f64,
}

impl Liquid {
    /// Water at a temperature from 0 to 100 °C at atmospheric pressure.
    ///
    /// Density: Kell, J. Chem. Eng. Data 20 (1975) 97–105. Viscosity:
    /// Kestin, Sokolov and Wakeham, J. Phys. Chem. Ref. Data 7 (1978)
    /// 941–948, with 1.002 mPa·s at 20 °C.
    pub fn water(celsius: f64) -> Result<Self, PumpError> {
        if !(0.0..=100.0).contains(&celsius) {
            return Err(PumpError::Value(format!(
                "water is liquid from 0 to 100 °C, not at {celsius:.0} °C"
            )));
        }
        let t = celsius;
        let density =
            (999.83952 + 16.945176 * t - 7.9870401e-3 * t.powi(2) - 46.170461e-6 * t.powi(3)
                + 105.56302e-9 * t.powi(4)
                - 280.54253e-12 * t.powi(5))
                / (1.0 + 16.879850e-3 * t);
        let below = 20.0 - t;
        let exponent = below / (t + 96.0)
            * (1.2378 - 1.303e-3 * below + 3.06e-6 * below.powi(2) + 2.55e-8 * below.powi(3));
        let dynamic = 1.002e-3 * 10f64.powf(exponent);
        Ok(Self {
            density,
            viscosity: dynamic / density,
        })
    }

    /// Refuses in words what is no liquid or too thick a one.
    pub fn check(&self) -> Result<(), PumpError> {
        if !(self.density.is_finite() && self.density > 0.0) {
            return Err(PumpError::Value(
                "the liquid's density must be positive".to_owned(),
            ));
        }
        if !(self.viscosity.is_finite() && self.viscosity > 0.0) {
            return Err(PumpError::Value(
                "the liquid's viscosity must be positive".to_owned(),
            ));
        }
        if self.viscosity > THICKEST * (1.0 + 1e-9) {
            return Err(PumpError::TooThick {
                viscosity: self.viscosity * 1e6,
                limit: THICKEST * 1e6,
            });
        }
        Ok(())
    }
}
