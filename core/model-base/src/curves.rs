// SPDX-License-Identifier: MIT
//! Points and ends of the kernel's 3D curves and of sweep paths (F3), plain
//! geometry without the model (mitcad#777: below the model, next to the
//! [`Kernel`] trait, for the mock kernel too).

use mitcad_vec3::{add, cross, distance, scale, sub};

use crate::kernel::Curve3;
#[cfg(doc)]
use crate::kernel::Kernel;
use crate::sweeps::PathCurve;

const TAU: f64 = std::f64::consts::TAU;

/// A point of a conic at parameter `t`.
pub fn conic_point(
    center: [f64; 3],
    normal: [f64; 3],
    x_axis: [f64; 3],
    (major, minor): (f64, f64),
    t: f64,
) -> [f64; 3] {
    let y_axis = crate::profile::cross(normal, x_axis);
    add(
        center,
        add(
            scale(x_axis, major * t.cos()),
            scale(y_axis, minor * t.sin()),
        ),
    )
}

/// A point of a helix at parameter `t` (see [`Curve3::Helix`]).
pub fn helix_point(
    center: [f64; 3],
    axis: [f64; 3],
    x_axis: [f64; 3],
    (radius, pitch): (f64, f64),
    t: f64,
) -> [f64; 3] {
    add(
        conic_point(center, axis, x_axis, (radius, radius), t),
        scale(axis, pitch * t / TAU),
    )
}

/// A point of a B-spline with its full knot vector (de Boor, rational in
/// homogeneous coordinates).
pub fn bspline_point(
    degree: usize,
    poles: &[[f64; 3]],
    weights: &[f64],
    knots: &[f64],
    t: f64,
) -> [f64; 3] {
    let n = poles.len();
    let p = degree;
    let mut k = p;
    while k + 1 < n && knots[k + 1] <= t {
        k += 1;
    }
    let mut d: Vec<[f64; 4]> = (0..=p)
        .map(|j| {
            let i = k + j - p;
            let w = weights.get(i).copied().unwrap_or(1.0);
            let q = poles[i];
            [q[0] * w, q[1] * w, q[2] * w, w]
        })
        .collect();
    for r in 1..=p {
        for j in (r..=p).rev() {
            let i = k + j - p;
            let span = knots[i + p + 1 - r] - knots[i];
            let alpha = if span == 0.0 {
                0.0
            } else {
                (t - knots[i]) / span
            };
            d[j] = std::array::from_fn(|c| (1.0 - alpha) * d[j - 1][c] + alpha * d[j][c]);
        }
    }
    let h = d[p];
    [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
}

/// The start and end of an open curve; None for a closed one.
pub fn curve_ends(curve: &Curve3) -> Option<([f64; 3], [f64; 3])> {
    match curve {
        Curve3::Point(p) => Some((*p, *p)),
        Curve3::Line { start, end } => Some((*start, *end)),
        Curve3::Conic { closed: true, .. } => None,
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            ..
        } => {
            let at = |t| conic_point(*center, *normal, *x_axis, (*major, *minor), t);
            Some((at(*start), at(*end)))
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
                return poles.first().zip(poles.last()).map(|(a, b)| (*a, *b));
            }
            let (t0, t1) = (knots[p], knots[poles.len()]);
            let a = bspline_point(p, poles, weights, knots, t0);
            let b = bspline_point(p, poles, weights, knots, t1);
            let size = poles.iter().flatten().fold(1.0_f64, |m, v| m.max(v.abs()));
            (distance(a, b) > 1e-9 * size).then_some((a, b))
        }
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => {
            let at = |t| helix_point(*center, *axis, *x_axis, (*radius, *pitch), t);
            Some((at(*start), at(*end)))
        }
    }
}

/// The directions of a curve at its start and at its end, along its run (of
/// any length), from its derivative there, not from a chord (mitcad#7051);
/// a closed conic's at the point it starts and ends at. None for a point.
/// A spline whose derivative vanishes at an end has the direction it
/// leaves or arrives in there.
pub fn end_tangents(curve: &Curve3) -> Option<([f64; 3], [f64; 3])> {
    match curve {
        Curve3::Point(_) => None,
        Curve3::Line { start, end } => {
            let d = sub(*end, *start);
            Some((d, d))
        }
        Curve3::Conic {
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
            ..
        } => {
            let y_axis = cross(*normal, *x_axis);
            let at = |t: f64| {
                add(
                    scale(*x_axis, -major * t.sin()),
                    scale(y_axis, minor * t.cos()),
                )
            };
            let first = at(*start);
            Some((first, if *closed { first } else { at(*end) }))
        }
        Curve3::Helix {
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
            ..
        } => {
            let y_axis = cross(*axis, *x_axis);
            let rise = scale(*axis, pitch / TAU);
            let at = |t: f64| {
                add(
                    add(
                        scale(*x_axis, -radius * t.sin()),
                        scale(y_axis, radius * t.cos()),
                    ),
                    rise,
                )
            };
            Some((at(*start), at(*end)))
        }
        Curve3::BSpline {
            degree,
            poles,
            weights,
            knots,
        } => {
            let p = *degree as usize;
            if p == 0 || poles.len() <= p || knots.len() != poles.len() + p + 1 {
                let (first, last) = (poles.first()?, poles.last()?);
                let d = sub(*last, *first);
                return Some((d, d));
            }
            // The first and the last knot span that has a length.
            let has_length = |k: &usize| knots[*k] < knots[*k + 1];
            let first = (p..poles.len()).find(has_length)?;
            let last = (p..poles.len()).rev().find(has_length)?;
            let leaving = |k: usize, at: f64, towards: f64| {
                leaving_direction(&span_poles(p, poles, weights, knots, k, at, towards))
            };
            Some((
                leaving(first, knots[first], knots[first + 1])?,
                scale(leaving(last, knots[last + 1], knots[last])?, -1.0),
            ))
        }
    }
}

/// The Bézier poles of a B-spline's knot span `k` (`knots[k] < knots[k +
/// 1]`), from its end at the knot `at` to its end at the knot `towards`:
/// the curve's blossom at the two knots, `towards` taken 0 to `degree`
/// times (rational in homogeneous coordinates, as [`bspline_point`]).
fn span_poles(
    degree: usize,
    poles: &[[f64; 3]],
    weights: &[f64],
    knots: &[f64],
    k: usize,
    at: f64,
    towards: f64,
) -> Vec<[f64; 3]> {
    let p = degree;
    (0..=p)
        .map(|count| {
            let mut d: Vec<[f64; 4]> = (k - p..=k)
                .map(|i| {
                    let w = weights.get(i).copied().unwrap_or(1.0);
                    let q = poles[i];
                    [q[0] * w, q[1] * w, q[2] * w, w]
                })
                .collect();
            for r in 1..=p {
                let t = if r <= count { towards } else { at };
                for j in (r..=p).rev() {
                    let i = k + j - p;
                    // (Holds the span `k`, so it is longer than zero.)
                    let alpha = (t - knots[i]) / (knots[i + p + 1 - r] - knots[i]);
                    d[j] = std::array::from_fn(|c| (1.0 - alpha) * d[j - 1][c] + alpha * d[j][c]);
                }
            }
            let h = d[p];
            [h[0] / h[3], h[1] / h[3], h[2] / h[3]]
        })
        .collect()
}

/// The direction in which a Bézier curve of these poles leaves the first
/// one: towards the next pole that is not at the same point. None when
/// they are all there.
fn leaving_direction(poles: &[[f64; 3]]) -> Option<[f64; 3]> {
    let first = *poles.first()?;
    let far = poles.iter().flatten().fold(0.0_f64, |m, v| m.max(v.abs()));
    let reach = poles
        .iter()
        .fold(0.0_f64, |m, q| m.max(distance(*q, first)));
    // Poles closer than this are one point, apart by rounding only.
    let same = 1e-9 * reach + 1e-12 * far;
    poles
        .iter()
        .find(|q| distance(**q, first) > same)
        .map(|q| sub(*q, first))
}

/// The curve run the other way.
pub fn reversed(curve: Curve3) -> Curve3 {
    match curve {
        Curve3::Point(p) => Curve3::Point(p),
        Curve3::Line { start, end } => Curve3::Line {
            start: end,
            end: start,
        },
        // With the normal reversed, the point at t is the old point at -t.
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => Curve3::Conic {
            center,
            normal: normal.map(|v| -v),
            x_axis,
            major,
            minor,
            start: -end,
            end: -start,
            closed,
        },
        Curve3::BSpline {
            degree,
            mut poles,
            mut weights,
            knots,
        } => {
            poles.reverse();
            weights.reverse();
            let (first, last) = (knots[0], knots[knots.len() - 1]);
            let knots = knots.iter().rev().map(|k| first + last - k).collect();
            Curve3::BSpline {
                degree,
                poles,
                weights,
                knots,
            }
        }
        // As a conic's: with the axis reversed the point at t is the old
        // point at -t (the rise turns with the axis).
        Curve3::Helix {
            center,
            axis,
            x_axis,
            radius,
            pitch,
            start,
            end,
        } => Curve3::Helix {
            center,
            axis: axis.map(|v| -v),
            x_axis,
            radius,
            pitch,
            start: -end,
            end: -start,
        },
    }
}

/// True when the path's last curve ends where its first starts (or it is
/// one closed curve), within [`join_tolerance`].
pub fn is_closed(path: &[PathCurve]) -> bool {
    let (Some(first), Some(last)) = (path.first(), path.last()) else {
        return false;
    };
    match (curve_ends(&first.curve), curve_ends(&last.curve)) {
        (None, _) => true,
        (Some((start, _)), Some((_, end))) => distance(start, end) <= join_tolerance(path),
        _ => false,
    }
}

/// The path run the other way.
pub fn reversed_path(path: Vec<PathCurve>) -> Vec<PathCurve> {
    path.into_iter()
        .rev()
        .map(|p| PathCurve {
            name: p.name,
            curve: reversed(p.curve),
        })
        .collect()
}

/// Ends closer than this join.
pub fn tolerance(path: &[PathCurve]) -> f64 {
    let mut size: f64 = 1.0;
    for piece in path {
        if let Some((a, b)) = curve_ends(&piece.curve) {
            size = a.iter().chain(&b).fold(size, |m, v| m.max(v.abs()));
        }
    }
    1e-6 * size
}

/// Ends closer than this join, wherever the path lies (mitcad#3555): 1e-6
/// of the path's size (the diagonal of the box round its pieces' ends, at
/// least 1 mm) plus 1e-11 of how far its ends lie from the origin, the
/// floating-point allowance Project has (`tolerance` in
/// core/sketch/src/project.rs, mitcad#3422). [`tolerance`] is a share of
/// that distance instead: 215 mm 215 km from the origin, where it joined
/// the ends of 10 mm pieces into one.
pub fn size_tolerance(path: &[PathCurve]) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut far = 0.0_f64;
    for piece in path {
        if let Some((a, b)) = curve_ends(&piece.curve) {
            for p in [a, b] {
                lo = std::array::from_fn(|k| lo[k].min(p[k]));
                hi = std::array::from_fn(|k| hi[k].max(p[k]));
                far = far.max(distance(p, [0.0; 3]));
            }
        }
    }
    let size = if lo[0] <= hi[0] {
        distance(lo, hi)
    } else {
        0.0
    };
    1e-6 * size.max(1.0) + 1e-11 * far
}

/// The most of [`tolerance`] that [`join_tolerance`] keeps (mm): the
/// import's default geometric tolerance (mitcad#224), which [`tolerance`]
/// reaches 10 m from the origin.
pub const JOIN_SHARE_LIMIT: f64 = 0.01;

/// Ends closer than this join in a feature's path (mitcad#3563): the
/// pieces of a Sweep's, Pipe's or Loft's path, rail or section, of a Rib's
/// or a Boundary Surface's curves, the ends of a 3D sketch's joined curves,
/// and whether a path is closed ([`is_closed`]).
///
/// It is [`size_tolerance`], by the size of the pieces wherever they lie,
/// but never less than [`tolerance`] (the share of the largest coordinate
/// the paths joined by before) up to [`JOIN_SHARE_LIMIT`]. Within 10 m of
/// the origin ends join as they did, so an imported body's edges whose ends
/// meet only within that share still make one path; 215 km away the share
/// was 215 mm, and the ends of 10 mm pieces became one point there and the
/// feature failed (it is 0.01 mm there now).
pub fn join_tolerance(path: &[PathCurve]) -> f64 {
    join_tolerance_of(
        path.iter()
            .filter_map(|p| curve_ends(&p.curve))
            .flat_map(|(a, b)| [a, b]),
    )
}

/// [`join_tolerance`] of these ends (a planar sketch's ends with z 0, the
/// ends of chains).
pub fn join_tolerance_of(ends: impl IntoIterator<Item = [f64; 3]>) -> f64 {
    let mut lo = [f64::INFINITY; 3];
    let mut hi = [f64::NEG_INFINITY; 3];
    let mut far = 0.0_f64;
    let mut largest = 1.0_f64;
    for p in ends {
        lo = std::array::from_fn(|k| lo[k].min(p[k]));
        hi = std::array::from_fn(|k| hi[k].max(p[k]));
        far = far.max(distance(p, [0.0; 3]));
        largest = p.iter().fold(largest, |m, v| m.max(v.abs()));
    }
    let size = if lo[0] <= hi[0] {
        distance(lo, hi)
    } else {
        0.0
    };
    let by_size = 1e-6 * size.max(1.0) + 1e-11 * far;
    by_size.max((1e-6 * largest).min(JOIN_SHARE_LIMIT))
}

#[cfg(test)]
mod join_tolerance_tests {
    use super::*;

    fn line(start: [f64; 3], end: [f64; 3]) -> PathCurve {
        PathCurve {
            name: "c1".to_owned(),
            curve: Curve3::Line { start, end },
        }
    }

    #[test]
    fn near_the_origin_it_is_at_least_the_share_of_the_coordinates() {
        // (mitcad#3563) A 10 mm piece 500 mm from the origin: the share of
        // its coordinates, 5e-4 mm, as before.
        let path = [line([500.0, 0.0, 0.0], [510.0, 0.0, 0.0])];
        assert!((join_tolerance(&path) - 1e-6 * 510.0).abs() < 1e-12);
        assert!(join_tolerance(&path) >= tolerance(&path));
        // At the origin by the pieces' size (at least 1 mm).
        let path = [line([0.0; 3], [0.5, 0.0, 0.0])];
        assert!((join_tolerance(&path) - 1e-6).abs() < 1e-11);
    }

    #[test]
    fn far_from_the_origin_it_stays_far_below_the_pieces() {
        // 215 km away the share was 215 mm; it stops at the limit, and the
        // ends of a U of three 10 mm lines stay 10 mm apart: not closed.
        let x0 = -215_000_000.0;
        let path = [
            line([x0, 0.0, 0.0], [x0 + 10.0, 0.0, 0.0]),
            line([x0 + 10.0, 0.0, 0.0], [x0 + 10.0, 10.0, 0.0]),
            line([x0 + 10.0, 10.0, 0.0], [x0, 10.0, 0.0]),
        ];
        assert!(tolerance(&path) > 200.0);
        assert_eq!(join_tolerance(&path), JOIN_SHARE_LIMIT);
        assert!(!is_closed(&path));
        // Closed when the last line comes back to the start.
        let mut square = path.to_vec();
        square.push(line([x0, 10.0, 0.0], [x0, 0.0, 0.0]));
        assert!(is_closed(&square));
    }
}
