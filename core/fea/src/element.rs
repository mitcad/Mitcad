// SPDX-License-Identifier: MIT
//! The quadratic tetrahedron (tet10) and its boundary pieces: the
//! six-node triangle (tri6) and the three-node segment.
//!
//! Natural coordinates (ξ, η, ζ) with the volume coordinates
//! L0 = 1 − ξ − η − ζ, L1 = ξ, L2 = η, L3 = ζ; the corner shape functions
//! Li (2 Li − 1) and the mid-edge ones 4 La Lb (standard serendipity-free
//! quadratic Lagrange tetrahedron, see any FE textbook, e.g. Zienkiewicz,
//! Taylor and Zhu, "The Finite Element Method: Its Basis and Fundamentals",
//! chapter 6). Integration is full: the four-point rule of degree 2, exact
//! for the stiffness of a straight-sided element.

use mitcad_vec3::{self as v3, Vec3};

use crate::material::Elastic;
use crate::mesh::TET10_EDGES;

/// The four-point rule of degree 2 on the reference tetrahedron: points
/// and weights (the weights sum to its volume, 1/6).
pub const GAUSS4: [([f64; 3], f64); 4] = {
    const A: f64 = 0.585_410_196_624_968_5;
    const B: f64 = 0.138_196_601_125_010_5;
    const W: f64 = 1.0 / 24.0;
    [
        ([B, B, B], W),
        ([A, B, B], W),
        ([B, A, B], W),
        ([B, B, A], W),
    ]
};

/// The natural coordinates of the ten nodes.
pub const NODE_NATURAL: [[f64; 3]; 10] = [
    [0.0, 0.0, 0.0],
    [1.0, 0.0, 0.0],
    [0.0, 1.0, 0.0],
    [0.0, 0.0, 1.0],
    [0.5, 0.0, 0.0],
    [0.5, 0.5, 0.0],
    [0.0, 0.5, 0.0],
    [0.0, 0.0, 0.5],
    [0.5, 0.0, 0.5],
    [0.0, 0.5, 0.5],
];

fn volume_coordinates(xi: [f64; 3]) -> [f64; 4] {
    [1.0 - xi[0] - xi[1] - xi[2], xi[0], xi[1], xi[2]]
}

/// The ten shape functions at `xi`.
pub fn shape(xi: [f64; 3]) -> [f64; 10] {
    let l = volume_coordinates(xi);
    let mut n = [0.0; 10];
    for corner in 0..4 {
        n[corner] = l[corner] * (2.0 * l[corner] - 1.0);
    }
    for (edge, [a, b]) in TET10_EDGES.iter().enumerate() {
        n[4 + edge] = 4.0 * l[*a] * l[*b];
    }
    n
}

/// The shape functions' derivatives with respect to (ξ, η, ζ) at `xi`.
pub fn natural_derivatives(xi: [f64; 3]) -> [[f64; 3]; 10] {
    let l = volume_coordinates(xi);
    // dN/dL for each volume coordinate, then d/dξk = d/dL(k+1) − d/dL0.
    let mut by_l = [[0.0; 4]; 10];
    for corner in 0..4 {
        by_l[corner][corner] = 4.0 * l[corner] - 1.0;
    }
    for (edge, [a, b]) in TET10_EDGES.iter().enumerate() {
        by_l[4 + edge][*a] = 4.0 * l[*b];
        by_l[4 + edge][*b] = 4.0 * l[*a];
    }
    by_l.map(|d| [d[1] - d[0], d[2] - d[0], d[3] - d[0]])
}

/// The inverse of a 3×3 matrix and its determinant; `None` when it is
/// singular.
pub fn inverse3(m: [[f64; 3]; 3]) -> Option<([[f64; 3]; 3], f64)> {
    let c00 = m[1][1] * m[2][2] - m[1][2] * m[2][1];
    let c01 = m[1][2] * m[2][0] - m[1][0] * m[2][2];
    let c02 = m[1][0] * m[2][1] - m[1][1] * m[2][0];
    let det = m[0][0] * c00 + m[0][1] * c01 + m[0][2] * c02;
    if det == 0.0 || !det.is_finite() {
        return None;
    }
    let inv = 1.0 / det;
    Some((
        [
            [
                c00 * inv,
                (m[0][2] * m[2][1] - m[0][1] * m[2][2]) * inv,
                (m[0][1] * m[1][2] - m[0][2] * m[1][1]) * inv,
            ],
            [
                c01 * inv,
                (m[0][0] * m[2][2] - m[0][2] * m[2][0]) * inv,
                (m[0][2] * m[1][0] - m[0][0] * m[1][2]) * inv,
            ],
            [
                c02 * inv,
                (m[0][1] * m[2][0] - m[0][0] * m[2][1]) * inv,
                (m[0][0] * m[1][1] - m[0][1] * m[1][0]) * inv,
            ],
        ],
        det,
    ))
}

/// The geometry of an element at one natural point.
#[derive(Clone, Copy, Debug)]
pub struct PointGeometry {
    /// The shape functions' gradients in x, y, z.
    pub gradients: [Vec3; 10],
    /// The Jacobian's determinant (positive for a valid element).
    pub det: f64,
}

/// The Jacobian `J[i][j] = ∂x_j / ∂ξ_i` at `xi`.
fn jacobian(points: &[Vec3; 10], derivatives: &[[f64; 3]; 10]) -> [[f64; 3]; 3] {
    let mut j = [[0.0; 3]; 3];
    for (point, d) in points.iter().zip(derivatives) {
        for i in 0..3 {
            for k in 0..3 {
                j[i][k] += d[i] * point[k];
            }
        }
    }
    j
}

/// The shape functions' gradients and the Jacobian's determinant at `xi`;
/// `None` when the Jacobian is singular.
pub fn geometry_at(points: &[Vec3; 10], xi: [f64; 3]) -> Option<PointGeometry> {
    let derivatives = natural_derivatives(xi);
    let (inv, det) = inverse3(jacobian(points, &derivatives))?;
    let gradients = derivatives.map(|d| {
        [
            inv[0][0] * d[0] + inv[0][1] * d[1] + inv[0][2] * d[2],
            inv[1][0] * d[0] + inv[1][1] * d[1] + inv[1][2] * d[2],
            inv[2][0] * d[0] + inv[2][1] * d[1] + inv[2][2] * d[2],
        ]
    });
    Some(PointGeometry { gradients, det })
}

/// Whether the Jacobian is positive at every integration point and node.
pub fn jacobian_positive(points: &[Vec3; 10]) -> bool {
    GAUSS4
        .iter()
        .map(|(xi, _)| *xi)
        .chain(NODE_NATURAL)
        .all(|xi| {
            let det = v3_det(jacobian(points, &natural_derivatives(xi)));
            det.is_finite() && det > 0.0
        })
}

fn v3_det(m: [[f64; 3]; 3]) -> f64 {
    v3::dot(m[0], v3::cross(m[1], m[2]))
}

/// The element's volume.
pub fn volume(points: &[Vec3; 10]) -> f64 {
    GAUSS4
        .iter()
        .map(|(xi, w)| w * v3_det(jacobian(points, &natural_derivatives(*xi))))
        .sum()
}

/// The element stiffness matrix of an isotropic material, 30×30, the
/// degree of freedom of node `n`, component `c` at `3 n + c`:
/// `K_ab,ij = ∫ λ ∂Na/∂x_i ∂Nb/∂x_j + μ ∂Na/∂x_j ∂Nb/∂x_i + μ δ_ij ∇Na·∇Nb dV`.
pub fn stiffness(points: &[Vec3; 10], elastic: Elastic) -> Option<[[f64; 30]; 30]> {
    let Elastic { lambda, mu } = elastic;
    let mut k = [[0.0; 30]; 30];
    for (xi, weight) in GAUSS4 {
        let geometry = geometry_at(points, xi)?;
        let factor = weight * geometry.det;
        let g = &geometry.gradients;
        for a in 0..10 {
            for b in 0..10 {
                let dot = v3::dot(g[a], g[b]);
                for i in 0..3 {
                    for j in 0..3 {
                        let mut value = lambda * g[a][i] * g[b][j] + mu * g[a][j] * g[b][i];
                        if i == j {
                            value += mu * dot;
                        }
                        k[3 * a + i][3 * b + j] += factor * value;
                    }
                }
            }
        }
    }
    Some(k)
}

/// A material's 6×6 stiffness `D` in Voigt form: stress (xx, yy, zz, xy,
/// yz, zx) = `D` · strain (xx, yy, zz and the engineering shears γxy, γyz,
/// γzx). An anisotropic element's material (a printed part, mitcad#5986).
pub type Constitutive = [[f64; 6]; 6];

/// The isotropic `D` of [`Elastic`] (the general form of [`stiffness`]).
pub fn isotropic_constitutive(elastic: Elastic) -> Constitutive {
    let Elastic { lambda, mu } = elastic;
    let mut d = [[0.0; 6]; 6];
    for (i, row) in d.iter_mut().enumerate().take(3) {
        for (j, value) in row.iter_mut().enumerate().take(3) {
            *value = lambda + if i == j { 2.0 * mu } else { 0.0 };
        }
    }
    for (i, row) in d.iter_mut().enumerate().skip(3) {
        row[i] = mu;
    }
    d
}

/// The element stiffness matrix of a general (anisotropic) material,
/// `K_ab = ∫ B_aᵀ D B_b dV`, with the degrees of freedom as [`stiffness`]
/// orders them.
pub fn stiffness_general(points: &[Vec3; 10], d: &Constitutive) -> Option<[[f64; 30]; 30]> {
    let mut k = [[0.0; 30]; 30];
    for (xi, weight) in GAUSS4 {
        let geometry = geometry_at(points, xi)?;
        let factor = weight * geometry.det;
        let g = &geometry.gradients;
        // B_a (6 × 3) of each node: the strain of its unit displacements.
        let b: [[[f64; 3]; 6]; 10] = std::array::from_fn(|a| {
            let [x, y, z] = g[a];
            [
                [x, 0.0, 0.0],
                [0.0, y, 0.0],
                [0.0, 0.0, z],
                [y, x, 0.0],
                [0.0, z, y],
                [z, 0.0, x],
            ]
        });
        for a in 0..10 {
            // D · B_b first would repeat per a; (B_aᵀ D) once per a.
            let mut bd = [[0.0; 6]; 3];
            for (i, row) in bd.iter_mut().enumerate() {
                for (m, value) in row.iter_mut().enumerate() {
                    *value = (0..6).map(|l| b[a][l][i] * d[l][m]).sum();
                }
            }
            for bb in 0..10 {
                for i in 0..3 {
                    for j in 0..3 {
                        let value: f64 = (0..6).map(|m| bd[i][m] * b[bb][m][j]).sum();
                        k[3 * a + i][3 * bb + j] += factor * value;
                    }
                }
            }
        }
    }
    Some(k)
}

/// The stress of a strain (tensor components, see [`strain_at`]) in a
/// general material.
pub fn stress_general(strain: [f64; 6], d: &Constitutive) -> [f64; 6] {
    let e = [
        strain[0],
        strain[1],
        strain[2],
        2.0 * strain[3],
        2.0 * strain[4],
        2.0 * strain[5],
    ];
    std::array::from_fn(|i| (0..6).map(|j| d[i][j] * e[j]).sum())
}

/// The consistent nodal forces of a uniform body force (force per volume).
pub fn body_force(points: &[Vec3; 10], force: Vec3) -> Option<[Vec3; 10]> {
    let mut forces = [[0.0; 3]; 10];
    for (xi, weight) in GAUSS4 {
        let geometry = geometry_at(points, xi)?;
        let n = shape(xi);
        for (node, value) in forces.iter_mut().zip(n) {
            *node = v3::add_scaled(*node, force, weight * geometry.det * value);
        }
    }
    Some(forces)
}

/// The strain tensor (xx, yy, zz, xy, yz, zx; tensor shear components,
/// half the engineering ones) at natural point `xi` from the nodes'
/// displacements.
pub fn strain_at(
    points: &[Vec3; 10],
    displacements: &[Vec3; 10],
    xi: [f64; 3],
) -> Option<[f64; 6]> {
    let geometry = geometry_at(points, xi)?;
    // h[i][j] = ∂u_i / ∂x_j
    let mut h = [[0.0; 3]; 3];
    for (u, g) in displacements.iter().zip(&geometry.gradients) {
        for i in 0..3 {
            for j in 0..3 {
                h[i][j] += u[i] * g[j];
            }
        }
    }
    Some([
        h[0][0],
        h[1][1],
        h[2][2],
        0.5 * (h[0][1] + h[1][0]),
        0.5 * (h[1][2] + h[2][1]),
        0.5 * (h[2][0] + h[0][2]),
    ])
}

/// The stress of a strain (both as tensor components, see [`strain_at`]).
pub fn stress_of(strain: [f64; 6], elastic: Elastic) -> [f64; 6] {
    let Elastic { lambda, mu } = elastic;
    let trace = strain[0] + strain[1] + strain[2];
    [
        lambda * trace + 2.0 * mu * strain[0],
        lambda * trace + 2.0 * mu * strain[1],
        lambda * trace + 2.0 * mu * strain[2],
        2.0 * mu * strain[3],
        2.0 * mu * strain[4],
        2.0 * mu * strain[5],
    ]
}

/// The six-point rule of degree 4 on the reference triangle (Strang and
/// Fix): points (s, t) and weights (summing to its area, 1/2).
pub const TRI_GAUSS6: [([f64; 2], f64); 6] = {
    const A: f64 = 0.445_948_490_915_965;
    const WA: f64 = 0.223_381_589_678_011 / 2.0;
    const B: f64 = 0.091_576_213_509_771;
    const WB: f64 = 0.109_951_743_655_322 / 2.0;
    [
        ([A, A], WA),
        ([1.0 - 2.0 * A, A], WA),
        ([A, 1.0 - 2.0 * A], WA),
        ([B, B], WB),
        ([1.0 - 2.0 * B, B], WB),
        ([B, 1.0 - 2.0 * B], WB),
    ]
};

/// The tri6 shape functions at (s, t) (corners, then the mid nodes of
/// (0, 1), (1, 2), (2, 0)) and their derivatives along s and t.
pub fn tri6_shape(s: f64, t: f64) -> ([f64; 6], [[f64; 2]; 6]) {
    let l0 = 1.0 - s - t;
    let n = [
        l0 * (2.0 * l0 - 1.0),
        s * (2.0 * s - 1.0),
        t * (2.0 * t - 1.0),
        4.0 * l0 * s,
        4.0 * s * t,
        4.0 * t * l0,
    ];
    let d0 = 1.0 - 4.0 * l0;
    let d = [
        [d0, d0],
        [4.0 * s - 1.0, 0.0],
        [0.0, 4.0 * t - 1.0],
        [4.0 * (l0 - s), -4.0 * s],
        [4.0 * t, 4.0 * s],
        [-4.0 * t, 4.0 * (l0 - t)],
    ];
    (n, d)
}

/// One integration point of a boundary triangle.
#[derive(Clone, Copy, Debug)]
pub struct SurfacePoint {
    /// The position.
    pub point: Vec3,
    /// The outward unit normal.
    pub normal: Vec3,
    /// The area the point stands for (the weight times the area scale).
    pub area: f64,
    /// The shape functions of the six nodes.
    pub shape: [f64; 6],
}

/// The integration points of a boundary triangle with nodes `x` (corners
/// ordered outward, see [`crate::mesh::TET10_FACES`]).
pub fn surface_points(x: &[Vec3; 6]) -> impl Iterator<Item = SurfacePoint> + '_ {
    TRI_GAUSS6.iter().filter_map(move |([s, t], weight)| {
        let (n, d) = tri6_shape(*s, *t);
        let mut point = [0.0; 3];
        let mut along_s = [0.0; 3];
        let mut along_t = [0.0; 3];
        for k in 0..6 {
            point = v3::add_scaled(point, x[k], n[k]);
            along_s = v3::add_scaled(along_s, x[k], d[k][0]);
            along_t = v3::add_scaled(along_t, x[k], d[k][1]);
        }
        let normal = v3::cross(along_s, along_t);
        let scale = v3::norm(normal);
        (scale > 0.0).then(|| SurfacePoint {
            point,
            normal: v3::scale(normal, 1.0 / scale),
            area: weight * scale,
            shape: n,
        })
    })
}

/// One integration point of an edge segment: position, the length it
/// stands for and the shape functions of its end, mid and end nodes.
#[derive(Clone, Copy, Debug)]
pub struct LinePoint {
    /// The position.
    pub point: Vec3,
    /// The length the point stands for.
    pub length: f64,
    /// The shape functions of the three nodes.
    pub shape: [f64; 3],
}

/// The integration points of an edge segment (end, mid, end): the
/// three-point Gauss rule on [0, 1].
pub fn line_points(x: &[Vec3; 3]) -> impl Iterator<Item = LinePoint> + '_ {
    let offset = 0.5 * (0.6f64).sqrt();
    let rule = [
        (0.5 - offset, 5.0 / 18.0),
        (0.5, 8.0 / 18.0),
        (0.5 + offset, 5.0 / 18.0),
    ];
    rule.into_iter().map(move |(r, weight)| {
        let n = [
            (1.0 - r) * (1.0 - 2.0 * r),
            4.0 * r * (1.0 - r),
            r * (2.0 * r - 1.0),
        ];
        let d = [4.0 * r - 3.0, 4.0 - 8.0 * r, 4.0 * r - 1.0];
        let mut point = [0.0; 3];
        let mut tangent = [0.0; 3];
        for k in 0..3 {
            point = v3::add_scaled(point, x[k], n[k]);
            tangent = v3::add_scaled(tangent, x[k], d[k]);
        }
        LinePoint {
            point,
            length: weight * v3::norm(tangent),
            shape: n,
        }
    })
}
