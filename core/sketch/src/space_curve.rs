// SPDX-License-Identifier: MIT
//! Curves in space, as Trim, Extend and Break of a 3D sketch need them
//! (mitcad#6979): a point and tangent at a parameter, the nearest point, where
//! two curves meet, and a spline's piece or its extension along an end's
//! tangent. The curves are a 3D sketch's own and its reference curves, in the
//! sketch's local coordinates (millimetres).
//!
//! Two curves in space meet where they come within a given reach of each
//! other ([`meets`]): each pair of near chords of the two gives a start, from
//! which the least distance is found (Gauss-Newton on both parameters, and
//! where the curves run along each other there, a search of the distance
//! along the first). Curves that lie on each other over a length meet
//! nowhere in it, as in a planar sketch: there is no one place to cut.

use std::f64::consts::TAU;

use mitcad_vec3::{add, add_scaled, cross, distance, dot, norm, scale, sub, unit};

use crate::geometry::Nurbs;
use crate::kernel::Curve3;

type V3 = [f64; 3];

/// Chords of a full turn, and of one knot span of a spline.
const TURN_CHORDS: f64 = 72.0;
const SPAN_CHORDS: usize = 12;
/// The sine of the angle between two tangents at or below which the curves
/// run along each other where they meet.
const ALONG: f64 = 1e-3;

/// A curve in space with its parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum SpaceCurve {
    /// From `a` (0) to `b` (1).
    Line {
        a: V3,
        b: V3,
    },
    /// `center + major cos t x + minor sin t y + rise t axis`: a circle, an
    /// ellipse, an arc of either, or with a rise a helix.
    Round {
        center: V3,
        x: V3,
        y: V3,
        axis: V3,
        major: f64,
        minor: f64,
        rise: f64,
        start: f64,
        end: f64,
        closed: bool,
    },
    Spline(SpaceSpline),
}

/// A B-spline in space: its x and y, and its z, as two planar splines on the
/// same knots and weights, so that a knot inserted in both is one inserted in
/// the curve.
#[derive(Debug, Clone, PartialEq)]
pub struct SpaceSpline {
    xy: Nurbs,
    z: Nurbs,
    closed: bool,
}

/// Where two curves meet: their parameters there and how far apart they are.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Meeting {
    pub ta: f64,
    pub tb: f64,
    pub gap: f64,
}

impl SpaceSpline {
    pub fn new(degree: usize, poles: &[V3], weights: &[f64], knots: &[f64]) -> Option<Self> {
        if degree == 0 || poles.len() <= degree || knots.len() != poles.len() + degree + 1 {
            return None;
        }
        // All weights 1: a curve without weights.
        let weights: &[f64] = if weights.iter().all(|w| *w == 1.0) {
            &[]
        } else {
            weights
        };
        let of = |f: fn(&V3) -> [f64; 2]| Nurbs {
            degree,
            control: poles.iter().map(f).collect(),
            weights: weights.to_vec(),
            knots: knots.to_vec(),
        };
        Some(Self::of_parts(
            of(|p| [p[0], p[1]]),
            of(|p| [p[2], 0.0]),
            false,
        ))
    }

    fn of_parts(xy: Nurbs, z: Nurbs, open: bool) -> Self {
        let mut spline = Self {
            xy,
            z,
            closed: false,
        };
        let (lo, hi) = spline.domain();
        let size = spline
            .poles()
            .iter()
            .map(|p| distance(*p, spline.poles()[0]))
            .fold(0.0, f64::max);
        spline.closed =
            !open && distance(spline.eval(lo).0, spline.eval(hi).0) <= 1e-9 * (1.0 + size);
        spline
    }

    pub fn degree(&self) -> usize {
        self.xy.degree
    }

    pub fn poles(&self) -> Vec<V3> {
        self.xy
            .control
            .iter()
            .zip(&self.z.control)
            .map(|(a, b)| [a[0], a[1], b[0]])
            .collect()
    }

    pub fn weights(&self) -> &[f64] {
        &self.xy.weights
    }

    pub fn knots(&self) -> &[f64] {
        &self.xy.knots
    }

    fn domain(&self) -> (f64, f64) {
        self.xy.domain()
    }

    fn eval(&self, t: f64) -> (V3, V3) {
        let ([p, d, _], [q, e, _]) = (self.xy.eval(t), self.z.eval(t));
        ([p[0], p[1], q[0]], [d[0], d[1], e[0]])
    }

    /// The piece from `t0` to `t1`, exactly on the curve; of a closed one
    /// with `t1` before `t0` the piece across its seam. None for a piece of
    /// no length.
    pub fn piece(&self, t0: f64, t1: f64) -> Option<Self> {
        let of = |n: &Nurbs| {
            if t1 < t0 {
                n.piece_around(t0, t1)
            } else {
                n.piece(t0, t1)
            }
        };
        Some(Self::of_parts(of(&self.xy)?, of(&self.z)?, true))
    }

    /// The curve run the other way.
    fn turned(&self) -> Self {
        let (first, last) = (self.xy.knots[0], self.xy.knots[self.xy.knots.len() - 1]);
        let of = |n: &Nurbs| Nurbs {
            degree: n.degree,
            control: n.control.iter().rev().copied().collect(),
            weights: n.weights.iter().rev().copied().collect(),
            knots: n.knots.iter().rev().map(|k| first + last - k).collect(),
        };
        Self {
            xy: of(&self.xy),
            z: of(&self.z),
            closed: self.closed,
        }
    }

    /// The curve with a straight piece from its end (its start with
    /// `at_start`) to `to`, which lies along the end's tangent: the curve
    /// itself unchanged, the joint smooth. The straight piece is run through
    /// at the speed the curve ends with, so a curve without weights needs no
    /// pole at the joint and stays smooth there when it is dragged; one with
    /// weights keeps its old end as a pole.
    pub fn with_line(&self, at_start: bool, to: V3) -> Option<Self> {
        if at_start {
            return Some(self.turned().with_line(false, to)?.turned());
        }
        let (lo, hi) = self.domain();
        // Clamped at both ends, whatever its knots were.
        let whole = self.piece(lo, hi)?;
        let p = whole.degree();
        let (end, speed) = whole.eval(hi);
        let (length, speed) = (distance(end, to), norm(speed));
        if speed <= 0.0 || length <= 0.0 {
            return None;
        }
        let far = hi + length / speed;
        let rational = !whole.weights().is_empty();
        let mut poles = whole.poles();
        let mut weights = whole.weights().to_vec();
        let mut knots = whole.knots()[..whole.knots().len() - 1].to_vec();
        if !rational {
            poles.pop();
            knots.pop();
        }
        let last = weights.last().copied();
        for i in 1..=p {
            poles.push(add_scaled(end, sub(to, end), i as f64 / p as f64));
            weights.extend(last);
        }
        knots.extend(std::iter::repeat_n(far, p + 1));
        Self::new(p, &poles, &weights, &knots)
    }
}

impl SpaceCurve {
    /// A model curve; None for a point and for a spline whose knots do not
    /// fit its poles.
    pub fn of(curve: &Curve3) -> Option<Self> {
        Some(match curve {
            Curve3::Point(_) => return None,
            Curve3::Line { start, end } => Self::Line { a: *start, b: *end },
            Curve3::Conic {
                center,
                normal,
                x_axis,
                major,
                minor,
                start,
                end,
                closed,
            } => Self::Round {
                center: *center,
                x: *x_axis,
                y: cross(*normal, *x_axis),
                axis: *normal,
                major: *major,
                minor: *minor,
                rise: 0.0,
                start: *start,
                end: if *closed { *start + TAU } else { *end },
                closed: *closed,
            },
            Curve3::Helix {
                center,
                axis,
                x_axis,
                radius,
                pitch,
                start,
                end,
            } => Self::Round {
                center: *center,
                x: *x_axis,
                y: cross(*axis, *x_axis),
                axis: *axis,
                major: *radius,
                minor: *radius,
                rise: pitch / TAU,
                start: *start,
                end: *end,
                closed: false,
            },
            Curve3::BSpline {
                degree,
                poles,
                weights,
                knots,
            } => Self::Spline(SpaceSpline::new(*degree as usize, poles, weights, knots)?),
        })
    }

    pub fn domain(&self) -> (f64, f64) {
        match self {
            Self::Line { .. } => (0.0, 1.0),
            Self::Round { start, end, .. } => (*start, *end),
            Self::Spline(s) => s.domain(),
        }
    }

    pub fn is_closed(&self) -> bool {
        match self {
            Self::Line { .. } => false,
            Self::Round { closed, .. } => *closed,
            Self::Spline(s) => s.closed,
        }
    }

    /// The point at `t` and the derivative there.
    pub fn eval(&self, t: f64) -> (V3, V3) {
        match self {
            Self::Line { a, b } => (add_scaled(*a, sub(*b, *a), t), sub(*b, *a)),
            Self::Round {
                center,
                x,
                y,
                axis,
                major,
                minor,
                rise,
                ..
            } => {
                let (s, c) = t.sin_cos();
                let at =
                    |u: f64, v: f64, w: f64| add(add(scale(*x, u), scale(*y, v)), scale(*axis, w));
                (
                    add(*center, at(major * c, minor * s, rise * t)),
                    at(-major * s, minor * c, *rise),
                )
            }
            Self::Spline(s) => s.eval(t),
        }
    }

    pub fn point(&self, t: f64) -> V3 {
        self.eval(t).0
    }

    /// Whether its parameter may run past its range (a full circle or
    /// ellipse).
    fn is_periodic(&self) -> bool {
        matches!(self, Self::Round { closed: true, .. })
    }

    /// A parameter of a full circle or ellipse in its range.
    pub fn wrap(&self, t: f64) -> f64 {
        if self.is_periodic() {
            let (lo, _) = self.domain();
            lo + (t - lo).rem_euclid(TAU)
        } else {
            t
        }
    }

    /// Parameters along the curve, both ends included.
    pub fn params(&self) -> Vec<f64> {
        let (lo, hi) = self.domain();
        let even = |n: usize| -> Vec<f64> {
            (0..=n)
                .map(|i| lo + (hi - lo) * i as f64 / n as f64)
                .collect()
        };
        match self {
            Self::Line { .. } => vec![lo, hi],
            Self::Round { .. } => {
                even((((hi - lo) / TAU * TURN_CHORDS).ceil() as usize).clamp(4, 4096))
            }
            Self::Spline(s) => {
                let mut stops = vec![lo];
                for k in s.knots() {
                    if *k > stops[stops.len() - 1] && *k <= hi {
                        stops.push(*k);
                    }
                }
                if stops.len() < 2 {
                    return even(SPAN_CHORDS);
                }
                let n = SPAN_CHORDS.max(s.degree() * 4);
                let mut out = vec![lo];
                for w in stops.windows(2) {
                    out.extend((1..=n).map(|i| w[0] + (w[1] - w[0]) * i as f64 / n as f64));
                }
                out
            }
        }
    }

    /// Points along the curve from `t0` on to `t1`; of a closed one with
    /// `t1` before `t0` across its seam.
    pub fn points_between(&self, t0: f64, t1: f64) -> Vec<V3> {
        let params = self.params();
        let mut ts = vec![t0];
        if t1 < t0 && self.is_closed() {
            ts.extend(params.iter().copied().filter(|t| *t > t0));
            ts.extend(params.iter().copied().filter(|t| *t < t1));
        } else {
            ts.extend(params.iter().copied().filter(|t| *t > t0 && *t < t1));
        }
        ts.push(t1);
        ts.into_iter().map(|t| self.point(t)).collect()
    }

    /// Its length, by chords.
    pub fn length(&self) -> f64 {
        let points: Vec<V3> = self.params().into_iter().map(|t| self.point(t)).collect();
        points.windows(2).map(|w| distance(w[0], w[1])).sum()
    }

    /// The nearest point between `lo` and `hi`: its parameter and distance.
    fn closest_between(&self, p: V3, lo: f64, hi: f64) -> (f64, f64) {
        let d = |t: f64| distance(self.point(t), p);
        let mut t = least(&d, lo, hi);
        // The last digits of the parameter, which the distance hides.
        for _ in 0..8 {
            let (at, along) = self.eval(t);
            let square = dot(along, along);
            if square <= 0.0 {
                break;
            }
            let next = (t + dot(along, sub(p, at)) / square).clamp(lo, hi);
            if d(next) > d(t) {
                break;
            }
            t = next;
        }
        (t, d(t))
    }

    /// The nearest point of the curve: its parameter and distance.
    pub fn closest(&self, p: V3) -> (f64, f64) {
        if let Self::Line { a, b } = self {
            let along = sub(*b, *a);
            let square = dot(along, along);
            let t = if square > 0.0 {
                (dot(sub(p, *a), along) / square).clamp(0.0, 1.0)
            } else {
                0.0
            };
            return (t, distance(self.point(t), p));
        }
        let ts = self.params();
        let ds: Vec<f64> = ts.iter().map(|t| distance(self.point(*t), p)).collect();
        let mut best: Option<(f64, f64)> = None;
        let last = ts.len() - 1;
        for i in 0..=last {
            // Each sample no farther than its neighbours starts a search.
            let before = if i == 0 { f64::INFINITY } else { ds[i - 1] };
            let after = if i == last { f64::INFINITY } else { ds[i + 1] };
            if ds[i] > before || ds[i] > after {
                continue;
            }
            let step = (ts[1] - ts[0]).abs();
            let from = if i > 0 {
                ts[i - 1]
            } else if self.is_periodic() {
                ts[0] - step
            } else {
                ts[0]
            };
            let to = if i < last {
                ts[i + 1]
            } else if self.is_periodic() {
                ts[last] + step
            } else {
                ts[last]
            };
            let found = self.closest_between(p, from, to);
            if best.is_none_or(|b| found.1 < b.1) {
                best = Some(found);
            }
        }
        let (t, gap) = best.unwrap_or((ts[0], ds[0]));
        (self.wrap(t), gap)
    }

    /// Whether `t` is at an end of an open curve, within `reach` of it.
    pub fn at_end(&self, t: f64, reach: f64) -> bool {
        if self.is_closed() {
            return false;
        }
        let (lo, hi) = self.domain();
        let p = self.point(t);
        // By the parameter too: a curve may pass its own end again.
        let near =
            |end: f64| distance(p, self.point(end)) <= reach && (t - end).abs() <= 0.01 * (hi - lo);
        near(lo) || near(hi)
    }
}

/// Where `d` is least between `lo` and `hi`, by golden sections.
fn least(d: &dyn Fn(f64) -> f64, lo: f64, hi: f64) -> f64 {
    let (mut a, mut b) = (lo, hi);
    let g = 0.5 * (5f64.sqrt() - 1.0);
    let (mut c, mut e) = (b - g * (b - a), a + g * (b - a));
    let (mut dc, mut de) = (d(c), d(e));
    for _ in 0..60 {
        if dc < de {
            b = e;
            e = c;
            de = dc;
            c = b - g * (b - a);
            dc = d(c);
        } else {
            a = c;
            c = e;
            dc = de;
            e = a + g * (b - a);
            de = d(e);
        }
    }
    [lo, 0.5 * (a + b), hi]
        .into_iter()
        .min_by(|x, y| d(*x).total_cmp(&d(*y)))
        .unwrap_or(lo)
}

/// A chord of a curve, and how far the curve may leave it.
struct Chord {
    t: [f64; 2],
    p: [V3; 2],
    bulge: f64,
}

fn chords(curve: &SpaceCurve) -> Vec<Chord> {
    let ts = curve.params();
    ts.windows(2)
        .map(|w| {
            let p = [curve.point(w[0]), curve.point(w[1])];
            let middle = curve.point(0.5 * (w[0] + w[1]));
            let half = scale(add(p[0], p[1]), 0.5);
            Chord {
                t: [w[0], w[1]],
                p,
                bulge: 2.0 * distance(middle, half),
            }
        })
        .collect()
}

/// The nearest places of two segments, as fractions along them, and how far
/// apart they are there.
fn segments(a: &[V3; 2], b: &[V3; 2]) -> (f64, f64, f64) {
    let (u, v, w) = (sub(a[1], a[0]), sub(b[1], b[0]), sub(a[0], b[0]));
    let (uu, uv, vv) = (dot(u, u), dot(u, v), dot(v, v));
    let (uw, vw) = (dot(u, w), dot(v, w));
    let det = uu * vv - uv * uv;
    let on_b = |s: f64| {
        if vv > 0.0 {
            ((s * uv + vw) / vv).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let on_a = |t: f64| {
        if uu > 0.0 {
            ((t * uv - uw) / uu).clamp(0.0, 1.0)
        } else {
            0.0
        }
    };
    let s = if det > 1e-14 * uu * vv {
        ((uv * vw - vv * uw) / det).clamp(0.0, 1.0)
    } else {
        0.5
    };
    let t = on_b(s);
    let s = on_a(t);
    let t = on_b(s);
    let gap = distance(add_scaled(a[0], u, s), add_scaled(b[0], v, t));
    (s, t, gap)
}

/// The least distance of two curves near the parameters `s` and `t`, each
/// kept in its range.
fn nearest(
    a: &SpaceCurve,
    b: &SpaceCurve,
    (mut s, mut t): (f64, f64),
    in_a: (f64, f64),
    in_b: (f64, f64),
    reach: f64,
) -> Meeting {
    for _ in 0..50 {
        let ((pa, da), (pb, db)) = (a.eval(s), b.eval(t));
        let r = sub(pa, pb);
        let (aa, bb, ab) = (dot(da, da), dot(db, db), dot(da, db));
        let det = aa * bb - ab * ab;
        if det <= 1e-13 * aa * bb {
            break; // side by side: no one crossing of the tangents
        }
        let (ar, br) = (dot(da, r), dot(db, r));
        let next_s = (s + (ab * br - bb * ar) / det).clamp(in_a.0, in_a.1);
        let next_t = (t + (aa * br - ab * ar) / det).clamp(in_b.0, in_b.1);
        let moved = (next_s - s).abs() * aa.sqrt() + (next_t - t).abs() * bb.sqrt();
        (s, t) = (next_s, next_t);
        if moved <= 1e-13 {
            break;
        }
    }
    let gap = distance(a.point(s), b.point(t));
    if gap <= reach {
        return Meeting { ta: s, tb: t, gap };
    }
    // Curves that touch, or run along each other: the distance along `a`.
    let to_b = |s: f64| b.closest_between(a.point(s), in_b.0, in_b.1);
    let s = least(&|s| to_b(s).1, in_a.0, in_a.1);
    let (t, gap) = to_b(s);
    Meeting { ta: s, tb: t, gap }
}

/// Where `a` and `b` meet: the places where they come within `reach` of each
/// other, in order along `a`, each once. Curves that lie on each other over a
/// length meet nowhere in it.
pub fn meets(a: &SpaceCurve, b: &SpaceCurve, reach: f64) -> Vec<Meeting> {
    let (of_a, of_b) = (chords(a), chords(b));
    let widened = |curve: &SpaceCurve, t: [f64; 2]| {
        let (lo, hi) = curve.domain();
        let step = t[1] - t[0];
        if curve.is_periodic() {
            (t[0] - step, t[1] + step)
        } else {
            ((t[0] - step).max(lo), (t[1] + step).min(hi))
        }
    };
    let mut found: Vec<Meeting> = Vec::new();
    for ca in &of_a {
        for cb in &of_b {
            let room = ca.bulge + cb.bulge + reach;
            let apart = (0..3).any(|k| {
                ca.p[0][k].min(ca.p[1][k]) - room > cb.p[0][k].max(cb.p[1][k])
                    || cb.p[0][k].min(cb.p[1][k]) - room > ca.p[0][k].max(ca.p[1][k])
            });
            if apart {
                continue;
            }
            let (s, t, gap) = segments(&ca.p, &cb.p);
            if gap > room {
                continue;
            }
            let start = (
                ca.t[0] + (ca.t[1] - ca.t[0]) * s,
                cb.t[0] + (cb.t[1] - cb.t[0]) * t,
            );
            let hit = nearest(a, b, start, widened(a, ca.t), widened(b, cb.t), reach);
            if hit.gap <= reach {
                found.push(Meeting {
                    ta: a.wrap(hit.ta),
                    tb: b.wrap(hit.tb),
                    gap: hit.gap,
                });
            }
        }
    }
    found.sort_by(|x, y| x.ta.total_cmp(&y.ta));
    // One place found from several chords, and a touch found as two places
    // with all between them within reach, is one meeting.
    let joined = |x: &Meeting, y: &Meeting| {
        let (from, to) = (a.point(x.ta), a.point(y.ta));
        distance(from, to) <= 10.0 * reach
            || (y.ta >= x.ta && b.closest(a.point(0.5 * (x.ta + y.ta))).1 <= reach)
    };
    let mut groups: Vec<Vec<Meeting>> = Vec::new();
    for hit in found {
        match groups.last_mut() {
            Some(group) if joined(&group[group.len() - 1], &hit) => group.push(hit),
            _ => groups.push(vec![hit]),
        }
    }
    if a.is_closed()
        && groups.len() > 1
        && let (Some(first), Some(last)) = (
            groups[0].first().copied(),
            groups[groups.len() - 1].last().copied(),
        )
        && distance(a.point(first.ta), a.point(last.ta)) <= 10.0 * reach
        && let Some(across) = groups.pop()
    {
        groups[0].extend(across);
    }
    let step = 0.01 * a.length().min(b.length());
    groups
        .into_iter()
        .filter(|group| !lie_together(a, b, &group[group.len() / 2], step, reach))
        .filter_map(|group| group.into_iter().min_by(|x, y| x.gap.total_cmp(&y.gap)))
        .collect()
}

/// Whether the curves lie on each other to a side of a meeting, `step`
/// millimetres along `a`.
fn lie_together(a: &SpaceCurve, b: &SpaceCurve, hit: &Meeting, step: f64, reach: f64) -> bool {
    let (da, db) = (a.eval(hit.ta).1, b.eval(hit.tb).1);
    let (Some(ua), Some(ub)) = (unit(da), unit(db)) else {
        return false;
    };
    if norm(cross(ua, ub)) > ALONG {
        return false;
    }
    let (lo, hi) = a.domain();
    let aside = step / norm(da);
    [hit.ta - aside, hit.ta + aside]
        .into_iter()
        .filter(|t| a.is_periodic() || (*t >= lo && *t <= hi))
        .any(|t| b.closest(a.point(t)).1 <= reach)
}
