// SPDX-License-Identifier: MIT
//! The NACA 6-series profiles (mitcad#6187): the family, the design lift
//! coefficient, how far back the load of the mean line is even (`a`) and
//! the greatest thickness. The code is a preset of them: `63-212` is the
//! family 63, a lift coefficient of 0.2 (the first digit after the hyphen
//! in tenths) and 12 %, with `a = 1`; another `a` is written after it,
//! `65-415 a=0.5`.
//!
//! - The thickness is the family's own at each thickness, from its
//!   conformal mapping (`conformal.rs`), with a sharp trailing edge.
//! - The mean line ([`uniform_load`]) is that of NACA Report 824
//!   (<https://ntrs.nasa.gov/citations/19930090976>) and NASA TM 4741: by
//!   thin airfoil theory its load is even from the leading edge to `a` and
//!   falls in a straight line to zero at the trailing edge.
//!
//! The formula's slope is infinite at the leading edge. The published
//! sections lay the thickness off there square to the slope at 0.5 % of the
//! chord, held forward to the leading edge. Held as it is, that turns the
//! surfaces by a degree or two in one point; here the direction comes to
//! the held one over 0.25 % of the chord ([`Lifted::direction`]). The
//! height stays the formula's. The difference from the published practice
//! is in front of 0.5 % only, under 0.006 % of the chord for a lift
//! coefficient of 0.4. With `a = 1` the slope is infinite at the trailing
//! edge too, and the last 0.5 % of the mean line is a parabola with its
//! height and slope there and its end.

use std::f64::consts::PI;

use serde::{Deserialize, Serialize};

use super::conformal::{MappedThickness, Mapping, SERIES_63, SERIES_64, SERIES_65, SERIES_66};
use super::designation::whole;
use super::five_digit::check_lift;
use super::surfaces::ThicknessOnMeanLine;

/// The least and the greatest thickness of a mapped family, as shares of
/// the chord. The published sections are from 6 % to 21 %.
const THICKNESS_RANGE: (f64, f64) = (0.01, 0.30);
/// The greatest `a` below 1: nearer to it the end of the load is a step no
/// curve follows.
const MOST_PARTIAL_LOAD: f64 = 0.99;

/// Where the direction the thickness is laid off in leaves the mean line's
/// slope, and where it is held.
const NOSE: (f64, f64) = (0.005, 0.0025);
/// Where the mean line with `a = 1` goes over to its parabola.
const TAIL: f64 = 0.995;

/// A 6-series family: its second digit is where the pressure is least on
/// the symmetric section without lift, in tenths of the chord.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum SixSeries {
    #[serde(rename = "63")]
    S63,
    #[serde(rename = "64")]
    S64,
    #[serde(rename = "65")]
    S65,
    #[serde(rename = "66")]
    S66,
}

impl SixSeries {
    pub const ALL: [Self; 4] = [Self::S63, Self::S64, Self::S65, Self::S66];

    /// The family's digits as a designation and a file have them.
    pub fn name(self) -> &'static str {
        match self {
            Self::S63 => "63",
            Self::S64 => "64",
            Self::S65 => "65",
            Self::S66 => "66",
        }
    }

    fn mapping(self) -> &'static Mapping {
        match self {
            Self::S63 => &SERIES_63,
            Self::S64 => &SERIES_64,
            Self::S65 => &SERIES_65,
            Self::S66 => &SERIES_66,
        }
    }
}

/// A 6-series profile's values; the lengths are shares of the chord.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct NacaSixSeries<P> {
    pub series: SixSeries,
    /// The lift coefficient the mean line is designed for; 0 is symmetric.
    pub design_lift_coefficient: P,
    /// `a`: how far from the leading edge the mean line's load is even; 1
    /// is to the trailing edge. Without lift it means nothing.
    pub uniform_load_ratio: P,
    /// The greatest thickness.
    pub thickness_ratio: P,
}

impl<P> NacaSixSeries<P> {
    /// Converts the values; `f` gets each one's field and value.
    pub fn map_params<Q, E>(
        &self,
        f: &mut dyn FnMut(&str, &P) -> Result<Q, E>,
    ) -> Result<NacaSixSeries<Q>, E> {
        Ok(NacaSixSeries {
            series: self.series,
            design_lift_coefficient: f("design_lift_coefficient", &self.design_lift_coefficient)?,
            uniform_load_ratio: f("uniform_load_ratio", &self.uniform_load_ratio)?,
            thickness_ratio: f("thickness_ratio", &self.thickness_ratio)?,
        })
    }
}

impl NacaSixSeries<f64> {
    /// The code whose profile this is; None for a profile no code gives.
    pub fn code(&self) -> Option<String> {
        let lift = whole(self.design_lift_coefficient, 10.0, 0..=9)?;
        let thickness = whole(self.thickness_ratio, 100.0, 1..=99)?;
        let code = format!("{}-{lift}{thickness:02}", self.series.name());
        if lift == 0 || self.uniform_load_ratio == 1.0 {
            return Some(code);
        }
        // `a` as it is entered, with at most two decimals.
        let a = whole(self.uniform_load_ratio, 100.0, 0..=99)?;
        Some(format!("{code} a={}", f64::from(a) / 100.0))
    }

    /// Whether the values are within their ranges, refused in words.
    pub fn check(&self) -> Result<(), String> {
        check_mapped_thickness(self.thickness_ratio)?;
        check_lift(self.design_lift_coefficient)?;
        let a = self.uniform_load_ratio;
        if !a.is_finite() {
            return Err("the uniform load of an airfoil must be a finite number".to_owned());
        }
        if self.design_lift_coefficient > 0.0
            && !((0.0..=MOST_PARTIAL_LOAD).contains(&a) || a == 1.0)
        {
            return Err(
                "the uniform load of a 6-series airfoil must be from 0 % to 99 % of the chord, \
                 or exactly 100 %: write 50 % or 0.5 for a = 0.5"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// The surfaces' thickness and mean line.
    pub(super) fn shape(&self) -> SixSeriesShape {
        SixSeriesShape {
            thickness: MappedThickness::new(self.series.mapping(), self.thickness_ratio),
            line: Lifted {
                lift: self.design_lift_coefficient,
                line: EvenLoad {
                    a: self.uniform_load_ratio,
                },
            },
        }
    }
}

/// The thickness is one a mapped family is made for.
pub(super) fn check_mapped_thickness(value: f64) -> Result<(), String> {
    let (thin, thick) = THICKNESS_RANGE;
    if (thin..=thick).contains(&value) {
        Ok(())
    } else {
        Err(
            "the thickness of a 6-series or 6A-series airfoil must be from 1 % to 30 % of the \
             chord: write 12 % or 0.12 for twelve percent"
                .to_owned(),
        )
    }
}

/// A mean line for a lift coefficient of 1.
pub(super) trait UnitMeanLine {
    /// Its height, slope and second derivative at `x`.
    fn at(&self, x: f64) -> [f64; 3];

    /// The x where a derivative jumps.
    fn joints(&self) -> Vec<f64>;
}

/// A mean line in proportion to the lift coefficient, with the direction
/// its thickness is laid off in at the leading edge.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lifted<L> {
    pub(super) lift: f64,
    pub(super) line: L,
}

impl<L: UnitMeanLine> Lifted<L> {
    pub(super) fn mean_line(&self, x: f64) -> [f64; 3] {
        if self.lift == 0.0 {
            return [0.0; 3];
        }
        self.line.at(x).map(|v| self.lift * v)
    }

    /// The slope whose normal the thickness is laid off along, and its
    /// derivative by `x`: the mean line's behind 0.5 % of the chord, from
    /// there over 0.25 % smoothly to a constant one.
    pub(super) fn direction(&self, x: f64) -> [f64; 2] {
        let (from, to) = NOSE;
        let [_, slope, bend] = self.mean_line(x.max(from));
        if x >= from {
            return [slope, bend];
        }
        // The slope's derivative falls to zero in a straight line.
        let width = from - to;
        let into = (x - to).max(0.0);
        [
            slope - 0.5 * bend * (width - into * into / width),
            bend * into / width,
        ]
    }

    /// The stations where a derivative jumps.
    pub(super) fn breaks(&self) -> Vec<f64> {
        if self.lift == 0.0 {
            return Vec::new();
        }
        let mut joints = self.line.joints();
        joints.extend([NOSE.0, NOSE.1]);
        joints.into_iter().map(f64::sqrt).collect()
    }
}

/// The 6-series mean line of one `a`.
#[derive(Debug, Clone, Copy)]
pub(super) struct EvenLoad {
    a: f64,
}

impl UnitMeanLine for EvenLoad {
    fn at(&self, x: f64) -> [f64; 3] {
        if self.a == 1.0 && x > TAIL {
            // Zero at the end, with the formula's height and slope at TAIL.
            let [height, slope, _] = uniform_load(1.0, TAIL);
            let (u, width) = (1.0 - x, 1.0 - TAIL);
            let square = (-slope - height / width) / width;
            let line = height / width - square * width;
            return [
                u * (line + square * u),
                -(line + 2.0 * square * u),
                2.0 * square,
            ];
        }
        uniform_load(self.a, x)
    }

    fn joints(&self) -> Vec<f64> {
        vec![if self.a == 1.0 { TAIL } else { self.a }]
    }
}

/// The mean line whose load is even to `a` and falls in a straight line to
/// zero at the trailing edge, for a lift coefficient of 1: its height,
/// slope and second derivative at `x`. At the edges, where the slope is
/// infinite, it has a finite one.
pub(super) fn uniform_load(a: f64, x: f64) -> [f64; 3] {
    const LEAST: f64 = 1e-12;
    let ln = |v: f64| v.abs().max(LEAST).ln();
    let back = 1.0 - x;
    if a == 1.0 {
        let scale = 0.25 / PI;
        return [
            -scale * (back * ln(back) + x * ln(x)),
            scale * (ln(back) - ln(x)),
            -scale * (1.0 / x.max(LEAST) + 1.0 / back.max(LEAST)),
        ];
    }
    let rest = 1.0 - a;
    let g = -(a * a * (0.5 * ln(a) - 0.25) + 0.25) / rest;
    let h = rest * (0.5 * ln(rest) - 0.25) + g;
    let ahead = a - x;
    let scale = 0.5 / (PI * (a + 1.0));
    let square = |v: f64| v * v * (0.5 * ln(v) - 0.25);
    [
        scale * ((square(ahead) - square(back)) / rest - x * ln(x) + g - h * x),
        scale * ((back * ln(back) - ahead * ln(ahead)) / rest - ln(x) - 1.0 - h),
        scale * ((ln(ahead) - ln(back)) / rest - 1.0 / x.max(LEAST)),
    ]
}

/// A 6-series profile's thickness and mean line on a chord of 1.
#[derive(Debug, Clone, Copy)]
pub(super) struct SixSeriesShape {
    thickness: MappedThickness,
    line: Lifted<EvenLoad>,
}

impl ThicknessOnMeanLine for SixSeriesShape {
    fn half_thickness(&self, s: f64) -> [f64; 2] {
        self.thickness.at(s)
    }

    fn mean_line(&self, x: f64) -> [f64; 3] {
        self.line.mean_line(x)
    }

    fn direction(&self, x: f64) -> [f64; 2] {
        self.line.direction(x)
    }

    fn breaks(&self) -> Vec<f64> {
        self.line.breaks()
    }
}
