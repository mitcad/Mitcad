// SPDX-License-Identifier: MIT
//! A section's lift, drag and moment coefficients over every angle of
//! attack (−180° to 180°) at one or more Reynolds numbers: the one type
//! every source of section data fills (the trained model
//! [`crate::trained`], the estimate from the outline
//! [`mod@crate::estimate`], a measured table), so that the studies that read
//! it do not know where it comes from.
//!
//! Past stall the coefficients follow the flat plate relations of Viterna
//! and Corrigan, "Fixed Pitch Rotor Performance of Large Horizontal Axis
//! Wind Turbines" (NASA CP-2230, 1982), which start from the stall point;
//! with the flow from behind, 0.7 of the lift of the mirrored angle. At ±180°
//! both sides are one flow: from the mirrored stalls the drag goes evenly to
//! the mean of the two stall points' drags there.

use std::f64::consts::{FRAC_PI_2, PI};

/// The share of the mirrored angle's lift a section has with the flow from
/// behind.
const BACKWARDS_LIFT: f64 = 0.7;
/// The step of the angles past stall.
const STEP: f64 = PI / 90.0;

/// The coefficients at one Reynolds number.
#[derive(Clone, Debug, PartialEq)]
pub struct Curve {
    /// Ascending from −π to π.
    alpha: Vec<f64>,
    cl: Vec<f64>,
    cd: Vec<f64>,
    cm: Vec<f64>,
    /// The angle without lift.
    zero_lift: f64,
    /// The lift slope at small angles, per radian.
    slope: f64,
    /// The angles between which the flow follows the section.
    stall: (f64, f64),
}

/// A point of a measured or estimated curve between the two stalls.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Point {
    pub alpha: f64,
    pub cl: f64,
    pub cd: f64,
    pub cm: f64,
}

/// The coefficients at an angle and a Reynolds number.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Reading {
    pub cl: f64,
    pub cd: f64,
    /// About the quarter chord, positive nose up.
    pub cm: f64,
    /// The lift the section would have if its flow never came off.
    pub attached_lift: f64,
    /// Whether the angle is past stall, on either side.
    pub stalled: bool,
}

/// A section's curves by Reynolds number.
#[derive(Clone, Debug, PartialEq)]
pub struct Polar {
    /// Ascending, one for each curve.
    reynolds: Vec<f64>,
    curves: Vec<Curve>,
    /// The Reynolds numbers between which the source stands behind it.
    trusted: (f64, f64),
}

/// The lift and drag at `alpha` between the stall and a right angle, from
/// the stall point, for a plate whose drag across the flow is `most`.
fn past_stall(alpha: f64, stall: Point, most: f64) -> (f64, f64) {
    let (s0, c0) = stall.alpha.sin_cos();
    let (s, c) = alpha.sin_cos();
    let k_lift = (stall.cl - most * s0 * c0) * s0 / (c0 * c0);
    let k_drag = (stall.cd - most * s0 * s0) / c0;
    (most * s * c + k_lift * c * c / s, most * s * s + k_drag * c)
}

/// A curve's points seen upside down.
fn flipped(p: Point) -> Point {
    Point {
        alpha: -p.alpha,
        cl: -p.cl,
        cd: p.cd,
        cm: -p.cm,
    }
}

/// An angle without its whole turns, from −π to π.
pub(crate) fn within_a_turn(alpha: f64) -> f64 {
    alpha - 2.0 * PI * (alpha / (2.0 * PI)).round()
}

/// The points past a positive stall, up to the flow from behind, whose drag
/// is `behind`.
fn stalled_side(stall: Point, most: f64, behind: f64) -> Vec<Point> {
    let from_behind = PI - stall.alpha;
    let mut angles: Vec<f64> = (1..)
        .map(|k| stall.alpha + STEP * f64::from(k))
        .take_while(|&a| a < PI - 1e-6)
        .collect();
    angles.push(PI);
    angles
        .into_iter()
        .map(|alpha| {
            let mirrored = alpha.min(PI - alpha).max(stall.alpha);
            let (lift, drag) = past_stall(mirrored, stall, most);
            let (cl, cd) = if alpha <= FRAC_PI_2 {
                (lift, drag)
            } else if alpha <= from_behind {
                (-BACKWARDS_LIFT * lift, drag)
            } else {
                let share = (PI - alpha) / stall.alpha;
                (
                    -BACKWARDS_LIFT * stall.cl * share,
                    behind + share * (stall.cd - behind),
                )
            };
            // The force's place moves from the quarter chord at stall to
            // the middle across the flow and on to the other quarter.
            let (s, c) = alpha.sin_cos();
            let share = (alpha - stall.alpha) / (PI - stall.alpha);
            let across = cl * c + cd * s;
            Point {
                alpha,
                cl,
                cd,
                cm: stall.cm * (1.0 - share) - across * 0.5 * share,
            }
        })
        .collect()
}

impl Curve {
    /// A whole curve from its points between the negative and the positive
    /// stall (ascending; the first and the last are the stall points), and
    /// the aspect ratio of the blade or wing, which decides the drag across
    /// the flow (1.11 + 0.018 times it, at most 2.01).
    pub fn from_points(points: &[Point], aspect: f64) -> Result<Curve, String> {
        let ascending = points.windows(2).all(|w| w[0].alpha < w[1].alpha);
        let usable = points
            .iter()
            .all(|p| [p.alpha, p.cl, p.cd, p.cm].iter().all(|v| v.is_finite()) && p.cd > 0.0);
        let (Some(&first), Some(&last)) = (points.first(), points.last()) else {
            return Err("the section data has no points".to_owned());
        };
        if points.len() < 4 || !ascending || !usable {
            return Err(
                "the section data needs at least four points with rising angles and a drag above 0"
                    .to_owned(),
            );
        }
        let about_zero = first.alpha > -FRAC_PI_2
            && first.alpha < 0.0
            && last.alpha > 0.0
            && last.alpha < FRAC_PI_2;
        if !about_zero || first.cl >= 0.0 || last.cl <= 0.0 {
            return Err("the section data must hold the lift on both sides of 0".to_owned());
        }
        let most = (1.11 + 0.018 * aspect.max(0.0)).min(2.01);
        let zero_lift = points
            .windows(2)
            .find(|w| w[0].cl <= 0.0 && w[1].cl > 0.0)
            .map(|w| w[0].alpha - w[0].cl * (w[1].alpha - w[0].alpha) / (w[1].cl - w[0].cl))
            .ok_or_else(|| "the section data has no angle without lift".to_owned())?;
        // The slope over the points with little lift.
        let (mut top, mut bottom) = (0.0, 0.0);
        for p in points {
            let end = if p.cl > 0.0 { last.cl } else { first.cl };
            if p.cl / end <= 0.6 {
                top += p.cl * (p.alpha - zero_lift);
                bottom += (p.alpha - zero_lift).powi(2);
            }
        }
        if !(bottom > 0.0 && top > 0.0) {
            return Err("the section data has too few points at small angles".to_owned());
        }
        let mut curve = Curve {
            alpha: Vec::new(),
            cl: Vec::new(),
            cd: Vec::new(),
            cm: Vec::new(),
            zero_lift,
            slope: top / bottom,
            stall: (first.alpha, last.alpha),
        };
        let behind = 0.5 * (first.cd + last.cd);
        let below = stalled_side(flipped(first), most, behind)
            .into_iter()
            .rev()
            .map(flipped);
        let above = stalled_side(last, most, behind);
        for p in below.chain(points.iter().copied()).chain(above) {
            curve.alpha.push(p.alpha);
            curve.cl.push(p.cl);
            curve.cd.push(p.cd);
            curve.cm.push(p.cm);
        }
        Ok(curve)
    }

    /// The curve with a lift slope of the attached flow known otherwise than
    /// from its own points.
    pub fn with_slope(mut self, slope: f64) -> Curve {
        self.slope = slope;
        self
    }

    /// The angles of the negative and the positive stall.
    pub fn stall(&self) -> (f64, f64) {
        self.stall
    }

    /// The angle without lift.
    pub fn zero_lift(&self) -> f64 {
        self.zero_lift
    }

    /// The lift slope at small angles, per radian.
    pub fn slope(&self) -> f64 {
        self.slope
    }

    /// The highest lift before stall.
    pub fn highest_lift(&self) -> f64 {
        self.alpha
            .iter()
            .zip(&self.cl)
            .filter(|(a, _)| **a >= self.stall.0 && **a <= self.stall.1)
            .map(|(_, cl)| *cl)
            .fold(f64::NEG_INFINITY, f64::max)
    }

    /// The lowest drag.
    pub fn lowest_drag(&self) -> f64 {
        self.cd.iter().copied().fold(f64::INFINITY, f64::min)
    }

    /// The coefficients at an angle (any; whole turns are taken off).
    pub fn at(&self, alpha: f64) -> Reading {
        let alpha = within_a_turn(alpha);
        let above = self
            .alpha
            .partition_point(|&a| a < alpha)
            .clamp(1, self.alpha.len() - 1);
        let (a, b) = (self.alpha[above - 1], self.alpha[above]);
        let t = ((alpha - a) / (b - a)).clamp(0.0, 1.0);
        let mix = |list: &[f64]| list[above - 1] + t * (list[above] - list[above - 1]);
        Reading {
            cl: mix(&self.cl),
            cd: mix(&self.cd),
            cm: mix(&self.cm),
            attached_lift: self.slope * (alpha - self.zero_lift).sin(),
            stalled: alpha < self.stall.0 || alpha > self.stall.1,
        }
    }
}

impl Reading {
    /// The reading between this one and `other`: `share` of the other.
    pub fn blend(&self, other: &Reading, share: f64) -> Reading {
        let mix = |a: f64, b: f64| a + share * (b - a);
        Reading {
            cl: mix(self.cl, other.cl),
            cd: mix(self.cd, other.cd),
            cm: mix(self.cm, other.cm),
            attached_lift: mix(self.attached_lift, other.attached_lift),
            stalled: if share < 0.5 {
                self.stalled
            } else {
                other.stalled
            },
        }
    }

    /// The reading at a Mach number below sonic flow (Prandtl and Glauert):
    /// the lift of the attached flow grows by `1/√(1 − M²)`, that of a
    /// stalled section does not.
    pub fn at_mach(&self, mach: f64) -> Reading {
        let growth = 1.0 / (1.0 - mach.clamp(0.0, 0.8).powi(2)).sqrt() - 1.0;
        let attached = if self.attached_lift.abs() < 1e-9 {
            1.0
        } else {
            // 1 while the lift follows the slope, 0 at three quarters of it.
            ((self.cl / self.attached_lift - 0.75) / 0.25).clamp(0.0, 1.0)
        };
        Reading {
            cl: self.cl * (1.0 + growth * attached),
            cm: self.cm * (1.0 + growth * attached),
            ..*self
        }
    }
}

impl Polar {
    /// A section's data: a curve for each Reynolds number, and the Reynolds
    /// numbers between which its source stands behind it.
    pub fn new(mut curves: Vec<(f64, Curve)>, trusted: (f64, f64)) -> Result<Polar, String> {
        curves.sort_by(|a, b| a.0.total_cmp(&b.0));
        if curves.is_empty()
            || curves.iter().any(|(re, _)| !(re.is_finite() && *re > 0.0))
            || curves.windows(2).any(|w| w[0].0 == w[1].0)
        {
            return Err("the section data needs different Reynolds numbers above 0".to_owned());
        }
        let (reynolds, curves) = curves.into_iter().unzip();
        Ok(Polar {
            reynolds,
            curves,
            trusted,
        })
    }

    /// The curves with their Reynolds numbers.
    pub fn curves(&self) -> impl Iterator<Item = (f64, &Curve)> {
        self.reynolds.iter().copied().zip(&self.curves)
    }

    /// Whether the source stands behind the data at a Reynolds number.
    pub fn trusts(&self, reynolds: f64) -> bool {
        reynolds >= self.trusted.0 && reynolds <= self.trusted.1
    }

    /// The angles of the negative and the positive stall at a Reynolds
    /// number, between the curves by its logarithm as the coefficients.
    pub fn stalls(&self, reynolds: f64) -> (f64, f64) {
        let above = self.reynolds.partition_point(|&re| re < reynolds);
        if above == 0 {
            return self.curves[0].stall;
        }
        if above == self.reynolds.len() {
            return self.curves[above - 1].stall;
        }
        let (low, high) = (self.reynolds[above - 1], self.reynolds[above]);
        let share = (reynolds / low).ln() / (high / low).ln();
        let mix = |a: f64, b: f64| a + share * (b - a);
        let (a, b) = (self.curves[above - 1].stall, self.curves[above].stall);
        (mix(a.0, b.0), mix(a.1, b.1))
    }

    /// The coefficients at an angle and a Reynolds number, between the
    /// curves by its logarithm; beside them the nearest curve's. Stalled is
    /// what lies past [`Polar::stalls`].
    pub fn at(&self, alpha: f64, reynolds: f64) -> Reading {
        let above = self.reynolds.partition_point(|&re| re < reynolds);
        if above == 0 {
            return self.curves[0].at(alpha);
        }
        if above == self.reynolds.len() {
            return self.curves[above - 1].at(alpha);
        }
        let (low, high) = (self.reynolds[above - 1].ln(), self.reynolds[above].ln());
        let share = (reynolds.ln() - low) / (high - low);
        let reading = self.curves[above - 1]
            .at(alpha)
            .blend(&self.curves[above].at(alpha), share);
        let (first, last) = self.stalls(reynolds);
        Reading {
            stalled: !(first..=last).contains(&within_a_turn(alpha)),
            ..reading
        }
    }
}
