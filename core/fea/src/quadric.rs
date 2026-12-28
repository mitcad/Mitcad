// SPDX-License-Identifier: MIT
//! A face's exact normals where it is a quadric: a cylinder, a cone, a
//! sphere, an ellipsoid.
//!
//! A mesh's nodes lie on the design's surface, but its quadratic triangles
//! leave it a little between them, and so do their normals: 0.02° to 0.2° on
//! a round face of usual elements. A frictionless round part that is free to
//! turn would be held by that error. The quadric through the nodes gives the
//! surface's own normals.

use mitcad_vec3::{self as v3, Vec3};

use crate::linalg::symmetric_eigen;

/// A quadric's terms at `p`: x², y², z², xy, yz, zx, x, y, z, 1.
fn terms([x, y, z]: Vec3) -> [f64; 10] {
    [x * x, y * y, z * z, x * y, y * z, z * x, x, y, z, 1.0]
}

/// The gradient of the quadric `q` at `p`: along its normal there.
fn gradient(q: &[f64; 10], [x, y, z]: Vec3) -> Vec3 {
    [
        2.0 * q[0] * x + q[3] * y + q[5] * z + q[6],
        2.0 * q[1] * y + q[3] * x + q[4] * z + q[7],
        2.0 * q[2] * z + q[4] * y + q[5] * x + q[8],
    ]
}

/// A quadric in a frame of its own: along the points' principal axes, each
/// measured by their spread along it, so that a shallow face and a long thin
/// one are as clear as a round one.
struct Quadric {
    centre: Vec3,
    /// Each axis over the points' spread along it.
    axes: [Vec3; 3],
    terms: [f64; 10],
}

impl Quadric {
    /// The one quadric through the points; none where they lie on several
    /// (a flat face), or on none.
    fn through(points: &[Vec3]) -> Option<Self> {
        let count = points.len() as f64;
        let sum = points.iter().fold([0.0; 3], |sum, p| v3::add(sum, *p));
        let centre = v3::scale(sum, 1.0 / count);
        let mut spread = [0.0; 9];
        for p in points {
            let from = v3::sub(*p, centre);
            for (i, a) in from.iter().enumerate() {
                for (j, b) in from.iter().enumerate() {
                    spread[3 * i + j] += a * b / count;
                }
            }
        }
        let (squares, directions) = symmetric_eigen(&spread, 3);
        if squares[0] <= FLAT * FLAT * squares[2] {
            return None;
        }
        let axes = [0, 1, 2].map(|k| {
            let d = &directions[k];
            v3::scale([d[0], d[1], d[2]], 1.0 / squares[k].sqrt())
        });
        let mut own = Self {
            centre,
            axes,
            terms: [0.0; 10],
        };
        let mut sum = [0.0; 100];
        for p in points {
            let row = terms(own.place(*p));
            for (i, a) in row.iter().enumerate() {
                for (j, b) in row.iter().enumerate() {
                    sum[10 * i + j] += a * b;
                }
            }
        }
        let (values, vectors) = symmetric_eigen(&sum, 10);
        if values[1] <= SEVERAL * values[9] {
            return None;
        }
        own.terms.copy_from_slice(&vectors[0]);
        let size = squares[2].sqrt();
        points
            .iter()
            .all(|p| {
                let value: f64 = terms(own.place(*p))
                    .iter()
                    .zip(&own.terms)
                    .map(|(a, b)| a * b)
                    .sum();
                value.abs() <= OFF * size * v3::norm(own.normal(*p))
            })
            .then_some(own)
    }

    fn place(&self, p: Vec3) -> Vec3 {
        let from = v3::sub(p, self.centre);
        self.axes.map(|axis| v3::dot(axis, from))
    }

    /// Along the surface's normal at `p`.
    fn normal(&self, p: Vec3) -> Vec3 {
        let slope = gradient(&self.terms, self.place(p));
        let parts = self.axes.iter().zip(slope);
        parts.fold([0.0; 3], |sum, (axis, s)| v3::add_scaled(sum, *axis, s))
    }
}

/// A face whose nodes spread this share as far along one axis as along
/// another is flat.
const FLAT: f64 = 1e-7;
/// The second eigenvalue over the last under which the points lie on more
/// than one quadric.
const SEVERAL: f64 = 1e-6;
/// How far a node may lie from the quadric, over the nodes' spread.
const OFF: f64 = 1e-6;
/// The cosine of the largest angle (1°) between an element's normal and the
/// surface's: more is another surface through the same nodes.
const SAME: f64 = 0.999_848;

/// The normals of a face at its nodes `points`, when they lie on a quadric
/// that is not flat; `normals` are the elements' own, which say the side,
/// and stand where the surface has none (a cone's tip). `corner`: which
/// nodes are an element's corners. A node between two corners may lie off
/// the surface (an edge kept straight).
pub(crate) fn exact_normals(
    points: &[Vec3],
    corner: &[bool],
    normals: &[Vec3],
) -> Option<Vec<Vec3>> {
    if points.len() < 10 {
        return None;
    }
    let quadric = Quadric::through(points).or_else(|| {
        let corners = points.iter().zip(corner).filter(|(_, own)| **own);
        let corners: Vec<Vec3> = corners.map(|(p, _)| *p).collect();
        (corners.len() >= 10).then(|| Quadric::through(&corners))?
    })?;
    let along: Vec<Vec3> = points.iter().map(|p| quadric.normal(*p)).collect();
    let steepest = along.iter().map(|g| v3::norm(*g)).fold(0.0, f64::max);
    along
        .iter()
        .zip(normals)
        .map(|(slope, own)| {
            let length = v3::norm(*slope);
            if length <= 1e-6 * steepest {
                return Some(*own);
            }
            let exact = v3::scale(*slope, 1.0 / length);
            let same = v3::dot(exact, *own);
            (same.abs() > SAME).then(|| v3::scale(exact, same.signum()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The nodes of a face over a grid and its true normals, each turned by
    /// up to 0.4°, more than an element's are.
    fn face(at: impl Fn(f64, f64) -> (Vec3, Vec3)) -> [Vec<Vec3>; 3] {
        let (mut points, mut exact, mut rough) = (Vec::new(), Vec::new(), Vec::new());
        for i in 0..5 {
            for j in 0..5 {
                let (p, n) = at(0.25 * f64::from(i), 0.25 * f64::from(j));
                points.push(p);
                exact.push(n);
                let shake = v3::scale([1.0, -0.5, 0.7], 0.005 * f64::from((i + 2 * j) % 3 - 1));
                rough.push(v3::unit(v3::add(n, shake)).unwrap());
            }
        }
        [points, exact, rough]
    }

    #[track_caller]
    fn found(at: impl Fn(f64, f64) -> (Vec3, Vec3)) {
        let [points, exact, rough] = face(at);
        let corner = vec![true; points.len()];
        let normals = exact_normals(&points, &corner, &rough).expect("a quadric");
        for (n, wanted) in normals.iter().zip(&exact) {
            assert!(v3::distance(*n, *wanted) < 1e-9, "{n:?} is not {wanted:?}");
        }
    }

    #[test]
    fn a_round_face_has_its_surfaces_normals() {
        // A quarter of a bore of radius 100 mm off the origin, facing in.
        found(|u, v| {
            let (s, c) = (1.5 * u).sin_cos();
            ([340.0 + 100.0 * c, 100.0 * s, 30.0 * v], [-c, -s, 0.0])
        });
        // A thin rod, and a face hardly curved.
        found(|u, v| {
            let (s, c) = (1.5 * u).sin_cos();
            ([c, s, 1000.0 * v], [c, s, 0.0])
        });
        found(|u, v| {
            let (s, c) = (0.02 * u).sin_cos();
            ([1000.0 * c, 1000.0 * s, 100.0 * v], [c, s, 0.0])
        });
        // A cone of 30° and a part of a sphere.
        found(|u, v| {
            let (s, c) = (1.5 * u).sin_cos();
            let r = 5.0 + 5.0 * v;
            let (rise, across) = 30f64.to_radians().sin_cos();
            let n = [across * c, across * s, -rise];
            ([r * c, r * s, r * across / rise], n)
        });
        found(|u, v| {
            let ((s, c), (t, d)) = (u.sin_cos(), v.sin_cos());
            let n = [c * d, s * d, t];
            (v3::scale(n, 7.0), n)
        });
    }

    #[test]
    fn a_flat_face_and_one_of_another_kind_keep_the_elements_normals() {
        let flat = face(|u, v| ([u, v, 0.0], [0.0, 0.0, 1.0]));
        let corner = vec![true; 25];
        assert_eq!(exact_normals(&flat[0], &corner, &flat[1]), None);
        assert_eq!(exact_normals(&flat[0], &corner, &flat[2]), None);
        // A wave both ways is no quadric.
        let wave = face(|u, v| {
            let ((s, c), (t, d)) = ((3.0 * u).sin_cos(), (3.0 * v).sin_cos());
            let n = v3::unit([-0.3 * c * d, 0.3 * s * t, 1.0]).unwrap();
            ([u, v, 0.1 * s * d], n)
        });
        assert_eq!(exact_normals(&wave[0], &corner, &wave[2]), None);
        // Nor are two rows of nodes enough for one.
        assert_eq!(exact_normals(&wave[0][..9], &corner, &wave[2]), None);
        assert_eq!(exact_normals(&[], &[], &[]), None);
    }

    /// A mid-edge node off the surface is passed over.
    #[test]
    fn a_straight_edge_does_not_hide_the_surface() {
        let [mut points, exact, rough] = face(|u, v| {
            let (s, c) = (1.5 * u).sin_cos();
            ([5.0 * c, 5.0 * s, 10.0 * v], [c, s, 0.0])
        });
        let mut corner = vec![true; points.len()];
        points[7] = v3::scale(points[7], 0.99);
        corner[7] = false;
        let normals = exact_normals(&points, &corner, &rough).expect("a quadric");
        assert!(v3::distance(normals[0], exact[0]) < 1e-9);
        assert!(v3::distance(normals[24], exact[24]) < 1e-9);
    }
}
