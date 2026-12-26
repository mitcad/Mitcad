// SPDX-License-Identifier: MIT
//! The NACA four-digit profiles (mitcad#6183): the greatest camber, its
//! place and the greatest thickness as shares of the chord. The code is a
//! preset of the three (`2412`: 0.02, 0.4 and 0.12); any other values are a
//! custom profile of the same family.
//!
//! The formulas are those of NASA TM X-3284 and NASA TM 4741:
//!
//! - half the thickness at `x`: `5 t (0.2969 √x - 0.1260 x - 0.3516 x² +
//!   0.2843 x³ - 0.1015 x⁴)`, whose trailing edge is 0.0021 · 5 t on each
//!   side: finite;
//! - the mean line, two parabolas that meet at the greatest camber:
//!   `m / p² (2 p x - x²)` before it and
//!   `m / (1 - p)² (1 - 2 p + 2 p x - x²)` behind it.
//!
//! The mean line's curvature jumps where the parabolas meet, so the
//! surfaces of the definition have a corner there, of a few hundredths of a
//! degree for the usual codes; the section's curves round it within their
//! tolerance.

use serde::{Deserialize, Serialize};

use super::surfaces::ThicknessOnMeanLine;

/// The coefficients of the thickness by the powers 1, 2, 4, 6 and 8 of the
/// station `s = √x`.
const THICKNESS: [(i32, f64); 5] = [
    (1, 0.2969),
    (2, -0.1260),
    (4, -0.3516),
    (6, 0.2843),
    (8, -0.1015),
];

/// The least and the greatest thickness, as shares of the chord.
const THICKNESS_RANGE: (f64, f64) = (0.001, 1.0);
/// The greatest camber a profile may have, as a share of the chord.
const MOST_CAMBER: f64 = 0.5;
/// Where the greatest camber may be, as shares of the chord.
const POSITION_RANGE: (f64, f64) = (0.01, 0.99);

/// How far from a code's values a profile still is that code: rounding, not
/// a difference anybody could enter.
const SAME: f64 = 1e-12;

/// A four-digit profile's values: shares of the chord (0.12 is 12 %).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NacaFourDigit<P> {
    /// The greatest height of the mean line over the chord; 0 is symmetric.
    pub camber_ratio: P,
    /// Where the greatest camber is, from the leading edge; without camber
    /// it means nothing (a code gives 0).
    pub camber_position_ratio: P,
    /// The greatest thickness.
    pub thickness_ratio: P,
}

impl<P> NacaFourDigit<P> {
    /// Converts the values; `f` gets each one's field and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<NacaFourDigit<Q>, E> {
        Ok(NacaFourDigit {
            camber_ratio: f("camber_ratio", &self.camber_ratio)?,
            camber_position_ratio: f("camber_position_ratio", &self.camber_position_ratio)?,
            thickness_ratio: f("thickness_ratio", &self.thickness_ratio)?,
        })
    }
}

impl NacaFourDigit<f64> {
    /// The values of a four-digit code (`"2412"`, `"0012"`).
    pub fn from_code(code: &str) -> Result<Self, String> {
        let digits: Vec<u32> = code.chars().filter_map(|c| c.to_digit(10)).collect();
        if digits.len() != 4 || code.chars().count() != 4 {
            return Err(
                "a four-digit NACA code is four digits, such as 0012 or 2412, with its leading \
                 zeros"
                    .to_owned(),
            );
        }
        let (camber, position, thickness) = (digits[0], digits[1], 10 * digits[2] + digits[3]);
        if thickness == 0 {
            return Err(
                "the last two digits of a four-digit NACA code are the thickness in percent and \
                 cannot be 00"
                    .to_owned(),
            );
        }
        if (camber == 0) != (position == 0) {
            return Err(
                "the first two digits of a four-digit NACA code are the camber and its place: \
                 both zero for a symmetric airfoil (0012) or neither (2412)"
                    .to_owned(),
            );
        }
        Ok(Self {
            camber_ratio: f64::from(camber) / 100.0,
            camber_position_ratio: f64::from(position) / 10.0,
            thickness_ratio: f64::from(thickness) / 100.0,
        })
    }

    /// The code whose profile this is, with its leading zeros; None for a
    /// profile no code gives.
    pub fn code(&self) -> Option<String> {
        let digit = |value: f64, scale: f64, most: f64| {
            let whole = (value * scale).round();
            ((value - whole / scale).abs() <= SAME && (0.0..=most).contains(&whole))
                .then_some(whole as u32)
        };
        let camber = digit(self.camber_ratio, 100.0, 9.0)?;
        let position = if camber == 0 {
            0
        } else {
            digit(self.camber_position_ratio, 10.0, 9.0).filter(|p| *p > 0)?
        };
        let thickness = digit(self.thickness_ratio, 100.0, 99.0).filter(|t| *t > 0)?;
        Some(format!("{camber}{position}{thickness:02}"))
    }

    /// Whether the values are within their ranges, refused in words.
    pub fn check(&self) -> Result<(), String> {
        check_thickness(self.thickness_ratio)?;
        if !(0.0..=MOST_CAMBER).contains(&self.camber_ratio) {
            return Err(
                "the camber of an airfoil must be from 0 % to 50 % of the chord: write 2 % or \
                 0.02 for two percent"
                    .to_owned(),
            );
        }
        if !self.camber_position_ratio.is_finite() {
            return Err("the camber position of an airfoil must be a finite number".to_owned());
        }
        let (front, back) = POSITION_RANGE;
        if self.camber_ratio > 0.0 && !(front..=back).contains(&self.camber_position_ratio) {
            return Err(
                "the camber position of a cambered airfoil must be from 1 % to 99 % of the \
                 chord: write 40 % or 0.4 for forty percent"
                    .to_owned(),
            );
        }
        Ok(())
    }
}

/// The thickness is one the four-digit distribution is made for.
pub(super) fn check_thickness(value: f64) -> Result<(), String> {
    let (thin, thick) = THICKNESS_RANGE;
    if (thin..thick).contains(&value) {
        Ok(())
    } else {
        Err(
            "the thickness of an airfoil must be from 0.1 % to less than 100 % of the chord: \
             write 12 % or 0.12 for twelve percent"
                .to_owned(),
        )
    }
}

/// Half the four-digit thickness of the greatest thickness `thickness` at
/// the station `s`, and its derivative by `s`; the five-digit profiles have
/// the same.
pub(super) fn four_digit_thickness(thickness: f64, s: f64) -> [f64; 2] {
    let mut sum = [0.0; 2];
    for (power, factor) in THICKNESS {
        sum[0] += factor * s.powi(power);
        sum[1] += factor * f64::from(power) * s.powi(power - 1);
    }
    sum.map(|v| 5.0 * thickness * v)
}

impl ThicknessOnMeanLine for NacaFourDigit<f64> {
    fn half_thickness(&self, s: f64) -> [f64; 2] {
        four_digit_thickness(self.thickness_ratio, s)
    }

    fn mean_line(&self, x: f64) -> [f64; 3] {
        let (m, p) = (self.camber_ratio, self.camber_position_ratio);
        if m == 0.0 {
            return [0.0; 3];
        }
        let (factor, start) = if x < p {
            (m / (p * p), 0.0)
        } else {
            (m / ((1.0 - p) * (1.0 - p)), 1.0 - 2.0 * p)
        };
        [
            factor * (start + 2.0 * p * x - x * x),
            2.0 * factor * (p - x),
            -2.0 * factor,
        ]
    }

    fn breaks(&self) -> Vec<f64> {
        if self.camber_ratio == 0.0 {
            Vec::new()
        } else {
            vec![self.camber_position_ratio.sqrt()]
        }
    }
}
