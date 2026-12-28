// SPDX-License-Identifier: MIT
//! The cubic spline through points of a surface (mitcad#6183): curvature
//! continuous (C2), with the surface's own derivatives at its two ends, on
//! knots the caller chooses. Interpolation, not a least-squares fit: the
//! points are exact, so the spline only has to follow them between the
//! knots, and two surfaces on the same knots get matching control points.

use crate::bspline::DEGREE;
use crate::geometry::{Nurbs, P2};

/// The control points of the cubic spline through `points` at the
/// parameters `stations` (strictly increasing, at least two), leaving the
/// first with the derivative `start` and arriving at the last with `end`.
/// They go with [`clamped_knots`]: `stations.len() + 2` points. In a plane
/// for a section, in space for a wing's surface (`mitcad_wing`).
pub fn interpolate<const N: usize>(
    stations: &[f64],
    points: &[[f64; N]],
    start: [f64; N],
    end: [f64; N],
) -> Vec<[f64; N]> {
    let n = stations.len() - 1;
    let step: Vec<f64> = stations.windows(2).map(|w| w[1] - w[0]).collect();
    let mut control = vec![[0.0; N]; n + 3];
    for axis in 0..N {
        let q = |i: usize| points[i][axis];
        // The derivatives at the stations: the ends' as given, the others'
        // from a continuous second derivative (a tridiagonal system).
        let mut slope = vec![0.0; n + 1];
        slope[0] = start[axis];
        slope[n] = end[axis];
        let mut upper = vec![0.0; n + 1];
        let mut right = vec![0.0; n + 1];
        right[0] = slope[0];
        for i in 1..n {
            let (l, r) = (step[i - 1], step[i]);
            let rhs = 3.0 * (r * (q(i) - q(i - 1)) / l + l * (q(i + 1) - q(i)) / r);
            let pivot = 2.0 * (l + r) - r * upper[i - 1];
            upper[i] = l / pivot;
            right[i] = (rhs - r * right[i - 1]) / pivot;
        }
        for i in (1..n).rev() {
            slope[i] = right[i] - upper[i] * slope[i + 1];
        }
        // The control points are the spline's blossom at three knots in a
        // row, from the value, slope and second derivative at the middle
        // one.
        control[0][axis] = q(0);
        control[1][axis] = q(0) + slope[0] * step[0] / 3.0;
        for i in 1..n {
            let (l, r) = (step[i - 1], step[i]);
            let bend =
                6.0 * (q(i + 1) - q(i)) / (r * r) - (4.0 * slope[i] + 2.0 * slope[i + 1]) / r;
            control[i + 1][axis] = q(i) + slope[i] * (r - l) / 3.0 - bend * l * r / 6.0;
        }
        control[n + 1][axis] = q(n) - slope[n] * step[n - 1] / 3.0;
        control[n + 2][axis] = q(n);
    }
    control
}

/// The full clamped knot vector of a spline on `stations`.
pub fn clamped_knots(stations: &[f64]) -> Vec<f64> {
    let (first, last) = (stations[0], stations[stations.len() - 1]);
    let mut knots = vec![first; DEGREE];
    knots.extend_from_slice(stations);
    knots.extend(std::iter::repeat_n(last, DEGREE));
    knots
}

/// The spline of `control` on the full knot vector `knots`.
pub fn curve(control: Vec<P2>, knots: Vec<f64>) -> Nurbs {
    Nurbs {
        degree: DEGREE,
        control,
        weights: Vec::new(),
        knots,
    }
}

/// The same curve run the other way, on the same domain.
pub fn reversed(spline: &Nurbs) -> Nurbs {
    let sum = spline.knots[0] + spline.knots[spline.knots.len() - 1];
    Nurbs {
        degree: spline.degree,
        control: spline.control.iter().rev().copied().collect(),
        weights: spline.weights.iter().rev().copied().collect(),
        knots: spline.knots.iter().rev().map(|k| sum - k).collect(),
    }
}

/// The distance of `p` from `spline` near the parameter `t`: a few Newton
/// steps from there to the nearest point, never farther than the curve's
/// point at `t` itself.
pub fn distance_near(spline: &Nurbs, p: P2, t: f64) -> f64 {
    let (lo, hi) = spline.domain();
    let away = |at: P2| (at[0] - p[0]).hypot(at[1] - p[1]);
    let mut best = away(spline.point(t));
    let mut t = t;
    for _ in 0..4 {
        let [c, d1, d2] = spline.eval(t);
        let diff = [c[0] - p[0], c[1] - p[1]];
        let speed = d1[0] * d1[0] + d1[1] * d1[1];
        let mut slope = speed + diff[0] * d2[0] + diff[1] * d2[1];
        if !(slope.is_finite() && slope > 0.0) {
            slope = speed;
        }
        if !(slope.is_finite() && slope > 0.0) {
            break;
        }
        t = (t - (diff[0] * d1[0] + diff[1] * d1[1]) / slope).clamp(lo, hi);
        best = best.min(away(spline.point(t)));
    }
    best
}
