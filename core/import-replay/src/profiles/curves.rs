// SPDX-License-Identifier: MIT
//! The file's sketch curves as [`super`] needs them: points along a curve,
//! where two curves meet, the pieces a curve is cut into and the
//! even-odd test of a point against pieces.
//!
//! Lines, arcs and circles are exact. Ellipses and elliptical arcs are
//! exact for the ray test and the parameter of a point, and meet other
//! curves numerically; splines (NURBS) are numeric throughout: curves are
//! flattened to polylines to find where they meet, and every meeting point
//! is then refined on the curves themselves (Newton's method in both
//! parameters), so that the pieces are cut where the curves really meet
//! and numbered along the curve's parameter as the file numbers them.

use std::f64::consts::TAU;

use mitcad_dump::Geometry;
use mitcad_vec3::vec2::distance as dist;
use mitcad_vec3::vec2::{cross, dot, sub};

/// Distances (cm) within which curves meet.
pub(super) const TOL: f64 = 2e-5;

/// A direction for the even-odd ray, unlikely to pass a vertex.
const RAY_ANGLE: f64 = 0.813_771_9;

pub(super) type P = [f64; 2];

/// A NURBS curve of the sketch: its domain is `[knots[degree],
/// knots[poles - degree - 1 + degree]]`, the span the curve is defined on.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Spline {
    degree: usize,
    knots: Vec<f64>,
    poles: Vec<P>,
    /// Empty for a non-rational curve.
    weights: Vec<f64>,
    lo: f64,
    hi: f64,
    /// The curve ends where it starts (and is not a point).
    closed: bool,
}

impl Spline {
    fn of(g: &Geometry) -> Option<Spline> {
        let n = g.nurbs.as_ref()?;
        let degree = n["degree"].as_u64()? as usize;
        let knots: Vec<f64> = n["knots"]
            .as_array()?
            .iter()
            .map(|v| v.as_f64())
            .collect::<Option<_>>()?;
        let poles: Vec<P> = n["controlPoints"]
            .as_array()?
            .iter()
            .map(|p| {
                let v = p.as_array()?;
                let (x, y) = (v.first()?.as_f64()?, v.get(1)?.as_f64()?);
                // A spline out of the sketch's plane (a 3D sketch) is no
                // curve of the profiles.
                if v.get(2)
                    .and_then(|z| z.as_f64())
                    .is_some_and(|z| z.abs() > 1e-6)
                {
                    return None;
                }
                Some([x, y])
            })
            .collect::<Option<_>>()?;
        let weights: Vec<f64> = if n["isRational"] == true {
            n["weights"]
                .as_array()?
                .iter()
                .map(|v| v.as_f64())
                .collect::<Option<_>>()?
        } else {
            Vec::new()
        };
        if degree == 0
            || poles.len() <= degree
            || knots.len() != poles.len() + degree + 1
            || (!weights.is_empty() && weights.len() != poles.len())
            || weights.iter().any(|w| *w <= 0.0)
            || knots.windows(2).any(|w| w[1] < w[0])
        {
            return None;
        }
        let (lo, hi) = (knots[degree], knots[poles.len()]);
        if hi <= lo {
            return None;
        }
        let mut s = Spline {
            degree,
            knots,
            poles,
            weights,
            lo,
            hi,
            closed: false,
        };
        s.closed =
            dist(s.point(0.0), s.point(1.0)) < TOL && dist(s.point(0.0), s.point(0.5)) > 10.0 * TOL;
        Some(s)
    }

    /// The point at `t` of [0, 1] along the domain.
    fn point(&self, t: f64) -> P {
        let p = self.degree;
        let n = self.poles.len();
        let u = self.lo + t.clamp(0.0, 1.0) * (self.hi - self.lo);
        let mut i = p;
        while i + 1 < n && self.knots[i + 1] <= u {
            i += 1;
        }
        // The basis functions of the span (Cox-de Boor).
        let mut basis = vec![0.0; p + 1];
        let mut left = vec![0.0; p + 1];
        let mut right = vec![0.0; p + 1];
        basis[0] = 1.0;
        for j in 1..=p {
            left[j] = u - self.knots[i + 1 - j];
            right[j] = self.knots[i + j] - u;
            let mut saved = 0.0;
            for r in 0..j {
                let den = right[r + 1] + left[j - r];
                let temp = if den.abs() < 1e-300 {
                    0.0
                } else {
                    basis[r] / den
                };
                basis[r] = saved + right[r + 1] * temp;
                saved = left[j - r] * temp;
            }
            basis[j] = saved;
        }
        let (mut x, mut y, mut w) = (0.0, 0.0, 0.0);
        for (j, b) in basis.iter().enumerate() {
            let k = i - p + j;
            let c = b * self.weights.get(k).copied().unwrap_or(1.0);
            x += c * self.poles[k][0];
            y += c * self.poles[k][1];
            w += c;
        }
        [x / w, y / w]
    }

    /// Flattening points: enough for the pieces' crossings to be found.
    fn samples(&self) -> usize {
        let spans = self.knots.windows(2).filter(|w| w[1] > w[0]).count().max(1);
        (spans * 48).clamp(128, 4096)
    }
}

/// A curve of the file's sketch, parameterised over [0, 1].
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Curve {
    Line {
        s: P,
        e: P,
    },
    /// An arc or circle: the angle from `reference` towards `perp`, from
    /// `a0` to `a1`.
    Round {
        c: P,
        r: f64,
        reference: P,
        perp: P,
        a0: f64,
        a1: f64,
        circle: bool,
    },
    /// An ellipse or elliptical arc: `c + a cos(t) u + b sin(t) v` for the
    /// angle `t` from `a0` to `a1` (a whole ellipse from its major axis).
    Ellipse {
        c: P,
        u: P,
        v: P,
        a: f64,
        b: f64,
        a0: f64,
        a1: f64,
        closed: bool,
    },
    Spline(Spline),
}

impl Curve {
    /// A curve of the file's geometry (sketch space, cm); None for a kind
    /// the profiles do not follow.
    pub(super) fn of(g: &Geometry) -> Option<Curve> {
        let two = |v: Option<[f64; 3]>| v.map(|v| [v[0], v[1]]);
        match g.geometry_type.as_deref()? {
            "Line3D" => Some(Curve::Line {
                s: two(g.start_point)?,
                e: two(g.end_point)?,
            }),
            t @ ("Arc3D" | "Circle3D") => {
                let c = two(g.center)?;
                let r = g.radius.filter(|r| *r > 1e-12)?;
                let sign = if g.normal.map_or(1.0, |n| n[2]) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let circle = t == "Circle3D";
                let (reference, a0, a1) = if circle {
                    ([1.0, 0.0], 0.0, TAU)
                } else {
                    (two(g.reference_vector)?, g.start_angle?, g.end_angle?)
                };
                Some(Curve::Round {
                    c,
                    r,
                    reference,
                    perp: [-reference[1] * sign, reference[0] * sign],
                    a0,
                    a1,
                    circle,
                })
            }
            t @ ("Ellipse3D" | "EllipticalArc3D") => {
                let c = two(g.center)?;
                let a = g.major_radius.filter(|r| *r > 1e-12)?;
                let b = g.minor_radius.filter(|r| *r > 1e-12)?;
                let major = two(g.major_axis)?;
                let len = major[0].hypot(major[1]);
                if len < 1e-12 {
                    return None;
                }
                let u = [major[0] / len, major[1] / len];
                let sign = if g.normal.map_or(1.0, |n| n[2]) >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                let v = [-u[1] * sign, u[0] * sign];
                let closed = t == "Ellipse3D";
                let (a0, a1) = if closed {
                    (0.0, TAU)
                } else {
                    let (a0, mut a1) = (g.start_angle?, g.end_angle?);
                    while a1 <= a0 {
                        a1 += TAU;
                    }
                    (a0, a1.min(a0 + TAU))
                };
                Some(Curve::Ellipse {
                    c,
                    u,
                    v,
                    a,
                    b,
                    a0,
                    a1,
                    closed: closed || (a1 - a0 - TAU).abs() < 1e-9,
                })
            }
            "NurbsCurve3D" => Spline::of(g).map(Curve::Spline),
            _ => None,
        }
    }

    pub(super) fn point(&self, t: f64) -> P {
        match self {
            Curve::Line { s, e } => [s[0] + t * (e[0] - s[0]), s[1] + t * (e[1] - s[1])],
            Curve::Round {
                c,
                r,
                reference,
                perp,
                a0,
                a1,
                ..
            } => {
                let a = a0 + t * (a1 - a0);
                let (cos, sin) = (a.cos(), a.sin());
                [
                    c[0] + r * (cos * reference[0] + sin * perp[0]),
                    c[1] + r * (cos * reference[1] + sin * perp[1]),
                ]
            }
            Curve::Ellipse {
                c,
                u,
                v,
                a,
                b,
                a0,
                a1,
                ..
            } => {
                let t = a0 + t * (a1 - a0);
                let (x, y) = (a * t.cos(), b * t.sin());
                [c[0] + x * u[0] + y * v[0], c[1] + x * u[1] + y * v[1]]
            }
            Curve::Spline(s) => s.point(t),
        }
    }

    /// The parameter of a point on the curve (of the nearest point when it
    /// is not exactly on it).
    pub(super) fn param(&self, p: P) -> f64 {
        match self {
            Curve::Line { s, e } => {
                let d = sub(*e, *s);
                dot(sub(p, *s), d) / dot(d, d)
            }
            Curve::Round {
                c,
                r,
                reference,
                perp,
                a0,
                a1,
                circle,
            } => {
                let v = sub(p, *c);
                let mut a = (dot(v, *perp).atan2(dot(v, *reference)) - a0).rem_euclid(TAU);
                if !circle && a > TAU - TOL / r {
                    a -= TAU;
                }
                a / (a1 - a0)
            }
            Curve::Ellipse {
                c,
                u,
                v,
                a,
                b,
                a0,
                a1,
                closed,
            } => {
                let w = sub(p, *c);
                let mut t = ((dot(w, *v) / b).atan2(dot(w, *u) / a) - a0).rem_euclid(TAU);
                if !closed && t > TAU - TOL / a.min(*b) {
                    t -= TAU;
                }
                t / (a1 - a0)
            }
            Curve::Spline(_) => self.nearest(p),
        }
    }

    /// The parameter of the point of a numeric curve nearest to `p`.
    fn nearest(&self, p: P) -> f64 {
        let n = self.sample_count();
        let mut best = (f64::INFINITY, 0usize);
        for i in 0..=n {
            let d = dist(self.point(i as f64 / n as f64), p);
            if d < best.0 {
                best = (d, i);
            }
        }
        let mut lo = (best.1.saturating_sub(1)) as f64 / n as f64;
        let mut hi = ((best.1 + 1).min(n)) as f64 / n as f64;
        // Golden-section search for the nearest point within the two
        // neighbouring samples.
        let phi = 0.618_033_988_749_894_9;
        let (mut x1, mut x2) = (hi - phi * (hi - lo), lo + phi * (hi - lo));
        let (mut f1, mut f2) = (dist(self.point(x1), p), dist(self.point(x2), p));
        for _ in 0..60 {
            if f1 < f2 {
                hi = x2;
                x2 = x1;
                f2 = f1;
                x1 = hi - phi * (hi - lo);
                f1 = dist(self.point(x1), p);
            } else {
                lo = x1;
                x1 = x2;
                f1 = f2;
                x2 = lo + phi * (hi - lo);
                f2 = dist(self.point(x2), p);
            }
        }
        let t = 0.5 * (lo + hi);
        // A closed curve's end is its start.
        if self.is_closed() && t > 1.0 - 1e-12 {
            0.0
        } else {
            t
        }
    }

    /// How many segments a numeric curve is flattened to.
    fn sample_count(&self) -> usize {
        match self {
            Curve::Line { .. } => 1,
            Curve::Round { a0, a1, .. } => {
                (((a1 - a0).abs() / TAU * 360.0).ceil() as usize).clamp(8, 360)
            }
            Curve::Ellipse { a0, a1, .. } => {
                (((a1 - a0).abs() / TAU * 360.0).ceil() as usize).clamp(8, 360)
            }
            Curve::Spline(s) => s.samples(),
        }
    }

    fn samples(&self) -> Vec<(f64, P)> {
        let n = self.sample_count();
        (0..=n)
            .map(|i| {
                let t = i as f64 / n as f64;
                (t, self.point(t))
            })
            .collect()
    }

    pub(super) fn length(&self) -> f64 {
        match self {
            Curve::Line { s, e } => dist(*s, *e).max(1e-9),
            Curve::Round { r, a0, a1, .. } => (r * (a1 - a0).abs()).max(1e-9),
            _ => self
                .samples()
                .windows(2)
                .map(|w| dist(w[0].1, w[1].1))
                .sum::<f64>()
                .max(1e-9),
        }
    }

    /// An ellipse or spline, whose meetings with other curves are found
    /// numerically.
    pub(super) fn is_numeric(&self) -> bool {
        matches!(self, Curve::Ellipse { .. } | Curve::Spline(_))
    }

    /// A curve that closes on itself (its pieces are numbered from the
    /// piece that holds its start).
    pub(super) fn is_closed(&self) -> bool {
        match self {
            Curve::Round { circle, .. } => *circle,
            Curve::Ellipse { closed, .. } => *closed,
            Curve::Spline(s) => s.closed,
            Curve::Line { .. } => false,
        }
    }

    fn contains(&self, t: f64) -> bool {
        if self.is_closed() {
            return true;
        }
        let tol = TOL / self.length();
        (-tol..=1.0 + tol).contains(&t)
    }

    fn ends(&self) -> Vec<P> {
        if self.is_closed() {
            return Vec::new();
        }
        match self {
            Curve::Line { s, e } => vec![*s, *e],
            _ => vec![self.point(0.0), self.point(1.0)],
        }
    }

    /// Whether `p` lies on the curve (within [`TOL`]).
    fn passes(&self, p: P) -> bool {
        let t = self.param(p);
        self.contains(t) && dist(self.point(t.clamp(0.0, 1.0)), p) < 2.0 * TOL
    }

    /// The curve's bounding box.
    fn bounds(&self, samples: &[(f64, P)]) -> [P; 2] {
        let _ = self;
        let mut lo = [f64::INFINITY; 2];
        let mut hi = [f64::NEG_INFINITY; 2];
        for (_, p) in samples {
            for k in 0..2 {
                lo[k] = lo[k].min(p[k]);
                hi[k] = hi[k].max(p[k]);
            }
        }
        [lo, hi]
    }
}

/// Where a line meets a circle (centre `c`, radius `r`), within the line.
fn line_circle(s: P, e: P, c: P, r: f64) -> Vec<P> {
    let d = sub(e, s);
    let a = dot(d, d);
    let len = a.sqrt();
    let t0 = -dot(sub(s, c), d) / a;
    let at = |t: f64| [s[0] + t * d[0], s[1] + t * d[1]];
    let foot = at(t0);
    let gap = dist(foot, c);
    if gap > r + TOL {
        return Vec::new();
    }
    let h2 = r * r - gap * gap;
    let h = if h2 > 0.0 { h2.sqrt() } else { 0.0 };
    let ts = if h < 3.0 * TOL || r - gap < TOL {
        vec![t0]
    } else {
        vec![t0 - h / len, t0 + h / len]
    };
    ts.into_iter()
        .filter(|t| (-TOL / len..=1.0 + TOL / len).contains(t))
        .map(at)
        .collect()
}

/// Where segments `p0p1` and `q0q1` cross: the parameters along each.
fn segments_cross(p0: P, p1: P, q0: P, q1: P) -> Option<(f64, f64)> {
    let (d1, d2) = (sub(p1, p0), sub(q1, q0));
    let den = cross(d1, d2);
    if den.abs() < 1e-14 * (d1[0].hypot(d1[1]) * d2[0].hypot(d2[1])).max(1e-300) {
        return None;
    }
    let w = sub(q0, p0);
    let t = cross(w, d2) / den;
    let u = cross(w, d1) / den;
    let eps = 1e-9;
    ((-eps..=1.0 + eps).contains(&t) && (-eps..=1.0 + eps).contains(&u)).then_some((t, u))
}

/// Refines a crossing of two curves, near the parameters `ta` and `tb`, by
/// Newton's method on the difference of the two points.
fn refine(a: &Curve, b: &Curve, mut ta: f64, mut tb: f64) -> (f64, f64) {
    let h = 1e-6;
    let wrap = |t: f64, c: &Curve| {
        if c.is_closed() {
            t.rem_euclid(1.0)
        } else {
            t.clamp(0.0, 1.0)
        }
    };
    for _ in 0..30 {
        let f = sub(a.point(wrap(ta, a)), b.point(wrap(tb, b)));
        if f[0].hypot(f[1]) < 1e-12 {
            break;
        }
        let da = {
            let (t0, t1) = (
                (ta - h).max(if a.is_closed() { f64::MIN } else { 0.0 }),
                ta + h,
            );
            let (p0, p1) = (a.point(wrap(t0, a)), a.point(wrap(t1, a)));
            [(p1[0] - p0[0]) / (t1 - t0), (p1[1] - p0[1]) / (t1 - t0)]
        };
        let db = {
            let (t0, t1) = (
                (tb - h).max(if b.is_closed() { f64::MIN } else { 0.0 }),
                tb + h,
            );
            let (p0, p1) = (b.point(wrap(t0, b)), b.point(wrap(t1, b)));
            [(p1[0] - p0[0]) / (t1 - t0), (p1[1] - p0[1]) / (t1 - t0)]
        };
        // da * dta - db * dtb = -f
        let den = cross(da, [-db[0], -db[1]]);
        if den.abs() < 1e-18 {
            break;
        }
        let rhs = [-f[0], -f[1]];
        let dta = cross(rhs, [-db[0], -db[1]]) / den;
        let dtb = cross(da, rhs) / den;
        ta += dta;
        tb += dtb;
        if dta.abs() < 1e-14 && dtb.abs() < 1e-14 {
            break;
        }
    }
    (wrap(ta, a), wrap(tb, b))
}

/// Where two curves meet, when one is an ellipse or spline: found on the
/// curves flattened to polylines, refined on the curves, and the ends of
/// either curve that lie on the other.
fn crossings_numeric(a: &Curve, b: &Curve) -> Vec<P> {
    let (sa, sb) = (a.samples(), b.samples());
    let (ba, bb) = (a.bounds(&sa), b.bounds(&sb));
    let mut out = Vec::new();
    let margin = 1e-3 + 10.0 * TOL;
    let disjoint = (0..2).any(|k| ba[1][k] + margin < bb[0][k] || bb[1][k] + margin < ba[0][k]);
    if disjoint {
        return out;
    }
    for wa in sa.windows(2) {
        let (lo, hi) = (
            [
                wa[0].1[0].min(wa[1].1[0]) - margin,
                wa[0].1[1].min(wa[1].1[1]) - margin,
            ],
            [
                wa[0].1[0].max(wa[1].1[0]) + margin,
                wa[0].1[1].max(wa[1].1[1]) + margin,
            ],
        );
        for wb in sb.windows(2) {
            if wb[0].1[0].max(wb[1].1[0]) < lo[0]
                || wb[0].1[0].min(wb[1].1[0]) > hi[0]
                || wb[0].1[1].max(wb[1].1[1]) < lo[1]
                || wb[0].1[1].min(wb[1].1[1]) > hi[1]
            {
                continue;
            }
            if let Some((fa, fb)) = segments_cross(wa[0].1, wa[1].1, wb[0].1, wb[1].1) {
                let ta = wa[0].0 + fa * (wa[1].0 - wa[0].0);
                let tb = wb[0].0 + fb * (wb[1].0 - wb[0].0);
                let (ta, tb) = refine(a, b, ta, tb);
                let (p, q) = (a.point(ta), b.point(tb));
                if dist(p, q) < 10.0 * TOL {
                    out.push(p);
                }
            }
        }
    }
    out.extend(a.ends().into_iter().filter(|p| b.passes(*p)));
    out.extend(b.ends().into_iter().filter(|p| a.passes(*p)));
    if out.len() > 2 {
        out = overlap_ends(a, b, out);
    }
    out
}

/// Of the meeting points of two curves, those that are no more than the
/// ends of a stretch where they lie on each other: the points inside a
/// stretch of overlap (a spline along an arc) cut nothing the ends of the
/// stretch do not.
fn overlap_ends(a: &Curve, b: &Curve, points: Vec<P>) -> Vec<P> {
    let mut at: Vec<(f64, P)> = points.into_iter().map(|p| (a.param(p), p)).collect();
    at.sort_by(|x, y| x.0.total_cmp(&y.0));
    let tol = TOL / a.length();
    at.dedup_by(|y, x| y.0 - x.0 <= tol);
    // Whether the stretch from point i to the next lies on `b`.
    let on: Vec<bool> = at
        .windows(2)
        .map(|w| b.passes(a.point(0.5 * (w[0].0 + w[1].0))))
        .collect();
    at.iter()
        .enumerate()
        .filter(|(i, _)| !(*i > 0 && on[*i - 1] && on.get(*i).copied().unwrap_or(false)))
        .map(|(_, (_, p))| *p)
        .collect()
}

/// Where two curves meet; the ends of an overlap where they lie on each
/// other.
pub(super) fn crossings(a: &Curve, b: &Curve) -> Vec<P> {
    match (a, b) {
        (Curve::Line { s: s1, e: e1 }, Curve::Line { s: s2, e: e2 }) => {
            let (s1, e1, s2, e2) = (*s1, *e1, *s2, *e2);
            let (d1, d2) = (sub(e1, s1), sub(e2, s2));
            let den = cross(d1, d2);
            let (l1, l2) = (d1[0].hypot(d1[1]), d2[0].hypot(d2[1]));
            if den.abs() < 1e-7 * l1 * l2 {
                if cross(d1, sub(s2, s1)).abs() > TOL * l1 {
                    return Vec::new();
                }
                let mut out: Vec<P> = [s2, e2]
                    .into_iter()
                    .filter(|p| a.contains(a.param(*p)))
                    .collect();
                out.extend([s1, e1].into_iter().filter(|p| b.contains(b.param(*p))));
                return out;
            }
            let t = cross(sub(s2, s1), d2) / den;
            let u = cross(sub(s2, s1), d1) / den;
            if (-TOL / l1..=1.0 + TOL / l1).contains(&t)
                && (-TOL / l2..=1.0 + TOL / l2).contains(&u)
            {
                vec![a.point(t)]
            } else {
                Vec::new()
            }
        }
        (Curve::Line { s, e }, Curve::Round { c, r, .. }) => line_circle(*s, *e, *c, *r)
            .into_iter()
            .filter(|p| b.contains(b.param(*p)))
            .collect(),
        (Curve::Round { .. }, Curve::Line { .. }) => crossings(b, a),
        (Curve::Round { c: c1, r: r1, .. }, Curve::Round { c: c2, r: r2, .. }) => {
            let (c1, r1, c2, r2) = (*c1, *r1, *c2, *r2);
            let d = dist(c1, c2);
            if d < 1e-9 {
                if (r1 - r2).abs() >= TOL {
                    return Vec::new();
                }
                let mut out: Vec<P> = a
                    .ends()
                    .into_iter()
                    .filter(|p| b.contains(b.param(*p)))
                    .collect();
                out.extend(b.ends().into_iter().filter(|p| a.contains(a.param(*p))));
                return out;
            }
            if d > r1 + r2 + TOL || d < (r1 - r2).abs() - TOL {
                return Vec::new();
            }
            let x = (d * d + r1 * r1 - r2 * r2) / (2.0 * d);
            let h = (r1 * r1 - x * x).max(0.0).sqrt();
            let ex = [(c2[0] - c1[0]) / d, (c2[1] - c1[1]) / d];
            let ey = [-ex[1], ex[0]];
            let mut pts = vec![[c1[0] + x * ex[0] + h * ey[0], c1[1] + x * ex[1] + h * ey[1]]];
            if h > TOL {
                pts.push([c1[0] + x * ex[0] - h * ey[0], c1[1] + x * ex[1] - h * ey[1]]);
            }
            pts.into_iter()
                .filter(|p| a.contains(a.param(*p)) && b.contains(b.param(*p)))
                .collect()
        }
        _ => crossings_numeric(a, b),
    }
}

/// Sorted values with those within `tol` of the one before left out.
fn cluster(mut ts: Vec<f64>, tol: f64) -> Vec<f64> {
    ts.sort_by(f64::total_cmp);
    let mut out: Vec<f64> = Vec::new();
    for t in ts {
        if out.last().is_some_and(|l| t - l <= tol) {
            continue;
        }
        out.push(t);
    }
    out
}

/// The distance (cm) from a curve's end within which a cut is still one of
/// its own where [`TOL`] gives fewer pieces than the file counts
/// ([`pieces_near_ends`], mitcad#4035).
pub(super) const NEAR_END: f64 = 1e-7;

/// The pieces (parameter ranges) of `c` cut where the `others` cross it,
/// in the file's order.
pub(super) fn pieces(c: &Curve, others: &[&Curve]) -> Vec<(f64, f64)> {
    pieces_within(c, others, TOL)
}

/// [`pieces`] with the cuts closer to an end or to each other than
/// [`TOL`] kept down to [`NEAR_END`] (mitcad#4035): a projected edge's end
/// that meets a line 0.1 µm from that line's end cuts it there in the
/// file (a sliver profile between two nearly coincident projections), so
/// the file counts a piece of the line that [`pieces`] merges into its
/// end. Only where the file's count says so.
pub(super) fn pieces_near_ends(c: &Curve, others: &[&Curve]) -> Vec<(f64, f64)> {
    pieces_within(c, others, NEAR_END)
}

/// The pieces of `c` with cuts within `distance` (cm) of an end or of each
/// other merged.
fn pieces_within(c: &Curve, others: &[&Curve], distance: f64) -> Vec<(f64, f64)> {
    let tol = distance / c.length();
    let cuts: Vec<f64> = others
        .iter()
        .flat_map(|o| crossings(c, o))
        .map(|p| c.param(p))
        .collect();
    if c.is_closed() {
        let mut cuts = cluster(cuts.into_iter().map(|t| t.rem_euclid(1.0)).collect(), tol);
        if cuts.len() > 1 && cuts[cuts.len() - 1] - cuts[0] > 1.0 - tol {
            cuts.pop();
        }
        if cuts.is_empty() {
            return vec![(0.0, 1.0)];
        }
        let mut out: Vec<(f64, f64)> = (0..cuts.len())
            .map(|i| (cuts[i], cuts.get(i + 1).copied().unwrap_or(cuts[0] + 1.0)))
            .collect();
        // The piece holding the circle's start first.
        if cuts[0] > tol {
            out.rotate_right(1);
        }
        return out;
    }
    let mut ts = vec![0.0];
    ts.extend(
        cluster(cuts, tol)
            .into_iter()
            .filter(|t| tol < *t && *t < 1.0 - tol),
    );
    ts.push(1.0);
    ts.windows(2).map(|w| (w[0], w[1])).collect()
}

/// Where the ray from `p` crosses a piece of a curve: the distances along
/// the ray.
fn ray_hits(c: &Curve, p: P, t0: f64, t1: f64) -> Vec<f64> {
    let ray = [RAY_ANGLE.cos(), RAY_ANGLE.sin()];
    let mut hits = Vec::new();
    match c {
        Curve::Line { s, e } => {
            let d = sub(*e, *s);
            let den = cross(ray, d);
            if den.abs() < 1e-12 {
                return Vec::new();
            }
            let w = sub(*s, p);
            let along = cross(w, d) / den;
            if along > 1e-9 {
                hits.push((along, cross(w, ray) / den));
            }
        }
        Curve::Round { c: centre, r, .. } => {
            let f = sub(p, *centre);
            let b = dot(f, ray);
            let disc = b * b - (dot(f, f) - r * r);
            if disc < 0.0 {
                return Vec::new();
            }
            let q = disc.sqrt();
            for along in [-b - q, -b + q] {
                if along > 1e-9 {
                    hits.push((
                        along,
                        c.param([p[0] + along * ray[0], p[1] + along * ray[1]]),
                    ));
                }
            }
        }
        Curve::Ellipse {
            c: centre,
            u,
            v,
            a,
            b,
            ..
        } => {
            // In the frame where the ellipse is the unit circle.
            let w = sub(p, *centre);
            let f = [dot(w, *u) / a, dot(w, *v) / b];
            let d = [dot(ray, *u) / a, dot(ray, *v) / b];
            let (qa, qb, qc) = (dot(d, d), dot(f, d), dot(f, f) - 1.0);
            let disc = qb * qb - qa * qc;
            if disc < 0.0 {
                return Vec::new();
            }
            let q = disc.sqrt();
            for along in [(-qb - q) / qa, (-qb + q) / qa] {
                if along > 1e-9 {
                    hits.push((
                        along,
                        c.param([p[0] + along * ray[0], p[1] + along * ray[1]]),
                    ));
                }
            }
        }
        Curve::Spline(_) => {
            let n = c.sample_count();
            let side = |q: P| cross(ray, sub(q, p));
            let mut prev = (0.0, c.point(0.0));
            let mut prev_side = side(prev.1);
            for i in 1..=n {
                let t = i as f64 / n as f64;
                let q = c.point(t);
                let s = side(q);
                if (prev_side < 0.0) != (s < 0.0) && prev_side != s {
                    // The crossing within the segment, on the curve itself.
                    let (mut lo, mut hi) = (prev.0, t);
                    let mut s_lo = prev_side;
                    for _ in 0..50 {
                        let mid = 0.5 * (lo + hi);
                        let sm = side(c.point(mid));
                        if (sm < 0.0) == (s_lo < 0.0) {
                            lo = mid;
                            s_lo = sm;
                        } else {
                            hi = mid;
                        }
                    }
                    let u = 0.5 * (lo + hi);
                    let along = dot(sub(c.point(u), p), ray);
                    if along > 1e-9 {
                        hits.push((along, u));
                    }
                }
                prev = (t, q);
                prev_side = s;
            }
        }
    }
    hits.into_iter()
        .filter(|(_, u)| {
            if c.is_closed() {
                (u - t0).rem_euclid(1.0) <= t1 - t0 + 1e-9
            } else {
                t0 - 1e-9 <= *u && *u <= t1 + 1e-9
            }
        })
        .map(|(along, _)| along)
        .collect()
}

/// Whether `p` lies inside the pieces by the even-odd rule; crossings at
/// one place (coincident copies of a curve) count once.
pub(super) fn inside(pieces: &[(Curve, f64, f64)], p: P) -> bool {
    let mut hits: Vec<f64> = pieces
        .iter()
        .flat_map(|(c, t0, t1)| ray_hits(c, p, *t0, *t1))
        .collect();
    hits.sort_by(f64::total_cmp);
    let mut count = 0;
    let mut last = f64::NEG_INFINITY;
    for h in hits {
        if h - last >= 1e-6 {
            count += 1;
            last = h;
        }
    }
    count % 2 == 1
}

/// Straight lines that close the gaps of pieces that do not close up
/// ([`closes`]) (mitcad#3766): the ends with no other end near them, each
/// joined to the nearest such end not joined yet. A curve of the loop that
/// the sketch shortened after the profile was made leaves such a gap where
/// its cut-off part was; the even-odd rule's ray, going out through it,
/// took points outside the loop for inside. None where the loose ends do
/// not pair up.
pub(super) fn bridges(pieces: &[(Curve, f64, f64)]) -> Option<Vec<(Curve, f64, f64)>> {
    let tol = 5.0 * TOL;
    let mut ends: Vec<P> = Vec::new();
    for (c, t0, t1) in pieces {
        if c.is_closed() && t1 - t0 >= 1.0 - 1e-9 {
            continue;
        }
        ends.push(c.point(*t0));
        ends.push(c.point(*t1));
    }
    let mut loose: Vec<P> = ends
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !ends
                .iter()
                .enumerate()
                .any(|(j, q)| j != *i && dist(**p, *q) <= tol)
        })
        .map(|(_, p)| *p)
        .collect();
    if loose.is_empty() || loose.len() % 2 == 1 {
        return None;
    }
    let mut out = Vec::new();
    while let Some(a) = loose.pop() {
        let (k, _) = loose
            .iter()
            .enumerate()
            .min_by(|(_, p), (_, q)| dist(a, **p).total_cmp(&dist(a, **q)))?;
        let b = loose.swap_remove(k);
        out.push((Curve::Line { s: a, e: b }, 0.0, 1.0));
    }
    Some(out)
}

/// The two ends of pieces that do not close up ([`closes`]) where exactly
/// two ends have no other end near them: the one gap of a loop that lost a
/// curve (mitcad#5083). None where the pieces close, or leave no such pair.
pub(super) fn gap(pieces: &[(Curve, f64, f64)]) -> Option<(P, P)> {
    let tol = 5.0 * TOL;
    let mut ends: Vec<P> = Vec::new();
    for (c, t0, t1) in pieces {
        if c.is_closed() && t1 - t0 >= 1.0 - 1e-9 {
            continue;
        }
        ends.push(c.point(*t0));
        ends.push(c.point(*t1));
    }
    let loose: Vec<P> = ends
        .iter()
        .enumerate()
        .filter(|(i, p)| {
            !ends
                .iter()
                .enumerate()
                .any(|(j, q)| j != *i && dist(**p, *q) <= tol)
        })
        .map(|(_, p)| *p)
        .collect();
    match loose[..] {
        [a, b] if dist(a, b) > tol => Some((a, b)),
        _ => None,
    }
}

/// Whether the whole curve `c` (not a closed one) runs from `a` to `b` or
/// from `b` to `a`, its ends within the curves' meeting distance of them.
pub(super) fn spans(c: &Curve, a: P, b: P) -> bool {
    if c.is_closed() {
        return false;
    }
    let tol = 5.0 * TOL;
    let (s, e) = (c.point(0.0), c.point(1.0));
    (dist(s, a) <= tol && dist(e, b) <= tol) || (dist(s, b) <= tol && dist(e, a) <= tol)
}

/// The first and last point of pieces walked one after the other (each
/// given by the points it is walked from and to) as one open chain; None
/// where they are not one chain walked one way: a piece walked against the
/// others, a branch, a piece that closes on itself, several chains, or a
/// closed loop.
fn walked_chain(walk: &[(P, P)]) -> Option<(P, P)> {
    let tol = 5.0 * TOL;
    if walk.is_empty() || walk.iter().any(|(s, e)| dist(*s, *e) <= tol) {
        return None;
    }
    // The one start no piece ends at, and the one end no piece starts at.
    let unique = |of: fn(&(P, P)) -> P, other: fn(&(P, P)) -> P| -> Option<P> {
        let mut found = None;
        for (i, w) in walk.iter().enumerate() {
            let p = of(w);
            let meets = walk
                .iter()
                .enumerate()
                .filter(|(j, v)| *j != i && dist(p, other(v)) <= tol)
                .count();
            match meets {
                0 if found.is_none() => found = Some(p),
                1 => {}
                _ => return None,
            }
        }
        found
    };
    let first = unique(|w| w.0, |w| w.1)?;
    let last = unique(|w| w.1, |w| w.0)?;
    // Followed from its first point, the chain takes every piece once.
    let mut used = vec![false; walk.len()];
    let mut at = first;
    for _ in 0..walk.len() {
        let k = (0..walk.len()).find(|&k| !used[k] && dist(walk[k].0, at) <= tol)?;
        used[k] = true;
        at = walk[k].1;
    }
    (dist(at, last) <= tol).then_some((first, last))
}

/// Straight lines that join open chains of pieces into one loop
/// (mitcad#4220): `chains` gives each chain's pieces by the points its loop
/// walks them from and to (an outer loop counter-clockwise, a hole
/// clockwise). Each chain's last point is joined to the first point of
/// another chain where each is the other's nearest (the last points against
/// every chain's first points, the first points against every chain's last
/// points), so that the joined loop walks every chain its own loop's way.
/// None where a chain is not one chain walked one way, a last point's
/// nearest first point is its own chain's or not one that has it as its
/// nearest, or a join crosses a curve of `pieces` (the profile's) or
/// another join.
pub(super) fn joins(
    chains: &[Vec<(P, P)>],
    pieces: &[(Curve, f64, f64)],
) -> Option<Vec<(Curve, f64, f64)>> {
    if chains.len() < 2 {
        return None;
    }
    let ends: Vec<(P, P)> = chains
        .iter()
        .map(|w| walked_chain(w))
        .collect::<Option<_>>()?;
    let nearest = |p: P, of: fn(&(P, P)) -> P| {
        (0..ends.len()).min_by(|&a, &b| dist(p, of(&ends[a])).total_cmp(&dist(p, of(&ends[b]))))
    };
    let mut segments: Vec<(P, P)> = Vec::new();
    let mut taken = vec![false; ends.len()];
    for (k, &(_, last)) in ends.iter().enumerate() {
        let j = nearest(last, |e| e.0)?;
        if j == k || taken[j] || nearest(ends[j].0, |e| e.1)? != k {
            return None;
        }
        taken[j] = true;
        segments.push((last, ends[j].0));
    }
    let lines: Vec<Curve> = segments
        .iter()
        .map(|&(s, e)| Curve::Line { s, e })
        .collect();
    let tol = 5.0 * TOL;
    for (n, (line, &(s, e))) in lines.iter().zip(&segments).enumerate() {
        let away = |p: &P| dist(*p, s) > tol && dist(*p, e) > tol;
        let crosses_curve = pieces
            .iter()
            .any(|(c, _, _)| crossings(line, c).iter().any(away));
        let crosses_join = lines[n + 1..]
            .iter()
            .any(|other| !crossings(line, other).is_empty());
        if crosses_curve || crosses_join {
            return None;
        }
    }
    Some(lines.into_iter().map(|l| (l, 0.0, 1.0)).collect())
}

/// The whole closed curves among `pieces` (circles listed whole), where
/// every other piece's curve meets none of them (mitcad#5059: a loop of a
/// circle and a projected edge's arc that crossed it when the profile was
/// made, the edge moved off the circle since by a later change of the
/// model). None where there are no such curves, no others, or one of the
/// others still meets one of them.
pub(super) fn closed_apart(pieces: &[(Curve, f64, f64)]) -> Option<Vec<(Curve, f64, f64)>> {
    let whole = |(c, t0, t1): &(Curve, f64, f64)| c.is_closed() && t1 - t0 >= 1.0 - 1e-9;
    let (closed, open): (Vec<_>, Vec<_>) = pieces.iter().cloned().partition(whole);
    if closed.is_empty() || open.is_empty() {
        return None;
    }
    let apart = open.iter().all(|(o, ..)| {
        closed
            .iter()
            .all(|(c, ..)| crossings(o, c).is_empty() && o.ends().iter().all(|p| !c.passes(*p)))
    });
    apart.then_some(closed)
}

/// Whether the pieces close up into loops: every end of a piece lies
/// within a few tolerances of the end of exactly one other piece. A piece
/// that is a whole closed curve (a circle) closes on its own. No pieces do
/// not close.
pub(super) fn closes(pieces: &[(Curve, f64, f64)]) -> bool {
    let mut ends: Vec<P> = Vec::new();
    for (c, t0, t1) in pieces {
        if c.is_closed() && t1 - t0 >= 1.0 - 1e-9 {
            continue;
        }
        ends.push(c.point(*t0));
        ends.push(c.point(*t1));
    }
    if pieces.is_empty() {
        return false;
    }
    let tol = 5.0 * TOL;
    ends.iter().enumerate().all(|(i, p)| {
        ends.iter()
            .enumerate()
            .filter(|(j, q)| *j != i && dist(*p, **q) <= tol)
            .count()
            == 1
    })
}

/// Points along a piece, its ends included (the middle first, where two
/// pieces that do not lie on each other part soonest).
fn along_piece(c: &Curve, t0: f64, t1: f64) -> impl Iterator<Item = P> + '_ {
    [4usize, 0, 8, 2, 6, 1, 3, 5, 7]
        .into_iter()
        .map(move |k| c.point(t0 + (t1 - t0) * k as f64 / 8.0))
}

/// Whether the piece `(c, t0, t1)` lies on the piece `(o, u0, u1)`: every
/// point along it within a few tolerances of `o` between `u0` and `u1`.
fn lies_on(c: &Curve, t0: f64, t1: f64, o: &Curve, u0: f64, u1: f64) -> bool {
    let tol = 5.0 * TOL;
    let whole = o.is_closed() && u1 - u0 >= 1.0 - 1e-9;
    along_piece(c, t0, t1).all(|p| {
        let u = o.param(p);
        let at = if whole {
            u
        } else if o.is_closed() {
            // (A closed curve's piece may run past its start: `u1` > 1.)
            let span = u1 - u0;
            let from = (u - u0).rem_euclid(1.0);
            if from <= span {
                u0 + from
            } else if from - span < 1.0 - from {
                u1
            } else {
                u0
            }
        } else {
            u.clamp(u0.min(u1), u0.max(u1))
        };
        dist(o.point(at), p) <= tol
    })
}

/// The pieces less those that lie on another of them (mitcad#4920): a loop
/// that lists a curve and a shorter curve along it (a projected edge on a
/// circle of the sketch, a line drawn over part of another) walks their
/// shared stretch once, and the shorter piece has no ends of its own that
/// the loop must close. Of two pieces that lie on each other the first is
/// kept. The even-odd rule ([`inside`]) counts such crossings once anyway.
pub(super) fn uncovered(pieces: &[(Curve, f64, f64)]) -> Vec<(Curve, f64, f64)> {
    uncovered_at(pieces)
        .into_iter()
        .map(|i| pieces[i].clone())
        .collect()
}

/// [`uncovered`] by the pieces' indices.
pub(super) fn uncovered_at(pieces: &[(Curve, f64, f64)]) -> Vec<usize> {
    let on = |i: usize, j: usize| {
        let (c, t0, t1) = &pieces[i];
        let (o, u0, u1) = &pieces[j];
        lies_on(c, *t0, *t1, o, *u0, *u1)
    };
    (0..pieces.len())
        .filter(|&i| !(0..pieces.len()).any(|j| j != i && on(i, j) && (j < i || !on(j, i))))
        .collect()
}

/// The stretches of `c` from `a` to `b` where both lie on it and are apart
/// (mitcad#5027): each as the parameters it is walked from and to. An open
/// curve has one (its parameter rising or falling), a closed one two (either
/// way round; the one past its start with a parameter beyond 1). Ellipses
/// and splines give none.
pub(super) fn stretches(c: &Curve, a: P, b: P) -> Vec<(f64, f64)> {
    if c.is_numeric() || !c.passes(a) || !c.passes(b) || dist(a, b) <= 5.0 * TOL {
        return Vec::new();
    }
    let (ta, tb) = (c.param(a), c.param(b));
    if !c.is_closed() {
        return vec![(ta.clamp(0.0, 1.0), tb.clamp(0.0, 1.0))];
    }
    let (ta, tb) = (ta.rem_euclid(1.0), tb.rem_euclid(1.0));
    let rising = if tb > ta { (ta, tb) } else { (ta, tb + 1.0) };
    let falling = if tb < ta { (ta, tb) } else { (ta + 1.0, tb) };
    vec![rising, falling]
}

/// Whether `p` lies on the piece of `c` from `t0` to `t1` (`t0` <= `t1`, as
/// [`stretches`] gives them sorted) away from its ends.
pub(super) fn within(c: &Curve, t0: f64, t1: f64, p: P) -> bool {
    let tol = 5.0 * TOL;
    if dist(p, c.point(t0)) <= tol || dist(p, c.point(t1)) <= tol || !c.passes(p) {
        return false;
    }
    let t = c.param(p);
    if c.is_closed() {
        (t - t0).rem_euclid(1.0) < t1 - t0
    } else {
        t0 < t && t < t1
    }
}

/// Whether every point along the piece lies on one of `curves` (the
/// sketch's): a line closing a loop's gap where a curve of the profile was
/// that runs along curves the sketch has now (mitcad#4920: the profile's
/// bottom line made again under a new id) closes it with the sketch's own
/// curves.
pub(super) fn along_curves(piece: &(Curve, f64, f64), curves: &[&Curve]) -> bool {
    let (c, t0, t1) = piece;
    along_piece(c, *t0, *t1).all(|p| curves.iter().any(|o| o.passes(p)))
}
