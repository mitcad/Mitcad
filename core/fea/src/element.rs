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

/// The integration rule's points in volume coordinates: point k has
/// `L_k = RULE_A` and the others `RULE_B` (see [`GAUSS4`]).
const RULE_A: f64 = 0.585_410_196_624_968_5;
const RULE_B: f64 = 0.138_196_601_125_010_5;

/// The four-point rule of degree 2 on the reference tetrahedron: points
/// and weights (the weights sum to its volume, 1/6).
pub const GAUSS4: [([f64; 3], f64); 4] = {
    const A: f64 = RULE_A;
    const B: f64 = RULE_B;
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

/// A curved element whose Jacobian falls below this share of its
/// straight-sided shape's anywhere is nearly flat there (mitcad#6764): the
/// strain, which divides by the Jacobian, grows without bound where it goes
/// to zero. The mesher straightens such an element's edges.
pub const NEARLY_FLAT: f64 = 0.1;

/// From this smallest Jacobian ratio up an element's strain is taken at its
/// nodes, below it at its integration points ([`nodal_values`]). Against a
/// fine mesh of the reported plate (mitcad#6764) the values at the nodes are
/// as near as the extrapolated ones from here up, and farther off below.
/// Lamé's cylinder on elements of 0.89 and more read the bore's hoop stress
/// 1.3 % low extrapolated, where its bar is 1 % (the mesher's verification
/// cases).
pub const WELL_SHAPED: f64 = 0.6;

/// How near [`smallest_jacobian_ratio`] comes to the smallest ratio, and the
/// most halvings it takes for it.
const RATIO_TOLERANCE: f64 = 1e-3;
const RATIO_HALVINGS: usize = 64;

/// The smallest Jacobian of an element over its straight-sided shape's (the
/// tetrahedron of its corners): 1 for a straight element, small where a
/// curved one is nearly folded flat, below 0 where it is turned over; 0 when
/// its corners lie in a plane. Once the ratio is known to be at least
/// `enough` everywhere, the search ends and a value of at least `enough` is
/// returned.
///
/// The Jacobian matrix is linear in the element, its determinant a cubic: its
/// Bernstein coefficients bound it from below and are its values at the
/// corners, so the element is halved where the bound is lowest until a value
/// found lies within [`RATIO_TOLERANCE`] of it.
pub fn smallest_jacobian_ratio(points: &[Vec3; 10], enough: f64) -> f64 {
    let edge = |k: usize| v3::sub(points[k], points[0]);
    let straight = v3::dot(edge(1), v3::cross(edge(2), edge(3)));
    if !straight.is_finite() || straight <= 0.0 {
        return 0.0;
    }
    let whole: [[Vec3; 3]; 4] =
        std::array::from_fn(|k| jacobian(points, &natural_derivatives(NODE_NATURAL[k])));
    let (bound, mut found) = determinant_bounds(&whole);
    let mut parts = vec![(bound, whole)];
    for _ in 0..RATIO_HALVINGS {
        let Some(lowest) = (0..parts.len()).min_by(|a, b| parts[*a].0.total_cmp(&parts[*b].0))
        else {
            break;
        };
        let bound = parts[lowest].0;
        if bound >= enough * straight || bound >= found - RATIO_TOLERANCE * straight {
            break;
        }
        // Halved at the edge along which the matrix changes the most.
        let (_, part) = parts.swap_remove(lowest);
        let change = |[a, b]: [usize; 2]| -> f64 {
            (0..3)
                .map(|row| {
                    let d = v3::sub(part[a][row], part[b][row]);
                    v3::dot(d, d)
                })
                .sum()
        };
        let [a, b] = TET10_EDGES
            .into_iter()
            .max_by(|x, y| change(*x).total_cmp(&change(*y)))
            .unwrap_or([0, 1]);
        let middle: [Vec3; 3] =
            std::array::from_fn(|row| v3::scale(v3::add(part[a][row], part[b][row]), 0.5));
        for end in [a, b] {
            let mut half = part;
            half[end] = middle;
            let (bound, least) = determinant_bounds(&half);
            found = found.min(least);
            parts.push((bound, half));
        }
    }
    if found.is_finite() {
        found / straight
    } else {
        0.0
    }
}

/// A lower bound of the determinant of a matrix that is linear in a
/// tetrahedron, `rows` its rows at the corners, and its smallest value at
/// them: the least of the cubic's twenty Bernstein coefficients (each the
/// mean of the determinants with the rows taken at its three corners, in
/// every order) and the least of the four that are values.
fn determinant_bounds(rows: &[[Vec3; 3]; 4]) -> (f64, f64) {
    let mut sums = [0.0; 64];
    let mut counts = [0.0; 64];
    for b in 0..4 {
        for c in 0..4 {
            let across = v3::cross(rows[b][1], rows[c][2]);
            for a in 0..4 {
                let mut corners = [a, b, c];
                corners.sort_unstable();
                let at = 16 * corners[0] + 4 * corners[1] + corners[2];
                sums[at] += v3::dot(rows[a][0], across);
                counts[at] += 1.0;
            }
        }
    }
    let bound = sums
        .iter()
        .zip(&counts)
        .filter(|(_, count)| **count > 0.0)
        .map(|(sum, count)| sum / count)
        .fold(f64::INFINITY, f64::min);
    let least = (0..4).map(|k| sums[21 * k]).fold(f64::INFINITY, f64::min);
    (bound, least)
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

/// Values at the four integration points ([`GAUSS4`]) carried to the ten
/// nodes: the linear field through them at the corners (point k lies nearest
/// corner k), the mid-edge nodes between their corners. Exact for a
/// straight-sided element, whose strain is linear.
pub fn to_nodes(values: &[f64; 4]) -> [f64; 10] {
    let sum: f64 = values.iter().sum();
    let mut nodes = [0.0; 10];
    for k in 0..4 {
        nodes[k] = (values[k] - RULE_B * sum) / (RULE_A - RULE_B);
    }
    for (edge, [a, b]) in TET10_EDGES.iter().enumerate() {
        nodes[4 + edge] = 0.5 * (nodes[*a] + nodes[*b]);
    }
    nodes
}

/// [`to_nodes`] of each component.
pub fn components_to_nodes<const N: usize>(values: &[[f64; N]; 4]) -> [[f64; N]; 10] {
    let mut out = [[0.0; N]; 10];
    for component in 0..N {
        let nodes = to_nodes(&values.map(|v| v[component]));
        for (node, value) in out.iter_mut().zip(nodes) {
            node[component] = value;
        }
    }
    out
}

/// A quantity that divides by the Jacobian (a strain, a heat flux) at the ten
/// nodes of an element: `value` taken at them where the element is straight
/// or well-shaped ([`WELL_SHAPED`]), else at the integration points and
/// carried to the nodes ([`components_to_nodes`]). A curved element may be
/// nearly flat at a corner, where the strain of right displacements grows
/// without bound, while the integration points, which its stiffness is made
/// at, are sound (mitcad#6764).
pub fn nodal_values<const N: usize>(
    points: &[Vec3; 10],
    value: impl Fn([f64; 3]) -> Option<[f64; N]>,
) -> Option<[[f64; N]; 10]> {
    if smallest_jacobian_ratio(points, WELL_SHAPED) >= WELL_SHAPED {
        let mut at_nodes = [[0.0; N]; 10];
        for (node, xi) in at_nodes.iter_mut().zip(NODE_NATURAL) {
            *node = value(xi)?;
        }
        return Some(at_nodes);
    }
    let mut at_points = [[0.0; N]; 4];
    for (point, (xi, _)) in at_points.iter_mut().zip(GAUSS4) {
        *point = value(xi)?;
    }
    Some(components_to_nodes(&at_points))
}

/// The strain at the ten nodes (as [`strain_at`] gives it), by
/// [`nodal_values`].
pub fn nodal_strain(points: &[Vec3; 10], displacements: &[Vec3; 10]) -> Option<[[f64; 6]; 10]> {
    nodal_values(points, |xi| strain_at(points, displacements, xi))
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

#[cfg(test)]
mod tests {
    use super::*;

    /// A straight tet10 on these corners.
    fn straight(corners: [Vec3; 4]) -> [Vec3; 10] {
        let mut points = [[0.0; 3]; 10];
        points[..4].copy_from_slice(&corners);
        for (k, [a, b]) in TET10_EDGES.iter().enumerate() {
            points[4 + k] = v3::scale(v3::add(corners[*a], corners[*b]), 0.5);
        }
        points
    }

    const CORNERS: [Vec3; 4] = [
        [0.0, 0.0, 0.0],
        [4.0, 0.0, 0.0],
        [0.0, 4.0, 0.0],
        [0.0, 0.0, 4.0],
    ];

    /// The first edge's mid node moved along it towards corner 0: the row
    /// along it at that corner is `4 m - 1` of the edge, so the element's
    /// smallest ratio is `4 m - 1`, there, for `m` the node's place on it.
    fn towards_a_corner(m: f64) -> [Vec3; 10] {
        let mut points = straight(CORNERS);
        points[4] = [4.0 * m, 0.0, 0.0];
        points
    }

    #[test]
    fn extrapolation_is_exact_for_linear_fields() {
        // A linear field a + b ξ + c η + d ζ at the points and the nodes.
        let field = |xi: [f64; 3]| 3.0 + 2.0 * xi[0] - 5.0 * xi[1] + 0.5 * xi[2];
        let at_points = GAUSS4.map(|(xi, _)| field(xi));
        let nodes = to_nodes(&at_points);
        for (value, xi) in nodes.iter().zip(NODE_NATURAL) {
            assert!((value - field(xi)).abs() < 1e-12, "{value} {}", field(xi));
        }
    }

    /// Any displacements of a straight element or a well-shaped curved one:
    /// the strain at its nodes is the one taken there, to the last bit. One
    /// less well shaped has the integration points' carried to them.
    #[test]
    fn a_well_shaped_elements_nodal_strain_is_the_one_at_its_nodes() {
        let u: [Vec3; 10] =
            std::array::from_fn(|n| [0, 1, 2].map(|c| 1e-3 * ((7 * n + 3 * c) % 11) as f64));
        let slanted = straight([
            [0.0, 0.0, 0.0],
            [3.0, 0.5, 0.0],
            [0.4, 2.0, 0.3],
            [0.2, 0.7, 1.5],
        ]);
        for points in [slanted, towards_a_corner(1.7 / 4.0)] {
            let nodal = nodal_strain(&points, &u).expect("a sound element");
            let there = NODE_NATURAL.map(|xi| strain_at(&points, &u, xi).expect("sound"));
            assert_eq!(nodal, there);
        }
        let points = towards_a_corner(1.5 / 4.0);
        let nodal = nodal_strain(&points, &u).expect("a sound element");
        let carried = GAUSS4.map(|(xi, _)| strain_at(&points, &u, xi).expect("sound"));
        assert_eq!(nodal, components_to_nodes(&carried));
    }

    /// The reported element's ratio, 0.0002 at a corner: a small error of
    /// the displacements there gives a strain thousands of times too large
    /// at the node itself, not when it is taken from the integration points.
    #[test]
    fn a_nearly_flat_corner_does_not_blow_up_the_strain() {
        let points = towards_a_corner((1.0 + 2e-4) / 4.0);
        let mut u = points.map(|p| [1e-3 * p[0], 0.0, 0.0]);
        let uniform = nodal_strain(&points, &u).expect("a sound element");
        assert!(uniform.iter().all(|e| (e[0] - 1e-3).abs() < 1e-12));
        u[4][0] += 1e-5;
        let there = strain_at(&points, &u, NODE_NATURAL[0]).expect("not singular");
        assert!(there[0] > 0.04, "{there:?}");
        let nodal = nodal_strain(&points, &u).expect("a sound element");
        for strain in nodal {
            assert!((strain[0] - 1e-3).abs() < 1e-4, "{strain:?}");
        }
    }

    #[test]
    fn the_smallest_jacobian_ratio_is_found() {
        let all = f64::INFINITY;
        assert!((smallest_jacobian_ratio(&straight(CORNERS), all) - 1.0).abs() < 1e-12);
        // At a corner: exact, and below 0 for an element turned over there.
        for ratio in [0.5, 0.1, 2e-4, -0.2] {
            let found = smallest_jacobian_ratio(&towards_a_corner((1.0 + ratio) / 4.0), all);
            assert!((found - ratio).abs() < 1e-12, "{ratio}: {found}");
        }
        // Away from the corners, where it is 1.224 or more: 0.2256 by a grid
        // of 80 points along an edge.
        let mut points = straight(CORNERS);
        points[4..].copy_from_slice(&[
            [2.5, -0.5, -0.3],
            [2.0, 2.1, -0.7],
            [0.7, 1.6, 0.3],
            [-0.2, 0.1, 2.5],
            [1.5, -0.7, 1.3],
            [0.6, 2.5, 2.7],
        ]);
        let found = smallest_jacobian_ratio(&points, all);
        assert!((found - 0.2256).abs() < 2e-3, "{found}");
        // Known to be enough: at least that.
        assert!(smallest_jacobian_ratio(&points, 0.1) >= found - 1e-3);
        assert!(smallest_jacobian_ratio(&points, 0.25) < 0.25);
        // Its corners in a plane.
        let mut flat = CORNERS;
        flat[3] = [1.0, 1.0, 0.0];
        assert_eq!(smallest_jacobian_ratio(&straight(flat), all), 0.0);
    }
}
