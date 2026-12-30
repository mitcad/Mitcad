// SPDX-License-Identifier: MIT
//! Plane shapes of the openings: ellipses and polygons, the convex hull of
//! several, and distances between outlines.

use std::f64::consts::{FRAC_PI_2, PI, TAU};

use mitcad_model_base::profile::SegmentGeometry;
use mitcad_model_base::segments::{NamedSegment, sample};
use mitcad_vec3::vec2::{self, Vec2};

use crate::fit::{line, numbered};

/// Lengths under this are none, mm.
const NONE: f64 = 1e-9;

/// No edge of an opening is shorter than this, mm: what the geometry check
/// takes as a small edge (0.01), and so much more that the face on it is no
/// narrow one either, twice its area over its perimeter, in a sheet of 0.4 mm
/// or more. No larger than that: what is longer keeps its exact clearance.
pub(crate) const LEAST_EDGE: f64 = 0.0103;

/// An outline is made wider by at most this to have no shorter edge, mm.
const WIDER: f64 = 0.01;

/// An ellipse; a circle has two equal radii.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Ellipse {
    pub(crate) center: Vec2,
    pub(crate) major: f64,
    pub(crate) minor: f64,
    /// The major axis' angle.
    pub(crate) rotation: f64,
}

impl Ellipse {
    /// The one with two half diameters that are conjugate to each other: the
    /// points `center + p cos t + q sin t`.
    pub(crate) fn conjugate(center: Vec2, p: Vec2, q: Vec2) -> Self {
        let turn = 0.5 * (2.0 * vec2::dot(p, q)).atan2(vec2::dot(p, p) - vec2::dot(q, q));
        let (sin, cos) = turn.sin_cos();
        let a = vec2::add(vec2::scale(p, cos), vec2::scale(q, sin));
        let b = vec2::sub(vec2::scale(q, cos), vec2::scale(p, sin));
        let (major, minor) = (vec2::norm(a), vec2::norm(b));
        if major - minor <= NONE {
            Self {
                center,
                major,
                minor: major,
                rotation: 0.0,
            }
        } else {
            Self {
                center,
                major,
                minor,
                rotation: a[1].atan2(a[0]),
            }
        }
    }

    pub(crate) fn moved(self, by: Vec2) -> Self {
        Self {
            center: vec2::add(self.center, by),
            ..self
        }
    }

    /// One that has both this and another in it: the least such one for two
    /// alike, a little apart.
    fn with(&self, other: &Self) -> Self {
        // An ellipse is where `m` is, with the reach `sqrt(n·m·n)` from its
        // center towards `n`; `m` is symmetric: xx, xy, yy.
        let matrix = |e: &Self| {
            let (sin, cos) = e.rotation.sin_cos();
            let (a, b) = (e.major * e.major, e.minor * e.minor);
            [
                a * cos * cos + b * sin * sin,
                (a - b) * cos * sin,
                a * sin * sin + b * cos * cos,
            ]
        };
        let (a, b) = (matrix(self), matrix(other));
        let mut m = [0, 1, 2].map(|i: usize| 0.5 * (a[i] + b[i]));
        let way = vec2::sub(other.center, self.center);
        let apart = vec2::norm(way);
        if let Some([x, y]) = vec2::unit(way) {
            // Longer along the way between them by half of it at each end.
            let reach = (m[0] * x * x + 2.0 * m[1] * x * y + m[2] * y * y).sqrt();
            let more = apart * (reach + 0.25 * apart);
            m = [
                m[0] + more * x * x,
                m[1] + more * x * y,
                m[2] + more * y * y,
            ];
        }
        let (middle, half) = (0.5 * (m[0] + m[2]), (0.5 * (m[0] - m[2])).hypot(m[1]));
        let (major, minor) = ((middle + half).sqrt(), (middle - half).max(0.0).sqrt());
        let round = major - minor <= NONE;
        Self {
            center: vec2::lerp(self.center, other.center, 0.5),
            major,
            minor: if round { major } else { minor },
            rotation: if round {
                0.0
            } else {
                0.5 * (2.0 * m[1]).atan2(m[0] - m[2])
            },
        }
    }

    /// One that reaches farther by `by` or more in every direction.
    fn wider(&self, by: f64) -> Self {
        // Both half axes longer by `by` reach farther by less than it between
        // them, but by more than `by` times the shorter one's share.
        let more = by * self.major / self.minor;
        Self {
            major: self.major + more,
            minor: self.minor + more,
            ..*self
        }
    }

    pub(crate) fn is_circle(&self) -> bool {
        self.major == self.minor
    }

    pub(crate) fn point(&self, angle: f64) -> Vec2 {
        let (x, y) = (self.major * angle.cos(), self.minor * angle.sin());
        let (sin, cos) = self.rotation.sin_cos();
        [
            self.center[0] + x * cos - y * sin,
            self.center[1] + x * sin + y * cos,
        ]
    }

    /// How far it reaches in the direction of `angle`.
    fn reach(&self, angle: f64) -> f64 {
        let (sin, cos) = angle.sin_cos();
        let (across, along) = (angle - self.rotation).sin_cos();
        self.center[0] * cos
            + self.center[1] * sin
            + (self.major * along).hypot(self.minor * across)
    }

    /// The parameter of the point that reaches farthest towards `angle`.
    pub(crate) fn farthest(&self, angle: f64) -> f64 {
        let (sin, cos) = (angle - self.rotation).sin_cos();
        (self.minor * sin).atan2(self.major * cos)
    }

    /// The whole of it.
    pub(crate) fn whole(&self) -> SegmentGeometry {
        if self.is_circle() {
            SegmentGeometry::Circle {
                center: self.center,
                radius: self.major,
                start: 0.0,
            }
        } else {
            SegmentGeometry::Ellipse {
                center: self.center,
                major_radius: self.major,
                minor_radius: self.minor,
                rotation: self.rotation,
            }
        }
    }

    fn arc(&self, start: f64, end: f64) -> SegmentGeometry {
        if self.is_circle() {
            SegmentGeometry::Arc {
                center: self.center,
                radius: self.major,
                start_angle: self.rotation + start,
                end_angle: self.rotation + end,
            }
        } else {
            SegmentGeometry::EllipseArc {
                center: self.center,
                major_radius: self.major,
                minor_radius: self.minor,
                rotation: self.rotation,
                start_angle: start,
                end_angle: end,
            }
        }
    }
}

/// The ellipses whose hull has a set, and with `out` also the same ones
/// moved by it.
fn with_moved(ellipses: &[Ellipse], out: Option<Vec2>) -> Vec<Ellipse> {
    let moved = out
        .into_iter()
        .flat_map(|by| ellipses.iter().map(move |e| e.moved(by)));
    ellipses.iter().copied().chain(moved).collect()
}

/// Turning once round, the angles where one ellipse takes over from another
/// as the one that reaches farthest: the angle, the one before it and the one
/// after it. Empty where one has it all round.
fn changes(shapes: &[Ellipse]) -> Vec<(f64, usize, usize)> {
    const STEPS: usize = 360;
    let mut angles: Vec<f64> = (0..=STEPS).map(|i| TAU * i as f64 / STEPS as f64).collect();
    // Two of one size change over square to the line between them.
    for (i, a) in shapes.iter().enumerate() {
        for b in &shapes[..i] {
            let way = vec2::sub(a.center, b.center);
            if vec2::norm(way) > NONE {
                let across = way[1].atan2(way[0]);
                angles.push((across + FRAC_PI_2).rem_euclid(TAU));
                angles.push((across - FRAC_PI_2).rem_euclid(TAU));
            }
        }
    }
    angles.sort_by(f64::total_cmp);
    // The farthest one, `now` where no other is farther.
    let farthest = |angle: f64, now: Option<usize>| -> usize {
        let reach: Vec<f64> = shapes.iter().map(|s| s.reach(angle)).collect();
        let most = reach.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        match now {
            Some(i) if reach[i] >= most - NONE => i,
            _ => reach.iter().position(|r| *r >= most).unwrap_or(0),
        }
    };
    let first = farthest(0.0, None);
    let mut now = first;
    let mut changes: Vec<(f64, usize, usize)> = Vec::new();
    for w in angles.windows(2) {
        let mut low = w[0];
        for _ in 0..4 * shapes.len() {
            let mut next = farthest(w[1], Some(now));
            if next == now {
                break;
            }
            let mut high = w[1];
            for _ in 0..60 {
                let middle = 0.5 * (low + high);
                let there = farthest(middle, Some(now));
                if there == now {
                    low = middle;
                } else {
                    (high, next) = (middle, there);
                }
            }
            changes.push((high, now, next));
            (now, low) = (next, high);
        }
    }
    if now != first {
        changes.push((TAU, now, first));
    }
    changes
}

/// The most that the hull of some ellipses is outside that of others.
fn outside(of: &[Ellipse], others: &[Ellipse]) -> f64 {
    const STEPS: usize = 720;
    let reach = |shapes: &[Ellipse], angle: f64| {
        shapes
            .iter()
            .map(|s| s.reach(angle))
            .fold(f64::NEG_INFINITY, f64::max)
    };
    (0..STEPS)
        .map(|i| TAU * i as f64 / STEPS as f64)
        .map(|angle| reach(of, angle) - reach(others, angle))
        .fold(0.0, f64::max)
}

/// The ellipses with those merged between which the hull (with `out`, of them
/// and the same ones moved by it) would have an edge that is too short. The
/// new hull has the old one in it and is at most [`WIDER`]; where that is
/// not enough the short edge stays.
fn merged(mut shapes: Vec<Ellipse>, out: Option<Vec2>) -> Vec<Ellipse> {
    let all = with_moved(&shapes, out);
    let mut fewer = false;
    while shapes.len() > 1 {
        let (now, count) = (with_moved(&shapes, out), shapes.len());
        let mut used = vec![false; count];
        let mut short: Vec<(f64, [usize; 2])> = Vec::new();
        for (angle, from, to) in changes(&now) {
            let ends = [from, to].map(|i| now[i].point(now[i].farthest(angle)));
            let length = vec2::distance(ends[0], ends[1]);
            let pair = [from % count, to % count];
            for i in pair {
                used[i] = true;
            }
            if length > NONE && length < LEAST_EDGE && pair[0] != pair[1] {
                short.push((length, pair));
            }
        }
        if short.is_empty() {
            break;
        }
        // One that is nowhere the farthest changes nothing.
        if used.contains(&false) {
            let mut used = used.into_iter();
            shapes.retain(|_| used.next().unwrap_or(true));
            fewer = true;
            continue;
        }
        short.sort_by(|a, b| a.0.total_cmp(&b.0));
        let next = short.into_iter().find_map(|(_, [i, j])| {
            let (a, b) = (shapes[i], shapes[j]);
            [a, b, a.with(&b)]
                .into_iter()
                .map(|one| {
                    let mut kept: Vec<Ellipse> = (0..count)
                        .filter(|k| *k != i && *k != j)
                        .map(|k| shapes[k])
                        .collect();
                    kept.push(one);
                    let hull = with_moved(&kept, out);
                    (outside(&all, &hull) + outside(&hull, &all), kept)
                })
                .min_by(|a, b| a.0.total_cmp(&b.0))
                .filter(|(wider, _)| *wider <= WIDER)
        });
        let Some((_, kept)) = next else {
            break;
        };
        shapes = kept;
        fewer = true;
    }
    let missing = if fewer {
        outside(&all, &with_moved(&shapes, out))
    } else {
        0.0
    };
    if missing <= NONE {
        return shapes;
    }
    // What is left out is made up for all round, and a hundredth of it more
    // for what lies between the angles it is measured at.
    let grown = shapes.iter().map(|e| e.wider(1.01 * missing)).collect();
    merged(grown, out)
}

/// A piece of a hull: an arc of an ellipse, or a line.
struct Piece {
    /// The ellipse with the angles the arc is between.
    round: Option<(Ellipse, f64, f64)>,
    ends: [Vec2; 2],
}

/// Where the straight pieces on either side of a short arc between `ends`
/// meet: outside it, by less than a ten-thousandth of a millimeter where the
/// radius is half a millimeter or more.
fn corner(before: [Vec2; 2], ends: [Vec2; 2], after: [Vec2; 2]) -> Vec2 {
    let (r, s) = (
        vec2::sub(before[1], before[0]),
        vec2::sub(after[1], after[0]),
    );
    let det = vec2::cross(r, s);
    if det > 1e-6 * vec2::norm(r) * vec2::norm(s) {
        let share = vec2::cross(vec2::sub(ends[1], ends[0]), s) / det;
        vec2::add(ends[0], vec2::scale(r, share))
    } else {
        // As good as one line: the arc is no higher than a rounding.
        vec2::lerp(ends[0], ends[1], 0.5)
    }
}

/// The convex hull of ellipses, and with `out` of them and the same ones
/// moved by it: arcs of them, joined by the lines that touch two.
/// Counter-clockwise.
///
/// Exact, but for edges shorter than [`LEAST_EDGE`]: sections that differ by
/// so little are taken together, always outwards ([`merged`]), and an arc as
/// short between two lines is the corner they meet in.
pub(crate) fn ellipse_hull(ellipses: &[Ellipse], out: Option<Vec2>) -> Vec<NamedSegment> {
    let mut shapes: Vec<Ellipse> = Vec::with_capacity(ellipses.len());
    for e in ellipses {
        let same = |s: &Ellipse| {
            vec2::distance(s.center, e.center) <= NONE
                && (s.major - e.major).abs() <= NONE
                && (s.minor - e.minor).abs() <= NONE
        };
        if !shapes.iter().any(same) {
            shapes.push(*e);
        }
    }
    if shapes.is_empty() {
        return Vec::new();
    }
    let shapes = with_moved(&merged(shapes, out), out);
    let changes = changes(&shapes);
    if changes.is_empty() {
        // The one that is farthest at any angle is so at all.
        let whole = shapes
            .iter()
            .max_by(|a, b| a.reach(0.0).total_cmp(&b.reach(0.0)));
        return whole
            .map(|shape| NamedSegment {
                name: "round".to_owned(),
                geometry: shape.whole(),
            })
            .into_iter()
            .collect();
    }
    let mut pieces: Vec<Piece> = Vec::with_capacity(2 * changes.len());
    for (k, (angle, from, to)) in changes.iter().enumerate() {
        let before = if k == 0 {
            changes[changes.len() - 1].0 - TAU
        } else {
            changes[k - 1].0
        };
        let shape = shapes[*from];
        let start = shape.farthest(before);
        let mut end = shape.farthest(*angle);
        while end < start - NONE {
            end += TAU;
        }
        if angle - before > PI && end - start < NONE {
            end += TAU;
        }
        if end - start > NONE {
            pieces.push(Piece {
                round: Some((shape, start, end)),
                ends: [shape.point(start), shape.point(end)],
            });
        }
        let ends = [from, to].map(|i| shapes[*i].point(shapes[*i].farthest(*angle)));
        if vec2::distance(ends[0], ends[1]) > NONE {
            pieces.push(Piece { round: None, ends });
        }
    }
    let mut k = 0;
    while k < pieces.len() {
        let count = pieces.len();
        let (before, after) = ((k + count - 1) % count, (k + 1) % count);
        let short = pieces[k]
            .round
            .is_some_and(|(shape, start, end)| (end - start) * shape.major < LEAST_EDGE);
        let lines = [before, after].iter().all(|i| pieces[*i].round.is_none());
        if short && lines && count > 3 {
            let at = corner(pieces[before].ends, pieces[k].ends, pieces[after].ends);
            pieces[before].ends[1] = at;
            pieces[after].ends[0] = at;
            pieces.remove(k);
        } else {
            k += 1;
        }
    }
    let (mut rounds, mut lines) = (0, 0);
    pieces
        .iter()
        .map(|piece| {
            if let Some((shape, start, end)) = &piece.round {
                rounds += 1;
                NamedSegment {
                    name: numbered("round", rounds - 1),
                    geometry: shape.arc(*start, *end),
                }
            } else {
                lines += 1;
                line(numbered("side", lines - 1), piece.ends[0], piece.ends[1])
            }
        })
        .collect()
}

/// A convex polygon's edges, counter-clockwise, without those shorter than
/// [`LEAST_EDGE`]: the edges on either side of one go on to where they meet,
/// which is outside it. An edge stays where they meet farther out than
/// [`WIDER`].
pub(crate) fn without_short_edges<T>(mut edges: Vec<(T, [Vec2; 2])>) -> Vec<(T, [Vec2; 2])> {
    let mut k = 0;
    while k < edges.len() && edges.len() > 3 {
        let count = edges.len();
        let (before, after) = ((k + count - 1) % count, (k + 1) % count);
        let [from, to] = edges[k].1;
        let length = vec2::distance(from, to);
        let at = (length < LEAST_EDGE)
            .then(|| {
                let [r, s] =
                    [before, after].map(|i| vec2::unit(vec2::sub(edges[i].1[1], edges[i].1[0])));
                let (r, s) = (r?, s?);
                let det = vec2::cross(r, s);
                let way = vec2::sub(to, from);
                // Both go on outwards to one point, and not far.
                let (on, back) = (vec2::cross(way, s) / det, vec2::cross(r, way) / det);
                let high = on * vec2::cross(way, r).abs() / length;
                (det > 1e-9 && on >= 0.0 && back >= 0.0 && high <= WIDER)
                    .then(|| vec2::add(from, vec2::scale(r, on)))
            })
            .flatten();
        if let Some(at) = at {
            edges[before].1[1] = at;
            edges[after].1[0] = at;
            edges.remove(k);
        } else {
            k += 1;
        }
    }
    edges
}

/// The corners of the convex hull of points, counter-clockwise.
pub(crate) fn point_hull(points: &[Vec2]) -> Vec<Vec2> {
    let mut sorted = points.to_vec();
    sorted.sort_by(|a, b| a[0].total_cmp(&b[0]).then(a[1].total_cmp(&b[1])));
    // Points above each other but for a rounding follow by their height: in
    // the order of their roundings the chain would turn back on the line
    // through them and lose the corner it turns at.
    for above in sorted.chunk_by_mut(|a, b| b[0] - a[0] <= NONE) {
        above.sort_by(|a, b| a[1].total_cmp(&b[1]));
    }
    sorted.dedup_by(|a, b| vec2::distance(*a, *b) <= NONE);
    if sorted.len() < 3 {
        return sorted;
    }
    let chain = |points: &mut dyn Iterator<Item = Vec2>| {
        let mut hull: Vec<Vec2> = Vec::new();
        for p in points {
            while let [.., a, b] = hull[..] {
                let (ab, bp) = (vec2::sub(b, a), vec2::sub(p, b));
                // One that lies on the line past it is no corner: as far
                // from it as points of one place are, however near its
                // neighbors are.
                if vec2::cross(ab, bp) > NONE * vec2::distance(a, p) {
                    break;
                }
                hull.pop();
            }
            hull.push(p);
        }
        hull.pop();
        hull
    };
    let mut hull = chain(&mut sorted.iter().copied());
    hull.extend(chain(&mut sorted.iter().rev().copied()));
    hull.dedup_by(|a, b| vec2::distance(*a, *b) <= NONE);
    while hull.len() > 1 && vec2::distance(hull[0], hull[hull.len() - 1]) <= NONE {
        hull.pop();
    }
    hull
}

/// Points of a segment, its end left out, near enough together for a check
/// (a few thousandths of a millimeter for an opening).
pub(crate) fn dots(segment: &SegmentGeometry) -> Vec<Vec2> {
    const ROUND: f64 = 128.0;
    let arc = |start: f64, end: f64| ((end - start).abs() / TAU * ROUND).ceil().max(1.0) as usize;
    let mut points = match segment {
        SegmentGeometry::Line { .. } => return sample(segment, 1)[..1].to_vec(),
        SegmentGeometry::Arc {
            start_angle,
            end_angle,
            ..
        } => sample(segment, arc(*start_angle, *end_angle)),
        SegmentGeometry::Circle { .. } => sample(segment, ROUND as usize),
        SegmentGeometry::Ellipse {
            center,
            major_radius,
            minor_radius,
            rotation,
        } => on_ellipse(
            (*center, *major_radius, *minor_radius, *rotation),
            0.0,
            TAU,
            ROUND as usize,
        ),
        SegmentGeometry::EllipseArc {
            center,
            major_radius,
            minor_radius,
            rotation,
            start_angle,
            end_angle,
        } => on_ellipse(
            (*center, *major_radius, *minor_radius, *rotation),
            *start_angle,
            *end_angle,
            arc(*start_angle, *end_angle),
        ),
        // Eight pieces a span, as the sections' polylines have.
        SegmentGeometry::BSpline { knots, .. } => knots
            .windows(2)
            .flat_map(|w| (0..8).map(move |i| w[0] + (w[1] - w[0]) * f64::from(i) / 8.0))
            .chain(knots.last().copied())
            .filter_map(|t| mitcad_model_base::segments::bspline_point(segment, t))
            .collect(),
    };
    points.pop();
    points
}

fn on_ellipse(
    (center, major, minor, rotation): (Vec2, f64, f64, f64),
    start: f64,
    end: f64,
    count: usize,
) -> Vec<Vec2> {
    let ellipse = Ellipse {
        center,
        major,
        minor,
        rotation,
    };
    (0..=count)
        .map(|i| ellipse.point(start + (end - start) * i as f64 / count as f64))
        .collect()
}

/// A closed polygon with the segment each of its edges is of.
#[derive(Debug, Clone)]
pub(crate) struct Outline {
    pub(crate) points: Vec<Vec2>,
    /// The index of the segment that starts or goes on at each point.
    pub(crate) of: Vec<usize>,
    pub(crate) low: Vec2,
    pub(crate) high: Vec2,
}

impl Outline {
    /// Of segments one after the other, each run from its start to its end.
    pub(crate) fn of(segments: &[NamedSegment]) -> Self {
        let (mut points, mut of) = (Vec::new(), Vec::new());
        for (i, s) in segments.iter().enumerate() {
            let dots = dots(&s.geometry);
            of.extend(std::iter::repeat_n(i, dots.len()));
            points.extend(dots);
        }
        Self::closed(points, of)
    }

    /// Of a sketch's segments one after the other, each run either way.
    pub(crate) fn either_way(segments: &[NamedSegment]) -> Self {
        let curves: Vec<&SegmentGeometry> = segments.iter().map(|s| &s.geometry).collect();
        let (mut points, mut of) = (Vec::new(), Vec::new());
        for (i, (curve, reversed)) in curves
            .iter()
            .zip(SegmentGeometry::reversed_round(&curves))
            .enumerate()
        {
            let mut dots = dots(curve);
            if reversed {
                // From its end, without its start.
                dots.extend(curve.sample().last());
                dots.reverse();
                dots.pop();
            }
            of.extend(std::iter::repeat_n(i, dots.len()));
            points.extend(dots);
        }
        Self::closed(points, of)
    }

    /// With a straight edge from each point to the next.
    pub(crate) fn polygon(points: Vec<Vec2>) -> Self {
        let of = (0..points.len()).collect();
        Self::closed(points, of)
    }

    fn closed(points: Vec<Vec2>, of: Vec<usize>) -> Self {
        let (mut low, mut high) = ([f64::INFINITY; 2], [f64::NEG_INFINITY; 2]);
        for p in &points {
            low = [low[0].min(p[0]), low[1].min(p[1])];
            high = [high[0].max(p[0]), high[1].max(p[1])];
        }
        Self {
            points,
            of,
            low,
            high,
        }
    }

    pub(crate) fn edge(&self, i: usize) -> [Vec2; 2] {
        [self.points[i], self.points[(i + 1) % self.points.len()]]
    }

    pub(crate) fn edges(&self) -> impl Iterator<Item = [Vec2; 2]> + '_ {
        (0..self.points.len()).map(|i| self.edge(i))
    }

    pub(crate) fn contains(&self, p: Vec2) -> bool {
        self.edges().fold(false, |inside, [a, b]| {
            let over = (a[1] > p[1]) != (b[1] > p[1])
                && p[0] < a[0] + (p[1] - a[1]) / (b[1] - a[1]) * (b[0] - a[0]);
            inside != over
        })
    }

    /// Whether the boxes round the two are at most `limit` apart.
    pub(crate) fn near(&self, other: &Self, limit: f64) -> bool {
        (0..2).all(|k| self.low[k] <= other.high[k] + limit && other.low[k] <= self.high[k] + limit)
    }

    /// The least distance between the edges of the two that is under
    /// `limit`, and the points it is between; `kept` leaves out edges of
    /// this one by their segment. 0 where edges cross.
    pub(crate) fn distance(
        &self,
        other: &Self,
        limit: f64,
        kept: &dyn Fn(usize) -> bool,
    ) -> Option<(f64, [Vec2; 2])> {
        let mut best: Option<(f64, [Vec2; 2])> = None;
        for (i, segment) in self.of.iter().enumerate() {
            let [a, b] = self.edge(i);
            let least = best.map_or(limit, |b| b.0);
            let far = (0..2).any(|k| {
                a[k].min(b[k]) > other.high[k] + least || a[k].max(b[k]) < other.low[k] - least
            });
            if far || !kept(*segment) {
                continue;
            }
            for edge in other.edges() {
                let (d, ends) = between_edges([a, b], edge);
                if best.is_none_or(|b| d < b.0) && d < limit {
                    best = Some((d, ends));
                }
            }
        }
        best
    }

    /// The parts of this outline inside a convex one: for each a start and
    /// an end, counted in edges from the first point. A part over the first
    /// point is in two pieces.
    pub(crate) fn inside_convex(&self, convex: &Self) -> Vec<[f64; 2]> {
        let mut parts: Vec<[f64; 2]> = Vec::new();
        for (i, [a, b]) in self.edges().enumerate() {
            let outside =
                (0..2).any(|k| a[k].min(b[k]) > convex.high[k] || a[k].max(b[k]) < convex.low[k]);
            if outside {
                continue;
            }
            let run = vec2::sub(b, a);
            let (mut from, mut to) = (0.0f64, 1.0f64);
            for [p, q] in convex.edges() {
                // Inside is on the left of every edge.
                let along = vec2::sub(q, p);
                let start = vec2::cross(along, vec2::sub(a, p));
                let slope = vec2::cross(along, run);
                if slope == 0.0 {
                    if start < 0.0 {
                        to = -1.0;
                    }
                } else if slope > 0.0 {
                    from = from.max(-start / slope);
                } else {
                    to = to.min(-start / slope);
                }
            }
            if to > from {
                parts.push([i as f64 + from, i as f64 + to]);
            }
        }
        parts
    }

    /// Whether another outline lies wholly in this one, which is convex; it
    /// may touch it.
    pub(crate) fn holds(&self, other: &Self) -> bool {
        self.edges().all(|[p, q]| {
            let along = vec2::sub(q, p);
            let least = -NONE * vec2::norm(along);
            other
                .points
                .iter()
                .all(|x| vec2::cross(along, vec2::sub(*x, p)) >= least)
        })
    }

    /// The point at a place counted in edges.
    pub(crate) fn point(&self, at: f64) -> Vec2 {
        let i = (at.max(0.0) as usize).min(self.points.len() - 1);
        let [a, b] = self.edge(i);
        vec2::lerp(a, b, at - i as f64)
    }
}

/// The nearest point of a segment to `p`.
fn nearest([a, b]: [Vec2; 2], p: Vec2) -> Vec2 {
    let run = vec2::sub(b, a);
    let square = vec2::dot(run, run);
    if square <= 0.0 {
        return a;
    }
    let share = (vec2::dot(vec2::sub(p, a), run) / square).clamp(0.0, 1.0);
    vec2::lerp(a, b, share)
}

/// The least distance of two segments and the points it is between; 0 where
/// they cross.
fn between_edges(a: [Vec2; 2], b: [Vec2; 2]) -> (f64, [Vec2; 2]) {
    let (r, s) = (vec2::sub(a[1], a[0]), vec2::sub(b[1], b[0]));
    let det = vec2::cross(r, s);
    if det != 0.0 {
        let q = vec2::sub(b[0], a[0]);
        let (t, u) = (vec2::cross(q, s) / det, vec2::cross(q, r) / det);
        if (0.0..=1.0).contains(&t) && (0.0..=1.0).contains(&u) {
            let at = vec2::lerp(a[0], a[1], t);
            return (0.0, [at, at]);
        }
    }
    let mut best = (f64::INFINITY, [a[0], b[0]]);
    let pairs = [
        [a[0], nearest(b, a[0])],
        [a[1], nearest(b, a[1])],
        [nearest(a, b[0]), b[0]],
        [nearest(a, b[1]), b[1]],
    ];
    for ends in pairs {
        let d = vec2::distance(ends[0], ends[1]);
        if d < best.0 {
            best = (d, ends);
        }
    }
    best
}

/// The common part of two convex polygons.
pub(crate) fn common(a: &Outline, b: &Outline) -> Vec<Vec2> {
    let mut points = a.points.clone();
    for [p, q] in b.edges() {
        let along = vec2::sub(q, p);
        let off = |x: Vec2| vec2::cross(along, vec2::sub(x, p));
        let mut kept = Vec::with_capacity(points.len() + 2);
        for i in 0..points.len() {
            let (x, y) = (points[i], points[(i + 1) % points.len()]);
            let (fx, fy) = (off(x), off(y));
            if fx >= 0.0 {
                kept.push(x);
            }
            if (fx > 0.0 && fy < 0.0) || (fx < 0.0 && fy > 0.0) {
                kept.push(vec2::lerp(x, y, fx / (fx - fy)));
            }
        }
        points = kept;
        if points.is_empty() {
            break;
        }
    }
    points
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The section of a bar and the same one far above it, as a slot has
    /// them: the corners of each side lie above each other, but for the
    /// last digit, in every order.
    #[test]
    fn a_hull_keeps_the_corners_that_lie_above_each_other() {
        let heights = [1.0, 9.0, 601.0, 609.0];
        for turn in 0..256_usize {
            let points: Vec<Vec2> = (0..8)
                .map(|i| {
                    let x = if i < 4 { -2.1 } else { 2.1 };
                    // By 0 to 3 roundings to one side.
                    let off = f64::from(u8::try_from(turn * (2 * i + 1) / 7 % 4).unwrap());
                    [x + off * 4.5e-16, heights[i % 4]]
                })
                .collect();
            let hull = point_hull(&points);
            assert_eq!(hull.len(), 4, "{points:?}: {hull:?}");
            for corner in [[-2.1, 1.0], [2.1, 1.0], [2.1, 609.0], [-2.1, 609.0]] {
                assert!(
                    hull.iter().any(|p| vec2::distance(*p, corner) < 1e-12),
                    "{points:?}: {hull:?}"
                );
            }
        }
    }

    /// The same section twice, 0.08 mm beside itself, as a bar has it that
    /// goes through a rib a little askew: the corners on the two long sides
    /// are on one line but for a rounding, and none of the hull's.
    #[test]
    fn a_hull_has_no_corners_on_its_sides() {
        for turn in 0..256_usize {
            let points: Vec<Vec2> = (0..8)
                .map(|i| {
                    let x = [-5.0, -4.92, 5.0, 5.08][i % 4];
                    let y = if i < 4 { 97.85 } else { 102.15 };
                    // By 0 to 3 times 1e-13 up.
                    let off = f64::from(u8::try_from(turn * (2 * i + 1) / 7 % 4).unwrap());
                    [x, y + off * 1e-13]
                })
                .collect();
            let hull = point_hull(&points);
            assert_eq!(hull.len(), 4, "{points:?}: {hull:?}");
            for corner in [[-5.0, 97.85], [5.08, 97.85], [5.08, 102.15], [-5.0, 102.15]] {
                assert!(
                    hull.iter().any(|p| vec2::distance(*p, corner) < 1e-12),
                    "{points:?}: {hull:?}"
                );
            }
        }
    }

    /// The sections of a rod through a rib, seen along the rib's normal:
    /// `lean` on the middle plane, bending by 1/`bend` a millimeter towards a
    /// direction that turns by `turn` a millimeter, cut every `step`.
    fn rod(radius: f64, thickness: f64, lean: Vec2, bend: f64, turn: f64) -> Vec<Ellipse> {
        let step = (8.0 * bend * 0.000_45).sqrt();
        let half = 0.5 * thickness;
        let mut heights = vec![-half];
        let mut next = 0.3 * step - half;
        while next < half {
            heights.push(next);
            next += step;
        }
        heights.push(half);
        heights
            .into_iter()
            .map(|h| {
                let (sin, cos) = (0.7 + turn * h).sin_cos();
                let slope = [lean[0] + h / bend * cos, lean[1] + h / bend * sin];
                let center = [cos, sin].map(|c| 0.5 * h * h / bend * c);
                let long = vec2::norm(slope).hypot(1.0);
                Ellipse {
                    center: vec2::add(center, vec2::scale(lean, h)),
                    major: radius * long,
                    minor: radius,
                    rotation: slope[1].atan2(slope[0]),
                }
            })
            .collect()
    }

    /// However little the sections of a rod differ: no edge is shorter than
    /// the least, the hull closes, and every section is in it, with not more
    /// than a hundredth of a millimeter to spare. The support of a section
    /// is that of its ellipse, `c·n + |(a cos, b sin)|`.
    #[test]
    fn a_hull_of_ellipses_has_no_short_edges() {
        for (radius, thickness, bend) in [
            (3.15, 2.0, 1000.0),
            (0.6, 1.0, 300.0),
            (6.0, 6.0, 300.0),
            (12.0, 3.0, 5000.0),
        ] {
            for lean in [
                [0.0, 0.0],
                [0.0001, 0.0],
                [0.003, 0.001],
                [-0.02, 0.01],
                [0.1, 0.6],
            ] {
                for (turn, out) in [(0.0, None), (0.05, None), (0.05, Some([0.0, 300.0]))] {
                    let sections = rod(radius, thickness, lean, bend, turn);
                    let found = ellipse_hull(&sections, out);
                    let about = format!("{radius}, {thickness}, {bend}, {lean:?}, {turn}, {out:?}");
                    let mut points: Vec<Vec2> = Vec::new();
                    let mut last: Option<Vec2> = None;
                    for s in &found {
                        let along = if matches!(s.geometry, SegmentGeometry::Line { .. }) {
                            sample(&s.geometry, 1)
                        } else {
                            drawn(&s.geometry)
                        };
                        let length: f64 =
                            along.windows(2).map(|w| vec2::distance(w[0], w[1])).sum();
                        assert!(length > 0.01, "{about}: {length} of {}", s.name);
                        if let Some(last) = last {
                            assert!(vec2::distance(last, along[0]) < 1e-8, "{about}: {}", s.name);
                        }
                        last = along.last().copied();
                        points.extend(along);
                    }
                    assert!(vec2::distance(points[0], points[points.len() - 1]) < 1e-8);
                    for i in 0..45 {
                        let angle = TAU * f64::from(i) / 45.0;
                        let (sin, cos) = angle.sin_cos();
                        let has = points
                            .iter()
                            .map(|p| p[0] * cos + p[1] * sin)
                            .fold(f64::NEG_INFINITY, f64::max);
                        let needs = sections
                            .iter()
                            .map(|e| {
                                let more = out.map_or(0.0, |o: Vec2| o[0] * cos + o[1] * sin);
                                let (across, along) = (angle - e.rotation).sin_cos();
                                e.center[0] * cos
                                    + e.center[1] * sin
                                    + (e.major * along).hypot(e.minor * across)
                                    + more.max(0.0)
                            })
                            .fold(f64::NEG_INFINITY, f64::max);
                        let spare = has - needs;
                        assert!(
                            (-0.0001..0.01).contains(&spare),
                            "{about}: {spare} at {angle}"
                        );
                    }
                }
            }
        }
    }

    /// Points along an arc, less than 0.0001 mm from it.
    fn drawn(arc: &SegmentGeometry) -> Vec<Vec2> {
        const COUNT: usize = 800;
        match arc {
            SegmentGeometry::Ellipse {
                center,
                major_radius,
                minor_radius,
                rotation,
            } => on_ellipse(
                (*center, *major_radius, *minor_radius, *rotation),
                0.0,
                TAU,
                COUNT,
            ),
            SegmentGeometry::EllipseArc {
                center,
                major_radius,
                minor_radius,
                rotation,
                start_angle,
                end_angle,
            } => on_ellipse(
                (*center, *major_radius, *minor_radius, *rotation),
                *start_angle,
                *end_angle,
                COUNT,
            ),
            other => sample(other, COUNT),
        }
    }

    /// A tube that leans by 0.0107 mm through its rib: the lines between its
    /// two sections are long enough, and the opening is the exact one.
    #[test]
    fn a_hull_whose_edges_are_long_enough_is_exact() {
        let circle = |x: f64| Ellipse {
            center: [x, 0.0],
            major: 6.15,
            minor: 6.15,
            rotation: 0.0,
        };
        let hull = ellipse_hull(&[circle(0.0), circle(0.0107)], None);
        assert_eq!(hull.len(), 4, "{hull:?}");
        let lines: Vec<Vec<Vec2>> = hull
            .iter()
            .filter(|s| matches!(s.geometry, SegmentGeometry::Line { .. }))
            .map(|s| sample(&s.geometry, 1))
            .collect();
        assert_eq!(lines.len(), 2, "{hull:?}");
        for ends in &lines {
            assert!((vec2::distance(ends[0], ends[1]) - 0.0107).abs() < 1e-9);
            for p in ends {
                assert!((p[1].abs() - 6.15).abs() < 1e-9, "{p:?}");
            }
        }
    }

    /// A square of 10 mm whose corners are cut off: the cut that is short
    /// gives the corner back, the one of 1 mm stays.
    #[test]
    fn a_short_edge_goes_and_its_corner_stays() {
        let corners = [
            [0.0, 0.0],
            [10.0, 0.0],
            [10.0, 9.996],
            [9.997, 10.0],
            [1.0, 10.0],
            [0.0, 9.0],
        ];
        let edges = (0..6)
            .map(|i| (i, [corners[i], corners[(i + 1) % 6]]))
            .collect();
        let found = without_short_edges(edges);
        let kept: Vec<usize> = found.iter().map(|(i, _)| *i).collect();
        assert_eq!(kept, [0, 1, 3, 4, 5]);
        for end in [found[1].1[1], found[2].1[0]] {
            assert!(vec2::distance(end, [10.0, 10.0]) < 1e-9, "{end:?}");
        }
    }
}
