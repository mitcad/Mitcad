//! Least squares conformal flattening of a triangulated face (Lévy, Petitjean, Ray and Maillot,
//! *Least squares conformal maps for automatic texture atlas generation*, ACM TOG 21(3) (SIGGRAPH
//! 2002) 362–371).
//!
//! Each triangle is put in its own orthonormal frame, `(x_j, y_j)`. A map to the plane,
//! `U_j = u_j + i v_j`, is conformal on the triangle when `Σ_j W_j U_j = 0` with
//! `W_j = (x_{j+2} − x_{j+1}) + i (y_{j+2} − y_{j+1})` (the paper's equation (6), indices mod 3),
//! and the conformal energy is `Σ_T |Σ_j W_j U_j|² / (2 A_T)`. Its real and imaginary parts give
//! two rows per triangle of a linear least squares problem. Two vertices are pinned (the paper's
//! choice: two boundary vertices far apart) at their true distance, which fixes the similarity
//! the energy leaves free and makes the problem full rank for a connected mesh.
//!
//! The problem is solved by conjugate gradients on the normal equations (CGLS: Hestenes and
//! Stiefel 1952; Björck, *Numerical methods for least squares problems*, SIAM 1996, §7.4) with
//! the columns scaled to unit length (Jacobi preconditioning), from a start that projects the
//! face onto its best plane. It stops by the backward-error tests of Paige and Saunders (LSQR,
//! ACM TOMS 8(1), 1982, §6) with the data's relative error set to the rounding of a dot product
//! of the matrix's densest column (Higham, *Accuracy and stability of numerical algorithms*,
//! 2nd ed., Lemma 3.1: `γ_k ≈ kε`), and by the iteration count of exact arithmetic
//! (Hestenes and Stiefel 1952: at most one step per unknown). A face that does not converge by
//! then is refused. Everything runs in a fixed order, so the result is the same on every
//! platform.

use crate::vec3::{P, cross, dot, norm, sub, unit};
use crate::{Error, Result};

/// The most multiply-adds one flattening may spend (a limit on hostile input, as the inside
/// tests' work limit): two matrix products of every nonzero per iteration. A face that needs
/// more is refused with a [`Error::Limit`]. A face of a few thousand points needs a few hundred
/// iterations (CG takes about `√κ` steps and `κ` grows with the points), far below it.
pub(crate) const MAX_WORK: u64 = 20_000_000_000;

/// A flattening: `uv[k]` is vertex `k`'s image.
pub(crate) struct Lscm {
    pub uv: Vec<[f64; 2]>,
    pub iterations: usize,
}

/// A sparse matrix by rows: `(column, value)` pairs, two rows per triangle.
struct Rows {
    start: Vec<usize>,
    entries: Vec<(usize, f64)>,
}

impl Rows {
    fn times(&self, x: &[f64], out: &mut [f64]) {
        for (r, o) in out.iter_mut().enumerate() {
            let (a, b) = (self.start[r], self.start[r + 1]);
            *o = self.entries[a..b].iter().map(|&(c, v)| v * x[c]).sum();
        }
    }
    fn transpose_times(&self, y: &[f64], out: &mut [f64]) {
        out.iter_mut().for_each(|o| *o = 0.0);
        for (r, &yr) in y.iter().enumerate() {
            for &(c, v) in &self.entries[self.start[r]..self.start[r + 1]] {
                out[c] += v * yr;
            }
        }
    }
}

/// Flatten `triangles` over `points` (a connected, edge-manifold triangle mesh with a boundary;
/// indices already checked in range; `used[k]` says whether point `k` is on a triangle). `pins` are two distinct vertices kept at `(0, 0)` and
/// `(|p_b − p_a|, 0)`; `start` is the initial guess for every vertex.
pub(crate) fn lscm(points: &[P], triangles: &[[u32; 3]], used: &[bool], pins: [usize; 2], start: &[[f64; 2]]) -> Result<Lscm> {
    let n = points.len();
    let [pa, pb] = pins;
    if pa == pb || pa >= n || pb >= n || start.len() != n || used.len() != n {
        return Err(Error::Failed("flattening: bad pins".into()));
    }
    // Unknowns: u then v of every vertex but the pins.
    let mut column = vec![usize::MAX; n];
    let mut free = 0usize;
    for (k, c) in column.iter_mut().enumerate() {
        if k != pa && k != pb && used[k] {
            *c = free;
            free += 1;
        }
    }
    let unknowns = 2 * free;
    let pinned_uv = [[0.0, 0.0], [norm(sub(points[pb], points[pa])), 0.0]];
    // Points on no triangle are not unknowns: they keep their start.
    let pin_of = |k: usize| {
        if k == pa {
            Some(pinned_uv[0])
        } else if k == pb {
            Some(pinned_uv[1])
        } else if column.get(k).is_none_or(|&c| c == usize::MAX) {
            Some(start.get(k).copied().unwrap_or_default())
        } else {
            None
        }
    };

    let mut rows = Rows { start: vec![0], entries: Vec::with_capacity(triangles.len() * 12) };
    let mut rhs = Vec::with_capacity(2 * triangles.len());
    for t in triangles {
        let [a, b, c] = t.map(|v| points[v as usize]);
        let (e1, e2) = (sub(b, a), sub(c, a));
        let normal = cross(e1, e2);
        let twice_area = norm(normal);
        let (Some(x), Some(nz)) = (unit(e1), unit(normal)) else {
            return Err(Error::Invalid("flattening: a degenerate triangle in the face's tessellation".into()));
        };
        let y = cross(nz, x);
        let local = [[0.0, 0.0], [dot(e1, x), 0.0], [dot(e2, x), dot(e2, y)]];
        let w = 1.0 / twice_area.sqrt();
        // W_j = (x_{j+2} − x_{j+1}) + i (y_{j+2} − y_{j+1}), scaled by 1/√(2A).
        let coef: [[f64; 2]; 3] = std::array::from_fn(|j| {
            let (p, q) = (local[(j + 1) % 3], local[(j + 2) % 3]);
            [w * (q[0] - p[0]), w * (q[1] - p[1])]
        });
        // Re: Σ (Wr u − Wi v) = 0; Im: Σ (Wi u + Wr v) = 0.
        for part in 0..2 {
            let mut b_row = 0.0;
            for (j, &vertex) in t.iter().enumerate() {
                let k = vertex as usize;
                let [wr, wi] = coef[j];
                let (cu, cv) = if part == 0 { (wr, -wi) } else { (wi, wr) };
                match pin_of(k) {
                    Some([u, v]) => b_row -= cu * u + cv * v,
                    None => {
                        rows.entries.push((column[k], cu));
                        rows.entries.push((free + column[k], cv));
                    }
                }
            }
            rhs.push(b_row);
            rows.start.push(rows.entries.len());
        }
    }

    // Column scaling: x = D z with D = 1/‖column‖.
    let mut colnorm = vec![0.0; unknowns];
    for &(c, v) in &rows.entries {
        colnorm[c] += v * v;
    }
    if colnorm.iter().any(|&s| !(s > 0.0)) {
        return Err(Error::Invalid("flattening: a vertex of the face's tessellation is on no triangle".into()));
    }
    let d: Vec<f64> = colnorm.iter().map(|s| 1.0 / s.sqrt()).collect();
    for e in &mut rows.entries {
        e.1 *= d[e.0];
    }

    // The start, in scaled unknowns.
    let mut z = vec![0.0; unknowns];
    for (k, &c) in column.iter().enumerate() {
        if c != usize::MAX {
            z[c] = start[k][0] / d[c];
            z[free + c] = start[k][1] / d[free + c];
        }
    }
    let m = rhs.len();
    let mut ax = vec![0.0; m];
    rows.times(&z, &mut ax);
    let mut r: Vec<f64> = rhs.iter().zip(&ax).map(|(b, a)| b - a).collect();
    let mut s = vec![0.0; unknowns];
    rows.transpose_times(&r, &mut s);
    let mut p = s.clone();
    let mut gamma = dot_n(&s, &s);
    let mut q = vec![0.0; m];
    let mut iterations = 0usize;
    // Backward-error tolerance: the rounding of a dot product over the densest column, whose
    // entries Aᵀr sums. The scaled matrix has unit columns, so ‖A‖_F = √unknowns.
    let mut per_column = vec![0usize; unknowns];
    rows.entries.iter().for_each(|&(c, _)| per_column[c] += 1);
    let tolerance = f64::EPSILON * per_column.iter().copied().max().unwrap_or(1) as f64;
    let norm_a = (unknowns as f64).sqrt();
    let norm_b = dot_n(&rhs, &rhs).sqrt();
    // At most one step per unknown in exact arithmetic (Hestenes and Stiefel 1952); the work
    // limit bounds hostile input.
    let work_cap = (MAX_WORK / (2 * rows.entries.len().max(1)) as u64) as usize;
    let cap = unknowns.min(work_cap);
    loop {
        let (norm_r, norm_s) = (dot_n(&r, &r).sqrt(), gamma.sqrt());
        let norm_z = dot_n(&z, &z).sqrt();
        // Paige and Saunders' tests: a (nearly) compatible system, or a least squares solution.
        if norm_r <= tolerance * (norm_b + norm_a * norm_z) || norm_s <= tolerance * norm_a * norm_r {
            break;
        }
        if iterations >= cap {
            return Err(Error::Limit(format!("flattening the face did not converge in {cap} iterations")));
        }
        iterations += 1;
        rows.times(&p, &mut q);
        let qq = dot_n(&q, &q);
        if !(qq > 0.0) {
            return Err(Error::Failed("flattening the face stalled: its search direction maps to zero".into()));
        }
        let alpha = gamma / qq;
        z.iter_mut().zip(&p).for_each(|(zi, pi)| *zi += alpha * pi);
        r.iter_mut().zip(&q).for_each(|(ri, qi)| *ri -= alpha * qi);
        rows.transpose_times(&r, &mut s);
        let next = dot_n(&s, &s);
        let beta = next / gamma;
        gamma = next;
        p.iter_mut().zip(&s).for_each(|(pi, si)| *pi = si + beta * *pi);
    }
    let mut uv = vec![[0.0; 2]; n];
    for (k, out) in uv.iter_mut().enumerate() {
        *out = match pin_of(k) {
            Some(fixed) => fixed,
            None => {
                let c = column[k];
                [z[c] * d[c], z[free + c] * d[free + c]]
            }
        };
    }
    if uv.iter().flatten().any(|x| !x.is_finite()) {
        return Err(Error::Failed("flattening the face gave non-finite coordinates".into()));
    }
    Ok(Lscm { uv, iterations })
}

fn dot_n(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// The start of the iteration: every point projected onto the face's best plane (normal: the
/// smallest principal direction of its points about their centroid), then moved and turned so
/// that the pins lie at their pinned places, which fixes the turn about the normal.
pub(crate) fn planar_start(points: &[P], pins: [usize; 2]) -> Vec<[f64; 2]> {
    let n = points.len().max(1) as f64;
    let mut c = [0.0; 3];
    for p in points {
        for k in 0..3 {
            c[k] += p[k] / n;
        }
    }
    let mut m = [[0.0; 3]; 3];
    for p in points {
        let d = sub(*p, c);
        for i in 0..3 {
            for j in 0..3 {
                m[i][j] += d[i] * d[j];
            }
        }
    }
    let normal = smallest_direction(m);
    // Any orthonormal frame of the plane: the pins' similarity below fixes the turn.
    // The coordinate axis least aligned with the normal starts the frame.
    let least = (0..3).min_by(|&a, &b| normal[a].abs().total_cmp(&normal[b].abs())).unwrap_or(0);
    let axis = std::array::from_fn(|k| if k == least { 1.0 } else { 0.0 });
    let e1 = unit(cross(normal, axis)).unwrap_or([1.0, 0.0, 0.0]);
    let e2 = cross(normal, e1);
    let flat: Vec<[f64; 2]> = points.iter().map(|p| [dot(sub(*p, c), e1), dot(sub(*p, c), e2)]).collect();
    // A similarity taking pin a to the origin and pin b onto the +u axis.
    let (a, b) = (flat.get(pins[0]).copied().unwrap_or([0.0; 2]), flat.get(pins[1]).copied().unwrap_or([1.0, 0.0]));
    let (dx, dy) = (b[0] - a[0], b[1] - a[1]);
    let l = (dx * dx + dy * dy).sqrt();
    let (cs, sn) = if l > 0.0 { (dx / l, dy / l) } else { (1.0, 0.0) };
    flat.iter()
        .map(|q| {
            let (x, y) = (q[0] - a[0], q[1] - a[1]);
            [cs * x + sn * y, -sn * x + cs * y]
        })
        .collect()
}

/// The unit eigenvector of the smallest eigenvalue of a symmetric 3×3 matrix, in closed form
/// (Smith, *Eigenvalues of a symmetric 3×3 matrix*, CACM 4(4), 1961: the eigenvalues are the
/// roots of the characteristic cubic, found by its trigonometric solution; the eigenvector is
/// the cross product of two rows of `M − λI`, which span the plane orthogonal to it). A matrix
/// with a repeated smallest eigenvalue has no one such direction; any is as good for a start,
/// and the z axis is taken when `M − λI` vanishes.
fn smallest_direction(m: [[f64; 3]; 3]) -> P {
    let q = (m[0][0] + m[1][1] + m[2][2]) / 3.0;
    let off = m[0][1] * m[0][1] + m[0][2] * m[0][2] + m[1][2] * m[1][2];
    let p2 = (m[0][0] - q).powi(2) + (m[1][1] - q).powi(2) + (m[2][2] - q).powi(2) + 2.0 * off;
    let p = (p2 / 6.0).sqrt();
    if !(p > 0.0) {
        return [0.0, 0.0, 1.0];
    }
    let b = |i: usize, j: usize| (m[i][j] - if i == j { q } else { 0.0 }) / p;
    let det = b(0, 0) * (b(1, 1) * b(2, 2) - b(1, 2) * b(2, 1)) - b(0, 1) * (b(1, 0) * b(2, 2) - b(1, 2) * b(2, 0))
        + b(0, 2) * (b(1, 0) * b(2, 1) - b(1, 1) * b(2, 0));
    let phi = libm::acos((det / 2.0).clamp(-1.0, 1.0)) / 3.0;
    let smallest = q + 2.0 * p * libm::cos(phi + 2.0 * std::f64::consts::FRAC_PI_3);
    let rows: [P; 3] = std::array::from_fn(|i| std::array::from_fn(|j| m[i][j] - if i == j { smallest } else { 0.0 }));
    let candidates = [cross(rows[0], rows[1]), cross(rows[0], rows[2]), cross(rows[1], rows[2])];
    let best = candidates.iter().copied().fold([0.0; 3], |best, v| if norm(v) > norm(best) { v } else { best });
    unit(best).unwrap_or([0.0, 0.0, 1.0])
}
