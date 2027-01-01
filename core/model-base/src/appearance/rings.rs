// SPDX-License-Identifier: MIT
//! The `rings` projection (mitcad#8222,
//! [`Projection::Rings`](super::Projection::Rings)): the image laid around
//! an axis, as the marks a lathe leaves. The image's width (u) runs around
//! the axis, its height (v) along the outline that would be turned: along
//! the axis on a cylinder's side, outward from the middle on a flat end.
//!
//! The rule, which the application's C++ (`app/render/RingProjection.hpp`,
//! for the shaded view, the render worker and the web export) follows
//! exactly:
//!
//! 1. The axis' direction is the body's grain direction (`set_body_grain`,
//!    the Appearance tool's Grain Direction), else the body's Z axis. A
//!    direction names no place, so each face finds its middle itself.
//! 2. A round face turns about its own middle: the point, seen along the
//!    axis, that its triangles' normals pass by nearest (area-weighted
//!    least squares), when they pass it within [`ROUND`] of its radius and
//!    turn enough to tell ([`TURNED`]).
//! 3. Any other face that faces along the axis (its normals within
//!    [`FACING`] of it in the mean) has its area's middle, or that of the
//!    body's round face nearest to it when that lies within [`NEAR`] of the
//!    face's reach: a shaft's end with a keyway keeps the shaft's axis.
//! 4. A face that is neither runs along the axis (a flat on a shaft, a
//!    block's side): the marks cross it in straight lines square to the
//!    axis.
//! 5. v is the way along the face's outline in mm: (radius, height along
//!    the axis) along the direction square to the face's mean normal, its
//!    larger part positive. u is the angle about the middle times the face's
//!    largest radius, that radius changed so that whole repeats of the image
//!    go round and no seam shows (with a texture turned by an angle one
//!    does). u runs the way that shows the image unmirrored from outside.
//! 6. Between the corners of a triangle both are read in a straight line,
//!    which rings are not: the triangles are halved at the edges whose
//!    middle is off by more than a two hundredth of the image, each edge judged by its ends
//!    alone, so that neighbours stay joined ([`RingFace::split`]).

use mitcad_vec3::{add, cross, dot, norm, scale, sub};

type V3 = [f64; 3];
/// A triangle's corners, counter-clockwise seen from outside.
pub type Triangle = [V3; 3];

/// How far a round face's normals may pass its middle, of its radius.
const ROUND: f64 = 0.15;
/// How much of a round face's normals must point across their main
/// direction (the smaller eigenvalue of their moment over the larger): an
/// arc of about 25 degrees.
const TURNED: f64 = 0.01;
/// The share of a face's normals along the axis for it to face along it.
const FACING: f64 = 0.7;
/// How near a round face's middle must be to a flat face's to be its
/// middle too, of the flat face's reach.
const NEAR: f64 = 0.1;
/// How often a triangle is halved at most.
const HALVINGS: u32 = 14;

/// Where a face's image lies.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Lay {
    /// Around `middle` (along [`RingFace`]'s x and y); `profile` is v's
    /// direction as (outward, along the axis), `way` the sign of u, `reach`
    /// the largest radius.
    Around {
        middle: [f64; 2],
        profile: [f64; 2],
        way: f64,
        reach: f64,
    },
    /// Straight across the axis.
    Straight { u: V3, v: V3 },
}

/// A face's place in the `rings` projection ([module documentation](self)).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingFace {
    axis: V3,
    x: V3,
    y: V3,
    lay: Lay,
}

/// A point's place in the image: its coordinates (mm) and the directions in
/// which they grow.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingPoint {
    pub at: [f64; 2],
    pub u: V3,
    pub v: V3,
}

/// A piece of a triangle ([`RingFace::split`]): each corner's weights of
/// the triangle's three corners, and its place in the image.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct RingPiece {
    pub weights: [[f64; 3]; 3],
    pub points: [RingPoint; 3],
}

/// The axis and two directions square to it, which depend on it alone.
fn frame(along: Option<V3>) -> (V3, V3, V3) {
    let axis = along
        .filter(|a| norm(*a) > 1e-12)
        .map_or([0.0, 0.0, 1.0], |a| scale(a, 1.0 / norm(a)));
    let mut least = 0;
    for k in 1..3 {
        if axis[k].abs() < axis[least].abs() - 1e-9 {
            least = k;
        }
    }
    let mut e = [0.0; 3];
    e[least] = 1.0;
    let x = sub(e, scale(axis, dot(axis, e)));
    let x = scale(x, 1.0 / norm(x));
    (axis, x, cross(axis, x))
}

/// The areas, unit normals and middles of a face's triangles, those without
/// an area left out.
fn facets(face: &[Triangle]) -> Vec<(f64, V3, V3)> {
    face.iter()
        .filter_map(|[a, b, c]| {
            let n = cross(sub(*b, *a), sub(*c, *a));
            let length = norm(n);
            (length > 0.0).then(|| {
                let middle = scale(add(add(*a, *b), *c), 1.0 / 3.0);
                (0.5 * length, scale(n, 1.0 / length), middle)
            })
        })
        .collect()
}

/// A round face's middle seen along the axis (rule 2.).
fn round_middle(facets: &[(f64, V3, V3)], x: V3, y: V3) -> Option<[f64; 2]> {
    let (mut xx, mut xy, mut yy, mut bx, mut by, mut area) = (0.0, 0.0, 0.0, 0.0, 0.0, 0.0);
    for (a, n, p) in facets {
        let m = [dot(*n, x), dot(*n, y)];
        let d = m[0] * dot(*p, x) + m[1] * dot(*p, y);
        xx += a * m[0] * m[0];
        xy += a * m[0] * m[1];
        yy += a * m[1] * m[1];
        bx += a * m[0] * d;
        by += a * m[1] * d;
        area += a;
    }
    let sum = xx + yy;
    let apart = ((xx - yy) * (xx - yy) + 4.0 * xy * xy).sqrt();
    if sum <= 1e-4 * area || sum - apart < TURNED * (sum + apart) {
        return None;
    }
    let determinant = xx * yy - xy * xy;
    let middle = [
        (yy * bx - xy * by) / determinant,
        (xx * by - xy * bx) / determinant,
    ];
    let (mut off, mut reach) = (0.0, 0.0);
    for (a, n, p) in facets {
        let m = [dot(*n, x), dot(*n, y)];
        let to = [dot(*p, x) - middle[0], dot(*p, y) - middle[1]];
        let passes = m[0] * to[1] - m[1] * to[0];
        off += a * passes * passes;
        reach += a * (m[0] * m[0] + m[1] * m[1]) * (to[0] * to[0] + to[1] * to[1]);
    }
    (off <= ROUND * ROUND * reach).then_some(middle)
}

/// Where the image lies on each face of a body: `faces` all its faces'
/// triangles, `along` its grain direction (rule 1.).
pub fn ring_faces(faces: &[Vec<Triangle>], along: Option<V3>) -> Vec<RingFace> {
    let (axis, x, y) = frame(along);
    let facets: Vec<_> = faces.iter().map(|face| facets(face)).collect();
    let round: Vec<Option<[f64; 2]>> = facets.iter().map(|f| round_middle(f, x, y)).collect();
    faces
        .iter()
        .zip(&facets)
        .zip(&round)
        .map(|((face, facets), own)| RingFace {
            axis,
            x,
            y,
            lay: lay(face, facets, *own, &round, axis, x, y),
        })
        .collect()
}

fn lay(
    face: &[Triangle],
    facets: &[(f64, V3, V3)],
    own: Option<[f64; 2]>,
    round: &[Option<[f64; 2]>],
    axis: V3,
    x: V3,
    y: V3,
) -> Lay {
    let seen = |p: V3| [dot(p, x), dot(p, y)];
    let apart = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).hypot(a[1] - b[1]);
    let reach_from = |middle: [f64; 2]| {
        face.iter()
            .flatten()
            .map(|p| apart(seen(*p), middle))
            .fold(0.0, f64::max)
    };
    let area: f64 = facets.iter().map(|f| f.0).sum();
    let mut normal = [0.0; 3];
    let mut middle = [0.0; 2];
    for (a, n, p) in facets {
        normal = add(normal, scale(*n, a / area));
        let p = seen(*p);
        middle = [middle[0] + p[0] * a / area, middle[1] + p[1] * a / area];
    }
    let facing = dot(normal, axis);
    if own.is_none() && facing.abs() < FACING && norm(normal) > 0.1 {
        let u = cross(axis, normal);
        let u = scale(u, 1.0 / norm(u));
        let v = cross(scale(normal, 1.0 / norm(normal)), u);
        return Lay::Straight { u, v };
    }
    let middle = own.unwrap_or_else(|| {
        let mut near = NEAR * reach_from(middle);
        let mut found = middle;
        for other in round.iter().flatten() {
            if apart(*other, middle) < near {
                near = apart(*other, middle);
                found = *other;
            }
        }
        found
    });
    // The mean normal as (outward, along the axis).
    let mut mean = [0.0, facing];
    for (a, n, p) in facets {
        let to = [seen(*p)[0] - middle[0], seen(*p)[1] - middle[1]];
        let r = to[0].hypot(to[1]);
        if r > 0.0 {
            mean[0] += a / area * (dot(*n, x) * to[0] + dot(*n, y) * to[1]) / r;
        }
    }
    if own.is_none() && facing.abs() >= FACING {
        // Flat or nearly: v straight outward.
        mean[0] = 0.0;
    }
    let length = mean[0].hypot(mean[1]);
    let mut profile = if length > 1e-3 {
        [-mean[1] / length, mean[0] / length]
    } else {
        [0.0, 1.0]
    };
    let larger = usize::from(profile[1].abs() >= profile[0].abs());
    if profile[larger] < 0.0 {
        profile = [-profile[0], -profile[1]];
    }
    let way = if profile[1] * mean[0] - profile[0] * mean[1] < 0.0 {
        -1.0
    } else {
        1.0
    };
    Lay::Around {
        middle,
        profile,
        way,
        reach: reach_from(middle),
    }
}

/// The angle in (-pi, pi].
fn wrapped(angle: f64) -> f64 {
    use std::f64::consts::{PI, TAU};
    let turned = angle.rem_euclid(TAU);
    if turned > PI { turned - TAU } else { turned }
}

impl RingFace {
    /// The point about the middle: (outward x, outward y, height).
    fn about(&self, middle: [f64; 2], p: V3) -> V3 {
        [
            dot(p, self.x) - middle[0],
            dot(p, self.y) - middle[1],
            dot(p, self.axis),
        ]
    }

    /// The radius u is measured at: the largest, changed to whole repeats
    /// of `width` mm.
    fn measured(reach: f64, width: f64) -> f64 {
        use std::f64::consts::TAU;
        (TAU * reach / width).round().max(1.0) * width / TAU
    }

    /// A point's place in an image `width` mm wide, its angle taken within
    /// half a turn of `near`.
    fn place(&self, p: V3, width: f64, near: f64) -> RingPoint {
        match self.lay {
            Lay::Straight { u, v } => RingPoint {
                at: [dot(p, u), dot(p, v)],
                u,
                v,
            },
            Lay::Around {
                middle,
                profile,
                way,
                reach,
            } => {
                let [a, b, height] = self.about(middle, p);
                let r = a.hypot(b);
                let angle = if r > 1e-9 {
                    near + wrapped(b.atan2(a) - near)
                } else {
                    near
                };
                let (sin, cos) = angle.sin_cos();
                let outward = add(scale(self.x, cos), scale(self.y, sin));
                let around = add(scale(self.x, -sin), scale(self.y, cos));
                RingPoint {
                    at: [
                        way * angle * Self::measured(reach, width),
                        profile[0] * r + profile[1] * height,
                    ],
                    u: scale(around, way),
                    v: add(scale(outward, profile[0]), scale(self.axis, profile[1])),
                }
            }
        }
    }

    /// A point's coordinates (mm) in an image `width` mm wide.
    pub fn point(&self, p: V3, width: f64) -> [f64; 2] {
        self.place(p, width, 0.0).at
    }

    /// Whether the edge's middle lies further than `tolerance` (mm) from
    /// where a straight line between its ends puts it.
    fn bends(&self, p: V3, q: V3, tolerance: f64) -> bool {
        let Lay::Around {
            middle, profile, ..
        } = self.lay
        else {
            return false;
        };
        let a = self.about(middle, p);
        let b = self.about(middle, q);
        let m = scale(add(a, b), 0.5);
        let radius = |p: V3| p[0].hypot(p[1]);
        let outward = (radius(m) - 0.5 * (radius(a) + radius(b))) * profile[0];
        if outward.abs() > tolerance {
            return true;
        }
        if radius(a) <= 1e-9 || radius(b) <= 1e-9 {
            return false;
        }
        let angle = |p: V3| p[1].atan2(p[0]);
        let half = 0.5 * wrapped(angle(b) - angle(a));
        let off = wrapped(angle(m) - angle(a) - half).abs();
        off * radius(m) > tolerance
    }

    /// The triangle in pieces small enough that the image, `size` mm large,
    /// may be read in a straight line between their corners (rule 6.).
    pub fn split(&self, triangle: Triangle, size: [f64; 2]) -> Vec<RingPiece> {
        let tolerance = match self.lay {
            Lay::Around { reach, .. } => (0.005 * size[0].min(size[1])).max(0.0005 * reach),
            Lay::Straight { .. } => 0.0,
        };
        let point = |w: [f64; 3]| {
            add(
                add(scale(triangle[0], w[0]), scale(triangle[1], w[1])),
                scale(triangle[2], w[2]),
            )
        };
        let between = |a: [f64; 3], b: [f64; 3]| scale(add(a, b), 0.5);
        let mut pieces = Vec::new();
        let mut left = vec![([[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]], 0)];
        while let Some((w, depth)) = left.pop() {
            let corners = w.map(point);
            let bent = [0, 1, 2].map(|k| {
                depth < HALVINGS && self.bends(corners[k], corners[(k + 1) % 3], tolerance)
            });
            // The edge from which the pieces are named: the only one halved,
            // or the only one not.
            let count = bent.iter().filter(|b| **b).count();
            let first = match count {
                1 => bent.iter().position(|b| *b).unwrap_or(0),
                2 => bent.iter().position(|b| !*b).unwrap_or(0),
                _ => 0,
            };
            let [i, j, k] = [0, 1, 2].map(|n| w[(first + n) % 3]);
            let next = depth + 1;
            match count {
                0 => pieces.push(self.piece(w, corners, size[0])),
                1 => {
                    let m = between(i, j);
                    left.extend([([i, m, k], next), ([m, j, k], next)]);
                }
                2 => {
                    let (a, b) = (between(j, k), between(k, i));
                    left.extend([([a, k, b], next), ([i, j, a], next), ([i, a, b], next)]);
                }
                _ => {
                    let (a, b, c) = (between(i, j), between(j, k), between(k, i));
                    left.extend([
                        ([i, a, c], next),
                        ([a, j, b], next),
                        ([c, b, k], next),
                        ([a, b, c], next),
                    ]);
                }
            }
        }
        pieces
    }

    fn piece(&self, weights: [[f64; 3]; 3], corners: Triangle, width: f64) -> RingPiece {
        let near = match self.lay {
            Lay::Around { middle, .. } => {
                let sum = add(add(corners[0], corners[1]), corners[2]);
                let [a, b, _] = self.about(middle, scale(sum, 1.0 / 3.0));
                b.atan2(a)
            }
            Lay::Straight { .. } => 0.0,
        };
        RingPiece {
            weights,
            points: corners.map(|p| self.place(p, width, near)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::f64::consts::TAU;

    /// A cylinder of radius `r` from the origin along `axis` (0: X, 1: Y,
    /// 2: Z), `offset` beside it, 48 sided: its side, its far end (one fan
    /// without a point in the middle, as a mesher makes it) and its near.
    fn cylinder(r: f64, h: f64, axis: usize, offset: [f64; 2]) -> Vec<Vec<Triangle>> {
        let at = |i: usize, z: f64| {
            let (sin, cos) = (TAU * (i % 48) as f64 / 48.0).sin_cos();
            let mut p = [0.0; 3];
            p[axis] = z;
            p[(axis + 1) % 3] = offset[0] + r * cos;
            p[(axis + 2) % 3] = offset[1] + r * sin;
            p
        };
        let side = (0..48)
            .flat_map(|i| {
                [
                    [at(i, 0.0), at(i + 1, 0.0), at(i + 1, h)],
                    [at(i, 0.0), at(i + 1, h), at(i, h)],
                ]
            })
            .collect();
        let far = (1..47)
            .map(|i| [at(0, h), at(i, h), at(i + 1, h)])
            .collect();
        let near = (1..47)
            .map(|i| [at(0, 0.0), at(i + 1, 0.0), at(i, 0.0)])
            .collect();
        vec![side, far, near]
    }

    fn close(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// Turned marks on a cylinder about the given direction, or about the
    /// body's Z without one, wherever the cylinder stands: on its side they
    /// run round the axis, one after another along it, a whole number of
    /// images round; on its ends they are circles about its middle although
    /// the end's triangles have corners on its rim only.
    #[test]
    fn turned_marks_run_round_the_given_axis_or_z() {
        let size = [40.0, 12.0];
        for (axis, along) in [(0, Some([2.0, 0.0, 0.0])), (2, None)] {
            let mut z = [0.0; 3];
            z[axis] = 1.0;
            let faces = cylinder(25.0, 60.0, axis, [70.0, -30.0]);
            let rings = ring_faces(&faces, along);
            for (k, (face, ring)) in faces.iter().zip(&rings).enumerate() {
                let mut area = 0.0;
                for triangle in face {
                    for piece in ring.split(*triangle, size) {
                        let corners = piece.weights.map(|w| {
                            add(
                                add(scale(triangle[0], w[0]), scale(triangle[1], w[1])),
                                scale(triangle[2], w[2]),
                            )
                        });
                        let normal =
                            cross(sub(corners[1], corners[0]), sub(corners[2], corners[0]));
                        area += 0.5 * norm(normal);
                        for (p, point) in corners.iter().zip(&piece.points) {
                            // Along a mark: square to the axis, and to the
                            // way outward from it.
                            assert!(close(dot(point.u, z), 0.0));
                            assert!(dot(cross(point.u, point.v), normal) > 0.0, "mirrored");
                            let r = (p[(axis + 1) % 3] - 70.0).hypot(p[(axis + 2) % 3] + 30.0);
                            let v = if k == 0 { p[axis] } else { r };
                            assert!((point.at[1] - v).abs() < 1e-3, "{:?} {v}", point.at);
                        }
                        // In the middle of the piece as well.
                        let sum = add(add(corners[0], corners[1]), corners[2]);
                        let m = scale(sum, 1.0 / 3.0);
                        let read = piece.points.iter().map(|p| p.at[1]).sum::<f64>() / 3.0;
                        assert!((read - ring.point(m, size[0])[1]).abs() < 0.2);
                    }
                }
                let whole: f64 = facets(face).iter().map(|f| f.0).sum();
                assert!((area - whole).abs() < 1e-6 * whole, "{area} {whole}");
            }
            // Whole images round: half a turn on either way is the same
            // place of the image.
            let mut a = [0.0; 3];
            a[(axis + 1) % 3] = 70.0 - 25.0;
            a[(axis + 2) % 3] = -30.0 + 1e-9;
            let mut b = a;
            b[(axis + 2) % 3] = -30.0 - 1e-9;
            let turn =
                (rings[0].point(a, size[0])[0] - rings[0].point(b, size[0])[0]).abs() / size[0];
            assert!(turn > 0.5 && (turn - turn.round()).abs() < 1e-6, "{turn}");
        }
    }

    /// A block's sides take straight marks square to the axis, its top
    /// circles about its own middle.
    #[test]
    fn a_block_has_straight_marks_on_its_sides_and_circles_on_its_top() {
        let quad = |a: V3, b: V3, c: V3, d: V3| vec![[a, b, c], [a, c, d]];
        let top = quad(
            [0.0, 0.0, 9.0],
            [80.0, 0.0, 9.0],
            [80.0, 40.0, 9.0],
            [0.0, 40.0, 9.0],
        );
        let front = quad(
            [0.0, 0.0, 0.0],
            [80.0, 0.0, 0.0],
            [80.0, 0.0, 9.0],
            [0.0, 0.0, 9.0],
        );
        let rings = ring_faces(&[top, front.clone()], None);
        assert!(close(rings[0].point([50.0, 20.0, 9.0], 16.0)[1], 10.0));
        assert!(close(rings[0].point([40.0, 10.0, 9.0], 16.0)[1], 10.0));
        assert_eq!(rings[1].split(front[0], [16.0, 16.0]).len(), 1);
        let [a, b] = [[10.0, 0.0, 4.0], [60.0, 0.0, 4.0]].map(|p| rings[1].point(p, 16.0));
        assert!(close(b[0] - a[0], 50.0) && close(a[1], 4.0) && close(b[1], 4.0));
    }
}
