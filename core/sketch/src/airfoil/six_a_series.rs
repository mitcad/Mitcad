// SPDX-License-Identifier: MIT
//! The NACA 6A-series profiles (mitcad#6187): the family, the design lift
//! coefficient and the greatest thickness. The code is a preset of them:
//! `63A409` is the family 63A, a lift coefficient of 0.4 (the first digit
//! after the A in tenths) and 9 %.
//!
//! The shape is that of NACA Report 903
//! (<https://www.pdas.com/refs/rep903.pdf>) and NASA TM X-3069:
//!
//! - The thickness is the family's own conformal mapping (`conformal.rs`)
//!   to 80 % of the chord, and straight from there to a trailing edge that
//!   is 0.42 % of the greatest thickness thick.
//! - The mean line is the 6-series one with `a = 0.8`, modified to be
//!   straight at the rear, so that both surfaces are straight there: the
//!   formula divided by 1.0209 to 85 % of the chord, and a straight line
//!   with the slope -0.24521 (for a lift coefficient of 1) from 90 %. The
//!   report's two parts do not meet to the last bit; a cubic joins them
//!   between, and every station the report tabulates keeps its value.
//!
//! At the leading edge it is as the 6-series (`six_series.rs`).

use serde::{Deserialize, Serialize};

use super::conformal::{MappedThickness, Mapping, SERIES_63A, SERIES_64A, SERIES_65A};
use super::designation::whole;
use super::five_digit::check_lift;
use super::six_series::{Lifted, UnitMeanLine, check_mapped_thickness, uniform_load};
use super::surfaces::ThicknessOnMeanLine;

/// Where the straight rear of the thickness begins.
const STRAIGHT: f64 = 0.8;
/// Half the trailing edge's thickness, as a share of the greatest one.
const TRAILING_EDGE: f64 = 0.0021;

/// The mean line's formula: its `a` and what it is divided by.
const LOAD: f64 = 0.8;
const DIVISOR: f64 = 1.0209;
/// The slope of its straight rear.
const REAR_SLOPE: f64 = -0.24521;
/// Where the formula ends and the straight rear begins.
const JOINED: (f64, f64) = (0.85, 0.90);

/// A 6A-series family, named as the 6-series one it comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SixASeries {
    #[serde(rename = "63A")]
    S63A,
    #[serde(rename = "64A")]
    S64A,
    #[serde(rename = "65A")]
    S65A,
}

impl SixASeries {
    pub const ALL: [Self; 3] = [Self::S63A, Self::S64A, Self::S65A];

    /// The family's digits and letter as a designation and a file have
    /// them.
    pub fn name(self) -> &'static str {
        match self {
            Self::S63A => "63A",
            Self::S64A => "64A",
            Self::S65A => "65A",
        }
    }

    fn mapping(self) -> &'static Mapping {
        match self {
            Self::S63A => &SERIES_63A,
            Self::S64A => &SERIES_64A,
            Self::S65A => &SERIES_65A,
        }
    }
}

/// A 6A-series profile's values; the thickness is a share of the chord.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NacaSixASeries<P> {
    pub series: SixASeries,
    /// The lift coefficient the mean line is designed for; 0 is symmetric.
    pub design_lift_coefficient: P,
    /// The greatest thickness.
    pub thickness_ratio: P,
}

impl<P> NacaSixASeries<P> {
    /// Converts the values; `f` gets each one's field and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<NacaSixASeries<Q>, E> {
        Ok(NacaSixASeries {
            series: self.series,
            design_lift_coefficient: f("design_lift_coefficient", &self.design_lift_coefficient)?,
            thickness_ratio: f("thickness_ratio", &self.thickness_ratio)?,
        })
    }
}

impl NacaSixASeries<f64> {
    /// The code whose profile this is; None for a profile no code gives.
    pub fn code(&self) -> Option<String> {
        let lift = whole(self.design_lift_coefficient, 10.0, 0..=9)?;
        let thickness = whole(self.thickness_ratio, 100.0, 1..=99)?;
        Some(format!("{}{lift}{thickness:02}", self.series.name()))
    }

    /// Whether the values are within their ranges, refused in words.
    pub fn check(&self) -> Result<(), String> {
        check_mapped_thickness(self.thickness_ratio)?;
        check_lift(self.design_lift_coefficient)
    }

    /// The surfaces' thickness and mean line.
    pub(super) fn shape(&self) -> SixASeriesShape {
        let thickness = MappedThickness::new(self.series.mapping(), self.thickness_ratio);
        let start = thickness.at(STRAIGHT.sqrt())[0];
        SixASeriesShape {
            thickness,
            start,
            end: TRAILING_EDGE * self.thickness_ratio,
            line: Lifted {
                lift: self.design_lift_coefficient,
                line: StraightRear,
            },
        }
    }
}

/// The mean line of the 6A-series.
#[derive(Debug, Clone, Copy)]
pub(super) struct StraightRear;

impl UnitMeanLine for StraightRear {
    fn at(&self, x: f64) -> [f64; 3] {
        let formula = |x: f64| uniform_load(LOAD, x).map(|v| v / DIVISOR);
        let (from, to) = JOINED;
        if x < from {
            return formula(x);
        }
        if x >= to {
            return [REAR_SLOPE * (x - 1.0), REAR_SLOPE, 0.0];
        }
        let [height, slope, _] = formula(from);
        let width = to - from;
        let u = (x - from) / width;
        let rise = REAR_SLOPE * (to - 1.0) - height;
        let square = 3.0 * rise - width * (2.0 * slope + REAR_SLOPE);
        let cube = width * (slope + REAR_SLOPE) - 2.0 * rise;
        [
            height + u * (width * slope + u * (square + u * cube)),
            slope + u * (2.0 * square + 3.0 * u * cube) / width,
            (2.0 * square + 6.0 * u * cube) / (width * width),
        ]
    }

    fn joints(&self) -> Vec<f64> {
        vec![LOAD, JOINED.0, JOINED.1]
    }
}

/// A 6A-series profile's thickness and mean line on a chord of 1.
#[derive(Debug, Clone, Copy)]
pub(super) struct SixASeriesShape {
    thickness: MappedThickness,
    /// Half the thickness where the straight rear begins and at its end.
    start: f64,
    end: f64,
    line: Lifted<StraightRear>,
}

impl ThicknessOnMeanLine for SixASeriesShape {
    fn half_thickness(&self, s: f64) -> [f64; 2] {
        let x = s * s;
        if x < STRAIGHT {
            return self.thickness.at(s);
        }
        let slope = (self.end - self.start) / (1.0 - STRAIGHT);
        [self.end + slope * (x - 1.0), 2.0 * s * slope]
    }

    fn mean_line(&self, x: f64) -> [f64; 3] {
        self.line.mean_line(x)
    }

    fn direction(&self, x: f64) -> [f64; 2] {
        self.line.direction(x)
    }

    fn breaks(&self) -> Vec<f64> {
        let mut breaks = self.line.breaks();
        if !breaks.contains(&STRAIGHT.sqrt()) {
            breaks.push(STRAIGHT.sqrt());
        }
        breaks
    }
}
