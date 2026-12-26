// SPDX-License-Identifier: MIT
//! A symmetric sparse matrix in compressed rows, both triangles stored
//! (the matrix-vector product of the iterative solver reads rows whole).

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

    /// `y = A x`.
    pub fn mul(&self, x: &[f64], y: &mut [f64]) {
        for (row, out) in y.iter_mut().enumerate() {
            let range = self.row_start[row]..self.row_start[row + 1];
            let mut sum = 0.0;
            for (col, value) in self.cols[range.clone()].iter().zip(&self.vals[range]) {
                sum += value * x[*col];
            }
            *out = sum;
        }
    }

    /// The diagonal.
    pub fn diagonal(&self) -> Vec<f64> {
        (0..self.n).map(|row| self.get(row, row)).collect()
    }
}
