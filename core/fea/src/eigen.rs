// SPDX-License-Identifier: MIT
//! The eigenvalue solver of modal and buckling analyses (mitcad#1335,
//! section 8): a block (band) Lanczos method with full
//! reorthogonalisation and thick restarts, applied to a shift-inverted
//! operator.
//!
//! The operator `Op = A⁻¹ C` is self-adjoint in the inner product of a
//! positive definite `B` (modal: `A = K − σ M`, `C = B = M`; buckling:
//! `A = B = K`, `C = K_G`), so the Lanczos basis is kept `B`-orthonormal
//! and the projected matrix `T = Vᵀ B Op V` is symmetric. The `count`
//! eigenvalues θ of `Op` that are largest in size are wanted: those of the
//! pencil nearest the shift. A block of `block` start vectors finds an
//! eigenvalue of that multiplicity (a square beam's two bending modes, a
//! free body's six rigid motions) without relying on rounding.
//!
//! Written from the published methods: Golub and Van Loan, "Matrix
//! Computations", sections 10.1 and 10.3 (Lanczos, block Lanczos, full
//! reorthogonalisation); Ericsson and Ruhe, "The spectral transformation
//! Lanczos method" (1980); Wu and Simon, "Thick-restart Lanczos method
//! for large symmetric eigenvalue problems" (2000).

use crate::control::{Control, Stage};
use crate::error::FeaError;

/// A converged eigenpair of the operator: θ and its `B`-normalised vector.
#[derive(Clone, Debug, PartialEq)]
pub struct RitzPair {
    /// The operator's eigenvalue θ.
    pub value: f64,
    /// Its vector, `vᵀ B v = 1`.
    pub vector: Vec<f64>,
}

/// The solver's settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LanczosSettings {
    /// How many eigenpairs (largest |θ|).
    pub count: usize,
    /// Start vectors per block: the largest multiplicity found without
    /// rounding's help.
    pub block: usize,
    /// A pair has converged when `‖Op v − θ v‖_B ≤ tolerance · |θ|`.
    pub tolerance: f64,
    /// Restarts before the solver gives up.
    pub max_restarts: usize,
}

impl LanczosSettings {
    /// `count` pairs in blocks of `block`, tolerance 1e-8.
    pub fn new(count: usize, block: usize) -> Self {
        Self {
            count,
            block,
            tolerance: 1e-8,
            max_restarts: 400,
        }
    }

    /// The basis' largest size for `n` unknowns: the vectors it keeps
    /// between restarts and room to grow.
    pub fn basis_size(&self, n: usize) -> usize {
        let block = self.block.clamp(1, n.max(1));
        (2 * self.count + 3 * block).max(30).min(n)
    }
}

/// The shift-inverted operator `x ↦ A⁻¹ C x`; it may fail (a cancel).
pub type Operator<'a> = dyn FnMut(&[f64]) -> Result<Vec<f64>, FeaError> + 'a;

/// The `settings.count` eigenpairs of `op` largest in size, by |θ|
/// descending. `op(x)` is `A⁻¹ C x`, `inner(x)` is `B x`; `n` the
/// unknowns. Fewer pairs than asked are returned only when `n` is smaller.
pub fn largest(
    n: usize,
    settings: &LanczosSettings,
    op: &mut Operator<'_>,
    inner: &dyn Fn(&[f64]) -> Vec<f64>,
    control: &Control,
) -> Result<Vec<RitzPair>, FeaError> {
    let count = settings.count.min(n);
    if count == 0 {
        return Ok(Vec::new());
    }
    let block = settings.block.clamp(1, n);
    let limit = settings.basis_size(n).max(count + 1).min(n);
    let mut basis = Basis::new(n, limit + block);
    let mut random = Random(0x9e37_79b9_7f4a_7c15);
    for _ in 0..block {
        let start: Vec<f64> = (0..n).map(|_| random.next()).collect();
        basis.append(start, inner, &mut random);
    }
    // The projection T[i][j] = (B v_i)ᵀ Op v_j, rows of every vector,
    // columns of the processed ones.
    let mut processed = 0;
    let mut worst_seen = 0;
    for _restart in 0..=settings.max_restarts {
        while processed < limit && processed < basis.len() {
            control.check()?;
            let mut w = op(&basis.vectors[processed])?;
            let coefficients = basis.orthogonalize(&mut w);
            for (row, c) in coefficients.into_iter().enumerate() {
                basis.set(row, processed, c);
            }
            let bw = inner(&w);
            let norm = dot(&w, &bw).max(0.0).sqrt();
            let scale = (0..basis.len())
                .map(|row| basis.get(row, processed).abs())
                .fold(0.0, f64::max);
            if norm > 1e-10 * scale && basis.len() < n {
                let index = basis.len();
                basis.push(scale_vec(&w, 1.0 / norm), scale_vec(&bw, 1.0 / norm));
                basis.set(index, processed, norm);
            } else if basis.len() == processed + 1 && basis.len() < n {
                // An invariant subspace: go on from a new direction.
                let start: Vec<f64> = (0..n).map(|_| random.next()).collect();
                basis.append(start, inner, &mut random);
            }
            processed += 1;
        }
        // Rayleigh–Ritz on the processed vectors.
        let m = processed;
        let mut t = vec![0.0; m * m];
        for i in 0..m {
            for j in 0..m {
                t[i * m + j] = 0.5 * (basis.get(i, j) + basis.get(j, i));
            }
        }
        let (values, vectors) = dense_eigen(&t, m);
        let mut order: Vec<usize> = (0..m).collect();
        order.sort_by(|&a, &b| values[b].abs().total_cmp(&values[a].abs()));
        // ‖Op y − θ y‖_B = ‖Σ_r v_r (Σ_c T[r][c] s_c)‖ over the unprocessed r.
        let residual = |k: usize| -> f64 {
            (m..basis.len())
                .map(|r| {
                    let along: f64 = (0..m).map(|c| basis.get(r, c) * vectors[k][c]).sum();
                    along * along
                })
                .sum::<f64>()
                .sqrt()
        };
        let exhausted = m == n || basis.len() == m;
        let wanted = &order[..count.min(m)];
        let converged = wanted
            .iter()
            .take_while(|&&k| {
                exhausted
                    || residual(k) <= settings.tolerance * values[k].abs().max(f64::MIN_POSITIVE)
            })
            .count();
        worst_seen = worst_seen.max(converged);
        control.report(Stage::Solve, converged as f64 / count as f64);
        if converged >= count || exhausted {
            return Ok(wanted
                .iter()
                .map(|&k| RitzPair {
                    value: values[k],
                    vector: basis.combine(&vectors[k], m),
                })
                .collect());
        }
        // Thick restart: the best Ritz vectors kept, then the unprocessed
        // vectors, which are B-orthogonal to them.
        let keep = (count + (limit - count) / 2)
            .min(m - 1)
            .max(count.min(m - 1));
        let kept: Vec<usize> = order[..keep].to_vec();
        let mut next = Basis::new(n, limit + block);
        let tail: Vec<(Vec<f64>, Vec<f64>)> = (m..basis.len())
            .map(|r| (basis.vectors[r].clone(), basis.b_vectors[r].clone()))
            .collect();
        let couplings: Vec<Vec<f64>> = (m..basis.len())
            .map(|r| {
                kept.iter()
                    .map(|&k| (0..m).map(|c| basis.get(r, c) * vectors[k][c]).sum())
                    .collect()
            })
            .collect();
        for &k in &kept {
            next.push(
                basis.combine(&vectors[k], m),
                basis.combine_b(&vectors[k], m),
            );
        }
        for (i, &k) in kept.iter().enumerate() {
            next.set(i, i, values[k]);
        }
        for (offset, (v, bv)) in tail.into_iter().enumerate() {
            let row = next.len();
            next.push(v, bv);
            for (i, c) in couplings[offset].iter().enumerate() {
                next.set(row, i, *c);
            }
        }
        basis = next;
        processed = keep;
    }
    Err(FeaError::EigenNotConverged {
        found: worst_seen,
        wanted: count,
    })
}

/// The B-orthonormal basis, its B-products and the projection's entries.
struct Basis {
    n: usize,
    stride: usize,
    vectors: Vec<Vec<f64>>,
    b_vectors: Vec<Vec<f64>>,
    projection: Vec<f64>,
}

impl Basis {
    fn new(n: usize, capacity: usize) -> Self {
        Self {
            n,
            stride: capacity,
            vectors: Vec::with_capacity(capacity),
            b_vectors: Vec::with_capacity(capacity),
            projection: vec![0.0; capacity * capacity],
        }
    }

    fn len(&self) -> usize {
        self.vectors.len()
    }

    fn get(&self, row: usize, col: usize) -> f64 {
        self.projection[row * self.stride + col]
    }

    fn set(&mut self, row: usize, col: usize, value: f64) {
        self.projection[row * self.stride + col] = value;
    }

    fn push(&mut self, v: Vec<f64>, bv: Vec<f64>) {
        if self.len() == self.stride {
            // Room for one more row and column.
            let stride = self.stride + 1;
            let mut grown = vec![0.0; stride * stride];
            for row in 0..self.stride {
                grown[row * stride..row * stride + self.stride]
                    .copy_from_slice(&self.projection[row * self.stride..(row + 1) * self.stride]);
            }
            self.projection = grown;
            self.stride = stride;
        }
        self.vectors.push(v);
        self.b_vectors.push(bv);
    }

    /// Removes from `w` its parts along every vector (twice, classical
    /// Gram–Schmidt in the B inner product); the coefficients removed.
    fn orthogonalize(&self, w: &mut [f64]) -> Vec<f64> {
        let mut coefficients = vec![0.0; self.len()];
        for _pass in 0..2 {
            for (i, (v, bv)) in self.vectors.iter().zip(&self.b_vectors).enumerate() {
                let c = dot(bv, w);
                coefficients[i] += c;
                for (x, vi) in w.iter_mut().zip(v) {
                    *x -= c * vi;
                }
            }
        }
        coefficients
    }

    /// Appends `start` made B-orthonormal to the basis; another random
    /// direction when it lies in the basis' span.
    fn append(
        &mut self,
        mut start: Vec<f64>,
        inner: &dyn Fn(&[f64]) -> Vec<f64>,
        random: &mut Random,
    ) {
        for _attempt in 0..8 {
            let before = dot(&start, &inner(&start)).max(0.0).sqrt();
            self.orthogonalize(&mut start);
            let bv = inner(&start);
            let norm = dot(&start, &bv).max(0.0).sqrt();
            if norm > 1e-8 * before && norm > 0.0 {
                self.push(scale_vec(&start, 1.0 / norm), scale_vec(&bv, 1.0 / norm));
                return;
            }
            start = (0..self.n).map(|_| random.next()).collect();
        }
    }

    /// `Σ_c v_c s_c` over the first `m` vectors.
    fn combine(&self, s: &[f64], m: usize) -> Vec<f64> {
        combine(&self.vectors[..m], s)
    }

    /// `Σ_c (B v_c) s_c` over the first `m` vectors.
    fn combine_b(&self, s: &[f64], m: usize) -> Vec<f64> {
        combine(&self.b_vectors[..m], s)
    }
}

fn combine(vectors: &[Vec<f64>], s: &[f64]) -> Vec<f64> {
    let n = vectors.first().map_or(0, Vec::len);
    let mut out = vec![0.0; n];
    for (v, c) in vectors.iter().zip(s) {
        if *c != 0.0 {
            for (o, x) in out.iter_mut().zip(v) {
                *o += c * x;
            }
        }
    }
    out
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn scale_vec(v: &[f64], factor: f64) -> Vec<f64> {
    v.iter().map(|x| x * factor).collect()
}

/// A small deterministic generator (xorshift64*), values in (−1, 1):
/// the same start vectors in every run.
struct Random(u64);

impl Random {
    fn next(&mut self) -> f64 {
        let mut x = self.0;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.0 = x;
        let bits = x.wrapping_mul(0x2545_f491_4f6c_dd1d) >> 11;
        bits as f64 / (1u64 << 53) as f64 * 2.0 - 1.0
    }
}

/// The eigenvalues (ascending) and unit eigenvectors of the symmetric
/// `n`×`n` matrix `a` (row-major): Householder reduction to tridiagonal
/// form, then the implicit QL method with Wilkinson's shift (Golub and
/// Van Loan, "Matrix Computations", sections 8.3.1 and 8.3.5; Wilkinson
/// and Reinsch, "Handbook for Automatic Computation II", procedures tred2
/// and tql2). The Lanczos basis' projection is a few hundred rows at most,
/// where Jacobi's method would be slow.
pub fn dense_eigen(a: &[f64], n: usize) -> (Vec<f64>, Vec<Vec<f64>>) {
    if n == 0 {
        return (Vec::new(), Vec::new());
    }
    // v[row][col]; columns become the eigenvectors.
    let mut v: Vec<Vec<f64>> = (0..n).map(|i| a[i * n..(i + 1) * n].to_vec()).collect();
    let mut d = vec![0.0; n];
    let mut e = vec![0.0; n];
    tridiagonalize(&mut v, &mut d, &mut e);
    tridiagonal_ql(&mut v, &mut d, &mut e);
    let mut pairs: Vec<(f64, Vec<f64>)> = (0..n)
        .map(|col| (d[col], (0..n).map(|row| v[row][col]).collect()))
        .collect();
    pairs.sort_by(|x, y| x.0.total_cmp(&y.0));
    pairs.into_iter().unzip()
}

/// Householder reduction of the symmetric `v` to tridiagonal form: the
/// diagonal in `d`, the subdiagonal in `e[1..]`, the transformation in
/// `v`.
fn tridiagonalize(v: &mut [Vec<f64>], d: &mut [f64], e: &mut [f64]) {
    let n = d.len();
    d.copy_from_slice(&v[n - 1][..n]);
    for i in (1..n).rev() {
        let scale: f64 = d[..i].iter().map(|x| x.abs()).sum();
        let mut h = 0.0;
        if scale == 0.0 {
            e[i] = d[i - 1];
            for j in 0..i {
                d[j] = v[i - 1][j];
                v[i][j] = 0.0;
                v[j][i] = 0.0;
            }
        } else {
            for k in 0..i {
                d[k] /= scale;
                h += d[k] * d[k];
            }
            let f = d[i - 1];
            let mut g = h.sqrt();
            if f > 0.0 {
                g = -g;
            }
            e[i] = scale * g;
            h -= f * g;
            d[i - 1] = f - g;
            for x in e[..i].iter_mut() {
                *x = 0.0;
            }
            for j in 0..i {
                let f = d[j];
                v[j][i] = f;
                let mut g = e[j] + v[j][j] * f;
                for k in j + 1..i {
                    g += v[k][j] * d[k];
                    e[k] += v[k][j] * f;
                }
                e[j] = g;
            }
            let mut f = 0.0;
            for j in 0..i {
                e[j] /= h;
                f += e[j] * d[j];
            }
            let hh = f / (h + h);
            for j in 0..i {
                e[j] -= hh * d[j];
            }
            for j in 0..i {
                let f = d[j];
                let g = e[j];
                for k in j..i {
                    v[k][j] -= f * e[k] + g * d[k];
                }
                d[j] = v[i - 1][j];
                v[i][j] = 0.0;
            }
        }
        d[i] = h;
    }
    // The transformation accumulated.
    for i in 0..n - 1 {
        v[n - 1][i] = v[i][i];
        v[i][i] = 1.0;
        let h = d[i + 1];
        if h != 0.0 {
            for k in 0..=i {
                d[k] = v[k][i + 1] / h;
            }
            for j in 0..=i {
                let mut g = 0.0;
                for k in 0..=i {
                    g += v[k][i + 1] * v[k][j];
                }
                for k in 0..=i {
                    v[k][j] -= g * d[k];
                }
            }
        }
        for k in 0..=i {
            v[k][i + 1] = 0.0;
        }
    }
    for j in 0..n {
        d[j] = v[n - 1][j];
        v[n - 1][j] = 0.0;
    }
    v[n - 1][n - 1] = 1.0;
    e[0] = 0.0;
}

/// The implicit QL method on the tridiagonal matrix (`d`, `e[1..]`),
/// the rotations applied to `v`'s columns; the eigenvalues end in `d`.
fn tridiagonal_ql(v: &mut [Vec<f64>], d: &mut [f64], e: &mut [f64]) {
    let n = d.len();
    for i in 1..n {
        e[i - 1] = e[i];
    }
    e[n - 1] = 0.0;
    let mut f = 0.0;
    let mut largest: f64 = 0.0;
    let eps = f64::EPSILON;
    for l in 0..n {
        largest = largest.max(d[l].abs() + e[l].abs());
        let mut m = l;
        while m < n - 1 && e[m].abs() > eps * largest {
            m += 1;
        }
        if m > l {
            for _iteration in 0..64 {
                let g = d[l];
                let mut p = (d[l + 1] - g) / (2.0 * e[l]);
                let mut r = p.hypot(1.0);
                if p < 0.0 {
                    r = -r;
                }
                d[l] = e[l] / (p + r);
                d[l + 1] = e[l] * (p + r);
                let dl1 = d[l + 1];
                let h = g - d[l];
                for x in d[l + 2..].iter_mut() {
                    *x -= h;
                }
                f += h;
                p = d[m];
                let mut c = 1.0;
                let mut c2 = c;
                let mut c3 = c;
                let el1 = e[l + 1];
                let mut s = 0.0;
                let mut s2 = 0.0;
                for i in (l..m).rev() {
                    c3 = c2;
                    c2 = c;
                    s2 = s;
                    let g = c * e[i];
                    let h = c * p;
                    r = p.hypot(e[i]);
                    e[i + 1] = s * r;
                    s = e[i] / r;
                    c = p / r;
                    p = c * d[i] - s * g;
                    d[i + 1] = h + s * (c * g + s * d[i]);
                    for row in v.iter_mut() {
                        let h = row[i + 1];
                        row[i + 1] = s * row[i] + c * h;
                        row[i] = c * row[i] - s * h;
                    }
                }
                p = -s * s2 * c3 * el1 * e[l] / dl1;
                e[l] = s * p;
                d[l] = c * p;
                if e[l].abs() <= eps * largest {
                    break;
                }
            }
        }
        d[l] += f;
        e[l] = 0.0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The QL method agrees with the definition on a full symmetric
    /// matrix: A v = λ v, the vectors orthonormal, the trace kept.
    #[test]
    fn dense_eigen_of_a_symmetric_matrix() {
        let n = 12;
        let mut random = Random(7);
        let mut a = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..=i {
                let x = random.next();
                a[i * n + j] = x;
                a[j * n + i] = x;
            }
        }
        let (values, vectors) = dense_eigen(&a, n);
        for (value, vector) in values.iter().zip(&vectors) {
            for row in 0..n {
                let av: f64 = (0..n).map(|k| a[row * n + k] * vector[k]).sum();
                assert!((av - value * vector[row]).abs() < 1e-12, "{av} {value}");
            }
        }
        for i in 0..n {
            for j in 0..n {
                let d: f64 = vectors[i].iter().zip(&vectors[j]).map(|(x, y)| x * y).sum();
                let expected = if i == j { 1.0 } else { 0.0 };
                assert!((d - expected).abs() < 1e-12);
            }
        }
        let trace: f64 = (0..n).map(|i| a[i * n + i]).sum();
        assert!((values.iter().sum::<f64>() - trace).abs() < 1e-12);
        assert!(values.windows(2).all(|w| w[0] <= w[1]));
    }

    /// A diagonal pencil with a double eigenvalue: the block finds both
    /// copies, and the values are the largest in size.
    #[test]
    fn diagonal_operator_with_a_double_value() {
        let n = 200;
        let diagonal: Vec<f64> = (0..n)
            .map(|i| match i {
                7 | 130 => 5.0,
                42 => -4.0,
                _ => 1.0 / (2.0 + i as f64),
            })
            .collect();
        let settings = LanczosSettings::new(3, 3);
        let mut op = |x: &[f64]| -> Result<Vec<f64>, FeaError> {
            Ok(x.iter().zip(&diagonal).map(|(x, d)| x * d).collect())
        };
        let inner = |x: &[f64]| x.to_vec();
        let pairs = largest(n, &settings, &mut op, &inner, &Control::none()).expect("converges");
        let values: Vec<f64> = pairs.iter().map(|p| p.value).collect();
        assert!(
            (values[0] - 5.0).abs() < 1e-10 && (values[1] - 5.0).abs() < 1e-10,
            "{values:?}"
        );
        assert!((values[2] + 4.0).abs() < 1e-10, "{values:?}");
        for pair in &pairs {
            let norm: f64 = pair.vector.iter().map(|x| x * x).sum();
            assert!((norm - 1.0).abs() < 1e-10);
        }
    }
}
