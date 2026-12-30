// SPDX-License-Identifier: MIT
//! A symmetric sparse matrix in compressed rows, both triangles stored
//! (the matrix-vector product of the iterative solver reads rows whole).

use crate::error::FeaError;
use crate::{memory, parallel};

/// A square sparse matrix in compressed sparse rows; the columns of each
/// row ascend.
#[derive(Clone, Debug, PartialEq)]
pub struct CsrMatrix {
    /// Rows (and columns).
    pub n: usize,
    /// Where each row's entries start in `cols` and `vals`; `n + 1` long.
    pub row_start: Vec<usize>,
    /// Column of each entry.
    pub cols: Vec<usize>,
    /// Value of each entry.
    pub vals: Vec<f64>,
}

impl CsrMatrix {
    /// A zero matrix with the given pattern: each row's columns, ascending
    /// and without repeats.
    pub fn from_pattern(rows: Vec<Vec<usize>>) -> Self {
        let n = rows.len();
        let mut row_start = Vec::with_capacity(n + 1);
        row_start.push(0);
        let mut cols = Vec::with_capacity(rows.iter().map(Vec::len).sum());
        for row in rows {
            cols.extend(row);
            row_start.push(cols.len());
        }
        let vals = vec![0.0; cols.len()];
        Self {
            n,
            row_start,
            cols,
            vals,
        }
    }

    /// [`Self::from_pattern`], [`FeaError::NoMemory`] when the system has
    /// none left for the entries.
    pub(crate) fn try_from_pattern(rows: Vec<Vec<usize>>) -> Result<Self, FeaError> {
        let n = rows.len();
        let entries = rows.iter().map(Vec::len).sum();
        let mut row_start = memory::with_room(n + 1)?;
        row_start.push(0);
        let mut cols = memory::with_room(entries)?;
        for row in rows {
            cols.extend(row);
            row_start.push(cols.len());
        }
        Ok(Self {
            n,
            row_start,
            cols,
            vals: memory::zeros(entries)?,
        })
    }

    /// Stored entries.
    pub fn nnz(&self) -> usize {
        self.cols.len()
    }

    /// The columns of row `row`.
    pub fn row_cols(&self, row: usize) -> &[usize] {
        &self.cols[self.row_start[row]..self.row_start[row + 1]]
    }

    /// Which of row `row`'s entries is in column `col`, which the pattern
    /// must hold.
    pub(crate) fn place(&self, row: usize, col: usize) -> usize {
        self.row_cols(row)
            .binary_search(&col)
            .expect("the pattern holds every entry an element adds")
    }

    /// Adds `value` to entry (`row`, `col`), which the pattern must hold.
    pub fn add(&mut self, row: usize, col: usize, value: f64) {
        let at = self.row_start[row] + self.place(row, col);
        self.vals[at] += value;
    }

    /// Entry (`row`, `col`), zero when the pattern lacks it.
    pub fn get(&self, row: usize, col: usize) -> f64 {
        let start = self.row_start[row];
        match self.row_cols(row).binary_search(&col) {
            Ok(offset) => self.vals[start + offset],
            Err(_) => 0.0,
        }
    }

    /// `y = A x`, the rows of a large matrix on several threads
    /// (mitcad#7082).
    pub fn mul(&self, x: &[f64], y: &mut [f64]) {
        parallel::for_rows(y, &self.row_start, |row, out| {
            let range = self.row_start[row]..self.row_start[row + 1];
            let mut sum = 0.0;
            for (col, value) in self.cols[range.clone()].iter().zip(&self.vals[range]) {
                sum += value * x[*col];
            }
            *out = sum;
        });
    }

    /// The diagonal.
    pub fn diagonal(&self) -> Vec<f64> {
        (0..self.n).map(|row| self.get(row, row)).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// mitcad#7082: a matrix of enough entries for several threads.
    #[test]
    fn a_large_product_is_each_rows_sum() {
        let (n, wide) = (3000, 100);
        let mut a = CsrMatrix::from_pattern(
            (0..n)
                .map(|row: usize| (row.saturating_sub(wide)..(row + 1).min(n)).collect())
                .collect(),
        );
        assert!(a.nnz() > 200_000);
        for (k, value) in a.vals.iter_mut().enumerate() {
            *value = (k as f64 * 0.7).sin();
        }
        let x: Vec<f64> = (0..n).map(|k| (k as f64 * 0.3).cos()).collect();
        let mut y = vec![f64::NAN; n];
        a.mul(&x, &mut y);
        for (row, y) in y.iter().enumerate() {
            let mut sum = 0.0;
            for col in a.row_cols(row) {
                sum += a.get(row, *col) * x[*col];
            }
            assert_eq!(*y, sum, "row {row}");
        }
    }
}
