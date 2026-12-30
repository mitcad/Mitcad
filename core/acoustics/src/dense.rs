// SPDX-License-Identifier: MIT
//! Small dense matrices: a complex system solved with partial pivoting, a
//! real one, and the eigenvalues of a symmetric matrix by Jacobi's
//! rotations (Golub and Van Loan, "Matrix Computations", 3.4 and 8.5).

use crate::Complex;

/// A square complex matrix by rows.
#[derive(Clone, Debug)]
pub(crate) struct Square {
    pub(crate) n: usize,
    pub(crate) values: Vec<Complex>,
}

impl Square {
    pub(crate) fn zeros(n: usize) -> Self {
        Self {
            n,
            values: vec![Complex::new(0.0, 0.0); n * n],
        }
    }

    pub(crate) fn add(&mut self, row: usize, column: usize, value: Complex) {
        self.values[row * self.n + column] += value;
    }

    pub(crate) fn row(&self, row: usize) -> &[Complex] {
        &self.values[row * self.n..(row + 1) * self.n]
    }

    /// Factorises the matrix; none when it is singular within rounding. The
    /// rows are scaled by their largest entry first: a circuit's rows have
    /// units of their own.
    pub(crate) fn factor(mut self) -> Option<Factor> {
        let n = self.n;
        let mut scales = Vec::with_capacity(n);
        for row in 0..n {
            let largest = self.row(row).iter().fold(0.0f64, |m, v| m.max(v.norm()));
            if !(largest > 0.0 && largest.is_finite()) {
                return None;
            }
            let scale = 1.0 / largest;
            for value in &mut self.values[row * n..(row + 1) * n] {
                *value *= scale;
            }
            scales.push(scale);
        }
        let mut order: Vec<usize> = (0..n).collect();
        for step in 0..n {
            let size = |row: usize| self.values[row * n + step].norm();
            let pivot = (step..n).max_by(|a, b| size(*a).total_cmp(&size(*b)))?;
            // The rows are scaled, not the columns, so only what is nothing
            // beside every double counts as singular.
            if size(pivot).is_nan() || size(pivot) <= 1e-280 {
                return None;
            }
            if pivot != step {
                for column in 0..n {
                    self.values.swap(step * n + column, pivot * n + column);
                }
                order.swap(step, pivot);
            }
            let inverse = self.values[step * n + step].inv();
            let (above, below) = self.values.split_at_mut((step + 1) * n);
            let top = &above[step * n..];
            for row in below.chunks_exact_mut(n) {
                let factor = row[step] * inverse;
                row[step] = factor;
                if factor == Complex::new(0.0, 0.0) {
                    continue;
                }
                for column in step + 1..n {
                    row[column] -= factor * top[column];
                }
            }
        }
        Some(Factor {
            lu: self,
            order,
            scales,
        })
    }
}

/// A factorised square matrix.
#[derive(Clone, Debug)]
pub(crate) struct Factor {
    lu: Square,
    order: Vec<usize>,
    scales: Vec<f64>,
}

impl Factor {
    /// Solves for one right-hand side, in the caller's units.
    pub(crate) fn solve(&self, b: &[Complex]) -> Vec<Complex> {
        let n = self.lu.n;
        let mut x: Vec<Complex> = self
            .order
            .iter()
            .map(|&row| b[row] * self.scales[row])
            .collect();
        for row in 0..n {
            let mut sum = x[row];
            for (value, known) in self.lu.row(row)[..row].iter().zip(&x) {
                sum -= value * known;
            }
            x[row] = sum;
        }
        for row in (0..n).rev() {
            let mut sum = x[row];
            for column in row + 1..n {
                sum -= self.lu.values[row * n + column] * x[column];
            }
            x[row] = sum * self.lu.values[row * n + row].inv();
        }
        x
    }
}

/// Solves a small real system by rows; none when it is singular.
pub(crate) fn solve_real(matrix: &[f64], b: &[f64]) -> Option<Vec<f64>> {
    let n = b.len();
    let mut square = Square::zeros(n);
    for (to, from) in square.values.iter_mut().zip(matrix) {
        *to = Complex::new(*from, 0.0);
    }
    let right: Vec<Complex> = b.iter().map(|v| Complex::new(*v, 0.0)).collect();
    let solution = square.factor()?.solve(&right);
    let real: Vec<f64> = solution.iter().map(|v| v.re).collect();
    real.iter().all(|v| v.is_finite()).then_some(real)
}

/// The eigenvalues of a symmetric matrix (by rows), ascending, each with
/// its unit vector, by Jacobi's cyclic rotations.
pub(crate) fn symmetric_eigen(matrix: &[f64], n: usize) -> Vec<(f64, Vec<f64>)> {
    let mut a = matrix.to_vec();
    let mut vectors = vec![0.0; n * n];
    for i in 0..n {
        vectors[i * n + i] = 1.0;
    }
    let total: f64 = a.iter().map(|v| v * v).sum::<f64>();
    for _ in 0..60 {
        let mut off = 0.0;
        for i in 0..n {
            for j in i + 1..n {
                off += a[i * n + j] * a[i * n + j];
            }
        }
        if off <= 1e-30 * total {
            break;
        }
        for p in 0..n {
            for q in p + 1..n {
                let apq = a[p * n + q];
                if apq == 0.0 {
                    continue;
                }
                let theta = (a[q * n + q] - a[p * n + p]) / (2.0 * apq);
                let t = theta.signum() / (theta.abs() + theta.hypot(1.0));
                let c = 1.0 / t.hypot(1.0);
                let s = t * c;
                for k in 0..n {
                    let (akp, akq) = (a[k * n + p], a[k * n + q]);
                    a[k * n + p] = c * akp - s * akq;
                    a[k * n + q] = s * akp + c * akq;
                }
                for k in 0..n {
                    let (apk, aqk) = (a[p * n + k], a[q * n + k]);
                    a[p * n + k] = c * apk - s * aqk;
                    a[q * n + k] = s * apk + c * aqk;
                }
                // The vectors by rows, so that a rotation walks two rows.
                let (head, tail) = vectors.split_at_mut(q * n);
                let first = &mut head[p * n..(p + 1) * n];
                for (vp, vq) in first.iter_mut().zip(&mut tail[..n]) {
                    let (one, two) = (*vp, *vq);
                    *vp = c * one - s * two;
                    *vq = s * one + c * two;
                }
            }
        }
    }
    let mut pairs: Vec<(f64, Vec<f64>)> = (0..n)
        .map(|i| (a[i * n + i], vectors[i * n..(i + 1) * n].to_vec()))
        .collect();
    pairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    pairs
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_complex_system_is_solved() {
        let n = 4;
        let mut square = Square::zeros(n);
        let entry = |i: usize, j: usize| {
            Complex::new(((i * 7 + j * 3) % 5) as f64 - 1.5, (i + 2 * j) as f64 * 0.3)
        };
        for i in 0..n {
            for j in 0..n {
                square.add(i, j, entry(i, j) * 10f64.powi(3 * i as i32 - 4));
            }
        }
        let wanted: Vec<Complex> = (0..n).map(|i| Complex::new(i as f64, -1.0)).collect();
        let b: Vec<Complex> = (0..n)
            .map(|i| square.row(i).iter().zip(&wanted).map(|(a, x)| a * x).sum())
            .collect();
        let found = square.factor().expect("regular").solve(&b);
        for (a, b) in found.iter().zip(&wanted) {
            assert!((a - b).norm() < 1e-9, "{a} for {b}");
        }
        assert!(Square::zeros(2).factor().is_none());
    }

    /// The second difference of `n` values held at both ends: `2 − 2 cos(k
    /// π / (n + 1))`.
    #[test]
    fn the_eigenvalues_of_a_string_of_masses() {
        let n = 12;
        let mut a = vec![0.0; n * n];
        for i in 0..n {
            a[i * n + i] = 2.0;
            if i + 1 < n {
                a[i * n + i + 1] = -1.0;
                a[(i + 1) * n + i] = -1.0;
            }
        }
        let pairs = symmetric_eigen(&a, n);
        for (index, (value, vector)) in pairs.iter().enumerate() {
            let angle = (index + 1) as f64 * std::f64::consts::PI / (n + 1) as f64;
            assert!((value - (2.0 - 2.0 * angle.cos())).abs() < 1e-12);
            for row in 0..n {
                let product: f64 = (0..n).map(|k| a[row * n + k] * vector[k]).sum();
                assert!((product - value * vector[row]).abs() < 1e-10);
            }
        }
    }
}
