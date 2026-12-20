// SPDX-License-Identifier: MIT
//! The NURBS work of Edit Spline (mitcad#5220) that `mitcad-geom2d`'s
//! [`Nurbs`] does not have: degree elevation (the same curve in the basis
//! of the higher degree, by interpolation at the new basis' Greville
//! abscissae in homogeneous coordinates, which gives it exactly),
//! reversal, lines and arcs as splines, splines joined end to end, a
//! closed periodic spline of control points and points along a spline.
//! Knot insertion, removal and pieces are `Nurbs`' own.

use std::f64::consts::FRAC_PI_2;

use mitcad_geom2d::geometry::{Curve2, Nurbs, P2};

use super::fit::{basis, solve};
use crate::entity::Spline;
use crate::outline::spline_curve;

/// The highest degree a drawing's spline has (DXF's 25).
pub(crate) const MAX_DEGREE: usize = 25;

/// A spline entity's curve; None when its knots do not fit its control
/// points.
pub(crate) fn of(s: &Spline) -> Option<Nurbs> {
    match spline_curve(s.degree, &s.knots, &s.control, &s.weights)? {
        Curve2::Nurbs(n) => Some(n),
        _ => None,
    }
}

/// Puts a curve into a spline entity's control data.
pub(crate) fn set(s: &mut Spline, n: Nurbs) {
    s.degree = n.degree as u32;
    s.knots = n.knots;
    s.control = n.control;
    s.weights = if n.weights.iter().all(|w| *w == 1.0) {
        Vec::new()
    } else {
        n.weights
    };
}

fn weight(n: &Nurbs, i: usize) -> f64 {
    n.weights.get(i).copied().unwrap_or(1.0)
}

/// The curve's point at `u` in homogeneous coordinates: `w x`, `w y`, `w`.
pub(crate) fn homogeneous(n: &Nurbs, u: f64) -> [f64; 3] {
    let (span, values) = basis(&n.knots, n.degree, n.control.len(), u);
    let mut out = [0.0; 3];
    for (k, v) in values.iter().enumerate() {
        let i = span - n.degree + k;
        let w = weight(n, i) * v;
        out[0] += w * n.control[i][0];
        out[1] += w * n.control[i][1];
        out[2] += w;
    }
    out
}

/// The same curve with knots clamped at its ends (a periodic spline's
/// knots are not): the piece over its whole domain.
pub(crate) fn clamped(n: &Nurbs) -> Option<Nurbs> {
    let (lo, hi) = n.domain();
    let p = n.degree;
    let at_ends = n.knots[..=p].iter().all(|k| *k == lo)
        && n.knots[n.knots.len() - p - 1..].iter().all(|k| *k == hi);
    if at_ends {
        return Some(n.clone());
    }
    n.piece(lo, hi)
}

/// The same clamped curve of degree `degree + by`: each knot there once
/// more for each degree added. None where the interpolation has no
/// answer (knots that do not fit).
pub(crate) fn elevated(n: &Nurbs, by: usize) -> Option<Nurbs> {
    if by == 0 {
        return Some(n.clone());
    }
    let n = clamped(n)?;
    let q = n.degree + by;
    let (values, mults) = n.distinct_knots();
    let mut knots = Vec::new();
    for (v, m) in values.iter().zip(&mults) {
        knots.extend(std::iter::repeat_n(*v, *m as usize + by));
    }
    let count = knots.len().checked_sub(q + 1)?;
    if count <= q {
        return None;
    }
    let greville: Vec<f64> = (0..count)
        .map(|i| knots[i + 1..=i + q].iter().sum::<f64>() / q as f64)
        .collect();
    let mut a = vec![vec![0.0; count]; count];
    let mut b = Vec::with_capacity(count);
    for (row, t) in greville.iter().enumerate() {
        let (span, values) = basis(&knots, q, count, *t);
        for (k, v) in values.iter().enumerate() {
            a[row][span - q + k] = *v;
        }
        b.push(homogeneous(&n, *t));
    }
    let x = solve(a, b)?;
    if x.iter().any(|h| h[2].is_nan() || h[2] <= 0.0) {
        return None;
    }
    let control = x.iter().map(|h| [h[0] / h[2], h[1] / h[2]]).collect();
    let weights = if n.weights.is_empty() {
        Vec::new()
    } else {
        x.iter().map(|h| h[2]).collect()
    };
    Some(Nurbs {
        degree: q,
        control,
        weights,
        knots,
    })
}

/// The same curve run the other way, over the same domain.
pub(crate) fn reversed(n: &Nurbs) -> Nurbs {
    let (a, b) = (n.knots[0], n.knots[n.knots.len() - 1]);
    Nurbs {
        degree: n.degree,
        control: n.control.iter().rev().copied().collect(),
        weights: n.weights.iter().rev().copied().collect(),
        knots: n.knots.iter().rev().map(|k| a + b - k).collect(),
    }
}

/// A line as a spline of degree 1.
pub(crate) fn line(a: P2, b: P2) -> Nurbs {
    Nurbs {
        degree: 1,
        control: vec![a, b],
        weights: Vec::new(),
        knots: vec![0.0, 0.0, 1.0, 1.0],
    }
}

/// An arc counter-clockwise from `start` to `end` (radians, `start <
/// end`) as a rational spline of degree 2, a piece for each quarter turn
/// or less.
pub(crate) fn arc(center: P2, radius: f64, start: f64, end: f64) -> Nurbs {
    let sweep = end - start;
    let pieces = ((sweep / FRAC_PI_2).ceil() as usize).max(1);
    let step = sweep / pieces as f64;
    let at = |angle: f64, r: f64| [center[0] + r * angle.cos(), center[1] + r * angle.sin()];
    let w = (step / 2.0).cos();
    let mut control = vec![at(start, radius)];
    let mut weights = vec![1.0];
    let mut knots = vec![0.0; 3];
    for i in 0..pieces {
        let a = start + step * i as f64;
        control.push(at(a + step / 2.0, radius / w));
        weights.push(w);
        control.push(at(a + step, radius));
        weights.push(1.0);
        let k = (i + 1) as f64 / pieces as f64;
        if i + 1 < pieces {
            knots.extend([k, k]);
        }
    }
    knots.extend([1.0; 3]);
    Nurbs {
        degree: 2,
        control,
        weights,
        knots,
    }
}

/// The length of a curve's control polygon (its parameter span when
/// joined to others).
fn polygon_length(n: &Nurbs) -> f64 {
    n.control
        .windows(2)
        .map(|w| (w[1][0] - w[0][0]).hypot(w[1][1] - w[0][1]))
        .sum()
}

/// Clamped curves end to end (each starting where the one before ends) as
/// one spline of the highest of their degrees, each over a parameter span
/// as long as its control polygon, with a corner at each joint. None
/// where one cannot be raised to that degree.
pub(crate) fn joined(pieces: &[Nurbs]) -> Option<Nurbs> {
    let q = pieces.iter().map(|n| n.degree).max()?;
    let rational = pieces.iter().any(|n| !n.weights.is_empty());
    let mut out: Option<Nurbs> = None;
    let mut from = 0.0;
    for piece in pieces {
        let mut n = elevated(&clamped(piece)?, q - piece.degree)?;
        let (a, b) = (n.knots[0], n.knots[n.knots.len() - 1]);
        let span = polygon_length(&n);
        let span = if span.is_finite() && span > 0.0 {
            span
        } else {
            1.0
        };
        for k in &mut n.knots {
            *k = from + (*k - a) / (b - a) * span;
        }
        from += span;
        if rational && n.weights.is_empty() {
            n.weights = vec![1.0; n.control.len()];
        }
        out = Some(match out {
            None => n,
            Some(mut whole) => {
                whole.knots.pop();
                whole.knots.extend_from_slice(&n.knots[q + 1..]);
                if rational {
                    let last = *whole.weights.last()?;
                    let s = last / n.weights[0];
                    whole.weights.extend(n.weights[1..].iter().map(|w| w * s));
                }
                whole.control.extend_from_slice(&n.control[1..]);
                whole
            }
        });
    }
    out
}

/// How many control points at its end repeat its first ones: a periodic
/// spline's `degree` wrapped points, else 0.
pub(crate) fn wrapped(s: &Spline) -> usize {
    let p = s.degree as usize;
    let n = s.control.len();
    let same_weights =
        s.weights.is_empty() || (s.weights.len() == n && s.weights[..p] == s.weights[n - p..]);
    if s.periodic && p > 0 && n > 2 * p && s.control[..p] == s.control[n - p..] && same_weights {
        p
    } else {
        0
    }
}

/// The closed periodic spline of control points: the first `degree` of
/// them wrapped round to the end, uniform knots over a domain of 0 to 1.
pub(crate) fn periodic(control: &[P2], weights: &[f64], degree: usize) -> Nurbs {
    let n = control.len();
    let mut points = control.to_vec();
    points.extend_from_slice(&control[..degree]);
    let weights = if weights.is_empty() {
        Vec::new()
    } else {
        let mut w = weights.to_vec();
        w.extend_from_slice(&weights[..degree]);
        w
    };
    let knots = (0..n + 2 * degree + 1)
        .map(|i| (i as f64 - degree as f64) / n as f64)
        .collect();
    Nurbs {
        degree,
        control: points,
        weights,
        knots,
    }
}

/// Points along a curve: each knot span divided into `per_span` equal
/// steps of its parameter, the domain's ends included.
pub(crate) fn points_along(n: &Nurbs, per_span: usize) -> Vec<P2> {
    let (lo, hi) = n.domain();
    let (values, _) = n.distinct_knots();
    let mut breaks: Vec<f64> = values.into_iter().filter(|k| *k > lo && *k < hi).collect();
    breaks.insert(0, lo);
    breaks.push(hi);
    let per_span = per_span.max(1);
    let mut out = Vec::new();
    for w in breaks.windows(2) {
        for j in 0..per_span {
            let t = w[0] + (w[1] - w[0]) * j as f64 / per_span as f64;
            out.push(n.point(t));
        }
    }
    out.push(n.point(hi));
    out
}
