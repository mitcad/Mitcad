// SPDX-License-Identifier: MIT
//! A symmetric matrix whose entries lie in a band along its diagonal,
//! factorised by Cholesky (mitcad#3281, mitcad#6868): the voxel solver's
//! coarsest level. Every step goes along the stored rows, so that it reads
//! numbers one after the other.

use super::multigrid::dot;
use super::wide::widest;

/// The lower half of a banded matrix, or its factor `L`.
pub(super) struct Band {
    /// The entries of a row left of the diagonal.
    bw: usize,
    /// Row `i` holds the columns `i − bw ..= i`, the diagonal last. In the
    /// factor the diagonal is 1 over `L`'s; 0 for an unknown nothing holds.
    rows: Vec<f64>,
}

impl Band {
    /// Of `n` unknowns, all 0.
    pub fn new(n: usize, bw: usize) -> Self {
        Self {
            bw,
            rows: vec![0.0; n * (bw + 1)],
        }
    }

    /// Adds to the entry at `row` and `column`, which is not right of the
    /// diagonal and lies in the band.
    pub fn add(&mut self, row: usize, column: usize, value: f64) {
        self.rows[row * (self.bw + 1) + column + self.bw - row] += value;
    }

    /// Makes the matrix its factor.
    pub fn factorise(&mut self) {
        factorise(self.bw, &mut self.rows);
    }

    /// Solves with the factor: `y`, the right-hand side, becomes the
    /// solution. An unknown nothing holds is left at 0.
    pub fn solve(&self, y: &mut [f64]) {
        solve(self.bw, &self.rows, y);
    }
}

widest! {
    fn factorise(bw: usize, rows: &mut [f64]) = factorise_rows;
}

widest! {
    fn solve(bw: usize, rows: &[f64], y: &mut [f64]) = solve_rows;
}

/// Row by row, each entry from the rows above; a pivot lost to rounding
/// marks an unknown nothing holds.
#[inline(always)]
fn factorise_rows(bw: usize, rows: &mut [f64]) {
    let width = bw + 1;
    for i in 0..rows.len() / width {
        let (above, rest) = rows.split_at_mut(i * width);
        let row = &mut rest[..width];
        // The row's first column, which every row above it that it meets
        // has as well (or the matrix begins there).
        let first = i.saturating_sub(bw);
        let from = first + bw - i;
        for j in first..i {
            let other = &above[j * width..(j + 1) * width];
            let at = j + bw - i;
            let sum = dot(&row[from..at], &other[first + bw - j..bw]);
            row[at] = (row[at] - sum) * other[bw];
        }
        let own = &row[from..bw];
        let left = row[bw] - dot(own, own);
        let original = row[bw].abs().max(f64::MIN_POSITIVE);
        row[bw] = if left.is_nan() || left <= 1e-13 * original {
            0.0
        } else {
            1.0 / left.sqrt()
        };
    }
}

/// `L z = y`, then `Lᵀ w = z`, in place.
#[inline(always)]
fn solve_rows(bw: usize, rows: &[f64], y: &mut [f64]) {
    let width = bw + 1;
    for (i, row) in rows.chunks_exact(width).enumerate() {
        let first = i.saturating_sub(bw);
        let sum = dot(&row[first + bw - i..bw], &y[first..i]);
        y[i] = (y[i] - sum) * row[bw];
    }
    for (i, row) in rows.chunks_exact(width).enumerate().rev() {
        let first = i.saturating_sub(bw);
        let value = y[i] * row[bw];
        y[i] = value;
        for (y, entry) in y[first..i].iter_mut().zip(&row[first + bw - i..bw]) {
            *y -= entry * value;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A positive definite matrix in a band, one unknown of which nothing
    /// holds: the matrix times the solution is the right-hand side, the
    /// free unknown 0. In the plain registers the same bits.
    #[test]
    fn a_band_is_solved_and_a_free_unknown_left_at_zero() {
        let (n, bw, free) = (40, 11, 17);
        let entry = |i: usize, j: usize| {
            if i == free || j == free || i.abs_diff(j) > bw {
                0.0
            } else if i == j {
                12.0 + (i % 3) as f64
            } else {
                ((i * j) as f64 * 0.618_034 + (i + j) as f64).fract() - 0.5
            }
        };
        let mut band = Band::new(n, bw);
        for i in 0..n {
            for j in i.saturating_sub(bw)..=i {
                band.add(i, j, entry(i, j));
            }
        }
        let mut plain = band.rows.clone();
        band.factorise();
        factorise_rows(bw, &mut plain);
        assert!(band.rows == plain, "the factor");
        let b: Vec<f64> = (0..n)
            .map(|i| if i == free { 0.0 } else { i as f64 - 9.5 })
            .collect();
        let mut x = b.clone();
        band.solve(&mut x);
        let mut again = b.clone();
        solve_rows(bw, &plain, &mut again);
        assert!(x == again, "the solution");
        assert_eq!(x[free], 0.0);
        for (i, b) in b.iter().enumerate() {
            let sum: f64 = x.iter().enumerate().map(|(j, x)| entry(i, j) * x).sum();
            assert!((sum - b).abs() < 1e-11, "row {i}: {sum} and {b}");
        }
    }
}
