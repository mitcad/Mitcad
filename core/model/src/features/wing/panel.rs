// SPDX-License-Identifier: MIT
//! The Wing feature's panel in numbers (mitcad#6185): its values checked,
//! the airfoil section at any share of its span, and the sections a loft
//! needs to be the panel within its tolerance. Pure geometry, no kernel.
//!
//! The coordinates of a section are those of the root's plane: x along the
//! chord from the leading edge to the trailing edge, y up through the
//! section, the origin at the root's quarter chord. Every section lies
//! parallel to the root, its share `s` of the span along the normal. At `s`
//!
//! - the quarter chord of the untwisted chord is at `|span| s tan(sweep)`
//!   along x and `|span| s tan(dihedral)` along y;
//! - the chord is `root + s (tip - root)`;
//! - the shape is the straight blend of the two end sections at their own
//!   sizes, what a ruled surface between them has there. On a chord of 1 the
//!   tip's part of it is `s tip / chord` ([`Panel::tip_part`]);
//! - the incidence is `root + s twist`, about the chord's point at the
//!   twist axis, which lies where it would be without a twist.
//!
//! **Tolerance.** Without a twist every point of a section goes along a
//! straight line, and the loft through the two ends is exact. With one it
//! goes round the twist axis while the loft through `n + 1` sections takes a
//! piecewise cubic (one parabola through three), so sections are added until
//! the loft is the panel within [`FIT_TOLERANCE`] of the longer chord, as
//! the sections' own curves are of the profile. The loft's surface is a
//! B-spline on the sections' knots, and so is the panel's true section at
//! the same place: between the two no point is farther than their control
//! points are ([`Panel::deviation`]), and those are compared at
//! [`SAMPLES`] places between every two sections by the rule the kernel
//! interpolates them by. The distance falls with the third power of the
//! number of spans, which gives the next number to try. More than
//! [`MAX_SECTIONS`] sections are refused, not made less exact.

use mitcad_vec3::norm;

use super::WingDef;
use crate::sketch::airfoil::{AirfoilSection, FIT_TOLERANCE, Placement, UnitSection};
use crate::sketch::geometry::{Nurbs, P2};

/// The most sections of one panel.
pub(super) const MAX_SECTIONS: usize = 64;

/// The shortest span, mm: twice the distance the kernel's loft takes two
/// points for one at.
const MIN_SPAN: f64 = 0.02;

/// The distance within which the kernel's loft takes a point for another one
/// of its section: this many mm, or [`LOFT_SHARE`] of the sections' size
/// where that is more (`skinned_loft_steps`, geometry/src/loft_skin.cpp).
const LOFT_TOLERANCE: f64 = 1e-4;

/// See [`LOFT_TOLERANCE`].
const LOFT_SHARE: f64 = 1e-6;

/// Places between two sections where the loft is compared with the panel.
const SAMPLES: usize = 8;

/// The twist axis of a wing that names none: the quarter chord.
const QUARTER: f64 = 0.25;

/// A wing panel's checked values and its loft's sections.
#[derive(Debug, Clone)]
pub(super) struct Panel {
    /// Along the root plane's normal, against it when negative.
    pub(super) span: f64,
    root_chord: f64,
    tip_chord: f64,
    /// How far aft and up of the root's the tip's quarter chord lies.
    tip_at: P2,
    incidence: f64,
    twist: f64,
    pivot: f64,
    root: UnitSection,
    tip: UnitSection,
    /// The sections' shares of the span, from 0 to 1.
    pub(super) shares: Vec<f64>,
}

fn acute(value: f64, message: &str) -> Result<(), String> {
    if value.is_finite() && value.abs() < std::f64::consts::FRAC_PI_2 {
        Ok(())
    } else {
        Err(message.to_owned())
    }
}

fn chord(value: f64, message: &str) -> Result<f64, String> {
    if value.is_finite() && value > 0.0 {
        Ok(value)
    } else {
        Err(message.to_owned())
    }
}

impl Panel {
    /// The panel of a definition with its values (millimeters, radians,
    /// fractions), refused in words where it makes no wing.
    pub(super) fn new(def: &WingDef<f64>) -> Result<Self, String> {
        if !(def.span.is_finite() && def.span.abs() >= MIN_SPAN) {
            return Err(
                "the wing's span is zero or too short to model: a negative span runs to the other \
                 side"
                    .to_owned(),
            );
        }
        let root_chord = chord(
            def.root_chord,
            "the wing's root chord must be greater than zero",
        )?;
        let tip_chord = match def.tip_chord {
            Some(value) => chord(value, "the wing's tip chord must be greater than zero")?,
            None => root_chord,
        };
        let angle = |value: Option<f64>| value.unwrap_or(0.0);
        let (sweep, dihedral) = (angle(def.sweep_angle), angle(def.dihedral_angle));
        let (incidence, twist) = (angle(def.incidence_angle), angle(def.twist_angle));
        acute(
            sweep,
            "the wing's sweep must be less than 90 degrees either way",
        )?;
        acute(
            dihedral,
            "the wing's dihedral must be less than 90 degrees either way",
        )?;
        acute(
            incidence,
            "the wing's root incidence must be less than 90 degrees either way: beyond that the \
             section is the wrong way round",
        )?;
        acute(
            incidence + twist,
            "the root incidence and the twist together must be less than 90 degrees either way: \
             beyond that the tip is the wrong way round",
        )?;
        let pivot = def.twist_axis_ratio.unwrap_or(QUARTER);
        if !(0.0..=1.0).contains(&pivot) {
            return Err(
                "the twist axis must lie on the chord, from 0 % at the leading edge to 100 % at \
                 the trailing edge"
                    .to_owned(),
            );
        }
        let (root, tip) = ends(def, root_chord, tip_chord)?;
        let mut panel = Self {
            span: def.span,
            root_chord,
            tip_chord,
            tip_at: [
                def.span.abs() * sweep.tan(),
                def.span.abs() * dihedral.tan(),
            ],
            incidence,
            twist,
            pivot,
            root,
            tip,
            shares: vec![0.0, 1.0],
        };
        panel.check_trailing_edge()?;
        panel.shares = panel.enough_shares()?;
        panel.check_blend()?;
        Ok(panel)
    }

    /// How far the loft may be from the panel, mm.
    pub(super) fn tolerance(&self) -> f64 {
        FIT_TOLERANCE * self.root_chord.max(self.tip_chord)
    }

    fn chord_at(&self, share: f64) -> f64 {
        self.root_chord + share * (self.tip_chord - self.root_chord)
    }

    /// The tip's part of the blended section on a chord of 1: the ends are
    /// blended at their own sizes.
    fn tip_part(&self, share: f64) -> f64 {
        share * self.tip_chord / self.chord_at(share)
    }

    /// Where the section at `share` lies in the root's plane.
    pub(super) fn placement(&self, share: f64) -> Placement<f64> {
        let chord = self.chord_at(share);
        Placement {
            chord,
            incidence_angle: self.incidence + share * self.twist,
            pivot_ratio: self.pivot,
            x: share * self.tip_at[0] + (self.pivot - QUARTER) * chord,
            y: share * self.tip_at[1],
        }
    }

    /// The panel's section at `share` of the span.
    pub(super) fn section(&self, share: f64) -> Result<AirfoilSection, String> {
        self.root
            .between(&self.tip, self.tip_part(share))?
            .placed(&self.placement(share))
    }

    /// The panel's loft goes through the sections at these shares.
    fn enough_shares(&self) -> Result<Vec<f64>, String> {
        let even =
            |spans: usize| -> Vec<f64> { (0..=spans).map(|i| i as f64 / spans as f64).collect() };
        let tolerance = self.tolerance();
        let mut spans = 1;
        loop {
            let shares = even(spans);
            let far = self.deviation(&shares)?;
            if far <= tolerance {
                return Ok(shares);
            }
            let next = if spans == 1 {
                2
            } else {
                let more = (spans as f64 * (far / tolerance).cbrt()).ceil();
                // Not a number and infinity try one more.
                if more < (2 * MAX_SECTIONS) as f64 {
                    (more as usize).max(spans + 1)
                } else {
                    spans + 1
                }
            };
            if spans + 1 == MAX_SECTIONS {
                return Err(
                    "the wing's tip is twisted too far against its root for so short a panel: \
                     use less twist or a longer span"
                        .to_owned(),
                );
            }
            spans = next.min(MAX_SECTIONS - 1);
        }
    }

    /// The largest distance found between the loft through the sections at
    /// `shares` and the panel, both cut by one plane parallel to the root:
    /// of their control points, which bounds that of the curves. Infinite
    /// where the loft would run back along the span.
    pub(super) fn deviation(&self, shares: &[f64]) -> Result<f64, String> {
        let sections: Vec<AirfoilSection> = shares
            .iter()
            .map(|s| self.section(*s))
            .collect::<Result<_, _>>()?;
        // The loft's parameter: the way between the outlines' centroids.
        let mut at = vec![0.0];
        for (pair, s) in sections.windows(2).zip(shares.windows(2)) {
            let (a, b) = (centroid(&pair[0]), centroid(&pair[1]));
            let way = norm([b[0] - a[0], b[1] - a[1], (s[1] - s[0]) * self.span]);
            at.push(at[at.len() - 1] + way);
        }
        let along = Interpolation::new(&at, shares);
        let rows: Vec<Vec<P2>> = sections.iter().map(controls).collect();
        let row = |k: usize, axis: usize| -> Vec<f64> { rows.iter().map(|r| r[k][axis]).collect() };
        let curves: Vec<[Interpolation; 2]> = (0..rows[0].len())
            .map(|k| [0, 1].map(|axis| Interpolation::new(&at, &row(k, axis))))
            .collect();
        let mut far = 0.0f64;
        for span in 0..shares.len() - 1 {
            let mut before = shares[span];
            for i in 1..=SAMPLES {
                let part = i as f64 / (SAMPLES + 1) as f64;
                let share = along.at(span, part);
                if !(share > before && share < shares[span + 1]) {
                    return Ok(f64::INFINITY);
                }
                before = share;
                let exact = controls(&self.section(share)?);
                for ([x, y], p) in curves.iter().zip(&exact) {
                    let d = (x.at(span, part) - p[0]).hypot(y.at(span, part) - p[1]);
                    // Not a number is never within the tolerance.
                    far = if d.is_finite() {
                        far.max(d)
                    } else {
                        f64::INFINITY
                    };
                }
            }
        }
        Ok(far)
    }

    /// The kernel's loft tells the trailing edge's two corners apart: it
    /// finds a section's corner within twice its tolerance of a matched
    /// point, and an edge a little longer than the tolerance itself has one
    /// corner's point cut the surface that ends in the other. A
    /// section between blends the edges of the ends, which point almost the
    /// same way, so it is enough to measure those two.
    fn check_trailing_edge(&self) -> Result<(), String> {
        let ends = [self.section(0.0)?, self.section(1.0)?];
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for [x, y] in ends.iter().flat_map(controls) {
            low = [low[0].min(x), low[1].min(y)];
            high = [high[0].max(x), high[1].max(y)];
        }
        let size = norm([high[0] - low[0], high[1] - low[1], self.span]);
        let least = 2.0 * LOFT_TOLERANCE.max(LOFT_SHARE * size);
        let thin = |section: &AirfoilSection| {
            section
                .trailing_edge
                .is_some_and(|[a, b]| length(a, b) < least)
        };
        if ends.iter().any(thin) {
            return Err(
                "the trailing edge is too thin to model on a wing of this size: use a thicker or \
                 a sharp trailing edge"
                    .to_owned(),
            );
        }
        Ok(())
    }

    /// Two different profiles blend into sections of their own: none of
    /// them crosses itself.
    fn check_blend(&self) -> Result<(), String> {
        const BETWEEN: usize = 16;
        if self.root == self.tip {
            return Ok(());
        }
        let between = (1..BETWEEN).map(|i| i as f64 / BETWEEN as f64);
        for share in between.chain(self.shares.iter().copied()) {
            self.root
                .between(&self.tip, self.tip_part(share))?
                .check_crossing()
                .map_err(|_| {
                    "the root and the tip profile are too different: the wing's surfaces cross \
                     between them"
                        .to_owned()
                })?;
        }
        Ok(())
    }

    /// The panel's exact volume, mm³. A section's area does not depend on
    /// its incidence, and a blend's is a quadratic of the share, which
    /// Simpson's rule integrates exactly.
    pub(super) fn volume(&self) -> Result<f64, String> {
        let area = |share: f64| Ok::<f64, String>(area(&self.section(share)?));
        Ok(self.span.abs() * (area(0.0)? + 4.0 * area(0.5)? + area(1.0)?) / 6.0)
    }

    /// How far the volume of a loft within its tolerance may be from
    /// [`Panel::volume`]: the tolerance all round the sections, and a ten
    /// thousandth for the kernel's integration.
    pub(super) fn volume_tolerance(&self) -> Result<f64, String> {
        let round = |share: f64| -> Result<f64, String> {
            let outline = polyline(&self.section(share)?);
            Ok(outline.windows(2).map(|w| length(w[0], w[1])).sum())
        };
        let longest = round(0.0)?.max(round(1.0)?);
        Ok(2.0 * self.tolerance() * longest * self.span.abs() + 1e-4 * self.volume()?)
    }
}

/// The root's and the tip's section on a chord of 1, on the same knots.
fn ends(
    def: &WingDef<f64>,
    root_chord: f64,
    tip_chord: f64,
) -> Result<(UnitSection, UnitSection), String> {
    let edge = |chord: f64| def.trailing_edge.on_unit_chord(chord);
    let root_profile = &*def.root_profile;
    let tip_profile = def.tip_profile.as_deref().unwrap_or(root_profile);
    if def.tip_profile.is_some() {
        root_profile
            .check()
            .map_err(|e| format!("root profile: {e}"))?;
        tip_profile
            .check()
            .map_err(|e| format!("tip profile: {e}"))?;
    }
    let mut matched = UnitSection::matched(&[
        (root_profile, edge(root_chord)?),
        (tip_profile, edge(tip_chord)?),
    ])?;
    let (Some(tip), Some(root)) = (matched.pop(), matched.pop()) else {
        return Err("the wing's sections could not be made".to_owned());
    };
    if root.is_sharp() != tip.is_sharp() {
        return Err(
            "one end of the wing has a sharp trailing edge and the other does not: choose a \
             sharp or a custom trailing edge for the wing"
                .to_owned(),
        );
    }
    Ok((root, tip))
}

/// A section's control points, the upper curve's and the lower one's.
fn controls(section: &AirfoilSection) -> Vec<P2> {
    let mut points = section.upper.control.clone();
    points.extend_from_slice(&section.lower.control);
    points
}

fn length(a: P2, b: P2) -> f64 {
    (b[0] - a[0]).hypot(b[1] - a[1])
}

/// The outline as a closed polyline, eight pieces a span of the curves.
fn polyline(section: &AirfoilSection) -> Vec<P2> {
    const PIECES: usize = 8;
    let side = |spline: &Nurbs| {
        let (knots, _) = spline.distinct_knots();
        let mut points = vec![spline.control[0]];
        for w in knots.windows(2) {
            for i in 1..=PIECES {
                points.push(spline.point(w[0] + (w[1] - w[0]) * i as f64 / PIECES as f64));
            }
        }
        points
    };
    let mut outline = side(&section.lower);
    outline.extend(side(&section.upper).into_iter().rev());
    outline
}

/// The centroid of the outline's length, where the kernel's loft measures
/// the way between two sections.
fn centroid(section: &AirfoilSection) -> P2 {
    let outline = polyline(section);
    let mut sum = [0.0; 2];
    let mut whole = 0.0;
    for w in outline.windows(2) {
        let piece = length(w[0], w[1]);
        whole += piece;
        sum[0] += piece * (w[0][0] + w[1][0]) / 2.0;
        sum[1] += piece * (w[0][1] + w[1][1]) / 2.0;
    }
    sum.map(|s| s / whole)
}

/// The area inside the outline: half the integral of `x dy - y dx` round
/// it, a polynomial of the fifth degree on each span of the cubic curves,
/// which three Gauss points integrate exactly.
fn area(section: &AirfoilSection) -> f64 {
    let outer = 0.6f64.sqrt();
    let gauss = [(-outer, 5.0 / 9.0), (0.0, 8.0 / 9.0), (outer, 5.0 / 9.0)];
    let cross = |a: P2, b: P2| a[0] * b[1] - a[1] * b[0];
    let swept = |spline: &Nurbs| -> f64 {
        let (knots, _) = spline.distinct_knots();
        knots
            .windows(2)
            .map(|w| {
                let (middle, half) = ((w[0] + w[1]) / 2.0, (w[1] - w[0]) / 2.0);
                gauss
                    .iter()
                    .map(|(x, weight)| {
                        let [point, derivative, _] = spline.eval(middle + half * x);
                        weight * half * cross(point, derivative)
                    })
                    .sum::<f64>()
            })
            .sum()
    };
    let closing = section.trailing_edge.map_or(0.0, |[a, b]| cross(a, b));
    (swept(&section.lower) + closing - swept(&section.upper)) / 2.0
}

/// One coordinate of the kernel's loft through values at increasing
/// parameters (`HermiteInterpolation`, geometry/src/skin.hpp): straight
/// through two; through more, on each piece the cubic with the tangents of
/// the parabola through each value and its neighbors, an end's the one that
/// makes the end piece a parabola.
struct Interpolation {
    steps: Vec<f64>,
    values: Vec<f64>,
    tangents: Vec<f64>,
}

impl Interpolation {
    fn new(at: &[f64], values: &[f64]) -> Self {
        let last = at.len() - 1;
        let steps: Vec<f64> = at.windows(2).map(|w| w[1] - w[0]).collect();
        let slopes: Vec<f64> = values
            .windows(2)
            .zip(&steps)
            .map(|(w, step)| (w[1] - w[0]) / step)
            .collect();
        let mut tangents = vec![slopes[0]; at.len()];
        for i in 1..last {
            let (a, b) = (steps[i - 1], steps[i]);
            tangents[i] = (b * slopes[i - 1] + a * slopes[i]) / (a + b);
        }
        if last > 1 {
            tangents[0] = 2.0 * slopes[0] - tangents[1];
            tangents[last] = 2.0 * slopes[last - 1] - tangents[last - 1];
        }
        Self {
            steps,
            values: values.to_vec(),
            tangents,
        }
    }

    /// The value `part` of the way along the piece `i`.
    fn at(&self, i: usize, part: f64) -> f64 {
        let (u, step) = (part, self.steps[i]);
        let (u2, u3) = (u * u, u * u * u);
        (2.0 * u3 - 3.0 * u2 + 1.0) * self.values[i]
            + (u3 - 2.0 * u2 + u) * step * self.tangents[i]
            + (3.0 * u2 - 2.0 * u3) * self.values[i + 1]
            + (u3 - u2) * step * self.tangents[i + 1]
    }
}

#[cfg(test)]
#[path = "tests.rs"]
mod tests;
