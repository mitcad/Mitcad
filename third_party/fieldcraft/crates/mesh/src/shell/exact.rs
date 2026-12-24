//! The shell mesher's exact decisions: which way a triangle faces, whether it has area, and the
//! Delaunay test on a plane, by the adaptive predicates of [`crate::predicates`] (Shewchuk,
//! *Adaptive Precision Floating-Point Arithmetic and Fast Robust Geometric Predicates*, DCG
//! 18:305–363, 1997), never by the sign of a rounded product (AGENTS.md, "Robust geometry").
//!
//! A triangle *faces* a point when the point lies on the side its right-hand normal points to:
//! the exact sign of the tetrahedron the triangle spans with it ([`tet_volume_sign`]). Against a
//! point off a reference triangle on its normal side (its *apex*), that tells exactly whether
//! another triangle turned over, or has no area seen from there (the four points coplanar).

use super::{P, normal};
use crate::predicates::{Point2, Point3, Sign, incircle, orient2d, snap_to_domain, tet_volume_sign};
use crate::tet::geometry::AnalyticSurface;
use crate::vec3::{add, cross, dot, norm, scale, sub};

/// `p` as a point of the predicates' domain (tessellation noise below it rounded to zero), or
/// none when a coordinate is outside it.
fn point(p: P) -> Option<Point3> {
    Point3::new(snap_to_domain(p[0]), snap_to_domain(p[1]), snap_to_domain(p[2])).ok()
}

/// The sign of the tetrahedron triangle `x` spans with `apex`: positive when `apex` lies on the
/// side of its right-hand normal, zero when coplanar (or a point is outside the domain).
pub(super) fn facing(x: [P; 3], apex: P) -> Sign {
    match (point(x[0]), point(x[1]), point(x[2]), point(apex)) {
        (Some(a), Some(b), Some(c), Some(d)) => tet_volume_sign(&a, &b, &c, &d),
        _ => Sign::Zero,
    }
}

/// A point off triangle `x` on its normal side (its centroid moved along its unit normal by its
/// longest edge), or none for a triangle without a normal.
pub(super) fn apex(x: [P; 3]) -> Option<P> {
    let n = normal(x[0], x[1], x[2]);
    let l = norm(n);
    let size = crate::vec3::dist(x[0], x[1]).max(crate::vec3::dist(x[1], x[2])).max(crate::vec3::dist(x[2], x[0]));
    (l > 0.0 && l.is_finite()).then(|| add(centroid(x), scale(n, size / l)))
}

/// The centroid of triangle `x`.
pub(super) fn centroid(x: [P; 3]) -> P {
    scale(add(add(x[0], x[1]), x[2]), 1.0 / 3.0)
}

/// Whether `after` faces the same way as `before`, the triangle it replaces or comes from:
/// both face `before`'s apex, exactly. False when either has no area seen from there.
pub(super) fn same_facing(before: [P; 3], after: [P; 3]) -> bool {
    apex(before).is_some_and(|a| facing(before, a) == Sign::Positive && facing(after, a) == Sign::Positive)
}

/// Whether `a, b, c` lie on one line: exactly, every triangle spanned with a point off them is
/// flat (the apex of the triangle's rounded normal is off the line whenever the line has length).
pub(super) fn collinear(a: P, b: P, c: P) -> bool {
    let x = [a, b, c];
    match apex(x) {
        Some(p) => facing(x, p) == Sign::Zero,
        // No normal in floating point: one off each coordinate axis decides it.
        None => (0..3).all(|k| {
            let mut off = centroid(x);
            off[k] += 1.0 + off[k].abs();
            facing(x, off) == Sign::Zero
        }),
    }
}

/// A plane's own coordinates: an origin and two unit axes in it.
#[derive(Debug, Clone, Copy)]
pub(super) struct PlaneFrame {
    origin: P,
    u: P,
    v: P,
}

impl PlaneFrame {
    /// The frame of a plane face's exact surface; none for another surface.
    pub(super) fn of(surface: Option<&AnalyticSurface>) -> Option<PlaneFrame> {
        let Some(&AnalyticSurface::Plane { normal: n, point }) = surface else { return None };
        // The axis least along the normal, crossed with it: a unit vector in the plane.
        let a = n.map(f64::abs);
        let k = if a[0] <= a[1] && a[0] <= a[2] {
            0
        } else if a[1] <= a[2] {
            1
        } else {
            2
        };
        let mut e = [0.0; 3];
        e[k] = 1.0;
        let u = cross(n, e);
        let lu = norm(u);
        if !(lu > 0.0 && lu.is_finite()) {
            return None;
        }
        let u = scale(u, 1.0 / lu);
        let v = cross(n, u);
        let lv = norm(v);
        (lv > 0.0 && lv.is_finite()).then(|| PlaneFrame { origin: point, u, v: scale(v, 1.0 / lv) })
    }

    fn at(&self, p: P) -> Option<Point2> {
        let d = sub(p, self.origin);
        Point2::new(snap_to_domain(dot(d, self.u)), snap_to_domain(dot(d, self.v))).ok()
    }

    /// Whether `d` lies strictly inside the circle through `a, b, c` (all on the plane), in the
    /// plane's coordinates, exactly: the Delaunay test of the edge `a`–`b` between triangles
    /// `a, b, c` and `b, a, d`. Cocircular points (or points outside the domain) are not inside.
    pub(super) fn in_circle(&self, a: P, b: P, c: P, d: P) -> bool {
        let (Some(a), Some(b), Some(c), Some(d)) = (self.at(a), self.at(b), self.at(c), self.at(d)) else { return false };
        let o = orient2d(&a, &b, &c);
        o != Sign::Zero && incircle(&a, &b, &c, &d) == o
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facing_and_turning_are_exact() {
        let t = [[0.0, 0.0, 0.0], [1.0, 0.0, 0.0], [0.0, 1.0, 0.0]];
        assert!(same_facing(t, t));
        assert!(!same_facing(t, [t[0], t[2], t[1]]));
        // A sliver a rounding error off its line still has area: it is not collinear.
        assert!(!collinear([0.0; 3], [1.0, 0.0, 0.0], [0.5, 1e-30, 0.0]));
        assert!(collinear([0.0; 3], [1.0, 1.0, 1.0], [3.0, 3.0, 3.0]));
        assert!(collinear([0.0; 3], [0.0; 3], [0.0; 3]));
        assert!(!same_facing(t, [t[0], t[1], [2.0, 0.0, 0.0]]));
    }

    #[test]
    fn delaunay_on_a_tilted_plane() {
        let n = scale([1.0, 1.0, 1.0], 1.0 / 3f64.sqrt());
        let frame = PlaneFrame::of(Some(&AnalyticSurface::Plane { normal: n, point: [0.0; 3] })).unwrap();
        // A square in the plane: the fourth corner is on the circle, a point inside is inside.
        let (u, v) = (frame.u, frame.v);
        let at = |s: f64, t: f64| add(scale(u, s), scale(v, t));
        assert!(frame.in_circle(at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(0.9, 0.9)));
        assert!(!frame.in_circle(at(0.0, 0.0), at(1.0, 0.0), at(0.0, 1.0), at(1.2, 1.2)));
        assert!(PlaneFrame::of(Some(&AnalyticSurface::Sphere { center: [0.0; 3], radius: 1.0 })).is_none());
    }
}
