//! Small dense linear algebra on 3 × 3 matrices that the model, the element library and the
//! solvers share, so that each has one implementation and one criterion: the symmetric
//! eigenproblem ([`symmetric_eigen`]) and what the spread of a set of weighted points says about
//! the moments it can carry ([`spread_rank`]: the remote load of [`crate::assembly_loads`] and the
//! distributing coupling of the solver crate take the same test).

/// The most cyclic sweeps [`symmetric_eigen`] makes (three or four suffice in practice).
const MAX_SWEEPS: usize = 32;

/// Sweeps stop when the squared off-diagonal part is at most this fraction of the squared
/// diagonal: an amplitude of 1e-18, round-off of the largest eigenvalue.
const SETTLED: f64 = 1.0e-36;

/// The least settled the matrix may be when the sweeps run out for it still to be accepted: an
/// amplitude of 1e-14, a few hundred ulps, which a matrix whose entries differ by many orders of
/// magnitude can stop at (each rotation leaves round-off of the larger diagonal entry it mixes).
/// Anything above is not converged, and [`symmetric_eigen`] says so with `None`.
const ACCEPTED: f64 = 1.0e-28;

/// How small the other spreads s₂ + s₃ of a set of points may be, relative to the largest s₁
/// (the eigenvalues of S = Σ wᵢ rᵢ rᵢᵀ), before the points are taken for collinear. A moment
/// about the line's direction e₁ is carried with the lever arm √(s₂ / W), so its forces grow as
/// √(s₁ / s₂) / extent, and the solve (condition number about s₁ / s₂) loses log₁₀(s₁ / s₂)
/// digits: at 1e-8, 8 of 16, leaving the 1e-8 relative accuracy the moment is already checked to;
/// below it the moment is refused as carried by nothing real (a lever arm under 1e-4 of the
/// extent).
pub const COLLINEAR: f64 = 1.0e-8;

/// The squared off-diagonal and diagonal parts of a symmetric matrix.
fn parts(m: &[[f64; 3]; 3]) -> (f64, f64) {
    let off = m[0][1] * m[0][1] + m[0][2] * m[0][2] + m[1][2] * m[1][2];
    let diag = m[0][0] * m[0][0] + m[1][1] * m[1][1] + m[2][2] * m[2][2];
    (off, diag)
}

/// Whether the off-diagonal part is at most `tolerance` of the diagonal one. Squares that
/// overflow are never settled (`inf <= inf` would say they were).
fn settled(m: &[[f64; 3]; 3], tolerance: f64) -> bool {
    let (off, diag) = parts(m);
    off.is_finite() && diag.is_finite() && (off == 0.0 || off <= tolerance * diag)
}

/// The eigenvalues and unit eigenvectors (the columns of the matrix returned) of a symmetric
/// 3 × 3 matrix, by cyclic Jacobi rotations (G. H. Golub, C. F. Van Loan, *Matrix
/// Computations*, 4th ed., Johns Hopkins 2013, §8.5): each rotation zeroes one off-diagonal
/// entry with the stable choice of angle, and the sweeps stop when the off-diagonal part is
/// round-off relative to the diagonal. Accurate to a few ulps of the largest eigenvalue. The
/// eigenvalues come in no particular order.
///
/// `None` when the matrix is not finite, and when [`MAX_SWEEPS`] sweeps leave the off-diagonal
/// part above round-off (**not converged**: the caller refuses, it is never handed a half-turned
/// basis). The sweeps square the entries, so a matrix whose squares overflow does not converge
/// either: scale it to order one first, as [`spread_rank`] does.
pub fn symmetric_eigen(a: &[[f64; 3]; 3]) -> Option<([f64; 3], [[f64; 3]; 3])> {
    if a.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    let mut m = [[a[0][0], 0.5 * (a[0][1] + a[1][0]), 0.5 * (a[0][2] + a[2][0])], [0.0; 3], [0.0; 3]];
    m[1] = [m[0][1], a[1][1], 0.5 * (a[1][2] + a[2][1])];
    m[2] = [m[0][2], m[1][2], a[2][2]];
    let mut v = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for _ in 0..MAX_SWEEPS {
        if settled(&m, SETTLED) {
            break;
        }
        for (p, q) in [(0, 1), (0, 2), (1, 2)] {
            let apq = m[p][q];
            if apq == 0.0 {
                continue;
            }
            // tan of the rotation angle, the smaller root of t² + 2θt − 1 = 0.
            let theta = (m[q][q] - m[p][p]) / (2.0 * apq);
            let sign = if theta >= 0.0 { 1.0 } else { -1.0 };
            let t = sign / (theta.abs() + (theta * theta + 1.0).sqrt());
            let c = 1.0 / (t * t + 1.0).sqrt();
            let s = t * c;
            for row in &mut m {
                let (mkp, mkq) = (row[p], row[q]);
                row[p] = c * mkp - s * mkq;
                row[q] = s * mkp + c * mkq;
            }
            let (rp, rq) = (m[p], m[q]);
            m[p] = [c * rp[0] - s * rq[0], c * rp[1] - s * rq[1], c * rp[2] - s * rq[2]];
            m[q] = [s * rp[0] + c * rq[0], s * rp[1] + c * rq[1], s * rp[2] + c * rq[2]];
            for row in &mut v {
                let (vp, vq) = (row[p], row[q]);
                row[p] = c * vp - s * vq;
                row[q] = s * vp + c * vq;
            }
        }
    }
    settled(&m, ACCEPTED).then_some(([m[0][0], m[1][1], m[2][2]], v))
}

/// What the scatter of a set of weighted points spans, hence which moments it can carry.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Rank {
    /// One point (S = 0): no moment, a force only.
    Point,
    /// Points on a line along the unit vector: every moment normal to it, none about it.
    Line([f64; 3]),
    /// A plane or a volume: every moment.
    Spread,
}

/// The principal spreads of a set of points and the rank they give.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spreads {
    pub rank: Rank,
    /// The eigenvalues s₁ ≥ s₂ ≥ s₃ of S, largest first.
    pub values: [f64; 3],
    /// The unit eigenvectors e₁, e₂, e₃ of S, the columns of the matrix, in the order of `values`.
    pub vectors: [[f64; 3]; 3],
}

/// The rank of the scatter matrix S = Σ wᵢ rᵢ rᵢᵀ (rᵢ about the weighted centroid, wᵢ ≥ 0) of a
/// set of points: **the** test of which moments the set carries, used by `remote_load` and by
/// the distributing coupling, so that they accept the same sets.
///
/// With the principal spreads s₁ ≥ s₂ ≥ s₃ along e₁, e₂, e₃, the inertia J = tr S · I − S of the
/// weights has the eigenvalues s₂ + s₃, s₁ + s₃, s₁ + s₂ along e₁, e₂, e₃: a moment about eᵢ is
/// carried unless the other two spreads vanish, which only e₁ can lack. So S = 0 is a
/// [`Rank::Point`]; s₂ + s₃ ≤ [`COLLINEAR`] s₁ a [`Rank::Line`] along e₁; else [`Rank::Spread`].
/// The criterion is relative, so it does not depend on the size of the points.
///
/// `None` when S is not finite or its eigenproblem does not converge. S is divided by its trace
/// first (the Jacobi sweeps square the entries, which overflows or underflows far inside the
/// range of f64); the eigenvectors are those of S, the eigenvalues are scaled back.
pub fn spread_rank(scatter: &[[f64; 3]; 3]) -> Option<Spreads> {
    let trace = scatter[0][0] + scatter[1][1] + scatter[2][2];
    if !trace.is_finite() {
        return None;
    }
    if trace <= 0.0 {
        return Some(Spreads { rank: Rank::Point, values: [0.0; 3], vectors: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] });
    }
    let (raw, vectors) = symmetric_eigen(&scatter.map(|row| row.map(|v| v / trace)))?;
    let mut order = [0, 1, 2];
    order.sort_by(|a, b| raw[*b].total_cmp(&raw[*a]));
    let values = order.map(|i| raw[i] * trace);
    let vectors: [[f64; 3]; 3] = std::array::from_fn(|row| std::array::from_fn(|col| vectors[row][order[col]]));
    // The sum of the other two spreads: no cancellation against the trace.
    let rank = if values[1] + values[2] <= COLLINEAR * values[0] { Rank::Line([vectors[0][0], vectors[1][0], vectors[2][0]]) } else { Rank::Spread };
    Some(Spreads { rank, values, vectors })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn symmetric_eigen_decomposes() {
        for a in [
            [[4.0, 1.0, -2.0], [1.0, 3.0, 0.5], [-2.0, 0.5, 1.0]],
            [[2.0, 0.0, 0.0], [0.0, 2.0, 0.0], [0.0, 0.0, 5.0]],
            [[1.0, 1e-9, 0.0], [1e-9, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [[1e6, 3.0, 2.0], [3.0, 1e-3, 0.0], [2.0, 0.0, -7.0]],
        ] {
            let (l, v) = symmetric_eigen(&a).unwrap();
            let scale = l.iter().fold(0.0f64, |m, x| m.max(x.abs()));
            for (k, lk) in l.iter().enumerate() {
                // A v_k = λ_k v_k and the v_k are orthonormal.
                for (i, row) in a.iter().enumerate() {
                    let av: f64 = row.iter().zip(&v).map(|(aij, vj)| aij * vj[k]).sum();
                    assert!((av - lk * v[i][k]).abs() < 1e-12 * scale, "{a:?}: {l:?}");
                }
                for m in 0..3 {
                    let d: f64 = v.iter().map(|row| row[k] * row[m]).sum();
                    assert!((d - if k == m { 1.0 } else { 0.0 }).abs() < 1e-13);
                }
            }
        }
        assert!(symmetric_eigen(&[[f64::NAN, 0.0, 0.0], [0.0; 3], [0.0; 3]]).is_none());
    }

    /// A matrix whose squares overflow does not converge: `None`, not a basis that was never
    /// turned (the squared parts are both infinite, which a bare comparison would call settled).
    #[test]
    fn a_matrix_that_does_not_converge_is_none() {
        let big = 1.0e200;
        assert!(symmetric_eigen(&[[big, big, 0.0], [big, 2.0 * big, 0.0], [0.0, 0.0, big]]).is_none());
        // The same shape at order one converges.
        assert!(symmetric_eigen(&[[1.0, 1.0, 0.0], [1.0, 2.0, 0.0], [0.0, 0.0, 1.0]]).is_some());
    }

    /// The rank of a scatter, by its principal spreads and whatever the size or the orientation of
    /// the points: one point, a line (the nodes (±1, ±1e-6) too), a plane, a volume.
    #[test]
    fn the_rank_of_a_scatter() {
        let scatter = |points: &[[f64; 3]]| {
            let mut s = [[0.0; 3]; 3];
            for p in points {
                for (a, row) in s.iter_mut().enumerate() {
                    for (b, v) in row.iter_mut().enumerate() {
                        *v += p[a] * p[b];
                    }
                }
            }
            s
        };
        let rank = |points: &[[f64; 3]]| spread_rank(&scatter(points)).unwrap().rank;
        assert_eq!(rank(&[]), Rank::Point);
        // Four nodes (±1, ±1e-6): S = diag(4, 4e-12, 0), s₂ / s₁ = 1e-12 ≤ 1e-8, a line along x.
        let e = 1.0e-6;
        let thin = rank(&[[1.0, e, 0.0], [1.0, -e, 0.0], [-1.0, e, 0.0], [-1.0, -e, 0.0]]);
        let Rank::Line(d) = thin else { panic!("{thin:?}") };
        assert!(d[0].abs() > 1.0 - 1e-12 && d[1].abs() < 1e-6 && d[2] == 0.0, "{d:?}");
        // With ±1e-3: s₂ / s₁ = 1e-6 > 1e-8, a plane.
        let e = 1.0e-3;
        assert_eq!(rank(&[[1.0, e, 0.0], [1.0, -e, 0.0], [-1.0, e, 0.0], [-1.0, -e, 0.0]]), Rank::Spread);
        // Points t (1, 2, 2) on a slanted line: its direction is the unit vector (1, 2, 2) / 3.
        let Rank::Line(d) = rank(&[[-1.0, -2.0, -2.0], [1.0, 2.0, 2.0]]) else { panic!("line") };
        let along = (d[0] + 2.0 * d[1] + 2.0 * d[2]) / 3.0;
        assert!((along.abs() - 1.0).abs() < 1e-12, "{d:?}");
        // The unit cube's corners: a volume.
        let cube: Vec<[f64; 3]> = (0..8).map(|i| [(i & 1) as f64 - 0.5, ((i >> 1) & 1) as f64 - 0.5, ((i >> 2) & 1) as f64 - 0.5]).collect();
        assert_eq!(rank(&cube), Rank::Spread);
        // The size of the points does not matter, nor do squares that overflow or underflow.
        for k in [1.0e100, 1.0e-85, 1.0e154] {
            let s = spread_rank(&[[0.5 * k, 0.5 * k, 0.0], [0.5 * k, 0.5 * k, 0.0], [0.0, 0.0, 0.0]]).unwrap();
            assert!(matches!(s.rank, Rank::Line(_)), "{k:e}: {s:?}");
            assert!(spread_rank(&[[2.0 * k, 0.5 * k, 0.0], [0.5 * k, k, 0.0], [0.0, 0.0, 0.5 * k]]).unwrap().rank == Rank::Spread, "{k:e}");
        }
        assert!(spread_rank(&[[f64::NAN, 0.0, 0.0], [0.0; 3], [0.0; 3]]).is_none());
        assert!(spread_rank(&[[f64::INFINITY, 0.0, 0.0], [0.0; 3], [0.0; 3]]).is_none());
    }
}
