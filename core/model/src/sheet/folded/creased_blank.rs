// SPDX-License-Identifier: MIT
//! The drawn blank of a sheet folded along a curved line (mitcad#6787) by
//! the rulings of its crease: where its outline and holes cross the line,
//! and whether the fold can be made at all.
//!
//! Every point of the blank belongs to the ruling nearest to it, square to
//! the crease ([`CreasedEmbedding::foot`]). That is one fold only while the
//! rulings do not meet inside the sheet: walked along the outline, the
//! ruling then never jumps. A jump, or a point past the centre of an arc, is
//! a sheet too wide for the line's curve.
//!
//! The two sides meet, on the sheet's surfaces, [`FoldedCrease::joint`] from
//! the crease. An edge of the sheet comes that near the line only where it
//! crosses it, straight through from one side to the other ([`Crossing`]).

use super::creased::Refusal;
use super::*;
use crate::notice::NoticePlace;
use crate::sketch::geometry::{Curve2, polygon_area, polygon_contains};
use mitcad_vec3::vec2;
use std::f64::consts::{PI, TAU};

type P2 = [f64; 2];

/// Values of `s` and `d` this near are one place (mm).
pub(super) const SAME: f64 = 3e-7;
/// How far beside a line its material is looked for (mm).
const BESIDE: f64 = 1e-5;
/// How far an end of the drawn line may lie inside the sheet's edge and
/// still be on it (mm): a drawing's precision. The sheet goes on past the
/// end as the line's end piece does, so nothing moves.
const ON_EDGE: f64 = 1e-3;
/// An edge crosses the line at more than this slope (its way across the
/// line to its way along it).
const LEAST_SLOPE: f64 = 0.05;

/// What a boundary piece of the blank is in its chart.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum RimKind {
    Line,
    Circle { centre: P2 },
    Other,
}

/// A place along a boundary piece, with its ruling.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Station {
    pub tau: f64,
    pub at: P2,
    pub foot: CreaseFoot,
}

/// A piece of the blank's boundary, run with the material on its left as
/// `tau` goes from 0 to 1.
pub(super) struct Rim {
    support: Curve2,
    t0: f64,
    t1: f64,
    pub kind: RimKind,
    pub piece: CurvePieceRef,
    /// It closes on itself (a round hole): `tau` goes on past 1.
    pub closed: bool,
    /// Where between 0 and 1 its curve is less smooth.
    pub knots: Vec<f64>,
    pub trace: Vec<Station>,
}

impl Rim {
    pub fn point(&self, tau: f64) -> P2 {
        self.support.point(self.t0 + (self.t1 - self.t0) * tau)
    }

    /// How the point moves with `tau`.
    pub fn slope(&self, tau: f64) -> P2 {
        let range = self.t1 - self.t0;
        vec2::scale(self.support.eval(self.t0 + range * tau)[1], range)
    }

    /// How far a circle turns as `tau` goes from 0 to 1.
    pub fn turn(&self) -> f64 {
        self.t1 - self.t0
    }
}

/// A stretch of an edge across the crease from one side's joint to the
/// other's.
pub(super) struct Crossing {
    /// The crease's piece it lies over.
    pub cell: usize,
    /// Whether it runs from the right to the left of the crease.
    pub rising: bool,
    /// Its pieces in the order it runs: the rim and its `tau`, and `d` at
    /// both ends.
    pub parts: Vec<CrossingPart>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct CrossingPart {
    pub rim: usize,
    pub tau: [f64; 2],
    pub d: [f64; 2],
}

/// The blank of a curved fold.
pub(super) struct Blank<'a> {
    pub e: &'a CreasedEmbedding,
    pub folded: FoldedCrease,
    pub rims: Vec<Rim>,
    /// The rims of each loop in order, the outline first.
    pub loops: Vec<Vec<usize>>,
    pub crossings: Vec<Crossing>,
    /// Where the outline crosses the line: along the crease.
    pub reach: [f64; 2],
}

/// The points of one refusal in the flat sheet, as a box.
fn around(e: &CreasedEmbedding, points: &[P2]) -> Vec<NoticePlace> {
    let mut min = [f64::INFINITY; 3];
    let mut max = [f64::NEG_INFINITY; 3];
    for p in points {
        for (i, v) in e.front_frame.point(*p).iter().enumerate() {
            min[i] = min[i].min(*v);
            max[i] = max[i].max(*v);
        }
    }
    if points.is_empty() {
        return Vec::new();
    }
    vec![NoticePlace::Box { min, max }]
}

/// Lengths in messages: two decimals, no more than needed.
fn mm(value: f64) -> String {
    let text = format!("{value:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    format!("{text} mm")
}

impl<'a> Blank<'a> {
    /// The blank `region` (its chart coordinates) folded as `e` says, or why
    /// it cannot be.
    pub fn new(e: &'a CreasedEmbedding, region: &MaterialRegion) -> Result<Self, Refusal> {
        let mut blank = Self::traced(e, region)?;
        blank.check_width()?;
        blank.find_crossings()?;
        blank.check_line()?;
        blank.check_turn()?;
        blank.check_apart()?;
        Ok(blank)
    }

    /// The blank with its edges on the crease's rulings, nothing checked:
    /// for its crease alone ([`Blank::crease_lines`]).
    pub fn traced(e: &'a CreasedEmbedding, region: &MaterialRegion) -> Result<Self, Refusal> {
        let mut region = region.clone();
        super::develop::orient(&mut region).map_err(Refusal::plain)?;
        let folded = e.folded();
        let mut blank = Blank {
            e,
            folded,
            rims: Vec::new(),
            loops: Vec::new(),
            crossings: Vec::new(),
            reach: [0.0; 2],
        };
        for l in &region.loops {
            let mut rims = Vec::new();
            for edge in &l.edges {
                blank.add_rims(edge, l.edges.len() == 1, &mut rims)?;
            }
            blank.loops.push(rims);
        }
        Ok(blank)
    }

    /// The rims of a boundary piece: one, or one from each corner of a
    /// spline to the next.
    fn add_rims(
        &mut self,
        edge: &MaterialEdge,
        alone: bool,
        rims: &mut Vec<usize>,
    ) -> Result<(), Refusal> {
        let support = edge.curve.support().map_err(|_| {
            Refusal::plain(
                "The sheet has an edge drawn as one closed spline, which a curved fold does not \
                 take: draw it as two or more pieces.",
            )
        })?;
        let (from, to) = (edge.curve.range.first, edge.curve.range.last);
        let kind = match &support {
            Curve2::Line { .. } => RimKind::Line,
            Curve2::Circle { center, .. } | Curve2::Arc { center, .. } => {
                RimKind::Circle { centre: *center }
            }
            _ => RimKind::Other,
        };
        let closed = alone && support.is_periodic() && ((to - from).abs() - TAU).abs() < 1e-9;
        // Knots inside the piece, those where it may turn a corner apart.
        let (mut smooth, mut corners) = (Vec::new(), Vec::new());
        if let Curve2::Nurbs(n) = &support {
            let (knots, multiplicities) = n.distinct_knots();
            let (lo, hi) = (from.min(to), from.max(to));
            let margin = 1e-9 * (hi - lo);
            for (k, m) in knots.iter().zip(multiplicities) {
                if *k > lo + margin && *k < hi - margin {
                    if m as usize >= n.degree {
                        corners.push(*k);
                    } else {
                        smooth.push(*k);
                    }
                }
            }
        }
        if to < from {
            corners.reverse();
        }
        corners.insert(0, from);
        corners.push(to);
        for ends in corners.windows(2) {
            let (t0, t1) = (ends[0], ends[1]);
            let mut knots: Vec<f64> = smooth
                .iter()
                .map(|k| (k - t0) / (t1 - t0))
                .filter(|k| *k > 1e-9 && *k < 1.0 - 1e-9)
                .collect();
            knots.sort_by(f64::total_cmp);
            let mut rim = Rim {
                support: support.clone(),
                t0,
                t1,
                kind,
                piece: edge.piece.clone(),
                closed,
                knots,
                trace: Vec::new(),
            };
            self.trace(&mut rim)?;
            rims.push(self.rims.len());
            self.rims.push(rim);
        }
        Ok(())
    }

    /// The rulings along a rim, at steps of half the thickness.
    fn trace(&self, rim: &mut Rim) -> Result<(), Refusal> {
        const ROUGH: u32 = 64;
        let rough: Vec<P2> = (0..=ROUGH)
            .map(|i| rim.point(f64::from(i) / f64::from(ROUGH)))
            .collect();
        let length: f64 = rough.windows(2).map(|w| vec2::distance(w[0], w[1])).sum();
        #[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
        let steps = (length / (self.e.thickness / 2.0))
            .ceil()
            .clamp(64.0, 20_000.0) as u32;
        for i in 0..=steps {
            let tau = f64::from(i) / f64::from(steps);
            let at = rim.point(tau);
            let Some(foot) = self.e.foot(at) else {
                return Err(self.too_wide(&[at]));
            };
            rim.trace.push(Station { tau, at, foot });
        }
        Ok(())
    }

    fn too_wide(&self, points: &[P2]) -> Refusal {
        let joint = self.folded.joint();
        // The widest a hollow side may be at the line's tightest arc.
        let widest = self
            .e
            .pieces
            .iter()
            .filter(|p| p.curvature != 0.0)
            .map(|p| 1.0 / p.curvature.abs() - joint)
            .fold(f64::INFINITY, f64::min);
        let said = if widest.is_finite() && widest > 0.0 {
            format!(
                "The sheet is too wide for the bend line's curve: on its hollow side the sheet \
                 would have to pass through itself. At the line's tightest arc that side can be \
                 up to {} wide: make it narrower, or the arc larger.",
                mm(widest)
            )
        } else {
            "The bend line's curve is too tight for the sheet's thickness at this angle: make the \
             arc larger or the angle smaller."
                .to_owned()
        };
        Refusal::new(said, around(self.e, points))
    }

    /// Every ruling reaches its points without meeting another.
    fn check_width(&self) -> Result<(), Refusal> {
        let joint = self.folded.joint();
        let room = |foot: &CreaseFoot| 1.0 - self.e.pieces[foot.piece].curvature * foot.d;
        let mut wrong = Vec::new();
        for rim in &self.rims {
            for s in &rim.trace {
                let curvature = self.e.pieces[s.foot.piece].curvature;
                if curvature * s.foot.d > 0.0
                    && s.foot.d.abs() > 1.0 / curvature.abs() - joint - 1e-3
                {
                    wrong.push(s.at);
                }
            }
            for w in rim.trace.windows(2) {
                let step = vec2::distance(w[0].at, w[1].at);
                let least = room(&w[0].foot).min(room(&w[1].foot)).max(0.0);
                if (w[1].foot.d - w[0].foot.d).abs() > 2.0 * step + 1e-6
                    || (w[1].foot.s - w[0].foot.s).abs() * least > 3.0 * step + 1e-6
                {
                    wrong.extend([w[0].at, w[1].at]);
                }
            }
        }
        if wrong.is_empty() {
            Ok(())
        } else {
            Err(self.too_wide(&wrong))
        }
    }

    /// The sorted `tau` in (0, 1) where `level` of a rim's ruling passes
    /// through zero. A rim along the level, and one that only touches it,
    /// pass nowhere; an end on the level is no place inside.
    pub fn roots(&self, rim: usize, level: &dyn Fn(CreaseFoot) -> f64) -> Vec<f64> {
        const ZERO: f64 = 1e-10;
        let rim = &self.rims[rim];
        let at = |tau: f64| self.e.foot(rim.point(tau)).map_or(f64::NAN, level);
        let bisect = |mut a: f64, mut b: f64| {
            let low = at(a);
            for _ in 0..80 {
                let m = (a + b) / 2.0;
                if m <= a || m >= b {
                    break;
                }
                if (at(m) > 0.0) == (low > 0.0) {
                    a = m;
                } else {
                    b = m;
                }
            }
            (a + b) / 2.0
        };
        let values: Vec<(f64, f64)> = rim.trace.iter().map(|s| (s.tau, level(s.foot))).collect();
        let mut out = Vec::new();
        for (i, w) in values.windows(2).enumerate() {
            let ((a, fa), (b, fb)) = (w[0], w[1]);
            match (fa.abs() <= ZERO, fb.abs() <= ZERO) {
                (true, true) => {}
                (true, false) => out.push(a),
                (false, true) => out.push(b),
                (false, false) if (fa > 0.0) != (fb > 0.0) => out.push(bisect(a, b)),
                // A dip through the level between two samples.
                (false, false) => {
                    let before = i.checked_sub(1).map(|k| values[k]);
                    let Some((p, fp)) = before else { continue };
                    if (fp > 0.0) != (fa > 0.0) || fa.abs() > fp.abs() || fa.abs() > fb.abs() {
                        continue;
                    }
                    let (mut lo, mut hi) = (p, b);
                    let sign = fa.signum();
                    for _ in 0..100 {
                        let (m, n) = (lo + (hi - lo) / 3.0, hi - (hi - lo) / 3.0);
                        if sign * at(m) < sign * at(n) {
                            hi = n;
                        } else {
                            lo = m;
                        }
                    }
                    let lowest = (lo + hi) / 2.0;
                    if sign * at(lowest) < -SAME {
                        out.push(bisect(p, lowest));
                        out.push(bisect(lowest, b));
                    }
                }
            }
        }
        // An end on the level is a corner already.
        let ends = [rim.point(0.0), rim.point(1.0)];
        out.sort_by(f64::total_cmp);
        out.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        out.retain(|t| {
            let p = rim.point(*t);
            rim.closed || ends.iter().all(|e| vec2::distance(*e, p) > SAME)
        });
        out
    }

    /// A rim cut at `cuts`: the `tau` its stretches run between. A closed
    /// one that is cut runs from cut to cut, past its own end.
    pub fn stretches(&self, rim: usize, mut cuts: Vec<f64>) -> Vec<[f64; 2]> {
        if self.rims[rim].closed {
            // Its end is its start.
            for cut in &mut cuts {
                if *cut > 1.0 - 1e-12 {
                    *cut = 0.0;
                }
            }
        }
        cuts.sort_by(f64::total_cmp);
        cuts.dedup_by(|a, b| (*a - *b).abs() < 1e-12);
        if cuts.is_empty() {
            return vec![[0.0, 1.0]];
        }
        if self.rims[rim].closed {
            let first = cuts[0] + 1.0;
            cuts.push(first);
        } else {
            cuts.insert(0, 0.0);
            cuts.push(1.0);
        }
        cuts.windows(2).map(|w| [w[0], w[1]]).collect()
    }

    /// The ruling of a rim's point.
    pub fn foot(&self, rim: usize, tau: f64) -> CreaseFoot {
        self.e
            .foot(self.rims[rim].point(tau))
            .unwrap_or(CreaseFoot {
                piece: 0,
                s: f64::NAN,
                d: f64::NAN,
            })
    }

    /// The stretches of the edges nearer the line than the joint, each
    /// across it.
    fn find_crossings(&mut self) -> Result<(), Refusal> {
        let joint = self.folded.joint();
        let outline_sides = |side: f64| {
            self.loops[0]
                .iter()
                .flat_map(|r| &self.rims[*r].trace)
                .map(|s| side * s.foot.d)
                .fold(f64::NEG_INFINITY, f64::max)
        };
        let widths = [outline_sides(1.0), outline_sides(-1.0)];
        if widths.iter().any(|w| *w <= 0.0) {
            return Err(Refusal::new(
                "The bend line does not cross the face: draw it from edge to edge of the sheet.",
                self.line_places(),
            ));
        }
        if widths.iter().any(|w| *w <= joint + SAME) {
            return Err(Refusal::new(
                format!(
                    "One side of the bend line is narrower than the fold's joint, which reaches \
                     {} from the line at this thickness and angle: make that side wider or the \
                     angle smaller.",
                    mm(joint)
                ),
                self.line_places(),
            ));
        }
        let mut crossings = Vec::new();
        for l in &self.loops {
            let mut stretches: Vec<(CrossingPart, bool)> = Vec::new();
            for rim in l {
                let mut cuts = self.roots(*rim, &|f| f.d - joint);
                cuts.extend(self.roots(*rim, &|f| f.d + joint));
                for tau in self.stretches(*rim, cuts) {
                    let middle = self.foot(*rim, (tau[0] + tau[1]) / 2.0);
                    stretches.push((
                        CrossingPart {
                            rim: *rim,
                            tau,
                            d: [self.foot(*rim, tau[0]).d, self.foot(*rim, tau[1]).d],
                        },
                        middle.d.abs() < joint,
                    ));
                }
            }
            let Some(outside) = stretches.iter().position(|s| !s.1) else {
                let points: Vec<P2> = l
                    .iter()
                    .flat_map(|r| &self.rims[*r].trace)
                    .map(|s| s.at)
                    .collect();
                return Err(self.too_near(&points));
            };
            stretches.rotate_left(outside);
            let mut near: Vec<CrossingPart> = Vec::new();
            for (part, inside) in stretches.into_iter().chain([(
                CrossingPart {
                    rim: 0,
                    tau: [0.0; 2],
                    d: [0.0; 2],
                },
                false,
            )]) {
                if inside {
                    near.push(part);
                } else if !near.is_empty() {
                    crossings.push(self.crossing(std::mem::take(&mut near))?);
                }
            }
        }
        self.crossings = crossings;
        Ok(())
    }

    fn too_near(&self, points: &[P2]) -> Refusal {
        Refusal::new(
            format!(
                "An edge of the sheet or of a hole runs along the bend line within the fold's \
                 joint, which reaches {} from the line at this thickness and angle: move the \
                 edge away from the line, or let it cross the line at a steeper angle.",
                mm(self.folded.joint())
            ),
            around(self.e, points),
        )
    }

    /// The stretch `parts` across the line.
    fn crossing(&self, parts: Vec<CrossingPart>) -> Result<Crossing, Refusal> {
        const STEPS: u32 = 32;
        let joint = self.folded.joint();
        let mut points = Vec::new();
        for part in &parts {
            for i in 0..=STEPS {
                let tau =
                    part.tau[0] + (part.tau[1] - part.tau[0]) * f64::from(i) / f64::from(STEPS);
                points.push((self.rims[part.rim].point(tau), self.foot(part.rim, tau)));
            }
        }
        let places: Vec<P2> = points.iter().map(|p| p.0).collect();
        let (from, to) = (points[0].1.d, points[points.len() - 1].1.d);
        let rising = to > from;
        let sign = if rising { 1.0 } else { -1.0 };
        let through = (sign * from + joint).abs() < 1e-6 && (sign * to - joint).abs() < 1e-6;
        let steep = points.windows(2).all(|w| {
            let (dd, ds) = (sign * (w[1].1.d - w[0].1.d), w[1].1.s - w[0].1.s);
            let step = vec2::distance(w[0].0, w[1].0);
            step < 1e-9 || dd >= LEAST_SLOPE * ds.abs() && dd > 0.0
        });
        if !through || !steep {
            return Err(self.too_near(&places));
        }
        // It lies over one piece of the line, both ways across it.
        let cell = self.e.piece_at(self.crossing_at(&parts, rising, 0.0).1);
        let window = self.e.window(cell);
        if points
            .iter()
            .any(|p| p.1.s < window[0] - SAME || p.1.s > window[1] + SAME)
        {
            return Err(Refusal::new(
                "An edge of the sheet or of a hole crosses the bend line at a slant right where \
                 one of the line's arcs ends: move the edge or the end of the arc a little.",
                around(self.e, &places),
            ));
        }
        Ok(Crossing {
            cell,
            rising,
            parts,
        })
    }

    /// The part, `s` and `tau` of a stretch across the line at the distance
    /// `d`.
    fn crossing_at(&self, parts: &[CrossingPart], rising: bool, d: f64) -> (usize, f64, f64) {
        let sign = if rising { 1.0 } else { -1.0 };
        let index = parts
            .iter()
            .position(|p| sign * d <= sign * p.d[1])
            .unwrap_or(parts.len() - 1);
        let part = &parts[index];
        let (mut a, mut b) = (part.tau[0], part.tau[1]);
        if sign * d <= sign * part.d[0] {
            b = a;
        } else if sign * d >= sign * part.d[1] {
            a = b;
        }
        for _ in 0..80 {
            let m = (a + b) / 2.0;
            if m <= a || m >= b {
                break;
            }
            if sign * (self.foot(part.rim, m).d - d) < 0.0 {
                a = m;
            } else {
                b = m;
            }
        }
        let tau = (a + b) / 2.0;
        (index, self.foot(part.rim, tau).s, tau)
    }

    /// Where a crossing passes the distance `d` from the line: the rim, its
    /// `tau`, `s`, and how `s` and `tau` move with `d`.
    pub fn along(&self, crossing: &Crossing, d: f64) -> Along {
        let (index, s, tau) = self.crossing_at(&crossing.parts, crossing.rising, d);
        let rim = crossing.parts[index].rim;
        let (ds, dd) = self.ways(rim, tau, s, d, crossing.cell);
        Along {
            rim,
            tau,
            s,
            ds: ds / dd,
            dtau: 1.0 / dd,
        }
    }

    /// How `s` and `d` of a rim's point move with its `tau`.
    pub fn ways(&self, rim: usize, tau: f64, s: f64, d: f64, cell: usize) -> (f64, f64) {
        let piece = &self.e.pieces[cell];
        let (sin, cos) = piece.heading_at(s).sin_cos();
        let v = self.rims[rim].slope(tau);
        (
            (v[0] * cos + v[1] * sin) / (1.0 - piece.curvature * d),
            v[1] * cos - v[0] * sin,
        )
    }

    fn line_places(&self) -> Vec<NoticePlace> {
        let points: Vec<P2> = self
            .e
            .pieces
            .iter()
            .flat_map(|p| {
                (0..=16_u32).map(|i| p.point(p.from + (p.to - p.from) * f64::from(i) / 16.0))
            })
            .collect();
        around(self.e, &points)
    }

    /// The line runs once across the outline, from edge to edge.
    fn check_line(&mut self) -> Result<(), Refusal> {
        let outline = &self.loops[0];
        let mut at: Vec<f64> = self
            .crossings
            .iter()
            .filter(|c| outline.contains(&c.parts[0].rim))
            .map(|c| self.crossing_at(&c.parts, c.rising, 0.0).1)
            .collect();
        at.sort_by(f64::total_cmp);
        let length = self.e.length();
        let places = |values: &[f64]| -> Vec<NoticePlace> {
            values
                .iter()
                .map(|s| NoticePlace::point(self.e.front_frame.point(self.e.chart(*s, 0.0))))
                .collect()
        };
        let [first, last] = at.as_slice() else {
            if at.is_empty() {
                return Err(Refusal::new(
                    "The bend line does not cross the face: draw it from edge to edge of the \
                     sheet.",
                    self.line_places(),
                ));
            }
            let beyond: Vec<f64> = at
                .iter()
                .copied()
                .filter(|s| *s < -ON_EDGE || *s > length + ON_EDGE)
                .collect();
            return Err(if beyond.is_empty() {
                Refusal::new(
                    "The bend line leaves the sheet and comes back: it can cross the sheet's \
                     outline only at its two ends.",
                    places(&at),
                )
            } else {
                Refusal::new(
                    "Past its end the bend line would run on as the same arc and meet the sheet \
                     again: cut the sheet back there, or end the line with a straight part.",
                    places(&beyond),
                )
            });
        };
        let mut inside = Vec::new();
        if *first < -ON_EDGE {
            inside.push(0.0);
        }
        if *last > length + ON_EDGE {
            inside.push(length);
        }
        if !inside.is_empty() {
            return Err(Refusal::new(
                "The bend line ends inside the sheet: draw it from edge to edge.",
                places(&inside),
            ));
        }
        self.reach = [*first, *last];
        Ok(())
    }

    /// No arc turns a whole turn or more once folded.
    fn check_turn(&self) -> Result<(), Refusal> {
        for (i, piece) in self.folded.pieces.iter().enumerate() {
            if piece.curvature == 0.0 {
                continue;
            }
            let (mut low, mut high) = (f64::INFINITY, f64::NEG_INFINITY);
            for s in self.rims.iter().flat_map(|r| &r.trace) {
                if s.foot.piece == i {
                    low = low.min(s.foot.s);
                    high = high.max(s.foot.s);
                }
            }
            let turn = (high - low) * piece.curvature.abs();
            if turn >= TAU {
                return Err(Refusal::new(
                    format!(
                        "Folded by this angle the sheet would turn {:.1} degrees round and run \
                         into itself; it can turn just under 360 degrees. Make the sheet's arc \
                         shorter or the angle smaller.",
                        turn.to_degrees()
                    ),
                    self.line_places(),
                ));
            }
        }
        Ok(())
    }

    /// Whether the material holds the chart point `p`.
    pub fn contains(&self, p: P2) -> bool {
        let mut inside = false;
        // The nearest of the outline's chords: near one the curve itself
        // decides.
        let mut nearest = (f64::INFINITY, 0, 0.0, 0.0);
        for l in &self.loops {
            let points: Vec<P2> = l
                .iter()
                .flat_map(|r| {
                    let trace = &self.rims[*r].trace;
                    trace[..trace.len() - 1].iter().map(|s| s.at)
                })
                .collect();
            inside ^= polygon_contains(&points, p);
            for r in l {
                for w in self.rims[*r].trace.windows(2) {
                    let along = vec2::sub(w[1].at, w[0].at);
                    let length2 = vec2::dot(along, along);
                    let f = if length2 > 0.0 {
                        (vec2::dot(vec2::sub(p, w[0].at), along) / length2).clamp(0.0, 1.0)
                    } else {
                        0.0
                    };
                    let off = vec2::distance(p, vec2::lerp(w[0].at, w[1].at, f));
                    if off < nearest.0 {
                        nearest = (
                            off,
                            *r,
                            w[0].tau + f * (w[1].tau - w[0].tau),
                            length2.sqrt(),
                        );
                    }
                }
            }
        }
        let (off, rim, tau, step) = nearest;
        let rim = &self.rims[rim];
        if rim.kind != RimKind::Line && off < step {
            let hint = rim.t0 + (rim.t1 - rim.t0) * tau;
            let (t, _) = rim.support.closest_near(p, hint);
            let mut found = (t - rim.t0) / (rim.t1 - rim.t0);
            if rim.support.is_periodic() {
                let turn = (TAU / (rim.t1 - rim.t0)).abs();
                found -= ((found - tau) / turn).round() * turn;
            }
            if rim.closed || (found > 1e-6 && found < 1.0 - 1e-6) {
                return vec2::cross(rim.slope(found), vec2::sub(p, rim.point(found))) > 0.0;
            }
        }
        inside
    }

    /// Whether there is material on both sides of the chart point at `(s,
    /// d)`: beside it along the crease (`across` false) or across it.
    pub fn material(&self, s: f64, d: f64, across: bool) -> bool {
        [-BESIDE, BESIDE].iter().all(|off| {
            let (s, d) = if across { (s, d + off) } else { (s + off, d) };
            self.contains(self.e.chart(s, d))
        })
    }

    /// The foot of a point just inside the material beside a rim.
    pub fn beside(&self, rim: usize, tau: f64) -> CreaseFoot {
        let r = &self.rims[rim];
        let inward = vec2::unit(vec2::perp(r.slope(tau))).unwrap_or([0.0, 0.0]);
        let p = vec2::add(r.point(tau), vec2::scale(inward, BESIDE));
        self.e.foot(p).unwrap_or(CreaseFoot {
            piece: 0,
            s: f64::NAN,
            d: f64::NAN,
        })
    }

    /// No two places of the folded sheet lie in one another: every point of
    /// the sheet's edges, on both surfaces and in the middle, is looked up
    /// in the folded sheet continued, and lies in the material there only
    /// where it is itself. Where two walls pass through each other, an edge
    /// of one of them passes through the other.
    fn check_apart(&self) -> Result<(), Refusal> {
        const APART: f64 = 1e-5;
        let half = self.e.thickness / 2.0;
        let tan = self.folded.half.tan();
        let mut wrong = Vec::new();
        for station in self.rims.iter().flat_map(|r| &r.trace) {
            let foot = station.foot;
            let side = side_of(foot.d);
            for h in [-half, 0.0, half] {
                if side * foot.d < h * tan {
                    continue;
                }
                let x = self.folded.point(foot.piece, side, foot.s, foot.d, h);
                for (other, height) in self.e.unfolded(&self.folded, x) {
                    if height.abs() >= half - APART
                        || (other.s - foot.s).abs() <= APART && side_of(other.d) == side
                    {
                        continue;
                    }
                    let curvature = self.e.pieces[other.piece].curvature;
                    if curvature * other.d >= 1.0 {
                        continue;
                    }
                    let p = self.e.chart(other.s, other.d);
                    let own = self
                        .e
                        .foot(p)
                        .is_some_and(|f| (f.s - other.s).abs() <= APART);
                    let elsewhere = vec2::distance(p, station.at) > 1e-4;
                    if own && elsewhere && self.contains(p) {
                        wrong.extend([station.at, p]);
                    }
                }
            }
        }
        if wrong.is_empty() {
            return Ok(());
        }
        Err(Refusal::new(
            "Folded by this angle the sheet's sides would run into each other: make the angle \
             smaller, the sides narrower or the bend line less curved.",
            around(self.e, &wrong),
        ))
    }

    /// The crease on the material, in chart coordinates: for each piece of
    /// the line the stretches between the sheet's edges and holes.
    pub fn crease_lines(&self) -> Vec<SegmentGeometry> {
        let mut at: Vec<f64> = Vec::new();
        for (i, rim) in self.rims.iter().enumerate() {
            at.extend(self.roots(i, &|f| f.d).iter().map(|t| self.foot(i, *t).s));
            // A corner of an edge on the line.
            at.extend(
                rim.trace
                    .iter()
                    .filter(|s| s.foot.d.abs() <= SAME)
                    .map(|s| s.foot.s),
            );
        }
        at.sort_by(f64::total_cmp);
        at.dedup_by(|a, b| (*a - *b).abs() <= SAME);
        let mut out = Vec::new();
        for on in at.windows(2) {
            if !self.contains(self.e.chart((on[0] + on[1]) / 2.0, 0.0)) {
                continue;
            }
            for (i, piece) in self.e.pieces.iter().enumerate() {
                let window = self.e.window(i);
                let (from, to) = (on[0].max(window[0]), on[1].min(window[1]));
                if to - from <= SAME {
                    continue;
                }
                out.push(match piece.centre() {
                    None => SegmentGeometry::Line {
                        start: piece.point(from),
                        end: piece.point(to),
                    },
                    Some(center) => {
                        // An arc runs counter-clockwise: one bending right
                        // from its end to its start.
                        let left = piece.curvature > 0.0;
                        let angle = |s: f64| {
                            let quarter = if left { -PI / 2.0 } else { PI / 2.0 };
                            piece.heading_at(s) + quarter
                        };
                        let first = if left { from } else { to };
                        let start_angle = angle(first).rem_euclid(TAU);
                        SegmentGeometry::Arc {
                            center,
                            radius: 1.0 / piece.curvature.abs(),
                            start_angle,
                            end_angle: start_angle + (to - from) * piece.curvature.abs(),
                        }
                    }
                });
            }
        }
        out
    }
}

/// Where a [`Crossing`] passes a distance from the line ([`Blank::along`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Along {
    pub rim: usize,
    pub tau: f64,
    pub s: f64,
    /// By the distance: along the crease, and along the rim.
    pub ds: f64,
    pub dtau: f64,
}

/// The signed area of a loop's points.
pub(super) fn area(points: &[P2]) -> f64 {
    polygon_area(points)
}
