// SPDX-License-Identifier: MIT
//! The curve through the points of an airfoil file (mitcad#6186): one
//! smooth cubic spline round the whole section, from the upper surface's
//! trailing edge through the nose to the lower one's, cut at the leading
//! edge into the two surfaces.
//!
//! - **One curve.** Curvature continuous through the leading edge, so the
//!   surfaces have a common tangent and one curvature there, whichever
//!   point of a round nose the file calls its leading edge. The three
//!   points that a section is placed and closed by, the leading edge and
//!   the two ends, are met exactly.
//! - **Stations.** A point's parameter is near the station `√x` of the
//!   generated profiles, but taken from the length along the outline, which
//!   is smooth through a nose that leans: the length of the parabola
//!   `x = s²`, `y = c s` is inverted, `c` following from the section's area.
//!   This only spaces the parameters; the shape comes from the points.
//! - **Knots.** Each surface has 16, 32 or 64 equal spans of the station:
//!   the knots a generated profile starts with, or those halved.
//! - **Smoothing.** The least squares of the distances, with a small part
//!   of the squared third derivative that keeps the curve from swinging
//!   between points far apart and from following the rounding of points
//!   close together. The fewest spans and the most smoothing that keep
//!   every point within the tolerance are taken.
//!
//! [`crate::point_fit`] (Insert Points) puts its knots where each file
//! needs them, on one curve without a point at the leading edge: two such
//! sections, or one and a generated profile, would share no knots.

use mitcad_model_base::ratio::format_percent;

use super::spline::{clamped_knots, curve, interpolate};
use crate::bspline::{DEGREE, basis, knot_vector};
use crate::geometry::{Nurbs, P2, dist};
use crate::point_fit::{cholesky_solve, correct_parameters};

/// How far a point of the file may be from its curve, as shares of the
/// chord: the first the fit can reach is taken. Points that scatter more
/// than the last are refused.
pub(super) const TOLERANCES: [f64; 3] = [1e-5, 5e-5, 2e-4];

/// The spans of one surface, tried in this order.
pub(super) const SPANS: [usize; 3] = [16, 32, 64];

/// The weights of the third derivative, from the smoothest curve to one
/// that all but goes through the points.
const SMOOTHING: [f64; 8] = [1e-8, 1e-9, 1e-10, 1e-11, 1e-12, 1e-13, 1e-14, 1e-15];

/// How many times each fit's parameters are corrected.
const ROUNDS: usize = 3;

/// The two surfaces fitted: control points from the leading edge to the
/// trailing edge on equal spans of the station.
pub(super) struct FittedOutline {
    pub upper: Vec<P2>,
    pub lower: Vec<P2>,
    /// The largest distance of a point from the curve.
    pub deviation: f64,
}

/// The knots of a surface with `control` control points: equal spans of the
/// station.
pub(super) fn surface_knots(control: usize) -> Vec<f64> {
    clamped_knots(&stations(control - DEGREE))
}

fn stations(spans: usize) -> Vec<f64> {
    (0..=spans).map(|i| i as f64 / spans as f64).collect()
}

/// Fits the surfaces `upper` and `lower`, each from the leading edge at the
/// origin to its trailing edge on a chord of 1. `last_place` is one unit of
/// the last decimal the points are written with: no fit is asked to be
/// closer than that.
pub(super) fn fit(upper: &[P2], lower: &[P2], last_place: f64) -> Result<FittedOutline, String> {
    let nose = upper.len() - 1;
    let mut points: Vec<P2> = upper.iter().rev().copied().collect();
    points.extend_from_slice(&lower[1..]);
    let first = parameters(upper, lower, area(&points).abs());
    let goals = TOLERANCES.map(|t| t.max(last_place));
    let mut tried: Vec<(Nurbs, usize, f64)> = Vec::new();
    for spans in SPANS {
        let knots = knot_vector(2 * spans + DEGREE);
        let bends = third_derivatives(&knots);
        for smoothing in SMOOTHING {
            let mut t = first.clone();
            let mut made = None;
            for _ in 0..ROUNDS {
                made = solve(&points, &t, &knots, &bends, smoothing)
                    .map(|control| curve(control, knots.clone()));
                let Some(made) = &made else { break };
                correct_parameters(&points, &mut t, made);
                t[nose] = 0.5;
            }
            let Some(made) = made else { continue };
            let deviation = points
                .iter()
                .zip(&t)
                .map(|(p, t)| dist(made.point(*t), *p))
                .fold(0.0, f64::max);
            if !deviation.is_finite() {
                continue;
            }
            if deviation <= goals[0] {
                return Ok(cut(&made, spans, deviation));
            }
            tried.push((made, spans, deviation));
        }
    }
    for goal in &goals[1..] {
        if let Some((made, spans, deviation)) = tried.iter().find(|(.., d)| d <= goal) {
            return Ok(cut(made, *spans, *deviation));
        }
    }
    let closest = tried.iter().map(|(.., d)| *d).fold(f64::INFINITY, f64::min);
    let away = if closest.is_finite() {
        format!(
            ": the closest one is {} of the chord away from a point",
            format_percent(closest, 3)
        )
    } else {
        String::new()
    };
    Err(format!(
        "no smooth curve follows the points of the airfoil file{away}. Look for a mistyped \
         coordinate, or smooth the points"
    ))
}

/// The area inside the closed outline `points`, positive when it runs
/// counter-clockwise.
pub(super) fn area(points: &[P2]) -> f64 {
    let next = points.iter().cycle().skip(1);
    0.5 * points
        .iter()
        .zip(next)
        .map(|(p, q)| p[0] * q[1] - q[0] * p[1])
        .sum::<f64>()
}

/// The points' parameters on the whole curve: 0 at the upper surface's end,
/// 0.5 at the leading edge, 1 at the lower surface's end.
fn parameters(upper: &[P2], lower: &[P2], area: f64) -> Vec<f64> {
    let nose = 2.0 * area;
    let [up, low] = [upper, lower].map(|surface| {
        let mut length = 0.0;
        let mut stations = vec![0.0];
        for w in surface.windows(2) {
            length += dist(w[0], w[1]);
            stations.push(station_at(length, nose));
        }
        stations
    });
    // Both surfaces end at 1. The change starts with the third power, so
    // the parameter runs through the leading edge without a jump in its
    // first two derivatives.
    let middle = 0.5 * (up[up.len() - 1] + low[low.len() - 1]);
    let [up, low] = [up, low].map(|stations| {
        let end = stations[stations.len() - 1] / middle;
        let change = (1.0 - end) / end.powi(3);
        stations
            .iter()
            .map(|s| {
                let s = s / middle;
                s + change * s.powi(3)
            })
            .collect::<Vec<f64>>()
    });
    let mut all: Vec<f64> = up.iter().rev().map(|s| 0.5 - 0.5 * s).collect();
    all.extend(low[1..].iter().map(|s| 0.5 + 0.5 * s));
    let last = all.len() - 1;
    all[0] = 0.0;
    all[last] = 1.0;
    all
}

/// The station up to which the parabola `x = s²`, `y = nose · s` is
/// `length` long.
fn station_at(length: f64, nose: f64) -> f64 {
    let along = |s: f64| {
        let speed = (2.0 * s).hypot(nose);
        (
            0.5 * s * speed + 0.25 * nose * nose * (2.0 * s / nose).asinh(),
            speed,
        )
    };
    // The length is convex and at least s², so Newton's steps come down to
    // the station from √length.
    let mut s = length.sqrt();
    for _ in 0..50 {
        let (at, speed) = along(s);
        let step = (at - length) / speed;
        s -= step;
        if step.abs() <= 1e-15 {
            break;
        }
    }
    s
}

/// The third derivative on one span, as a row of the four control points
/// from `from` on, and the span's length.
struct Bend {
    from: usize,
    row: [f64; DEGREE + 1],
    length: f64,
}

/// The third derivative of the cubic splines on `knots`, constant on each
/// span: differences of the control points, three times.
fn third_derivatives(knots: &[f64]) -> Vec<Bend> {
    let poles = knots.len() - DEGREE - 1;
    (DEGREE..poles)
        .map(|span| {
            let from = span - DEGREE;
            let mut rows = [[0.0; DEGREE + 1]; DEGREE + 1];
            for (i, row) in rows.iter_mut().enumerate() {
                row[i] = 1.0;
            }
            for order in 1..=DEGREE {
                for i in 0..=DEGREE - order {
                    let pole = from + i;
                    let factor = (DEGREE + 1 - order) as f64
                        / (knots[pole + DEGREE + 1] - knots[pole + order]);
                    let next = rows[i + 1];
                    for (value, after) in rows[i].iter_mut().zip(next) {
                        *value = factor * (after - *value);
                    }
                }
            }
            Bend {
                from,
                row: rows[0],
                length: knots[span + 1] - knots[span],
            }
        })
        .collect()
}

/// The normal equations of the control points between the two ends.
struct Equations {
    first: P2,
    last: P2,
    poles: usize,
    a: Vec<f64>,
    b: [Vec<f64>; 2],
}

impl Equations {
    /// The control point in the middle, which the leading edge fixes: the
    /// curve at that knot is a sixth of its neighbors and two thirds of
    /// itself, and lies at the origin.
    fn middle(&self) -> usize {
        self.poles / 2
    }

    /// One more square: the control points by `row` are `at`.
    fn add(&mut self, row: &mut [f64], at: P2, weight: f64) {
        let middle = self.middle();
        let share = 0.25 * row[middle];
        row[middle] = 0.0;
        row[middle - 1] -= share;
        row[middle + 1] -= share;
        let end = self.poles - 1;
        let unknowns = self.poles - 2;
        let used: Vec<usize> = (1..end).filter(|i| row[*i] != 0.0).collect();
        for (axis, (at, b)) in at.iter().zip(&mut self.b).enumerate() {
            let rest = at - row[0] * self.first[axis] - row[end] * self.last[axis];
            for i in &used {
                b[i - 1] += weight * row[*i] * rest;
            }
        }
        for i in &used {
            for j in &used {
                self.a[(i - 1) * unknowns + j - 1] += weight * row[*i] * row[*j];
            }
        }
    }

    fn solve(mut self) -> Option<Vec<P2>> {
        let middle = self.middle();
        let unknowns = self.poles - 2;
        self.a[(middle - 1) * unknowns + middle - 1] = 1.0;
        let [x, y] = cholesky_solve(&mut self.a, unknowns, &mut self.b)?;
        let mut control = vec![self.first];
        control.extend(x.iter().zip(&y).map(|(x, y)| [*x, *y]));
        control.push(self.last);
        let (before, after) = (control[middle - 1], control[middle + 1]);
        control[middle] = [0, 1].map(|k| -0.25 * (before[k] + after[k]));
        let finite = control.iter().flatten().all(|v| v.is_finite());
        finite.then_some(control)
    }
}

/// The control points of the curve on `knots` that fits `points` at the
/// parameters `t` best; None where they do not settle it.
fn solve(
    points: &[P2],
    t: &[f64],
    knots: &[f64],
    bends: &[Bend],
    smoothing: f64,
) -> Option<Vec<P2>> {
    let poles = knots.len() - DEGREE - 1;
    let unknowns = poles - 2;
    let mut equations = Equations {
        first: points[0],
        last: points[points.len() - 1],
        poles,
        a: vec![0.0; unknowns * unknowns],
        b: [vec![0.0; unknowns], vec![0.0; unknowns]],
    };
    for (p, t) in points.iter().zip(t) {
        equations.add(&mut basis(knots, poles, *t), *p, 1.0);
    }
    let mut row = vec![0.0; poles];
    for bend in bends {
        row.fill(0.0);
        row[bend.from..=bend.from + DEGREE].copy_from_slice(&bend.row);
        equations.add(&mut row, [0.0, 0.0], smoothing * bend.length);
    }
    equations.solve()
}

/// The whole curve cut at the leading edge: each half on `spans` spans is
/// the same curve, which its points and end derivatives settle.
fn cut(whole: &Nurbs, spans: usize, deviation: f64) -> FittedOutline {
    let stations = stations(spans);
    let half = |sign: f64| {
        let at = |s: f64| whole.eval(0.5 + sign * 0.5 * s);
        let mut points: Vec<P2> = stations.iter().map(|s| at(*s)[0]).collect();
        points[0] = [0.0, 0.0];
        let slope = |s: f64| at(s)[1].map(|v| sign * 0.5 * v);
        interpolate(&stations, &points, slope(0.0), slope(1.0))
    };
    FittedOutline {
        upper: half(-1.0),
        lower: half(1.0),
        deviation,
    }
}
