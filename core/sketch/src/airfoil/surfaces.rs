// SPDX-License-Identifier: MIT
//! What a profile gives the section (mitcad#6183): its two surfaces as
//! exact curves on a chord of length 1 ([`Surfaces`]), and the usual way to
//! make them, a thickness laid off square to a mean line
//! ([`ThicknessOnMeanLine`], [`Offsets`]).
//!
//! A family of profiles in a file of its own implements
//! [`ThicknessOnMeanLine`] (the NACA families) or [`Surfaces`] itself (a
//! stored section), and nothing else here changes.
//!
//! The chord runs from the leading edge at the origin to (1, 0). The
//! station `s` runs from 0 at the leading edge to 1 at the trailing edge,
//! the same for both surfaces, with `x = s²`: the thickness, which starts
//! with the square root of `x`, is smooth in it, so the nose needs no
//! special case.

use crate::geometry::P2;

/// One of a section's two surfaces.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Side {
    Upper,
    Lower,
}

impl Side {
    pub const BOTH: [Self; 2] = [Self::Upper, Self::Lower];

    /// +1 for the upper surface, -1 for the lower.
    fn sign(self) -> f64 {
        match self {
            Self::Upper => 1.0,
            Self::Lower => -1.0,
        }
    }
}

/// A point of a surface and the derivative there by the station.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SurfacePoint {
    pub at: P2,
    pub derivative: P2,
}

/// A profile's surfaces on a chord of length 1.
///
/// Both start at one point, the leading edge, with derivatives opposite to
/// each other and not zero (the common tangent at the nose), and end at the
/// trailing edge: at one point when it is sharp.
pub trait Surfaces {
    /// The point of `side` at the station `s`, 0 to 1.
    fn at(&self, side: Side, s: f64) -> SurfacePoint;

    /// Stations between 0 and 1 where a derivative jumps, such as the
    /// place of the greatest camber.
    fn breaks(&self) -> Vec<f64> {
        Vec::new()
    }

    /// Whether the surfaces bound a section at all, refused in words.
    fn check(&self) -> Result<(), String> {
        Ok(())
    }
}

/// The trailing edge on a chord of length 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum UnitTrailingEdge {
    /// As the profile's definition gives it.
    AsDefined,
    /// This thick, square to the mean line, as a share of the chord; 0 is
    /// sharp.
    Thick(f64),
}

/// A thickness distribution and a mean line on a chord of length 1.
pub trait ThicknessOnMeanLine {
    /// Half the thickness at the station `s` (at `x = s²`), and its
    /// derivative by `s`. Zero at the leading edge, with a derivative
    /// greater than zero.
    fn half_thickness(&self, s: f64) -> [f64; 2];

    /// The mean line at `x`: its height, slope and second derivative by
    /// `x`.
    fn mean_line(&self, x: f64) -> [f64; 3];

    /// The slope at `x` whose normal the thickness is laid off along, and
    /// its derivative by `x`: the mean line's own, but for a family whose
    /// mean line has an infinite slope at the leading edge.
    fn direction(&self, x: f64) -> [f64; 2] {
        let [_, slope, bend] = self.mean_line(x);
        [slope, bend]
    }

    /// The stations where the mean line's or the thickness's derivatives
    /// jump ([`Surfaces::breaks`]).
    fn breaks(&self) -> Vec<f64> {
        Vec::new()
    }
}

/// How many stations [`Offsets::check`] looks at.
const CHECK_STATIONS: usize = 400;

/// What a section that folds or crosses itself is told.
pub(super) const CROSSES_ITSELF: &str = "the airfoil section crosses itself: use less camber or \
     thickness, or move the greatest camber away from the edges";

/// The surfaces of a thickness laid off on both sides of a mean line,
/// square to it.
///
/// Another trailing edge than the definition's changes half the thickness
/// by the difference at the trailing edge times `x⁴`: nothing at the nose,
/// under a hundredth of the difference at the greatest thickness (30 % of
/// the chord). For the four-digit thickness this is the usual change of its
/// last coefficient (0.1036 for 0.1015 makes it sharp).
#[derive(Debug, Clone)]
pub struct Offsets<S> {
    shape: S,
    /// Added to half the thickness at the trailing edge.
    change: f64,
    edge: UnitTrailingEdge,
}

impl<S: ThicknessOnMeanLine> Offsets<S> {
    pub fn new(shape: S, edge: UnitTrailingEdge) -> Self {
        let change = match edge {
            UnitTrailingEdge::AsDefined => 0.0,
            UnitTrailingEdge::Thick(whole) => 0.5 * whole - shape.half_thickness(1.0)[0],
        };
        Self {
            shape,
            change,
            edge,
        }
    }

    fn half_thickness(&self, s: f64) -> [f64; 2] {
        let [y, slope] = self.shape.half_thickness(s);
        [
            y + self.change * s.powi(8),
            slope + 8.0 * self.change * s.powi(7),
        ]
    }
}

impl<S: ThicknessOnMeanLine> Surfaces for Offsets<S> {
    fn at(&self, side: Side, s: f64) -> SurfacePoint {
        let x = s * s;
        let [y, y_s] = self.half_thickness(s);
        let [height, rise, _] = self.shape.mean_line(x);
        let [slope, bend] = self.shape.direction(x);
        // The mean line's direction, without its angle: sin and cos from
        // the slope, and the angle's derivative by s.
        let length = slope.hypot(1.0);
        let (sin, cos) = (slope / length, 1.0 / length);
        let x_s = 2.0 * s;
        let turn = bend * x_s / (length * length);
        let sign = side.sign();
        SurfacePoint {
            at: [x - sign * y * sin, height + sign * y * cos],
            derivative: [
                x_s - sign * (y_s * sin + y * cos * turn),
                rise * x_s + sign * (y_s * cos - y * sin * turn),
            ],
        }
    }

    fn breaks(&self) -> Vec<f64> {
        self.shape.breaks()
    }

    /// The trailing edge is thinner than the section, the section has a
    /// thickness everywhere between its edges, and no surface folds back:
    /// half the thickness stays below the mean line's radius of curvature.
    fn check(&self) -> Result<(), String> {
        let stations = || {
            (1..CHECK_STATIONS)
                .map(|i| i as f64 / CHECK_STATIONS as f64)
                .chain(self.breaks())
        };
        if let UnitTrailingEdge::Thick(whole) = self.edge {
            let greatest = stations()
                .map(|s| self.shape.half_thickness(s)[0])
                .fold(0.0, f64::max);
            if whole >= 2.0 * greatest {
                return Err("the trailing edge must be thinner than the airfoil section".to_owned());
            }
        }
        for s in stations() {
            let y = self.half_thickness(s)[0];
            let [slope, bend] = self.shape.direction(s * s);
            let curvature = bend.abs() / slope.hypot(1.0).powi(3);
            if !(y > 0.0 && y * curvature < 1.0) {
                return Err(CROSSES_ITSELF.to_owned());
            }
        }
        Ok(())
    }
}
