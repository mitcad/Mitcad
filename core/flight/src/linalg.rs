// SPDX-License-Identifier: MIT
//! The small dense algebra the flight needs: a linear solve and the roots
//! of a small general matrix (the finite element crate's eigensolver is for
//! symmetric matrices only).

use std::ops::{Add, Div, Mul, Sub};

/// Solves `a x = b` in place (`a` row by row, `b.len()` rows) by Gaussian
/// elimination with partial pivoting; `b` becomes `x`. False when the matrix
/// is singular.
pub fn solve(a: &mut [f64], b: &mut [f64]) -> bool {
    let n = b.len();
    debug_assert_eq!(a.len(), n * n);
    for k in 0..n {
        let mut pivot = k;
        for i in k + 1..n {
            if a[i * n + k].abs() > a[pivot * n + k].abs() {
                pivot = i;
            }
        }
        let top = a[pivot * n + k];
        if top == 0.0 || !top.is_finite() {
            return false;
        }
        if pivot != k {
            for j in k..n {
                a.swap(k * n + j, pivot * n + j);
            }
            b.swap(k, pivot);
        }
        let (upper, lower) = a.split_at_mut((k + 1) * n);
        let row_k = &upper[k * n..];
        for (offset, row) in lower.chunks_exact_mut(n).enumerate() {
            let factor = row[k] / top;
            if factor != 0.0 {
                for j in k + 1..n {
                    row[j] -= factor * row_k[j];
                }
                b[k + 1 + offset] -= factor * b[k];
            }
        }
    }
    for k in (0..n).rev() {
        let mut sum = b[k];
        for j in k + 1..n {
            sum -= a[k * n + j] * b[j];
        }
        b[k] = sum / a[k * n + k];
    }
    b.iter().all(|v| v.is_finite())
}

/// A complex number, as much of one as the roots need.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Complex {
    pub re: f64,
    pub im: f64,
}

impl Complex {
    pub const ZERO: Self = Self { re: 0.0, im: 0.0 };

    pub fn real(re: f64) -> Self {
        Self { re, im: 0.0 }
    }

    pub fn scaled(self, by: f64) -> Self {
        Self {
            re: self.re * by,
            im: self.im * by,
        }
    }

    pub fn abs(self) -> f64 {
        self.re.hypot(self.im)
    }

    /// Its angle (radians, −π to π).
    pub fn phase(self) -> f64 {
        self.im.atan2(self.re)
    }
}

impl Add for Complex {
    type Output = Self;

    fn add(self, o: Self) -> Self {
        Self {
            re: self.re + o.re,
            im: self.im + o.im,
        }
    }
}

impl Sub for Complex {
    type Output = Self;

    fn sub(self, o: Self) -> Self {
        Self {
            re: self.re - o.re,
            im: self.im - o.im,
        }
    }
}

impl Mul for Complex {
    type Output = Self;

    fn mul(self, o: Self) -> Self {
        Self {
            re: self.re * o.re - self.im * o.im,
            im: self.re * o.im + self.im * o.re,
        }
    }
}

impl Div for Complex {
    type Output = Self;

    fn div(self, o: Self) -> Self {
        let d = o.re * o.re + o.im * o.im;
        Self {
            re: (self.re * o.re + self.im * o.im) / d,
            im: (self.im * o.re - self.re * o.im) / d,
        }
    }
}

/// The eigenvalues of a 4 × 4 matrix: the characteristic polynomial by
/// Faddeev and LeVerrier's recursion, its roots all at once by Weierstrass'
/// iteration (Durand and Kerner). Sorted by real part, a pair's positive
/// imaginary part first; none when the iteration does not settle.
pub fn eigenvalues4(a: &[[f64; 4]; 4]) -> Option<[Complex; 4]> {
    if a.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    // x⁴ + c[3] x³ + c[2] x² + c[1] x + c[0]
    let mut c = [0.0; 4];
    let mut m = [[0.0; 4]; 4];
    let mut last = 1.0;
    for k in 1..=4 {
        // M_k = A M_(k-1) + c I ;  c_(4-k) = -tr(A M_k) / k
        let mut next = [[0.0; 4]; 4];
        for i in 0..4 {
            for j in 0..4 {
                next[i][j] = (0..4).map(|l| a[i][l] * m[l][j]).sum();
            }
            next[i][i] += last;
        }
        m = next;
        let trace: f64 = (0..4)
            .map(|i| (0..4).map(|l| a[i][l] * m[l][i]).sum::<f64>())
            .sum();
        last = -trace / k as f64;
        c[4 - k] = last;
    }
    // Every root lies within this radius (Cauchy's bound, on the scaled
    // polynomial: Fujiwara).
    let radius = 2.0
        * (0..4)
            .map(|i| c[i].abs().powf(1.0 / (4 - i) as f64))
            .fold(0.0, f64::max);
    if radius == 0.0 {
        return Some([Complex { re: 0.0, im: 0.0 }; 4]);
    }
    let value = |x: Complex| {
        let mut p = Complex { re: 1.0, im: 0.0 };
        for i in (0..4).rev() {
            p = p * x;
            p.re += c[i];
        }
        p
    };
    let mut roots = [0.4_f64, 1.9, 3.3, 5.1].map(|angle| Complex {
        re: 0.5 * radius * angle.cos(),
        im: 0.5 * radius * angle.sin(),
    });
    let mut settled = false;
    for _ in 0..500 {
        let mut moved = 0.0_f64;
        for i in 0..4 {
            let mut below = Complex { re: 1.0, im: 0.0 };
            for j in 0..4 {
                if j != i {
                    below = below * (roots[i] - roots[j]);
                }
            }
            if below.abs() == 0.0 {
                roots[i].re += 1e-9 * radius;
                moved = radius;
                continue;
            }
            let step = value(roots[i]) / below;
            roots[i] = roots[i] - step;
            moved = moved.max(step.abs());
        }
        if moved <= 1e-14 * radius {
            settled = true;
            break;
        }
    }
    // A double root settles slower; what is left is checked by the value.
    if !settled
        && roots
            .iter()
            .any(|r| value(*r).abs() > 1e-9 * radius.powi(4))
    {
        return None;
    }
    for root in &mut roots {
        if root.im.abs() < 1e-9 * radius {
            root.im = 0.0;
        }
    }
    roots.sort_by(|p, q| p.re.total_cmp(&q.re).then(q.im.total_cmp(&p.im)));
    // A pair's two real parts differ by rounding: keep them side by side.
    for i in 0..3 {
        if roots[i].im != 0.0
            && let Some(j) = (i + 1..4).find(|&j| {
                (roots[j].im + roots[i].im).abs() < 1e-7 * radius
                    && (roots[j].re - roots[i].re).abs() < 1e-7 * radius
            })
        {
            roots.swap(i + 1, j);
            if roots[i].im < 0.0 {
                roots.swap(i, i + 1);
            }
        }
    }
    Some(roots)
}

/// The eigenvector of a 4 × 4 matrix for one of its eigenvalues, to any
/// scale: Gaussian elimination of `a − root` with the largest entry left as
/// each pivot. The last pivot is what rounding leaves of 0 and is not used.
pub fn eigenvector4(a: &[[f64; 4]; 4], root: Complex) -> [Complex; 4] {
    let mut m = a.map(|row| row.map(Complex::real));
    for i in 0..4 {
        m[i][i] = m[i][i] - root;
    }
    // The unknown each column belongs to.
    let mut order = [0, 1, 2, 3];
    let mut rank = 0;
    while rank < 3 {
        let (mut row, mut column) = (rank, rank);
        for i in rank..4 {
            for j in rank..4 {
                if m[i][j].abs() > m[row][column].abs() {
                    (row, column) = (i, j);
                }
            }
        }
        let pivot = m[row][column];
        if pivot.abs() == 0.0 {
            break;
        }
        m.swap(rank, row);
        for line in &mut m {
            line.swap(rank, column);
        }
        order.swap(rank, column);
        let head = m[rank];
        for line in &mut m[rank + 1..] {
            let factor = line[rank] / pivot;
            for j in rank..4 {
                line[j] = line[j] - factor * head[j];
            }
        }
        rank += 1;
    }
    let mut x = [Complex::ZERO; 4];
    x[rank] = Complex::real(1.0);
    for k in (0..rank).rev() {
        let sum = (k + 1..=rank).fold(Complex::ZERO, |sum, j| sum + m[k][j] * x[j]);
        x[k] = Complex::ZERO - sum / m[k][k];
    }
    let mut found = [Complex::ZERO; 4];
    for (k, unknown) in order.into_iter().enumerate() {
        found[unknown] = x[k];
    }
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_system_that_needs_pivoting_is_solved() {
        let mut a = [0.0, 2.0, 1.0, 1.0, 1.0, 1.0, 4.0, -1.0, 3.0];
        let mut b = [7.0, 6.0, 11.0];
        assert!(solve(&mut a, &mut b));
        for (got, want) in b.iter().zip([1.0, 2.0, 3.0]) {
            assert!((got - want).abs() < 1e-14, "{b:?}");
        }
        assert!(!solve(&mut [1.0, 2.0, 2.0, 4.0], &mut [1.0, 1.0]));
    }

    #[test]
    fn the_roots_of_companion_matrices() {
        // (x+1)(x+2)(x²+2x+5): -2, -1, -1 ± 2i
        let a = [
            [-5.0, -13.0, -19.0, -10.0],
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
        ];
        let roots = eigenvalues4(&a).expect("roots");
        let mut real: Vec<f64> = roots.iter().filter(|r| r.im == 0.0).map(|r| r.re).collect();
        real.sort_by(f64::total_cmp);
        assert_eq!(real.len(), 2, "{roots:?}");
        assert!((real[0] + 2.0).abs() < 1e-9 && (real[1] + 1.0).abs() < 1e-9);
        let pair: Vec<&Complex> = roots.iter().filter(|r| r.im != 0.0).collect();
        assert!((pair[0].im - 2.0).abs() < 1e-9 && (pair[1].im + 2.0).abs() < 1e-9);
        // The companion matrix' vectors are the root's powers.
        for root in roots {
            let v = eigenvector4(&a, root);
            let mut power = v[3];
            for k in (0..4).rev() {
                let off = (v[k] - power).abs();
                assert!(off < 1e-9 * v[0].abs(), "{root:?}: {v:?}");
                power = power * root;
            }
        }
        // Nothing moves: four zeros.
        assert_eq!(
            eigenvalues4(&[[0.0; 4]; 4]),
            Some([Complex { re: 0.0, im: 0.0 }; 4])
        );
        let still = eigenvector4(&[[0.0; 4]; 4], Complex::ZERO);
        assert!(still.iter().any(|v| v.abs() > 0.0));
    }
}
