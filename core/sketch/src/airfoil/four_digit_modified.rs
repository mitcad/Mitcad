// SPDX-License-Identifier: MIT
//! The NACA modified four-digit profiles (mitcad#6187): the four-digit
//! values, how blunt the leading edge is and where the greatest thickness
//! is. The code is a preset of them: `0012-63` is the 0012 with the leading
//! edge index 6 and the greatest thickness at 30 %.
//!
//! The formulas are those of NACA Report 492
//! (<https://www.pdas.com/refs/rep492.pdf>) and NASA TM X-3284. With `X` the
//! place of the greatest thickness and `t` the thickness, half of it is
//!
//! - before `X`: `5 t (a0 √x + a1 x + a2 x² + a3 x³)`,
//! - behind it: `5 t (d0 + d1 u + d2 u² + d3 u³)` with `u = 1 - x`.
//!
//! `a0 = 0.2969 I / 6` for the leading edge index `I`, so the leading
//! edge's radius goes with its square and 6 is the plain four-digit one;
//! `d0 = 0.002`; `d1` is the reports' table for five places of `X` and a
//! polynomial through it between them. The rest makes the two meet at `X`
//! with half the thickness `t / 2`, no slope and one curvature. The mean
//! line is the four-digit one. `0012-63` is close to the 0012 but not the
//! same.

use serde::{Deserialize, Serialize};

use super::designation::{interpolated, whole};
use super::four_digit::NacaFourDigit;
use super::surfaces::ThicknessOnMeanLine;

/// `d1` by the place of the greatest thickness.
const REAR: [[f64; 2]; 5] = [
    [0.2, 0.200],
    [0.3, 0.234],
    [0.4, 0.315],
    [0.5, 0.465],
    [0.6, 0.700],
];

/// The least and the greatest leading edge index: the shape has its
/// greatest thickness at its place in all of it.
const INDEX_RANGE: (f64, f64) = (0.1, 10.0);

/// A modified four-digit profile's values; the lengths are shares of the
/// chord.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NacaFourDigitModified<P> {
    /// The greatest height of the mean line over the chord; 0 is symmetric.
    pub camber_ratio: P,
    /// Where the greatest camber is, from the leading edge; without camber
    /// it means nothing (a code gives 0).
    pub camber_position_ratio: P,
    /// The greatest thickness.
    pub thickness_ratio: P,
    /// How blunt the leading edge is: 6 as a four-digit profile, 3 a
    /// quarter of its radius.
    pub leading_edge_index: P,
    /// Where the greatest thickness is, from the leading edge.
    pub thickness_position_ratio: P,
}

impl<P> NacaFourDigitModified<P> {
    /// Converts the values; `f` gets each one's field and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<NacaFourDigitModified<Q>, E> {
        Ok(NacaFourDigitModified {
            camber_ratio: f("camber_ratio", &self.camber_ratio)?,
            camber_position_ratio: f("camber_position_ratio", &self.camber_position_ratio)?,
            thickness_ratio: f("thickness_ratio", &self.thickness_ratio)?,
            leading_edge_index: f("leading_edge_index", &self.leading_edge_index)?,
            thickness_position_ratio: f(
                "thickness_position_ratio",
                &self.thickness_position_ratio,
            )?,
        })
    }
}

impl NacaFourDigitModified<f64> {
    /// The values of a code (`0012-63`): its four digits and the two after
    /// the hyphen.
    pub(super) fn from_digits(code: &str, [index, place]: [u32; 2]) -> Result<Self, String> {
        let base = NacaFourDigit::from_code(code)?;
        match index {
            0 => {
                return Err(
                    "a modified four-digit NACA airfoil with the leading edge index 0 has a \
                     sharp leading edge, which is not supported: use an index from 1 to 8"
                        .to_owned(),
                );
            }
            9 => {
                return Err(
                    "the leading edge index 9 of a modified four-digit NACA code means three \
                     times the usual radius or more, not one shape: enter the profile by its \
                     values with an index up to 10, or use an index from 1 to 8"
                        .to_owned(),
                );
            }
            _ => {}
        }
        if !(2..=6).contains(&place) {
            return Err(
                "the last digit of a modified four-digit NACA code is the place of the greatest \
                 thickness, from 2 for 20 % to 6 for 60 % of the chord"
                    .to_owned(),
            );
        }
        Ok(Self {
            camber_ratio: base.camber_ratio,
            camber_position_ratio: base.camber_position_ratio,
            thickness_ratio: base.thickness_ratio,
            leading_edge_index: f64::from(index),
            thickness_position_ratio: f64::from(place) / 10.0,
        })
    }

    /// The four-digit profile with the same mean line and thickness.
    fn base(&self) -> NacaFourDigit<f64> {
        NacaFourDigit {
            camber_ratio: self.camber_ratio,
            camber_position_ratio: self.camber_position_ratio,
            thickness_ratio: self.thickness_ratio,
        }
    }

    /// The code whose profile this is; None for a profile no code gives.
    pub fn code(&self) -> Option<String> {
        let base = self.base().code()?;
        let index = whole(self.leading_edge_index, 1.0, 1..=8)?;
        let place = whole(self.thickness_position_ratio, 10.0, 2..=6)?;
        Some(format!("{base}-{index}{place}"))
    }

    /// Whether the values are within their ranges, refused in words.
    pub fn check(&self) -> Result<(), String> {
        self.base().check()?;
        let (least, most) = INDEX_RANGE;
        if !(least..=most).contains(&self.leading_edge_index) {
            return Err(
                "the leading edge index of an airfoil must be from 0.1 to 10: 6 is the leading \
                 edge of a four-digit airfoil, less is sharper"
                    .to_owned(),
            );
        }
        let (front, back) = (REAR[0][0], REAR[REAR.len() - 1][0]);
        if !(front..=back).contains(&self.thickness_position_ratio) {
            return Err(
                "the place of the greatest thickness must be from 20 % to 60 % of the chord: \
                 write 30 % or 0.3 for thirty percent"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The surfaces' thickness and mean line.
    pub(super) fn shape(&self) -> ModifiedShape {
        let x = self.thickness_position_ratio;
        let u = 1.0 - x;
        let d1 = interpolated(REAR.iter().copied(), x);
        let d2 = (0.294 - 2.0 * u * d1) / (u * u);
        let d3 = (-0.196 + u * d1) / u.powi(3);
        let a0 = 0.2969 * self.leading_edge_index / 6.0;
        // What a1 x + a2 x² + a3 x³ has at the greatest thickness: its
        // value, slope and second derivative, the last that of the rear.
        let value = 0.1 - a0 * x.sqrt();
        let slope = -0.5 * a0 / x.sqrt();
        let bend = 2.0 * d2 + 6.0 * d3 * u + 0.25 * a0 * x.powf(-1.5);
        let square = (slope * x - value) / (x * x);
        let a3 = (0.5 * bend - square) / x;
        let a2 = square - 2.0 * a3 * x;
        let a1 = slope - 2.0 * a2 * x - 3.0 * a3 * x * x;
        ModifiedShape {
            base: self.base(),
            place: x,
            front: [a0, a1, a2, a3],
            rear: [0.002, d1, d2, d3],
        }
    }
}

/// A modified four-digit profile's thickness and mean line on a chord of 1.
#[derive(Debug, Clone, Copy)]
pub(super) struct ModifiedShape {
    base: NacaFourDigit<f64>,
    /// Where the greatest thickness is.
    place: f64,
    /// `a0` to `a3`.
    pub(super) front: [f64; 4],
    /// `d0` to `d3`.
    pub(super) rear: [f64; 4],
}

impl ThicknessOnMeanLine for ModifiedShape {
    fn half_thickness(&self, s: f64) -> [f64; 2] {
        let x = s * s;
        let [value, slope] = if x < self.place {
            let [a0, a1, a2, a3] = self.front;
            [
                a0 * s + x * (a1 + x * (a2 + x * a3)),
                a0 + 2.0 * s * (a1 + x * (2.0 * a2 + x * 3.0 * a3)),
            ]
        } else {
            let [d0, d1, d2, d3] = self.rear;
            let u = 1.0 - x;
            [
                d0 + u * (d1 + u * (d2 + u * d3)),
                -2.0 * s * (d1 + u * (2.0 * d2 + u * 3.0 * d3)),
            ]
        };
        [value, slope].map(|v| 5.0 * self.base.thickness_ratio * v)
    }

    fn mean_line(&self, x: f64) -> [f64; 3] {
        self.base.mean_line(x)
    }

    fn breaks(&self) -> Vec<f64> {
        let mut breaks = self.base.breaks();
        breaks.push(self.place.sqrt());
        breaks
    }
}
