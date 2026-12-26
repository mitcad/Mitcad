// SPDX-License-Identifier: MIT
//! What a body is made of in an impact: elastic, yielding by von Mises with
//! the hardening of the nonlinear analysis ([`crate::plasticity`]), and, only
//! where the data is given, stronger when it is strained fast and breaking at
//! a plastic strain.
//!
//! - **Speed of straining** (Johnson and Cook, 1983): the yield stress times
//!   `1 + C ln(ε̇/ε̇₀)` for rates above the reference `ε̇₀`.
//! - **Breaking** (the damage sum of Johnson and Cook, 1985, with one strain
//!   at break): `D += Δε_p / ε_b`, gone at `D = 1`. Plastic strain under
//!   strong pressure breaks nothing: none counts where the mean stress is
//!   below −1/3 of the von Mises stress (Bao and Wierzbicki, 2005), so a
//!   struck corner that is squashed is not taken for one that is torn.

use crate::error::FeaError;
use crate::material::Material;
use crate::plasticity::{Hardening, YieldCurve};

/// How much stronger a material is when it is strained fast.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RateLaw {
    /// Johnson and Cook's `C`: the share the yield stress grows by for each
    /// e-fold of the strain rate.
    pub coefficient: f64,
    /// The rate (per unit of time) its stress–strain curve was measured at.
    pub reference: f64,
}

/// What a body does past its elastic limit.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct BodyLaw {
    /// How it yields; none: it stays elastic.
    pub hardening: Option<Hardening>,
    /// The equivalent plastic strain it breaks at; none: it never does.
    pub breaking: Option<f64>,
    /// How its yield stress follows the speed of straining; none: it does
    /// not.
    pub rate: Option<RateLaw>,
}

/// The mean stress over the von Mises stress below which plastic strain
/// breaks nothing.
const NO_BREAK_BELOW: f64 = -1.0 / 3.0;

/// A body's constants as the elements read them.
#[derive(Clone, Debug)]
pub(super) struct Law {
    pub lambda: f64,
    pub mu: f64,
    pub bulk: f64,
    pub curve: Option<YieldCurve>,
    pub breaking: Option<f64>,
    pub rate: Option<RateLaw>,
}

impl Law {
    /// The constants of `material` with `law`, or a plain refusal.
    pub fn of(material: &Material, law: &BodyLaw) -> Result<Self, FeaError> {
        let elastic = material.elastic()?;
        let name = &material.name;
        let curve = match (&law.hardening, material.youngs_modulus) {
            (Some(hardening), Some(youngs)) => Some(hardening.yield_curve(youngs, name)?),
            _ => None,
        };
        if let Some(strain) = law.breaking {
            if !(strain.is_finite() && strain > 0.0) {
                return Err(FeaError::Material(format!(
                    "the plastic strain at which {name} breaks must be positive"
                )));
            }
            if curve.is_none() {
                return Err(FeaError::Material(format!(
                    "{name} breaks at a plastic strain, so it must yield first"
                )));
            }
        }
        if let Some(rate) = law.rate
            && !(rate.coefficient.is_finite()
                && rate.coefficient >= 0.0
                && rate.reference.is_finite()
                && rate.reference > 0.0)
        {
            return Err(FeaError::Material(format!(
                "the strengthening of {name} with speed needs a coefficient of 0 or more and a positive reference strain rate"
            )));
        }
        Ok(Self {
            lambda: elastic.lambda,
            mu: elastic.mu,
            bulk: elastic.lambda + 2.0 * elastic.mu / 3.0,
            curve,
            breaking: law.breaking,
            rate: law.rate,
        })
    }

    /// The plastic strain increment that brings the von Mises stress `q`
    /// back to the yield stress from the plastic strain `alpha` in `dt`; 0
    /// when it is not above it.
    pub fn plastic_increment(&self, q: f64, alpha: f64, dt: f64) -> f64 {
        let Some(curve) = &self.curve else {
            return 0.0;
        };
        if q <= curve.at(alpha).0 {
            return 0.0;
        }
        let slow = curve.return_increment(q, alpha, self.mu).0;
        let Some(rate) = self.rate.filter(|r| r.coefficient > 0.0 && dt > 0.0) else {
            return slow;
        };
        // The excess falls as the increment grows, and the faster law's
        // increment is the smaller one: halved until it does not matter.
        let excess = |gamma: f64| {
            let speed = (gamma / (dt * rate.reference)).max(1.0);
            let strength = curve.at(alpha + gamma).0 * (1.0 + rate.coefficient * speed.ln());
            q - 3.0 * self.mu * gamma - strength
        };
        let (mut low, mut high) = (0.0, slow);
        for _ in 0..50 {
            let middle = 0.5 * (low + high);
            if excess(middle) > 0.0 {
                low = middle;
            } else {
                high = middle;
            }
        }
        0.5 * (low + high)
    }

    /// How much nearer to breaking the plastic strain increment `gamma`
    /// brings a place with the mean stress `mean` and the von Mises stress
    /// `q` (1: broken).
    pub fn damage(&self, gamma: f64, mean: f64, q: f64) -> f64 {
        match self.breaking {
            Some(strain) if mean > NO_BREAK_BELOW * q => gamma / strain,
            _ => 0.0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn law(rate: Option<RateLaw>, breaking: Option<f64>) -> Law {
        let material = Material {
            name: "Steel".to_owned(),
            youngs_modulus: Some(200_000.0),
            poisson_ratio: Some(0.3),
            density: Some(7.85e-9),
            yield_strength: Some(250.0),
        };
        let law = BodyLaw {
            hardening: Some(Hardening::Bilinear {
                yield_strength: 250.0,
                tangent_modulus: 0.0,
            }),
            breaking,
            rate,
        };
        Law::of(&material, &law).expect("a good law")
    }

    #[test]
    fn the_stress_returns_to_the_yield_stress() {
        let slow = law(None, None);
        assert_eq!(slow.plastic_increment(249.0, 0.0, 1e-7), 0.0);
        let gamma = slow.plastic_increment(400.0, 0.0, 1e-7);
        assert!((400.0 - 3.0 * slow.mu * gamma - 250.0).abs() < 1e-9);
    }

    #[test]
    fn fast_straining_raises_the_yield_stress() {
        let rate = RateLaw {
            coefficient: 0.02,
            reference: 1.0,
        };
        let fast = law(Some(rate), None);
        let dt = 1e-7;
        let gamma = fast.plastic_increment(400.0, 0.0, dt);
        let strength = 250.0 * (1.0 + 0.02 * (gamma / dt).ln());
        assert!((400.0 - 3.0 * fast.mu * gamma - strength).abs() < 1e-6);
        assert!(gamma < law(None, None).plastic_increment(400.0, 0.0, dt));
    }

    #[test]
    fn a_squashed_place_does_not_break_and_a_pulled_one_does() {
        let brittle = law(None, Some(0.1));
        assert_eq!(brittle.damage(0.05, -200.0, 250.0), 0.0);
        assert!((brittle.damage(0.05, 83.0, 250.0) - 0.5).abs() < 1e-12);
        assert_eq!(law(None, None).damage(0.05, 83.0, 250.0), 0.0);
    }
}
