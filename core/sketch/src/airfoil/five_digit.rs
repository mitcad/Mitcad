// SPDX-License-Identifier: MIT
//! The NACA five-digit profiles (mitcad#6187): the design lift coefficient,
//! the place of the greatest camber, a simple or a reflexed mean line and
//! the greatest thickness. The code is a preset of them: `23012` is a lift
//! coefficient of 0.3 (the first digit times 0.15), the greatest camber at
//! 15 % (the second digit times 5 %), a simple mean line (0; 1 is
//! reflexed) and 12 %.
//!
//! The thickness is the four-digit one. The mean line is that of NACA
//! Report 537 (<https://www.pdas.com/refs/rep537.pdf>) and NASA TM 4741:
//! its second derivative is `k (x - r)` before `x = r`, and behind it zero
//! (simple) or `q k (x - r)` (reflexed), where `q` makes the moment about
//! the quarter chord zero. The curvature is continuous, so the surfaces
//! have no corner.
//!
//! The reports give `r` and `k` as a table for the five places of the
//! codes. [`FiveDigitShape`] has exactly these there; between them `r` goes
//! through the table's values as a polynomial of the place, and `k` follows
//! from the lift coefficient by thin airfoil theory, times the table's own
//! small rounding, which is carried between the places the same way.

use serde::{Deserialize, Serialize};

use super::designation::{interpolated, whole};
use super::four_digit::{check_thickness, four_digit_thickness};
use super::surfaces::ThicknessOnMeanLine;

/// The mean lines of the reports for a lift coefficient of 0.3: the place
/// of the greatest camber, `r` and `k`.
const SIMPLE: [[f64; 3]; 5] = [
    [0.05, 0.0580, 361.400],
    [0.10, 0.1260, 51.640],
    [0.15, 0.2025, 15.957],
    [0.20, 0.2900, 6.643],
    [0.25, 0.3910, 3.230],
];
// 0.3180 is the reports' r, not 1 / pi.
#[allow(clippy::approx_constant)]
const REFLEXED: [[f64; 3]; 4] = [
    [0.10, 0.1300, 51.990],
    [0.15, 0.2170, 15.793],
    [0.20, 0.3180, 6.520],
    [0.25, 0.4410, 3.191],
];
/// The lift coefficient of the tables.
const TABLE_LIFT: f64 = 0.3;

/// The greatest design lift coefficient a profile may have.
const MOST_LIFT: f64 = 2.0;
/// Rounding at the ends of the places' range.
const EDGE: f64 = 1e-12;

fn is_false(value: &bool) -> bool {
    !value
}

/// A five-digit profile's values; the lengths are shares of the chord.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NacaFiveDigit<P> {
    /// The lift coefficient the mean line is designed for; the camber is in
    /// proportion to it, 0 is symmetric.
    pub design_lift_coefficient: P,
    /// Where the greatest camber is, from the leading edge.
    pub camber_position_ratio: P,
    /// Whether the mean line turns up at the trailing edge, for no moment
    /// about the quarter chord.
    #[serde(default, skip_serializing_if = "is_false")]
    pub reflexed: bool,
    /// The greatest thickness.
    pub thickness_ratio: P,
}

impl<P> NacaFiveDigit<P> {
    /// Converts the values; `f` gets each one's field and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<NacaFiveDigit<Q>, E> {
        Ok(NacaFiveDigit {
            design_lift_coefficient: f("design_lift_coefficient", &self.design_lift_coefficient)?,
            camber_position_ratio: f("camber_position_ratio", &self.camber_position_ratio)?,
            reflexed: self.reflexed,
            thickness_ratio: f("thickness_ratio", &self.thickness_ratio)?,
        })
    }
}

impl NacaFiveDigit<f64> {
    /// The values of a code's five digits (`23012`, `23112`).
    pub(super) fn from_digits(digits: [u32; 5]) -> Result<Self, String> {
        let [lift, place, kind, tens, ones] = digits;
        let thickness = 10 * tens + ones;
        if lift == 0 {
            return Err(
                "the first digit of a five-digit NACA code is the design lift and cannot be 0: \
                 a symmetric airfoil has a four-digit code, such as 0012"
                    .to_owned(),
            );
        }
        let reflexed = match kind {
            0 => false,
            1 => true,
            _ => {
                return Err(
                    "the third digit of a five-digit NACA code is 0 for a simple mean line \
                     (23012) or 1 for a reflexed one (23112)"
                        .to_owned(),
                );
            }
        };
        if !(1..=5).contains(&place) {
            return Err(
                "the second digit of a five-digit NACA code is the camber position, from 1 for \
                 5 % to 5 for 25 % of the chord"
                    .to_owned(),
            );
        }
        if reflexed && place == 1 {
            return Err(
                "a reflexed five-digit NACA airfoil has its camber position from 10 % to 25 % \
                 of the chord: its second digit is from 2 to 5"
                    .to_owned(),
            );
        }
        if thickness == 0 {
            return Err(
                "the last two digits of a five-digit NACA code are the thickness in percent and \
                 cannot be 00"
                    .to_owned(),
            );
        }
        Ok(Self {
            design_lift_coefficient: f64::from(3 * lift) / 20.0,
            camber_position_ratio: f64::from(place) / 20.0,
            reflexed,
            thickness_ratio: f64::from(thickness) / 100.0,
        })
    }

    /// The code whose profile this is; None for a profile no code gives.
    pub fn code(&self) -> Option<String> {
        let lift = whole(self.design_lift_coefficient / 3.0, 20.0, 1..=9)?;
        let first = if self.reflexed { 2 } else { 1 };
        let place = whole(self.camber_position_ratio, 20.0, first..=5)?;
        let thickness = whole(self.thickness_ratio, 100.0, 1..=99)?;
        Some(format!(
            "{lift}{place}{}{thickness:02}",
            u32::from(self.reflexed)
        ))
    }

    /// Whether the values are within their ranges, refused in words.
    pub fn check(&self) -> Result<(), String> {
        check_thickness(self.thickness_ratio)?;
        check_lift(self.design_lift_coefficient)?;
        let place = self.camber_position_ratio;
        let least = if self.reflexed { 0.10 } else { 0.05 };
        if !(least - EDGE..=0.25 + EDGE).contains(&place) {
            return Err(if self.reflexed {
                "the camber position of a reflexed five-digit airfoil must be from 10 % to 25 % \
                 of the chord: write 15 % or 0.15 for fifteen percent"
            } else {
                "the camber position of a five-digit airfoil must be from 5 % to 25 % of the \
                 chord: write 15 % or 0.15 for fifteen percent"
            }
            .to_owned());
        }
        Ok(())
    }

    /// The surfaces' thickness and mean line.
    pub(super) fn shape(&self) -> FiveDigitShape {
        let table: &[[f64; 3]] = if self.reflexed { &REFLEXED } else { &SIMPLE };
        let behind = |m: f64, r: f64| {
            if self.reflexed {
                let ahead = r - m;
                (3.0 * ahead * ahead - r.powi(3)) / (1.0 - r).powi(3)
            } else {
                0.0
            }
        };
        let place = self.camber_position_ratio;
        let turn = interpolated(table.iter().map(|[m, r, _]| [*m, *r]), place);
        // What the table's k gives, over its lift coefficient: 1 but for
        // the rounding of its r.
        let rounding = interpolated(
            table
                .iter()
                .map(|[m, r, k]| [*m, k * lift(*r, behind(*m, *r)) / TABLE_LIFT]),
            place,
        );
        let behind = behind(place, turn);
        FiveDigitShape {
            turn,
            behind,
            factor: self.design_lift_coefficient * rounding / lift(turn, behind),
            thickness: self.thickness_ratio,
        }
    }
}

/// The design lift coefficient is one a mean line can have.
pub(super) fn check_lift(value: f64) -> Result<(), String> {
    if (0.0..=MOST_LIFT).contains(&value) {
        Ok(())
    } else {
        Err("the design lift coefficient of an airfoil must be from 0 to 2, such as 0.3".to_owned())
    }
}

/// The lift coefficient of the mean line with `k = 1`, by thin airfoil
/// theory: the first cosine coefficient of its slope, times pi.
fn lift(turn: f64, behind: f64) -> f64 {
    let c = 1.0 - 2.0 * turn;
    let s = (1.0 - c * c).sqrt();
    let front = s - s.powi(3) / 3.0 - c * c.acos();
    0.25 * (front + behind * (-c * std::f64::consts::PI - front))
}

/// A five-digit profile's thickness and mean line on a chord of 1.
#[derive(Debug, Clone, Copy)]
pub(super) struct FiveDigitShape {
    /// `r`: where the second derivative goes through zero.
    turn: f64,
    /// `q`: the second derivative's rate behind `r` over the one before it.
    behind: f64,
    /// `k`: that rate before `r`.
    factor: f64,
    thickness: f64,
}

impl ThicknessOnMeanLine for FiveDigitShape {
    fn half_thickness(&self, s: f64) -> [f64; 2] {
        four_digit_thickness(self.thickness, s)
    }

    fn mean_line(&self, x: f64) -> [f64; 3] {
        let (r, q, k) = (self.turn, self.behind, self.factor);
        let away = x - r;
        let rate = if away < 0.0 { 1.0 } else { q };
        // Zero at both ends of the chord.
        let fall = q * (1.0 - r).powi(3) + r.powi(3);
        [
            k / 6.0 * (rate * away.powi(3) - fall * x + r.powi(3)),
            k / 6.0 * (3.0 * rate * away * away - fall),
            k * rate * away,
        ]
    }

    fn breaks(&self) -> Vec<f64> {
        if self.factor == 0.0 {
            Vec::new()
        } else {
            vec![self.turn.sqrt()]
        }
    }
}
