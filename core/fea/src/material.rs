// SPDX-License-Identifier: MIT
//! Isotropic linear elastic materials (mitcad#1335, section 7.2). Values
//! are in the analysis' consistent units (for millimetres: N, MPa,
//! tonnes per cubic millimetre); a value not given is `None`, never 0.

use crate::error::FeaError;

/// A body's material as the analysis reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Material {
    /// The material's name, for messages.
    pub name: String,
    /// Young's modulus.
    pub youngs_modulus: Option<f64>,
    /// Poisson's ratio.
    pub poisson_ratio: Option<f64>,
    /// Density, needed by gravity.
    pub density: Option<f64>,
    /// Yield strength, needed by the safety factor only.
    pub yield_strength: Option<f64>,
}

/// The elastic constants an element uses.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Elastic {
    /// Lamé's first parameter.
    pub lambda: f64,
    /// The shear modulus.
    pub mu: f64,
}

impl Material {
    /// The elastic constants, or a plain refusal naming the value that is
    /// missing or out of range.
    pub fn elastic(&self) -> Result<Elastic, FeaError> {
        let name = &self.name;
        let e = self
            .youngs_modulus
            .ok_or_else(|| FeaError::Material(format!("Young's modulus not given for {name}")))?;
        let nu = self
            .poisson_ratio
            .ok_or_else(|| FeaError::Material(format!("Poisson's ratio not given for {name}")))?;
        if !(e.is_finite() && e > 0.0) {
            return Err(FeaError::Material(format!(
                "Young's modulus of {name} must be positive (it is {e})"
            )));
        }
        if !(nu.is_finite() && nu > -1.0 && nu < 0.5) {
            return Err(FeaError::Material(format!(
                "Poisson's ratio of {name} must be above -1 and below 0.5 (it is {nu})"
            )));
        }
        Ok(Elastic {
            lambda: e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu)),
            mu: e / (2.0 * (1.0 + nu)),
        })
    }

    /// The density, or a plain refusal (gravity needs it).
    pub fn required_density(&self) -> Result<f64, FeaError> {
        let name = &self.name;
        match self.density {
            Some(rho) if rho.is_finite() && rho >= 0.0 => Ok(rho),
            Some(rho) => Err(FeaError::Material(format!(
                "density of {name} must not be negative (it is {rho})"
            ))),
            None => Err(FeaError::Material(format!("density not given for {name}"))),
        }
    }
}
