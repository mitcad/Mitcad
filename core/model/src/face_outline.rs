// SPDX-License-Identifier: MIT
//! A flat face's outline as a component placed on it needs it
//! (mitcad#6892): its boundary curves, how far they reach along a
//! direction, how near they come to a point, and the face's middle.
//!
//! The middle is halfway between the outline's ends along the face's longest
//! straight edge and square to it. Holes in the face do not move it, as they
//! move its centre of mass: a component mounted on the middle stays there
//! when the mount's holes are made, and when the face changes size.

use crate::datum::{SurfaceGeometry, Vec3};
use crate::features::curve_loop::{closest, point_at, range};
use crate::features::geom_ref::{GeomRef, Resolver};
use crate::joints::{face_edge_axis, frame_along, frame_parts};
use crate::kernel::{Curve3, Kernel};
use crate::topo::{FaceBoundaryRef, FaceName, TopoName};
use mitcad_vec3::{add_scaled, cross, dot, norm, sub, unit};

/// A face's boundary curves with their edges' names where the kernel tells
/// them; empty when it cannot list them.
pub(crate) fn face_curves<K: Kernel>(
    kernel: &K,
    shape: &K::Shape,
    face: &FaceName,
) -> Vec<(Option<FaceBoundaryRef>, Curve3)> {
    match kernel.face_boundary(shape, face) {
        Ok(boundary) if !boundary.is_empty() => boundary
            .into_iter()
            .map(|(edge, curve)| (Some(edge), curve))
            .collect(),
        _ => kernel
            .curves_of(shape, &TopoName::Face(face.clone()))
            .unwrap_or_default()
            .into_iter()
            .map(|curve| (None, curve))
            .collect(),
    }
}

/// How far a curve reaches along the unit vector `way`: the least and the
/// greatest `dot(point, way)` of its points.
pub(crate) fn curve_reach(curve: &Curve3, way: Vec3) -> (f64, f64) {
    let along = |p: Vec3| dot(p, way);
    let ordered = |a: f64, b: f64| (a.min(b), a.max(b));
    match curve {
        Curve3::Point(p) => (along(*p), along(*p)),
        Curve3::Line { start, end } => ordered(along(*start), along(*end)),
        Curve3::Conic {
            center,
            normal,
            x_axis,
            major,
            minor,
            start,
            end,
            closed,
        } => {
            // center + major cos t x + minor sin t y along `way`: its
            // greatest at `top`, its least half a turn on.
            let x = major * dot(*x_axis, way);
            let y = minor * dot(cross(*normal, *x_axis), way);
            let (middle, reach) = (along(*center), x.hypot(y));
            if *closed {
                return (middle - reach, middle + reach);
            }
            let turn = std::f64::consts::TAU;
            let (first, last) = ordered(*start, *end);
            let passes = |t: f64| first + (t - first).rem_euclid(turn) <= last;
            let top = y.atan2(x);
            let at = |t: f64| middle + x * t.cos() + y * t.sin();
            let (low, high) = ordered(at(first), at(last));
            (
                if passes(top + turn / 2.0) {
                    middle - reach
                } else {
                    low
                },
                if passes(top) { middle + reach } else { high },
            )
        }
        Curve3::BSpline { .. } | Curve3::Helix { .. } => {
            let Some((t0, t1)) = range(curve) else {
                return (0.0, 0.0);
            };
            let at = |t: f64| along(point_at(curve, t));
            (
                -greatest(&|t| -at(t), t0, t1, samples(curve)),
                greatest(&at, t0, t1, samples(curve)),
            )
        }
    }
}

/// How many steps of its parameter a curve is searched in.
fn samples(curve: &Curve3) -> usize {
    match curve {
        Curve3::BSpline { poles, .. } => (poles.len() * 16).max(256),
        _ => 256,
    }
}

/// The greatest value of `f` from `t0` to `t1`: the best of `steps` steps,
/// refined by golden section between the steps beside it.
fn greatest(f: &dyn Fn(f64) -> f64, t0: f64, t1: f64, steps: usize) -> f64 {
    let at = |k: usize| t0 + (t1 - t0) * k as f64 / steps as f64;
    let best = (0..=steps)
        .max_by(|a, b| f(at(*a)).total_cmp(&f(at(*b))))
        .unwrap_or(0);
    let (mut a, mut b) = (at(best.saturating_sub(1)), at((best + 1).min(steps)));
    let ratio = (5f64.sqrt() - 1.0) / 2.0;
    for _ in 0..100 {
        let c = b - ratio * (b - a);
        let d = a + ratio * (b - a);
        if f(c) > f(d) {
            b = d;
        } else {
            a = c;
        }
    }
    f((a + b) / 2.0).max(f(at(best)))
}

/// How near a curve comes to a point.
pub(crate) fn curve_distance(curve: &Curve3, point: Vec3) -> Option<f64> {
    match curve {
        Curve3::Point(p) => Some(norm(sub(*p, point))),
        // Exact for a circle, whole or its arc's nearer end.
        Curve3::Conic {
            center,
            normal,
            major,
            minor,
            closed: true,
            ..
        } if (major - minor).abs() < 1e-12 => {
            let off = sub(point, *center);
            let height = dot(off, *normal);
            let flat = norm(add_scaled(off, *normal, -height));
            Some((flat - major).hypot(height))
        }
        _ => closest(curve, point).map(|(_, gap)| gap),
    }
}

/// The middle of what `curves` span on the plane through `origin` square to
/// `normal`, along `x` and square to it. None without curves.
pub(crate) fn outline_middle<'a>(
    curves: impl Iterator<Item = &'a Curve3>,
    origin: Vec3,
    normal: Vec3,
    x: Vec3,
) -> Option<Vec3> {
    let y = cross(normal, x);
    let mut spans: Option<[(f64, f64); 2]> = None;
    for curve in curves {
        let own = [curve_reach(curve, x), curve_reach(curve, y)];
        spans = Some(match spans {
            None => own,
            Some(so_far) => {
                std::array::from_fn(|i| (so_far[i].0.min(own[i].0), so_far[i].1.max(own[i].1)))
            }
        });
    }
    let [along, across] = spans?.map(|(low, high)| (low + high) / 2.0);
    let at = add_scaled(origin, x, along - dot(origin, x));
    Some(add_scaled(at, y, across - dot(origin, y)))
}

/// The middle of a flat face (see the module documentation), in its
/// component's coordinates. None for other geometry, a face that is not
/// planar, and where the kernel lists no boundary.
pub(crate) fn face_middle(r: &mut impl Resolver, geometry: &GeomRef) -> Option<Vec3> {
    let GeomRef::Face { body, face } = geometry else {
        return None;
    };
    let shape = r.shape(*body).ok()?;
    let face = crate::features::renamed::face_for(r, (*body, &shape), face).ok()?;
    let (origin, normal) = match r.kernel().face_geometry(&shape, &face).ok()? {
        SurfaceGeometry::Plane { origin, normal } => (origin, unit(normal)?),
        _ => return None,
    };
    let x =
        face_edge_axis(r, geometry).unwrap_or_else(|| frame_parts(&frame_along(origin, normal))[1]);
    let curves = face_curves(r.kernel(), &shape, &face);
    outline_middle(curves.iter().map(|(_, c)| c), origin, normal, x)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn line(start: Vec3, end: Vec3) -> Curve3 {
        Curve3::Line { start, end }
    }

    fn circle(center: Vec3, radius: f64) -> Curve3 {
        Curve3::Conic {
            center,
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: radius,
            minor: radius,
            start: 0.0,
            end: std::f64::consts::TAU,
            closed: true,
        }
    }

    #[test]
    fn a_hole_does_not_move_a_faces_middle() {
        let sides = [
            line([0.0, 0.0, 5.0], [100.0, 0.0, 5.0]),
            line([100.0, 0.0, 5.0], [100.0, 60.0, 5.0]),
            line([100.0, 60.0, 5.0], [0.0, 60.0, 5.0]),
            line([0.0, 60.0, 5.0], [0.0, 0.0, 5.0]),
            circle([20.0, 10.0, 5.0], 4.0),
        ];
        let middle = outline_middle(
            sides.iter(),
            [7.0, 3.0, 5.0],
            [0.0, 0.0, 1.0],
            [1.0, 0.0, 0.0],
        )
        .unwrap();
        assert!(norm(sub(middle, [50.0, 30.0, 5.0])) < 1e-9, "{middle:?}");
    }

    #[test]
    fn arcs_and_splines_reach_as_far_as_their_points() {
        // The upper half of a circle: up to its top, down to its ends.
        let arc = Curve3::Conic {
            center: [10.0, 0.0, 0.0],
            normal: [0.0, 0.0, 1.0],
            x_axis: [1.0, 0.0, 0.0],
            major: 5.0,
            minor: 5.0,
            start: 0.0,
            end: std::f64::consts::PI,
            closed: false,
        };
        let (low, high) = curve_reach(&arc, [0.0, 1.0, 0.0]);
        assert!(
            low.abs() < 1e-9 && (high - 5.0).abs() < 1e-9,
            "{low} {high}"
        );
        let (low, high) = curve_reach(&arc, [1.0, 0.0, 0.0]);
        assert!((low - 5.0).abs() < 1e-9 && (high - 15.0).abs() < 1e-9);
        // A parabola as a quadratic spline: its top is halfway to its pole.
        let spline = Curve3::BSpline {
            degree: 2,
            poles: vec![[0.0, 0.0, 0.0], [1.0, 2.0, 0.0], [2.0, 0.0, 0.0]],
            weights: Vec::new(),
            knots: vec![0.0, 0.0, 0.0, 1.0, 1.0, 1.0],
        };
        let (low, high) = curve_reach(&spline, [0.0, 1.0, 0.0]);
        assert!(
            low.abs() < 1e-9 && (high - 1.0).abs() < 1e-9,
            "{low} {high}"
        );
    }

    #[test]
    fn a_curves_distance_is_to_its_nearest_point() {
        let near = |curve: &Curve3, p: Vec3| curve_distance(curve, p).unwrap();
        assert!((near(&circle([0.0; 3], 10.0), [4.0, 0.0, 0.0]) - 6.0).abs() < 1e-9);
        assert!((near(&line([0.0; 3], [10.0, 0.0, 0.0]), [4.0, 3.0, 0.0]) - 3.0).abs() < 1e-9);
    }
}
