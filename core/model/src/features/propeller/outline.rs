// SPDX-License-Identifier: MIT
//! A propeller blade's sections on a chord of 1 (mitcad#7254), all on the
//! same knots, so that the same parameter is the same place round every one
//! and the blade's faces need no matching.
//!
//! An outline is three curves: the lower and the upper surface, both from
//! the leading edge to the trailing edge, and between their ends the closing
//! curve: a straight one of an airfoil's trailing edge, the ellipse's own
//! arc of a round section. So a round shank is round all the way, and its
//! faces run into the airfoil's without a face that begins or ends on the
//! way. With a sharp trailing edge there is no closing curve, of the round
//! sections either.
//!
//! The points are given from the blade's axis (the twist axis): the middle
//! of a round section, the propeller's twist axis ratio of an airfoil's
//! chord.

use std::f64::consts::PI;

use crate::sketch::airfoil::{Side, SurfacePoint, Surfaces, UnitSection};
use crate::sketch::geometry::{Nurbs, P2};

/// Half the angle of the arc that closes a round section where the
/// airfoils' trailing edge is not sharp, radians: about 6 degrees of the
/// circle, on the trailing side.
const CLOSING: f64 = 0.05;

/// A circle or an ellipse: 1 wide, `thickness` high.
#[derive(Debug, Clone, Copy)]
pub(super) struct Round {
    thickness: f64,
    /// The angle from the leading edge where the two surfaces end.
    end: f64,
}

impl Round {
    pub(super) fn new(thickness: f64, sharp: bool) -> Self {
        Self {
            thickness,
            end: if sharp { PI } else { PI - CLOSING },
        }
    }

    /// The point at `angle` from the leading edge over the lower side, and
    /// its derivative.
    fn lower(&self, angle: f64) -> [P2; 2] {
        let (sin, cos) = angle.sin_cos();
        let half = 0.5 * self.thickness;
        [[0.5 * (1.0 - cos), -half * sin], [0.5 * sin, -half * cos]]
    }

    /// The arc from the lower surface's end to the upper one's, one cubic
    /// piece: within 1e-10 of the ellipse.
    fn closing(&self) -> Nurbs {
        let ([a, da], [b, db]) = (self.lower(self.end), self.lower(2.0 * PI - self.end));
        let handle = 4.0 / 3.0 * (0.5 * (PI - self.end)).tan();
        piece([
            a,
            [a[0] + handle * da[0], a[1] + handle * da[1]],
            [b[0] - handle * db[0], b[1] - handle * db[1]],
            b,
        ])
    }
}

impl Surfaces for Round {
    fn at(&self, side: Side, s: f64) -> SurfacePoint {
        let [at, along] = self.lower(self.end * s);
        let derivative = along.map(|d| d * self.end);
        match side {
            Side::Lower => SurfacePoint { at, derivative },
            Side::Upper => SurfacePoint {
                at: [at[0], -at[1]],
                derivative: [derivative[0], -derivative[1]],
            },
        }
    }
}

/// One cubic piece over 0 to 1.
fn piece(control: [P2; 4]) -> Nurbs {
    Nurbs {
        degree: 3,
        control: control.to_vec(),
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 0.0, 0.0, 1.0, 1.0, 1.0, 1.0],
    }
}

/// The names of an outline's curves, in the order they are kept in.
pub(super) static CURVES: [&str; 3] = ["lower", "upper", "trailing_edge"];

/// See the module.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Outline {
    /// The lower and the upper surface, and the closing curve from the
    /// lower one's end to the upper one's unless the trailing edge is sharp.
    pub(super) curves: Vec<Nurbs>,
}

impl Outline {
    /// Of a fitted section, moved so that `axis` of its chord is the
    /// origin; `round`: the ellipse it is, whose arc closes it.
    pub(super) fn new(section: &UnitSection, axis: f64, round: Option<Round>) -> Self {
        Self::of([section.upper.clone(), section.lower.clone()], axis, round)
    }

    /// [`Outline::new`] of a section's upper and lower curve.
    pub(super) fn of([upper, lower]: [Nurbs; 2], axis: f64, round: Option<Round>) -> Self {
        let end = |n: &Nurbs| n.control[n.control.len() - 1];
        let (a, b) = (end(&lower), end(&upper));
        let mut curves = vec![lower, upper];
        // Not sharp ([`UnitSection::is_sharp`]).
        if a != b {
            curves.push(match round {
                Some(round) => {
                    let mut arc = round.closing();
                    // The ends to the last bit those of the fitted curves.
                    arc.control[0] = a;
                    arc.control[3] = b;
                    arc
                }
                None => piece([0.0, 1.0, 2.0, 3.0].map(|k| {
                    let share = k / 3.0;
                    [a[0] + share * (b[0] - a[0]), a[1] + share * (b[1] - a[1])]
                })),
            });
        }
        for curve in &mut curves {
            for p in &mut curve.control {
                p[0] -= axis;
            }
        }
        Self { curves }
    }

    /// The outline `share` of the way from this one to `other`.
    pub(super) fn between(&self, other: &Self, share: f64) -> Self {
        let mut mixed = self.clone();
        for (a, b) in mixed.curves.iter_mut().zip(&other.curves) {
            for (p, q) in a.control.iter_mut().zip(&b.control) {
                for axis in 0..2 {
                    p[axis] += share * (q[axis] - p[axis]);
                }
            }
        }
        mixed
    }

    /// Every curve's control points, one curve after the other.
    pub(super) fn control(&self) -> Vec<P2> {
        self.curves
            .iter()
            .flat_map(|c| c.control.iter().copied())
            .collect()
    }

    /// Points round the outline, `pieces` to each span of its curves, from
    /// the lower surface's trailing edge round the leading edge back to it
    /// (that first point not again): on every outline of a blade the same
    /// places. And the leading edge's place among them.
    pub(super) fn round(&self, pieces: usize) -> (Vec<P2>, usize) {
        let along = |curve: &Nurbs| -> Vec<P2> {
            let (knots, _) = curve.distinct_knots();
            let mut points = vec![curve.control[0]];
            for w in knots.windows(2) {
                for i in 1..=pieces {
                    let part = i as f64 / pieces as f64;
                    points.push(curve.point(w[0] + (w[1] - w[0]) * part));
                }
            }
            points
        };
        let mut points = along(&self.curves[0]);
        points.reverse();
        let leading = points.len() - 1;
        points.extend_from_slice(&along(&self.curves[1])[1..]);
        if let Some(closing) = self.curves.get(2) {
            let mut back = along(closing);
            back.reverse();
            points.extend_from_slice(&back[1..]);
        }
        points.pop();
        (points, leading)
    }

    /// The area inside: half the integral of `x dy - y dx` round it, which
    /// three Gauss points a span give exactly for cubic curves.
    pub(super) fn area(&self) -> f64 {
        let outer = 0.6f64.sqrt();
        let gauss = [(-outer, 5.0 / 9.0), (0.0, 8.0 / 9.0), (outer, 5.0 / 9.0)];
        let swept = |curve: &Nurbs| -> f64 {
            let (knots, _) = curve.distinct_knots();
            knots
                .windows(2)
                .map(|w| {
                    let (middle, half) = (0.5 * (w[0] + w[1]), 0.5 * (w[1] - w[0]));
                    gauss
                        .iter()
                        .map(|(x, weight)| {
                            let [p, d, _] = curve.eval(middle + half * x);
                            weight * half * (p[0] * d[1] - p[1] * d[0])
                        })
                        .sum::<f64>()
                })
                .sum()
        };
        // Along the lower surface, up the trailing edge, back the upper one.
        let closing = self.curves.get(2).map_or(0.0, swept);
        0.5 * (swept(&self.curves[0]) + closing - swept(&self.curves[1]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sketch::airfoil::{AirfoilProfile, FIT_TOLERANCE, UnitTrailingEdge};

    fn outlines(sharp: bool) -> Vec<Outline> {
        let edge = if sharp {
            UnitTrailingEdge::Thick(0.0)
        } else {
            UnitTrailingEdge::AsDefined
        };
        let naca = AirfoilProfile::from_designation("4412").unwrap();
        let airfoil = naca.surfaces(edge).unwrap();
        let (circle, ellipse) = (Round::new(1.0, sharp), Round::new(0.4, sharp));
        let sections = UnitSection::fit(&[&circle, &ellipse, &*airfoil]).unwrap();
        vec![
            Outline::new(&sections[0], 0.5, Some(circle)),
            Outline::new(&sections[1], 0.5, Some(ellipse)),
            Outline::new(&sections[2], 0.25, None),
        ]
    }

    #[test]
    fn a_circle_is_round_all_the_way() {
        for sharp in [false, true] {
            let all = outlines(sharp);
            assert_eq!(all[0].curves.len(), if sharp { 2 } else { 3 });
            for (outline, thickness) in [(&all[0], 1.0), (&all[1], 0.4)] {
                let (points, leading) = outline.round(6);
                for p in &points {
                    let off = (p[0] / 0.5).hypot(p[1] / (0.5 * thickness)) - 1.0;
                    assert!(off.abs() < 4.0 * FIT_TOLERANCE / thickness, "{sharp} {p:?}");
                }
                assert!((points[leading][0] + 0.5).abs() < 1e-12);
                let area = 0.25 * PI * thickness;
                assert!((outline.area() / area - 1.0).abs() < 1e-4);
            }
        }
    }

    #[test]
    fn the_curves_join_and_blend_on_the_same_knots() {
        for sharp in [false, true] {
            let all = outlines(sharp);
            for outline in &all {
                let end = |i: usize| *outline.curves[i].control.last().unwrap();
                assert_eq!(outline.curves[0].control[0], outline.curves[1].control[0]);
                if sharp {
                    assert_eq!(end(0), end(1));
                } else {
                    assert_eq!(outline.curves[2].control[0], end(0));
                    assert_eq!(end(2), end(1));
                }
                for (a, b) in outline.curves.iter().zip(&all[0].curves) {
                    assert_eq!(a.knots, b.knots);
                }
            }
            assert_eq!(all[0].between(&all[2], 0.0), all[0]);
            // An airfoil's twist axis is at the origin: its leading edge a
            // quarter of the chord before it.
            assert!((all[2].curves[0].control[0][0] + 0.25).abs() < 1e-12);
        }
    }
}
