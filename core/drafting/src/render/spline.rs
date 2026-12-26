// SPDX-License-Identifier: MIT
//! A spline as the view draws it (mitcad#6468): divided by the view's
//! tolerance, as arcs and ellipses are, not into a fixed number of chords.
//! A curve's snaps, picks and outline keep their own points
//! ([`mitcad_geom2d::geometry::Curve2::sample`]).

use mitcad_geom2d::geometry::{Nurbs, P2, dist};

use super::MAX_SEGMENTS;
use crate::rect::Rect;

/// The most chords one spline is drawn with, a [`MAX_SEGMENTS`] at most to
/// a knot span: one that would take more has all its spans divided coarser.
const MAX_CHORDS: usize = 65_536;

/// The points of a spline within `tolerance`, its two ends among them. A
/// knot span that does not reach `window` (in the spline's coordinates) is
/// one chord, outside it too: a long spline zoomed in costs what is seen
/// of it.
pub(super) fn points(n: &Nurbs, tolerance: f64, window: Option<&Rect>) -> Vec<P2> {
    // Half for the chords, half for the points left out below.
    let near = 0.5 * tolerance;
    let p = n.degree;
    // With positive weights a span lies within its own control points.
    let within = n.weights.iter().all(|w| *w > 0.0);
    let mut spans: Vec<(f64, f64, usize)> = Vec::new();
    for i in p..n.control.len() {
        let (u0, u1) = (n.knots[i], n.knots[i + 1]);
        if u1 <= u0 {
            continue;
        }
        let one = within
            && Rect::of_points(n.control[i - p..=i].iter().copied()).is_some_and(|hull| {
                dist(hull.min, hull.max) <= near || window.is_some_and(|w| !w.intersects(&hull))
            });
        spans.push((u0, u1, if one { 1 } else { chords(n, u0, u1, near) }));
    }
    let total: usize = spans.iter().map(|s| s.2).sum();
    let (_, end) = n.domain();
    let mut out: Vec<P2> = Vec::new();
    for (u0, u1, count) in spans {
        let count = if total > MAX_CHORDS {
            (count * MAX_CHORDS / total).max(1)
        } else {
            count
        };
        for k in 0..count {
            let at = n.point(u0 + (u1 - u0) * k as f64 / count as f64);
            // Zoomed out, points closer than the view shows are left out.
            if out.last().is_none_or(|last| dist(*last, at) > near) {
                out.push(at);
            }
        }
    }
    if out.is_empty() {
        out.push(n.point(n.domain().0));
    }
    out.push(n.point(end));
    out
}

/// How many chords of equal parameter steps follow a knot span within
/// `tolerance`: a chord over a step `h` lies within `h²/8` of the largest
/// second derivative from its curve. Within a span that derivative is a
/// polynomial, a cubic spline's largest at an end of the span.
fn chords(n: &Nurbs, u0: f64, u1: f64, tolerance: f64) -> usize {
    let looks = if n.weights.is_empty() {
        n.degree.max(1)
    } else {
        2 * n.degree.max(1)
    };
    // Just inside the span: at a knot the derivative may be the next one's.
    let inside = 1e-6;
    let bend = (0..=looks)
        .map(|k| {
            let s = inside + (1.0 - 2.0 * inside) * k as f64 / looks as f64;
            let [x, y] = n.eval(u0 + (u1 - u0) * s)[2];
            x.hypot(y)
        })
        .fold(0.0, f64::max);
    let count = ((u1 - u0) * (bend / (8.0 * tolerance)).sqrt()).ceil();
    if count.is_finite() {
        (count as usize).clamp(1, MAX_SEGMENTS)
    } else {
        8 * n.degree.max(1)
    }
}
