// SPDX-License-Identifier: MIT
//! The section's curves (mitcad#6183): a profile's exact surfaces as two
//! cubic splines on one knot vector ([`UnitSection`], on a chord of length
//! 1), and those placed in a plane ([`AirfoilSection`], millimetres).
//!
//! - **Tolerance.** Every point of the exact surfaces lies within
//!   [`FIT_TOLERANCE`] of the chord from its curve (0.0006 mm on a 300 mm
//!   chord). It is a share of the chord, so that a changed chord, incidence
//!   or place gives the same knots and as many control points.
//! - **Matching.** The upper and the lower curve run from the leading edge
//!   to the trailing edge on the same knots, and so do those of all
//!   sections fitted together ([`UnitSection::matched`]): the same parameter
//!   is the same station `√x`, and a loft needs no other matching.
//! - **Nose.** The two curves start at one point with opposite derivatives,
//!   the exact ones: they meet there with a common tangent.
//! - **Knots.** [`BASE_SPANS`] equal spans of the station and one knot at
//!   each break of the profile; a span the curve is too far from is halved
//!   until every one is within the tolerance. A profile that takes more than
//!   [`MAX_CONTROL`] control points is refused.

use mitcad_model_base::segments::NamedSegment;

use super::definition::{AirfoilDef, AirfoilProfile, Placement};
use super::spline::{clamped_knots, curve, distance_near, interpolate, reversed};
use super::surfaces::{CROSSES_ITSELF, Side, Surfaces, UnitTrailingEdge};
use crate::geometry::{Curve2, Nurbs, P2, dist};
use crate::profile::SegmentGeometry;

/// How far the exact surfaces may be from their curves, as a share of the
/// chord.
pub const FIT_TOLERANCE: f64 = 2e-6;

/// The spans a curve starts with.
pub const BASE_SPANS: usize = 16;

/// The most control points of one curve.
pub const MAX_CONTROL: usize = 120;

/// Where a span is compared with the surface, as shares of the span.
const SAMPLES: [f64; 5] = [0.1, 0.3, 0.5, 0.7, 0.9];

/// Ends of the two surfaces closer than this (of a chord of 1) are one
/// point: a sharp trailing edge.
const ONE_POINT: f64 = 1e-9;

/// The shortest trailing edge a section has, mm: a shorter one is no edge a
/// solid can have.
pub const MIN_TRAILING_EDGE: f64 = 1e-4;

/// A section's edges, by the name each keeps whatever the values are: what
/// a sketch and a solid name its geometry from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum AirfoilEdge {
    Upper,
    Lower,
    /// The closing segment of a trailing edge that is not sharp.
    TrailingEdge,
}

impl AirfoilEdge {
    pub fn name(self) -> &'static str {
        match self {
            Self::Upper => "upper",
            Self::Lower => "lower",
            Self::TrailingEdge => "trailing_edge",
        }
    }
}

/// A profile's two curves on a chord from the origin to (1, 0), from the
/// leading edge to the trailing edge, on the same knots.
#[derive(Debug, Clone, PartialEq)]
pub struct UnitSection {
    pub upper: Nurbs,
    pub lower: Nurbs,
    /// The largest distance found of the exact surfaces from the curves, as
    /// a share of the chord.
    pub deviation: f64,
}

impl UnitSection {
    /// The section of one profile.
    pub fn new(profile: &AirfoilProfile<f64>, edge: UnitTrailingEdge) -> Result<Self, String> {
        let mut sections = Self::matched(&[(profile, edge)])?;
        Ok(sections.remove(0))
    }

    /// The sections of several profiles, such as a wing's root and tip, all
    /// on the same knots.
    pub fn matched(
        profiles: &[(&AirfoilProfile<f64>, UnitTrailingEdge)],
    ) -> Result<Vec<Self>, String> {
        let mut surfaces = Vec::with_capacity(profiles.len());
        for (profile, edge) in profiles {
            surfaces.push(profile.surfaces(*edge)?);
        }
        let surfaces: Vec<&dyn Surfaces> = surfaces.iter().map(|s| &**s).collect();
        Self::fit(&surfaces)
    }

    /// [`UnitSection::matched`] of surfaces as they are.
    pub fn fit(surfaces: &[&dyn Surfaces]) -> Result<Vec<Self>, String> {
        for s in surfaces {
            s.check()?;
        }
        let mut stations = first_stations(surfaces);
        loop {
            let mut wide: Vec<usize> = Vec::new();
            let mut sections = Vec::with_capacity(surfaces.len());
            for &s in surfaces {
                let (section, far) = through(s, &stations);
                wide.extend(far);
                sections.push(section);
            }
            if wide.is_empty() {
                for section in &sections {
                    section.check_crossing()?;
                }
                return Ok(sections);
            }
            wide.sort_unstable();
            wide.dedup();
            if stations.len() + wide.len() + 2 > MAX_CONTROL {
                return Err(
                    "the airfoil section bends too sharply to be drawn within its tolerance: \
                     use less camber or thickness, or move the greatest camber away from the \
                     edges"
                        .to_owned(),
                );
            }
            let middles: Vec<f64> = wide
                .iter()
                .map(|i| 0.5 * (stations[*i] + stations[i + 1]))
                .collect();
            stations.extend(middles);
            stations.sort_by(f64::total_cmp);
        }
    }

    /// The section of surfaces on given `stations`, 0 and 1 the first and the
    /// last: on the knots of sections fitted before, for one of a family that
    /// was fitted with others of it.
    pub fn on_stations(surfaces: &dyn Surfaces, stations: &[f64]) -> Self {
        through(surfaces, stations).0
    }

    /// The upper and the lower curve of [`UnitSection::on_stations`] alone,
    /// without how far they are from the surfaces: measuring that takes many
    /// times as long as the curves, and a blade asks for hundreds of them
    /// (W-269).
    pub fn curves_on_stations(surfaces: &dyn Surfaces, stations: &[f64]) -> [Nurbs; 2] {
        splines(surfaces, stations)
    }

    /// The section `share` of the way from this one to `other`, on the same
    /// knots ([`UnitSection::matched`]): the one a ruled surface between
    /// their curves has there.
    pub fn between(&self, other: &Self, share: f64) -> Result<Self, String> {
        let mix = |a: &Nurbs, b: &Nurbs| {
            if a.knots != b.knots {
                return Err("the two airfoil sections are not matched".to_owned());
            }
            let mut mixed = a.clone();
            for (p, q) in mixed.control.iter_mut().zip(&b.control) {
                for axis in 0..2 {
                    p[axis] += share * (q[axis] - p[axis]);
                }
            }
            Ok(mixed)
        };
        Ok(Self {
            upper: mix(&self.upper, &other.upper)?,
            lower: mix(&self.lower, &other.lower)?,
            deviation: self.deviation.max(other.deviation),
        })
    }

    /// The upper curve's and the lower curve's end at the trailing edge:
    /// the same point when it is sharp.
    fn trailing_ends(&self) -> (P2, P2) {
        let last = |n: &Nurbs| n.control[n.control.len() - 1];
        (last(&self.upper), last(&self.lower))
    }

    /// Whether the trailing edge is sharp: one point, no closing segment.
    pub fn is_sharp(&self) -> bool {
        let (upper, lower) = self.trailing_ends();
        upper == lower
    }

    /// The section placed in its plane.
    pub fn placed(&self, placement: &Placement<f64>) -> Result<AirfoilSection, String> {
        placement.check()?;
        let map = |spline: &Nurbs| {
            let mut placed = spline.clone();
            for p in &mut placed.control {
                *p = placement.point(*p);
            }
            placed
        };
        let (upper, lower) = (map(&self.upper), map(&self.lower));
        let trailing_edge = if self.is_sharp() {
            None
        } else {
            let ends = [
                lower.control[lower.control.len() - 1],
                upper.control[upper.control.len() - 1],
            ];
            if dist(ends[0], ends[1]) < MIN_TRAILING_EDGE {
                return Err(
                    "the trailing edge is too thin to model: use a longer chord or a sharp \
                     trailing edge"
                        .to_owned(),
                );
            }
            Some(ends)
        };
        Ok(AirfoilSection {
            upper,
            lower,
            trailing_edge,
            leading_edge: placement.point([0.0, 0.0]),
            chord_end: placement.point([1.0, 0.0]),
            pivot: [placement.x, placement.y],
            quarter_chord: placement.point([0.25, 0.0]),
            deviation: self.deviation * placement.chord,
        })
    }

    /// The outline does not cross itself, by its polyline with four pieces
    /// a span: for a blend of two profiles ([`UnitSection::between`]), which
    /// is a section of its own.
    pub fn check_crossing(&self) -> Result<(), String> {
        const PIECES: usize = 4;
        let (stations, _) = self.upper.distinct_knots();
        let side = |spline: &Nurbs| {
            let mut points = vec![spline.control[0]];
            for w in stations.windows(2) {
                for i in 1..=PIECES {
                    let share = i as f64 / PIECES as f64;
                    points.push(spline.point(w[0] + (w[1] - w[0]) * share));
                }
            }
            // The end to the last bit, where pieces that meet do not cross.
            points.pop();
            points.push(spline.control[spline.control.len() - 1]);
            points
        };
        // Lower trailing edge, nose, upper trailing edge, and back.
        let mut outline = side(&self.lower);
        outline.reverse();
        outline.extend_from_slice(&side(&self.upper)[1..]);
        if !self.is_sharp() {
            outline.push(outline[0]);
        }
        let pieces: Vec<[P2; 2]> = outline.windows(2).map(|w| [w[0], w[1]]).collect();
        // Pieces next to each other, the last and the first too, share a point.
        let last = pieces.len() - 1;
        for (i, a) in pieces.iter().enumerate() {
            let apart = if i == 0 { last } else { last + 1 };
            if (i + 2..apart).any(|j| meet(*a, pieces[j])) {
                return Err(CROSSES_ITSELF.to_owned());
            }
        }
        Ok(())
    }
}

/// The first stations: equal spans, and each break in place of the station
/// nearest it.
fn first_stations(surfaces: &[&dyn Surfaces]) -> Vec<f64> {
    let span = 1.0 / BASE_SPANS as f64;
    let mut breaks: Vec<f64> = surfaces
        .iter()
        .flat_map(|s| s.breaks())
        .filter(|b| *b > 0.0 && *b < 1.0)
        .collect();
    breaks.sort_by(f64::total_cmp);
    // Breaks of two profiles closer than this share a station: the shorter
    // span would be of no use, and the distance is measured anyway.
    breaks.dedup_by(|b, a| *b - *a < 0.01 * span);
    let mut stations: Vec<f64> = (0..=BASE_SPANS)
        .map(|i| i as f64 / BASE_SPANS as f64)
        .filter(|s| *s == 0.0 || *s == 1.0 || breaks.iter().all(|b| (s - b).abs() >= 0.5 * span))
        .collect();
    stations.extend(breaks);
    stations.sort_by(f64::total_cmp);
    stations
}

/// The upper and the lower curve through the surfaces' points at `stations`.
fn splines(surfaces: &dyn Surfaces, stations: &[f64]) -> [Nurbs; 2] {
    let knots = clamped_knots(stations);
    let side = |side: Side| {
        let points: Vec<P2> = stations.iter().map(|s| surfaces.at(side, *s).at).collect();
        let start = surfaces.at(side, 0.0).derivative;
        let end = surfaces.at(side, 1.0).derivative;
        curve(interpolate(stations, &points, start, end), knots.clone())
    };
    let (upper, mut lower) = (side(Side::Upper), side(Side::Lower));
    // One point at the nose, and at a sharp trailing edge, to the last bit.
    lower.control[0] = upper.control[0];
    let last = upper.control.len() - 1;
    if dist(lower.control[last], upper.control[last]) <= ONE_POINT {
        lower.control[last] = upper.control[last];
    }
    [upper, lower]
}

/// The curves through the surfaces' points at `stations`, and the spans
/// where one is farther than the tolerance from its surface.
fn through(surfaces: &dyn Surfaces, stations: &[f64]) -> (UnitSection, Vec<usize>) {
    let [upper, lower] = splines(surfaces, stations);
    let mut wide = Vec::new();
    let mut deviation = 0.0f64;
    for (i, w) in stations.windows(2).enumerate() {
        let mut far = 0.0f64;
        for share in SAMPLES {
            let s = w[0] + (w[1] - w[0]) * share;
            for (spline, side) in [(&upper, Side::Upper), (&lower, Side::Lower)] {
                let away = distance_near(spline, surfaces.at(side, s).at, s);
                // Not a number is never within the tolerance.
                far = if away.is_finite() {
                    far.max(away)
                } else {
                    f64::INFINITY
                };
            }
        }
        if far > FIT_TOLERANCE {
            wide.push(i);
        }
        deviation = deviation.max(far);
    }
    let section = UnitSection {
        upper,
        lower,
        deviation,
    };
    (section, wide)
}

/// Whether two pieces cross or touch.
pub(super) fn meet(a: [P2; 2], b: [P2; 2]) -> bool {
    let overlap = (0..2).all(|k| {
        a[0][k].min(a[1][k]) <= b[0][k].max(b[1][k]) && b[0][k].min(b[1][k]) <= a[0][k].max(a[1][k])
    });
    let side =
        |[p, q]: [P2; 2], r: P2| (q[0] - p[0]) * (r[1] - p[1]) - (q[1] - p[1]) * (r[0] - p[0]);
    overlap && side(a, b[0]) * side(a, b[1]) <= 0.0 && side(b, a[0]) * side(b, a[1]) <= 0.0
}

/// An airfoil section in its plane, millimetres: with the chord along +X
/// the upper surface is on the +Y side.
#[derive(Debug, Clone, PartialEq)]
pub struct AirfoilSection {
    /// From the leading edge to the trailing edge.
    pub upper: Nurbs,
    /// From the leading edge to the trailing edge, on the upper curve's
    /// knots.
    pub lower: Nurbs,
    /// The closing segment, from the lower curve's end to the upper one's;
    /// None for a sharp trailing edge, where the curves meet.
    pub trailing_edge: Option<[P2; 2]>,
    /// Where the chord starts and the two curves meet.
    pub leading_edge: P2,
    /// Where the chord ends, midway across the trailing edge.
    pub chord_end: P2,
    /// The point of the chord the incidence turns about.
    pub pivot: P2,
    /// The chord's quarter point.
    pub quarter_chord: P2,
    /// The largest distance found of the exact surfaces from the curves.
    pub deviation: f64,
}

impl AirfoilSection {
    /// The section of a definition with its values.
    pub fn new(def: &AirfoilDef<f64>) -> Result<Self, String> {
        def.placement.check()?;
        let edge = def.trailing_edge.on_unit_chord(def.placement.chord)?;
        UnitSection::new(&def.profile, edge)?.placed(&def.placement)
    }

    /// The closed outline, counter-clockwise from the leading edge: the
    /// lower curve, the closing segment (not of a sharp trailing edge) and
    /// the upper curve back.
    pub fn outline(&self) -> Vec<(AirfoilEdge, Curve2)> {
        let mut outline = vec![(AirfoilEdge::Lower, Curve2::Nurbs(self.lower.clone()))];
        if let Some([a, b]) = self.trailing_edge {
            outline.push((AirfoilEdge::TrailingEdge, Curve2::Line { a, b }));
        }
        outline.push((AirfoilEdge::Upper, Curve2::Nurbs(reversed(&self.upper))));
        outline
    }

    /// The outline as named profile segments, for the kernel.
    pub fn segments(&self) -> Vec<NamedSegment> {
        self.outline()
            .into_iter()
            .map(|(edge, curve)| NamedSegment {
                name: edge.name().to_owned(),
                geometry: match curve {
                    Curve2::Nurbs(spline) => {
                        let (knots, multiplicities) = spline.distinct_knots();
                        SegmentGeometry::BSpline {
                            degree: spline.degree as u32,
                            poles: spline.control,
                            weights: spline.weights,
                            knots,
                            multiplicities,
                            periodic: false,
                        }
                    }
                    other => other.whole(),
                },
            })
            .collect()
    }
}
