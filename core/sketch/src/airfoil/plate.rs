// SPDX-License-Identifier: MIT
//! Sections made for a blade of sheet or a printed one (mitcad#8138): the
//! curved plate, as thick all along as its nose lets it be, and a profile
//! that is nowhere thinner than such a plate.
//!
//! Both are laid off on a mean line as the NACA profiles are, so they fit
//! the same knots and blend with them.

use super::four_digit::NacaFourDigit;
use super::surfaces::{Side, SurfacePoint, Surfaces, ThicknessOnMeanLine};
use crate::geometry::P2;

/// How far from the leading edge a plate reaches its whole thickness, by
/// that thickness. With the cube in [`plate_half_thickness`] the nose is
/// then as round as a half circle of the thickness.
const NOSE: f64 = 2.25;

/// The thickest plate, as a share of its chord: a thicker one has no place
/// for its nose.
pub const MOST_PLATE_THICKNESS: f64 = 0.4;

/// Half the thickness of a plate of `thickness` (on a chord of 1) at the
/// station `s`, and its derivative by `s`.
fn plate_half_thickness(thickness: f64, s: f64) -> [f64; 2] {
    let nose = (NOSE * thickness).sqrt();
    let left = 1.0 - s / nose;
    if left <= 0.0 {
        return [0.5 * thickness, 0.0];
    }
    [
        0.5 * thickness * (1.0 - left * left * left),
        1.5 * thickness * left * left / nose,
    ]
}

/// A plate bent along a mean line of two parabolas, on a chord of 1: its
/// nose is round, its trailing edge cut off square.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CurvedPlate {
    line: NacaFourDigit<f64>,
}

impl CurvedPlate {
    /// `camber` high at `position` of the chord, all shares of the chord.
    pub fn new(thickness: f64, camber: f64, position: f64) -> Result<Self, String> {
        if !(thickness > 0.0 && thickness <= MOST_PLATE_THICKNESS) {
            return Err(
                "the thickness of a curved plate must be greater than zero and at most 40 % of \
                 its chord"
                    .to_owned(),
            );
        }
        let line = NacaFourDigit {
            camber_ratio: camber,
            camber_position_ratio: position,
            thickness_ratio: thickness,
        };
        if !(0.0..=0.5).contains(&camber) || (camber > 0.0 && !(0.01..=0.99).contains(&position)) {
            return Err(
                "the camber of a curved plate must be from 0 % to 50 % of the chord, and its \
                 place from 1 % to 99 %"
                    .to_owned(),
            );
        }
        Ok(Self { line })
    }
}

impl ThicknessOnMeanLine for CurvedPlate {
    fn half_thickness(&self, s: f64) -> [f64; 2] {
        plate_half_thickness(self.line.thickness_ratio, s)
    }

    fn mean_line(&self, x: f64) -> [f64; 3] {
        self.line.mean_line(x)
    }

    fn breaks(&self) -> Vec<f64> {
        self.line.breaks()
    }
}

/// A profile that has a plate of a least thickness inside it: where it is
/// thicker it stays (1.5 % more at twice the least), where it is thinner it is
/// the plate. Half the thickness is `(a⁴ + b⁴)^¼` of the profile's and the
/// plate's, which is never less than either and has no corner between them.
///
/// The profile's trailing edge must not be sharp: a point has no direction to
/// be thick in.
pub struct Held<'a> {
    inner: &'a dyn Surfaces,
    least: f64,
}

impl<'a> Held<'a> {
    /// `least` is the thickness on the chord of 1.
    pub fn new(inner: &'a dyn Surfaces, least: f64) -> Result<Self, String> {
        if !(least > 0.0 && least <= MOST_PLATE_THICKNESS) {
            return Err(
                "the blade is too narrow for its least thickness: at most 40 % of the chord"
                    .to_owned(),
            );
        }
        // Two points of the same station may face each other a little askew
        // (a file's section): the plate is as much thicker there.
        let askew = (4..=32)
            .map(|i| f64::from(i) / 32.0)
            .map(|s| {
                let (upper, lower) = (inner.at(Side::Upper, s), inner.at(Side::Lower, s));
                let across = [0, 1].map(|k| upper.at[k] - lower.at[k]);
                let along = [0, 1].map(|k| upper.derivative[k] + lower.derivative[k]);
                let lengths = across[0].hypot(across[1]) * along[0].hypot(along[1]);
                (across[1] * along[0] - across[0] * along[1]) / lengths
            })
            .fold(1.0, f64::min);
        if askew.is_nan() || askew < 0.7 {
            return Err(
                "a least thickness cannot be held on this airfoil: its surfaces do not face each \
                 other"
                    .to_owned(),
            );
        }
        Ok(Self {
            inner,
            least: least / askew,
        })
    }
}

impl Surfaces for Held<'_> {
    fn at(&self, side: Side, s: f64) -> SurfacePoint {
        let (upper, lower) = (self.inner.at(Side::Upper, s), self.inner.at(Side::Lower, s));
        let half = |a: P2, b: P2, sign: f64| [0, 1].map(|k| 0.5 * (a[k] + sign * b[k]));
        let (middle, along) = (
            half(upper.at, lower.at, 1.0),
            half(upper.derivative, lower.derivative, 1.0),
        );
        let (out, out_s) = (
            half(upper.at, lower.at, -1.0),
            half(upper.derivative, lower.derivative, -1.0),
        );
        let [b, b_s] = plate_half_thickness(self.least, s);
        let fourth = |a: f64, b: f64| (a.powi(4) + b.powi(4)).sqrt().sqrt();
        let a = out[0].hypot(out[1]);
        // The way out from the mean line, and the half thickness, each with
        // its derivative.
        let (way, way_s, whole, whole_s) = if a > 0.0 {
            let way = out.map(|v| v / a);
            let a_s = out_s[0] * way[0] + out_s[1] * way[1];
            let whole = fourth(a, b);
            (
                way,
                [0, 1].map(|k| (out_s[k] - a_s * way[k]) / a),
                whole,
                (a.powi(3) * a_s + b.powi(3) * b_s) / whole.powi(3),
            )
        } else {
            // At the nose both start from nothing.
            let a_s = out_s[0].hypot(out_s[1]);
            (out_s.map(|v| v / a_s), [0.0; 2], 0.0, fourth(a_s, b_s))
        };
        let sign = match side {
            Side::Upper => 1.0,
            Side::Lower => -1.0,
        };
        SurfacePoint {
            at: [0, 1].map(|k| middle[k] + sign * whole * way[k]),
            derivative: [0, 1].map(|k| along[k] + sign * (whole_s * way[k] + whole * way_s[k])),
        }
    }

    fn breaks(&self) -> Vec<f64> {
        self.inner.breaks()
    }

    fn check(&self) -> Result<(), String> {
        self.inner.check()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::airfoil::{AirfoilProfile, FIT_TOLERANCE, Offsets, UnitSection, UnitTrailingEdge};

    fn apart(surfaces: &dyn Surfaces, s: f64) -> f64 {
        let [a, b] = Side::BOTH.map(|side| surfaces.at(side, s).at);
        (a[0] - b[0]).hypot(a[1] - b[1])
    }

    /// The derivative is the point's, by a central difference.
    #[track_caller]
    fn derivatives_hold(surfaces: &dyn Surfaces) {
        for i in 1..40 {
            let (s, h) = (f64::from(i) / 40.0 + 0.003, 1e-6);
            for side in Side::BOTH {
                let [a, b] = [s - h, s + h].map(|s| surfaces.at(side, s).at);
                let exact = surfaces.at(side, s).derivative;
                for k in 0..2 {
                    let slope = (b[k] - a[k]) / (2.0 * h);
                    assert!((slope - exact[k]).abs() < 1e-5, "{s} {side:?}: {slope}");
                }
            }
        }
    }

    #[test]
    fn a_plate_is_as_thick_all_along() {
        let plate = Offsets::new(
            CurvedPlate::new(0.05, 0.08, 0.45).unwrap(),
            UnitTrailingEdge::AsDefined,
        );
        derivatives_hold(&plate);
        for x in [0.12f64, 0.3, 0.7, 1.0] {
            assert!((apart(&plate, x.sqrt()) - 0.05).abs() < 1e-12, "{x}");
        }
        // The nose is round: half a circle's width a little way in.
        let x = 1e-6f64;
        let half = 0.5 * apart(&plate, x.sqrt());
        assert!(
            (half * half / (2.0 * x) / 0.025 - 1.0).abs() < 0.02,
            "{half}"
        );
        let section = &UnitSection::fit(&[&plate]).unwrap()[0];
        assert!(section.deviation <= FIT_TOLERANCE && !section.is_sharp());
        for wrong in [
            (0.0, 0.0, 0.5),
            (0.5, 0.0, 0.5),
            (0.05, 0.6, 0.5),
            (0.05, 0.1, 1.0),
        ] {
            assert!(CurvedPlate::new(wrong.0, wrong.1, wrong.2).is_err());
        }
    }

    #[test]
    fn a_held_section_is_never_thinner_than_its_plate() {
        let naca = AirfoilProfile::from_designation("4409").unwrap();
        let inner = naca.surfaces(UnitTrailingEdge::AsDefined).unwrap();
        let held = Held::new(&*inner, 0.04).unwrap();
        derivatives_hold(&held);
        for i in 0..=100 {
            let s = f64::from(i) / 100.0;
            let (thick, plate) = (apart(&held, s), 2.0 * plate_half_thickness(0.04, s)[0]);
            assert!(thick >= plate - 1e-12, "{s}: {thick} under {plate}");
            assert!(thick >= apart(&*inner, s) - 1e-12, "{s}");
        }
        assert!((apart(&held, 1.0) - 0.04).abs() < 1e-5);
        assert!((apart(&held, 0.55) / apart(&*inner, 0.55) - 1.0).abs() < 0.02);
        let section = &UnitSection::fit(&[&held]).unwrap()[0];
        assert!(section.deviation <= FIT_TOLERANCE);
        // The curves alone are the same ones.
        let (stations, _) = section.upper.distinct_knots();
        let [upper, lower] = UnitSection::curves_on_stations(&held, &stations);
        assert!(upper == section.upper && lower == section.lower);
    }
}
