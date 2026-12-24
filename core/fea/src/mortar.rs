// SPDX-License-Identifier: MIT
//! The mortar tie of bonded contacts (mitcad#1335 section 7.4,
//! mitcad#3330): the slave side's displacement equal to the master side's
//! in an integral sense, `∫ ψ_j (u_s − u_m) dΓ = 0` for every slave node
//! `j`, instead of at the slave nodes only. A uniform stress then passes
//! the interface exactly on non-matching meshes (the patch test), which a
//! node-to-surface tie does not.
//!
//! Written from the papers (no other solver's code): Wohlmuth, "A mortar
//! finite element method using dual spaces for the Lagrange multiplier"
//! (2000, the dual basis biorthogonal to the slave side's shape functions,
//! so that the slave side's matrix `D` is diagonal and the constraints are
//! eliminated with a sparse operator `D⁻¹ M`); Popp, Wohlmuth, Gee and Wall,
//! "Dual quadratic mortar finite element methods for 3D finite deformation
//! contact" (2012, the basis transformation of quadratic slave faces whose
//! corner shape functions integrate to zero, with α = 1/5); Puso, "A 3D
//! mortar method for solid mechanics" (2004, the segments: each slave
//! triangle clipped by the master triangles projected into its plane).
//!
//! - **Slave basis:** on each six-node slave triangle the shape functions
//!   are changed to `N̂_c = N_c + α (N_m1 + N_m2)` at a corner (its two mid
//!   nodes in the triangle) and `N̂_m = (1 − 2α) N_m` at a mid node: the
//!   same space, every function with a positive integral. In nodal values
//!   a corner's `û_c = u_c` and a mid node's
//!   `u_m = (1 − 2α) û_m + α (û_c1 + û_c2)`.
//! - **Dual basis:** per slave triangle `ψ_j = Σ_k A_jk N̂_k` with
//!   `A = D_e M_e⁻¹`, `M_e = ∫ N̂_j N̂_k`, `D_e = diag(∫ N̂_j)`: then
//!   `∫ ψ_j N̂_k = δ_jk ∫ N̂_j` and `Σ_j ψ_j = 1` (a constant traction lies
//!   in the multipliers' space, which is what the patch test needs). All
//!   three integrals go over the part of the triangle the master side
//!   covers: with a basis dual on the whole triangle a contact's edge that
//!   crosses it would keep a translation and the force, but neither a
//!   rotation nor the moment (the consistent dual basis: Cichosz and
//!   Bischoff, "Consistent treatment of boundaries with mortar contact
//!   formulations using dual Lagrange multipliers", 2011).
//! - **Segments:** every master triangle facing the slave triangle within
//!   the reach is projected into its plane and clipped by it; on each
//!   piece (a fan of triangles) a seven-point rule of degree five
//!   integrates `M_jl = ∫ ψ_j N_l` exactly for flat triangles (the master
//!   parameters are affine in the slave plane, the product of degree four),
//!   and `D_j = ∫ ψ_j` on the same pieces.
//! - **Elimination:** `û_j = Σ_l (M_jl / D_j) u_l` for every slave node
//!   whose support the master side covers (at least half of it; the
//!   weights sum to 1 and give the node's own place, so a rigid motion
//!   and any linear field pass), and the nodal values through the
//!   transformation above. A slave node a support holds in
//!   every direction, or one another contact tied already, stays as it is.
//!
//! On matching meshes the result is the identity (each slave node equal
//! to its coincident master node), on non-matching flat ones a linear
//! displacement field passes exactly, also where the master side covers
//! the slave side in part.

use std::collections::{BTreeMap, HashMap};

use mitcad_vec3::{self as v3, Vec3};

use crate::contacts::{FACING, Grid, SurfacePair, bounds_of, mean_size, triangle_normal};
use crate::element::tri6_shape;
use crate::linalg::symmetric_eigen;
use crate::mesh::{BoundaryFace, Mesh};

/// The basis transformation's factor of quadratic slave faces.
pub const ALPHA: f64 = 0.2;

/// The seven-point rule of degree five on a triangle: barycentric
/// coordinates and weights summing to 1.
const RULE: [([f64; 3], f64); 7] = {
    const A1: f64 = 0.059_715_871_789_770;
    const B1: f64 = 0.470_142_064_105_115;
    const W1: f64 = 0.132_394_152_788_506;
    const A2: f64 = 0.797_426_985_353_087;
    const B2: f64 = 0.101_286_507_323_456;
    const W2: f64 = 0.125_939_180_544_827;
    [
        ([1.0 / 3.0, 1.0 / 3.0, 1.0 / 3.0], 0.225),
        ([A1, B1, B1], W1),
        ([B1, A1, B1], W1),
        ([B1, B1, A1], W1),
        ([A2, B2, B2], W2),
        ([B2, A2, B2], W2),
        ([B2, B2, A2], W2),
    ]
};

/// The corners of each mid node of a six-node triangle (local 3, 4, 5).
const MID_CORNERS: [[usize; 2]; 3] = [[0, 1], [1, 2], [2, 0]];

/// The transformed slave shape functions `N̂` at (s, t).
pub fn hat_shape(s: f64, t: f64) -> [f64; 6] {
    let (n, _) = tri6_shape(s, t);
    [
        n[0] + ALPHA * (n[3] + n[5]),
        n[1] + ALPHA * (n[3] + n[4]),
        n[2] + ALPHA * (n[4] + n[5]),
        (1.0 - 2.0 * ALPHA) * n[3],
        (1.0 - 2.0 * ALPHA) * n[4],
        (1.0 - 2.0 * ALPHA) * n[5],
    ]
}

/// Eigenvalues of `M_e` below this share of its largest are left out of
/// its inverse: a sliver of a triangle cannot tell the six functions apart,
/// and its share of the integrals is as small.
const SLIVER: f64 = 1e-12;

/// The dual basis' coefficients `A = D_e M_e⁻¹` on the part of a slave
/// triangle its `M_e = ∫ N̂_j N̂_k` was integrated over (the `N̂` sum to 1, so
/// a row's sum is `∫ N̂_j`).
fn dual_coefficients(m: &[[f64; 6]; 6]) -> [[f64; 6]; 6] {
    let (values, vectors) = symmetric_eigen(m.as_flattened(), 6);
    let largest = values.last().copied().unwrap_or(0.0);
    let d = m.map(|row| row.iter().sum::<f64>());
    let mut a = [[0.0; 6]; 6];
    for (value, vector) in values.iter().zip(&vectors) {
        if *value <= SLIVER * largest {
            continue;
        }
        for j in 0..6 {
            for k in 0..6 {
                a[j][k] += d[j] * vector[j] * vector[k] / value;
            }
        }
    }
    a
}

/// An integration point of a covered piece: the slave triangle's nodes and
/// their `N̂` there, the master triangle's nodes and their shape functions,
/// and the area it stands for.
struct PiecePoint {
    slave: [usize; 6],
    hat: [f64; 6],
    master: [usize; 6],
    shape: [f64; 6],
    weight: f64,
}

type P2 = [f64; 2];

fn cross2(a: P2, b: P2) -> f64 {
    a[0] * b[1] - a[1] * b[0]
}

fn sub2(a: P2, b: P2) -> P2 {
    [a[0] - b[0], a[1] - b[1]]
}

/// The signed area of a polygon.
fn area2(polygon: &[P2]) -> f64 {
    let n = polygon.len();
    (0..n)
        .map(|i| cross2(polygon[i], polygon[(i + 1) % n]))
        .sum::<f64>()
        * 0.5
}

/// The part of `subject` inside the counter-clockwise triangle `clip`
/// (Sutherland–Hodgman).
fn clip_to_triangle(subject: Vec<P2>, clip: &[P2; 3]) -> Vec<P2> {
    let mut output = subject;
    for i in 0..3 {
        let (a, b) = (clip[i], clip[(i + 1) % 3]);
        let edge = sub2(b, a);
        let inside = |p: P2| cross2(edge, sub2(p, a));
        let input = std::mem::take(&mut output);
        let n = input.len();
        for k in 0..n {
            let current = input[k];
            let previous = input[(k + n - 1) % n];
            let (dc, dp) = (inside(current), inside(previous));
            if dc >= 0.0 {
                if dp < 0.0 {
                    output.push(intersect(previous, current, dp, dc));
                }
                output.push(current);
            } else if dp >= 0.0 {
                output.push(intersect(previous, current, dp, dc));
            }
        }
        if output.len() < 3 {
            return Vec::new();
        }
    }
    output
}

fn intersect(p: P2, q: P2, dp: f64, dq: f64) -> P2 {
    let f = dp / (dp - dq);
    [p[0] + f * (q[0] - p[0]), p[1] + f * (q[1] - p[1])]
}

/// The parameters (s, t) of `x` on the triangle (a, b, c): `x = a + s
/// (b − a) + t (c − a)`.
fn parameters(x: P2, triangle: &[P2; 3]) -> (f64, f64) {
    let ab = sub2(triangle[1], triangle[0]);
    let ac = sub2(triangle[2], triangle[0]);
    let ax = sub2(x, triangle[0]);
    let det = cross2(ab, ac);
    (cross2(ax, ac) / det, cross2(ab, ax) / det)
}

/// A master triangle: its six nodes, corners and outward normal.
struct MasterTriangle {
    nodes: [usize; 6],
    corners: [Vec3; 3],
    normal: Vec3,
}

/// Walks the segments of the `slave` faces against the `master` faces
/// within `reach` (Puso's segments, the module's notes): `face` is called
/// for every slave triangle that is not flat with its six nodes and area,
/// `point` for every integration point of a piece where a master triangle
/// overlaps it, with the slave triangle's nodes and the point's parameters
/// on it, the master triangle's nodes and parameters, and the weight (the
/// area the point stands for). The seven-point rule of degree five
/// integrates products of the two sides' quadratic shape functions exactly
/// on flat triangles.
#[allow(clippy::type_complexity)]
fn walk_segments(
    mesh: &Mesh,
    slave: &[BoundaryFace],
    master: &[BoundaryFace],
    reach: f64,
    face: &mut dyn FnMut(&[usize; 6], f64),
    point: &mut dyn FnMut(&[usize; 6], (f64, f64), &[usize; 6], (f64, f64), f64),
) {
    let masters: Vec<MasterTriangle> = master
        .iter()
        .filter_map(|face| {
            let nodes = mesh.face_nodes(face);
            let corners = [nodes[0], nodes[1], nodes[2]].map(|i| mesh.nodes[i]);
            Some(MasterTriangle {
                nodes,
                corners,
                normal: triangle_normal(&corners)?,
            })
        })
        .collect();
    if masters.is_empty() {
        return;
    }
    let size = mean_size(masters.iter().map(|m| m.corners));
    let grid = Grid::new(
        masters.iter().map(|m| bounds_of(&m.corners, reach)),
        size.max(reach),
    );
    let mut candidates: Vec<usize> = Vec::new();
    for slave_face in slave {
        let nodes = mesh.face_nodes(slave_face);
        let corners = [nodes[0], nodes[1], nodes[2]].map(|i| mesh.nodes[i]);
        let Some(normal) = triangle_normal(&corners) else {
            continue;
        };
        let Some(e1) = v3::unit(v3::sub(corners[1], corners[0])) else {
            continue;
        };
        let e2 = v3::cross(normal, e1);
        let origin = corners[0];
        let flat = |p: Vec3| {
            let r = v3::sub(p, origin);
            [v3::dot(r, e1), v3::dot(r, e2)]
        };
        let slave2 = corners.map(flat);
        let area = area2(&slave2);
        if area <= 0.0 {
            continue;
        }
        face(&nodes, area);
        let (low, high) = bounds_of(&corners, reach);
        grid.in_box(low, high, &mut candidates);
        for &index in &candidates {
            let m = &masters[index];
            if v3::dot(normal, m.normal) > FACING || m.nodes.iter().any(|n| nodes.contains(n)) {
                continue;
            }
            let master2 = m.corners.map(flat);
            let mut subject = master2.to_vec();
            if area2(&subject) < 0.0 {
                subject.reverse();
            }
            let piece = clip_to_triangle(subject, &slave2);
            if piece.len() < 3 || area2(&piece) <= 1e-12 * area {
                continue;
            }
            // The master triangle above the piece's middle: within the
            // reach of the slave triangle's plane (curved faces' facets
            // tilt away from it beside the piece).
            let middle = piece.iter().fold([0.0, 0.0], |sum, p| {
                [
                    sum[0] + p[0] / piece.len() as f64,
                    sum[1] + p[1] / piece.len() as f64,
                ]
            });
            let (sm, tm) = parameters(middle, &master2);
            let above = v3::add_scaled(
                v3::add_scaled(m.corners[0], v3::sub(m.corners[1], m.corners[0]), sm),
                v3::sub(m.corners[2], m.corners[0]),
                tm,
            );
            if v3::dot(v3::sub(above, origin), normal).abs() > reach {
                continue;
            }
            for k in 1..piece.len() - 1 {
                let fan = [piece[0], piece[k], piece[k + 1]];
                let fan_area = area2(&fan);
                if fan_area <= 0.0 {
                    continue;
                }
                for (bary, w) in RULE {
                    let x = [
                        bary[0] * fan[0][0] + bary[1] * fan[1][0] + bary[2] * fan[2][0],
                        bary[0] * fan[0][1] + bary[1] * fan[1][1] + bary[2] * fan[2][1],
                    ];
                    point(
                        &nodes,
                        parameters(x, &slave2),
                        &m.nodes,
                        parameters(x, &master2),
                        w * fan_area,
                    );
                }
            }
        }
    }
}

/// The integration points of the segments of the `slave` faces against
/// the `master` faces within `reach` (mitcad#3332, a conductance contact's
/// heat): each with both sides' nodes, their quadratic shape functions
/// there and the area it stands for. On flat faces the products of the
/// two sides' shape functions are integrated exactly, so the heat a
/// uniform jump passes reaches the master nodes as it should on
/// non-matching meshes too.
pub fn segment_points(
    mesh: &Mesh,
    slave: &[BoundaryFace],
    master: &[BoundaryFace],
    reach: f64,
) -> Vec<SurfacePair> {
    let mut points = Vec::new();
    walk_segments(
        mesh,
        slave,
        master,
        reach,
        &mut |_, _| {},
        &mut |slave_nodes, (s, t), master_nodes, (sm, tm), weight| {
            points.push(SurfacePair {
                slave: *slave_nodes,
                slave_weights: tri6_shape(s, t).0,
                master: *master_nodes,
                master_weights: tri6_shape(sm, tm).0,
                area: weight,
            });
        },
    );
    points
}

/// The mortar ties of one contact: for every slave node it ties, the
/// independent nodes its displacement is made of and their weights (master
/// nodes, or slave nodes left as they are). `stays(node)` tells the slave
/// nodes that keep their own displacement (held by a support in every
/// direction, or tied by another contact already); `reach` is how far the
/// master side may lie from the slave side.
pub fn mortar_ties(
    mesh: &Mesh,
    slave: &[BoundaryFace],
    master: &[BoundaryFace],
    reach: f64,
    stays: &dyn Fn(usize) -> bool,
) -> Vec<(usize, Vec<(usize, f64)>)> {
    // Per slave node: ∫ ψ_j over the covered pieces, ∫ N̂_j over its whole
    // support, and ∫ ψ_j N_l for each master node l.
    let mut covered: HashMap<usize, f64> = HashMap::new();
    let mut whole: HashMap<usize, f64> = HashMap::new();
    let mut coupling: HashMap<usize, BTreeMap<usize, f64>> = HashMap::new();
    // Per mid node: its two corners.
    let mut mid_corners: HashMap<usize, [usize; 2]> = HashMap::new();
    // The covered pieces' points, a slave triangle's together.
    let mut points: Vec<PiecePoint> = Vec::new();
    walk_segments(
        mesh,
        slave,
        master,
        reach,
        &mut |nodes, area| {
            for (local, &[a, b]) in MID_CORNERS.iter().enumerate() {
                mid_corners.insert(nodes[3 + local], [nodes[a], nodes[b]]);
            }
            // ∫ N̂_j over the triangle: 2α/3 of its area at a corner,
            // (1 − 2α)/3 at a mid node.
            for (j, &node) in nodes.iter().enumerate() {
                let share = if j < 3 {
                    2.0 * ALPHA / 3.0
                } else {
                    (1.0 - 2.0 * ALPHA) / 3.0
                };
                *whole.entry(node).or_insert(0.0) += share * area;
            }
        },
        &mut |nodes, (s, t), master_nodes, (sm, tm), weight| {
            points.push(PiecePoint {
                slave: *nodes,
                hat: hat_shape(s, t),
                master: *master_nodes,
                shape: tri6_shape(sm, tm).0,
                weight,
            });
        },
    );
    for pieces in points.chunk_by(|a, b| a.slave == b.slave) {
        let mut m = [[0.0; 6]; 6];
        for point in pieces {
            for j in 0..6 {
                for k in 0..6 {
                    m[j][k] += point.weight * point.hat[j] * point.hat[k];
                }
            }
        }
        let a = dual_coefficients(&m);
        for point in pieces {
            for (j, node) in point.slave.iter().enumerate() {
                let psi: f64 = a[j].iter().zip(point.hat).map(|(a, n)| a * n).sum();
                let value = point.weight * psi;
                *covered.entry(*node).or_insert(0.0) += value;
                let row = coupling.entry(*node).or_default();
                for (l, n) in point.master.iter().zip(point.shape) {
                    *row.entry(*l).or_insert(0.0) += value * n;
                }
            }
        }
    }
    // û_j of every slave node the master side covers.
    let mut hat: HashMap<usize, Vec<(usize, f64)>> = HashMap::new();
    for (&node, row) in &coupling {
        let d = covered.get(&node).copied().unwrap_or(0.0);
        let full = whole.get(&node).copied().unwrap_or(0.0);
        if stays(node) || !(d > 0.0 && full > 0.0 && d >= 0.5 * full) {
            continue;
        }
        let parts: Vec<(usize, f64)> = row
            .iter()
            .map(|(&l, &value)| (l, value / d))
            .filter(|(_, w)| w.abs() > 1e-14)
            .collect();
        if !parts.is_empty() {
            hat.insert(node, parts);
        }
    }
    // A corner's displacement: its û when tied, else its own.
    let corner_value =
        |c: usize| -> Vec<(usize, f64)> { hat.get(&c).cloned().unwrap_or_else(|| vec![(c, 1.0)]) };
    let mut out: Vec<(usize, Vec<(usize, f64)>)> = Vec::with_capacity(hat.len());
    for (&node, parts) in &hat {
        let combined = match mid_corners.get(&node) {
            None => parts.clone(),
            Some(&[c1, c2]) => {
                let mut sums: BTreeMap<usize, f64> = BTreeMap::new();
                for &(l, w) in parts {
                    *sums.entry(l).or_insert(0.0) += (1.0 - 2.0 * ALPHA) * w;
                }
                for c in [c1, c2] {
                    for (l, w) in corner_value(c) {
                        *sums.entry(l).or_insert(0.0) += ALPHA * w;
                    }
                }
                sums.into_iter().filter(|(_, w)| w.abs() > 1e-14).collect()
            }
        };
        out.push((node, combined));
    }
    out.sort_by_key(|(node, _)| *node);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The points and weights of the rule on a triangle given in the slave
    /// triangle's parameters.
    fn rule_on(corners: [P2; 3]) -> Vec<(P2, f64)> {
        let area = area2(&corners);
        RULE.iter()
            .map(|(bary, w)| {
                let x = [0, 1].map(|k| (0..3).map(|c| bary[c] * corners[c][k]).sum::<f64>());
                (x, w * area)
            })
            .collect()
    }

    #[test]
    fn the_dual_basis_is_biorthogonal_and_sums_to_one() {
        // The whole triangle, and a part of it cut off beside a corner.
        for part in [
            [[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
            [[0.3, 0.0], [1.0, 0.0], [0.3, 0.7]],
        ] {
            let points = rule_on(part);
            let mut m = [[0.0; 6]; 6];
            for (x, w) in &points {
                let n = hat_shape(x[0], x[1]);
                for j in 0..6 {
                    for k in 0..6 {
                        m[j][k] += w * n[j] * n[k];
                    }
                }
            }
            let a = dual_coefficients(&m);
            let mut product = [[0.0; 6]; 6];
            let mut integral = [0.0; 6];
            for (x, w) in &points {
                let n = hat_shape(x[0], x[1]);
                let psi = a.map(|row| row.iter().zip(n).map(|(a, n)| a * n).sum::<f64>());
                assert!((psi.iter().sum::<f64>() - 1.0).abs() < 1e-9);
                for j in 0..6 {
                    integral[j] += w * n[j];
                    for k in 0..6 {
                        product[j][k] += w * psi[j] * n[k];
                    }
                }
            }
            for j in 0..6 {
                for k in 0..6 {
                    let want = if j == k { integral[j] } else { 0.0 };
                    assert!(
                        (product[j][k] - want).abs() < 1e-10,
                        "{part:?}: ∫ ψ_{j} N̂_{k} = {}",
                        product[j][k]
                    );
                }
            }
        }
    }

    #[test]
    fn clipping_keeps_the_overlap() {
        let clip = [[0.0, 0.0], [2.0, 0.0], [0.0, 2.0]];
        let square = vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let piece = clip_to_triangle(square, &clip);
        assert!((area2(&piece) - 1.0).abs() < 1e-12);
        let outside = vec![[3.0, 3.0], [4.0, 3.0], [3.0, 4.0]];
        assert!(clip_to_triangle(outside, &clip).is_empty());
    }
}
