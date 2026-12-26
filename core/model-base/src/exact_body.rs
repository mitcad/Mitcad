// SPDX-License-Identifier: MIT
//! A solid given face by face with the edges its faces share (mitcad#6787):
//! input of [`crate::kernel::Kernel::exact_body`].
//!
//! The model works out every surface, curve and corner; the kernel only
//! puts them together. Faces share their edges by index, so nothing is sewn
//! and no neighbour is guessed. Lengths are mm, angles radians.

use crate::topo::FaceName;
use mitcad_vec3::Vec3;

/// A space curve of an edge, by its parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum ExactCurve {
    /// `origin + t direction`, `direction` a unit vector: `t` is the length.
    Line { origin: Vec3, direction: Vec3 },
    /// `centre + radius (cos t x_axis + sin t (normal x x_axis))`.
    Circle {
        centre: Vec3,
        normal: Vec3,
        x_axis: Vec3,
        radius: f64,
    },
    /// Cubic pieces through `points` at the rising `params` with the
    /// derivatives `tangents` there.
    Cubic {
        params: Vec<f64>,
        points: Vec<Vec3>,
        tangents: Vec<Vec3>,
    },
}

/// An edge: its curve from the parameter `first` to `last` (`first <
/// last`), and the vertices there (the same one for a closed curve).
#[derive(Debug, Clone, PartialEq)]
pub struct ExactEdge {
    pub curve: ExactCurve,
    pub first: f64,
    pub last: f64,
    pub vertices: [usize; 2],
}

/// A curve in the parameters of a face's surface, at the edge's parameter.
#[derive(Debug, Clone, PartialEq)]
pub enum ExactCurve2 {
    /// Straight from `start` at the edge's first parameter to `end` at its
    /// last.
    Line { start: [f64; 2], end: [f64; 2] },
    /// As [`ExactCurve::Cubic`].
    Cubic {
        params: Vec<f64>,
        points: Vec<[f64; 2]>,
        tangents: Vec<[f64; 2]>,
    },
}

/// A surface, by its parameters `(u, v)`.
#[derive(Debug, Clone, PartialEq)]
pub enum ExactSurface {
    /// `origin + u x_axis + v y_axis`.
    Plane {
        origin: Vec3,
        x_axis: Vec3,
        y_axis: Vec3,
    },
    /// `origin + radius (cos u x_axis + sin u (axis x x_axis)) + v axis`.
    Cylinder {
        origin: Vec3,
        axis: Vec3,
        x_axis: Vec3,
        radius: f64,
    },
    /// `origin + (radius + v sin a) (cos u x_axis + sin u (axis x x_axis)) +
    /// v cos a axis`, `a` the half angle (between 0 and pi/2).
    Cone {
        origin: Vec3,
        axis: Vec3,
        x_axis: Vec3,
        radius: f64,
        half_angle: f64,
    },
    /// Straight from a point of the first rail at `u` (`v = first`) to the
    /// second's (`v = last`); each rail cubic through its points at `params`
    /// with its tangents.
    Ruled {
        params: Vec<f64>,
        points: [Vec<Vec3>; 2],
        tangents: [Vec<Vec3>; 2],
        first: f64,
        last: f64,
    },
}

/// An edge of a face's loop, run from its last vertex to its first when
/// `reversed`.
#[derive(Debug, Clone, PartialEq)]
pub struct ExactUse {
    pub edge: usize,
    pub reversed: bool,
    /// The edge on the face's surface; none on a plane, where the kernel
    /// works it out. An edge used twice by one face (the seam of a closed
    /// surface) gives one on each side.
    pub curve: Option<ExactCurve2>,
}

/// A face: its loops run with the face on their left seen against the
/// surface's own normal (`du x dv`); `reversed` when the solid's outside
/// lies against that normal.
#[derive(Debug, Clone, PartialEq)]
pub struct ExactFace {
    /// The whole name, piece numbers and all.
    pub name: FaceName,
    pub surface: ExactSurface,
    pub loops: Vec<Vec<ExactUse>>,
    pub reversed: bool,
}

/// Input of [`crate::kernel::Kernel::exact_body`].
#[derive(Debug, Clone, Default, PartialEq)]
pub struct ExactBodySpec {
    pub vertices: Vec<Vec3>,
    pub edges: Vec<ExactEdge>,
    pub faces: Vec<ExactFace>,
    /// How far an edge may lie from its vertices and its faces, mm.
    pub tolerance: f64,
}

/// The value and derivative of cubic pieces ([`ExactCurve::Cubic`]) at `t`.
pub fn cubic_at<const N: usize>(
    params: &[f64],
    points: &[[f64; N]],
    tangents: &[[f64; N]],
    t: f64,
) -> ([f64; N], [f64; N]) {
    let k = params
        .partition_point(|p| *p <= t)
        .clamp(1, params.len() - 1);
    let (a, b) = (params[k - 1], params[k]);
    let h = b - a;
    let s = (t - a) / h;
    let (s2, s3) = (s * s, s * s * s);
    let value = std::array::from_fn(|i| {
        (2.0 * s3 - 3.0 * s2 + 1.0) * points[k - 1][i]
            + (s3 - 2.0 * s2 + s) * h * tangents[k - 1][i]
            + (3.0 * s2 - 2.0 * s3) * points[k][i]
            + (s3 - s2) * h * tangents[k][i]
    });
    let slope = std::array::from_fn(|i| {
        (6.0 * s2 - 6.0 * s) / h * (points[k - 1][i] - points[k][i])
            + (3.0 * s2 - 4.0 * s + 1.0) * tangents[k - 1][i]
            + (3.0 * s2 - 2.0 * s) * tangents[k][i]
    });
    (value, slope)
}

impl ExactCurve {
    pub fn point(&self, t: f64) -> Vec3 {
        match self {
            Self::Line { origin, direction } => mitcad_vec3::add_scaled(*origin, *direction, t),
            Self::Circle {
                centre,
                normal,
                x_axis,
                radius,
            } => {
                let y = mitcad_vec3::cross(*normal, *x_axis);
                let (s, c) = t.sin_cos();
                std::array::from_fn(|i| centre[i] + radius * (c * x_axis[i] + s * y[i]))
            }
            Self::Cubic {
                params,
                points,
                tangents,
            } => cubic_at(params, points, tangents, t).0,
        }
    }
}

impl ExactCurve2 {
    /// The point at `t` of an edge from `first` to `last`.
    pub fn point(&self, t: f64, first: f64, last: f64) -> [f64; 2] {
        match self {
            Self::Line { start, end } => {
                let s = (t - first) / (last - first);
                std::array::from_fn(|i| start[i] + s * (end[i] - start[i]))
            }
            Self::Cubic {
                params,
                points,
                tangents,
            } => cubic_at(params, points, tangents, t).0,
        }
    }
}

impl ExactSurface {
    pub fn point(&self, uv: [f64; 2]) -> Vec3 {
        let [u, v] = uv;
        match self {
            Self::Plane {
                origin,
                x_axis,
                y_axis,
            } => std::array::from_fn(|i| origin[i] + u * x_axis[i] + v * y_axis[i]),
            Self::Cylinder {
                origin,
                axis,
                x_axis,
                radius,
            } => {
                let y = mitcad_vec3::cross(*axis, *x_axis);
                let (s, c) = u.sin_cos();
                std::array::from_fn(|i| {
                    origin[i] + radius * (c * x_axis[i] + s * y[i]) + v * axis[i]
                })
            }
            Self::Cone {
                origin,
                axis,
                x_axis,
                radius,
                half_angle,
            } => {
                let y = mitcad_vec3::cross(*axis, *x_axis);
                let (s, c) = u.sin_cos();
                let (sa, ca) = half_angle.sin_cos();
                let r = radius + v * sa;
                std::array::from_fn(|i| {
                    origin[i] + r * (c * x_axis[i] + s * y[i]) + v * ca * axis[i]
                })
            }
            Self::Ruled {
                params,
                points,
                tangents,
                first,
                last,
            } => {
                let w = (v - first) / (last - first);
                let a = cubic_at(params, &points[0], &tangents[0], u).0;
                let b = cubic_at(params, &points[1], &tangents[1], u).0;
                std::array::from_fn(|i| a[i] + w * (b[i] - a[i]))
            }
        }
    }

    /// The surface's own normal `du x dv` at `uv` (not a unit vector).
    pub fn normal(&self, uv: [f64; 2]) -> Vec3 {
        let [u, v] = uv;
        let (du, dv): (Vec3, Vec3) = match self {
            Self::Plane { x_axis, y_axis, .. } => (*x_axis, *y_axis),
            Self::Cylinder { axis, x_axis, .. } => {
                let y = mitcad_vec3::cross(*axis, *x_axis);
                let (s, c) = u.sin_cos();
                (std::array::from_fn(|i| c * y[i] - s * x_axis[i]), *axis)
            }
            Self::Cone {
                axis,
                x_axis,
                half_angle,
                ..
            } => {
                let y = mitcad_vec3::cross(*axis, *x_axis);
                let (s, c) = u.sin_cos();
                let (sa, ca) = half_angle.sin_cos();
                (
                    std::array::from_fn(|i| c * y[i] - s * x_axis[i]),
                    std::array::from_fn(|i| sa * (c * x_axis[i] + s * y[i]) + ca * axis[i]),
                )
            }
            Self::Ruled {
                params,
                points,
                tangents,
                first,
                last,
            } => {
                let w = (v - first) / (last - first);
                let (a, da) = cubic_at(params, &points[0], &tangents[0], u);
                let (b, db) = cubic_at(params, &points[1], &tangents[1], u);
                (
                    std::array::from_fn(|i| da[i] + w * (db[i] - da[i])),
                    std::array::from_fn(|i| (b[i] - a[i]) / (last - first)),
                )
            }
        };
        mitcad_vec3::cross(du, dv)
    }
}

impl ExactBodySpec {
    /// Whether every edge is run once each way by the faces, so that they
    /// close.
    pub fn closed(&self) -> bool {
        let mut uses = vec![[0_u32; 2]; self.edges.len()];
        for used in self.faces.iter().flat_map(|f| {
            f.loops
                .iter()
                .flatten()
                .map(|u| (u.edge, u.reversed != f.reversed))
        }) {
            uses[used.0][usize::from(used.1)] += 1;
        }
        !self.faces.is_empty() && uses.iter().all(|u| *u == [1, 1])
    }

    /// The most an edge lies off a vertex or off a surface it bounds, by
    /// points along it.
    pub fn deviation(&self) -> f64 {
        const STEPS: u32 = 24;
        let mut worst = 0.0_f64;
        for e in &self.edges {
            for (vertex, t) in e.vertices.iter().zip([e.first, e.last]) {
                worst = worst.max(mitcad_vec3::distance(
                    self.vertices[*vertex],
                    e.curve.point(t),
                ));
            }
        }
        for f in &self.faces {
            for used in f.loops.iter().flatten() {
                let e = &self.edges[used.edge];
                for i in 0..=STEPS {
                    let t = e.first + (e.last - e.first) * f64::from(i) / f64::from(STEPS);
                    let p = e.curve.point(t);
                    let off = match (&used.curve, &f.surface) {
                        (Some(c), surface) => {
                            mitcad_vec3::distance(p, surface.point(c.point(t, e.first, e.last)))
                        }
                        (
                            None,
                            ExactSurface::Plane {
                                origin,
                                x_axis,
                                y_axis,
                            },
                        ) => mitcad_vec3::dot(
                            mitcad_vec3::sub(p, *origin),
                            mitcad_vec3::cross(*x_axis, *y_axis),
                        )
                        .abs(),
                        (None, _) => f64::INFINITY,
                    };
                    worst = worst.max(off);
                }
            }
        }
        worst
    }
}
