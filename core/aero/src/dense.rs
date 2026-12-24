// SPDX-License-Identifier: MIT
//! A dense linear system factorised once and solved for many right-hand
//! sides: Gauss elimination with row exchanges.

use crate::control::Control;
use crate::error::AeroError;

/// The factors of a square matrix, row by row.
pub struct Factors {
    size: usize,
    rows: Vec<f64>,
    order: Vec<usize>,
}

impl Factors {
    /// Factorises `rows` (`size × size`, row by row); refused when it is
    /// singular.
    pub fn new(size: usize, mut rows: Vec<f64>, control: &Control) -> Result<Self, AeroError> {
        debug_assert_eq!(rows.len(), size * size);
        let mut order: Vec<usize> = (0..size).collect();
        let largest = rows.iter().fold(0.0_f64, |m, v| m.max(v.abs()));
        for k in 0..size {
            if k % 16 == 0 {
                control.check()?;
            }
            let pivot = (k..size)
                .max_by(|&i, &j| {
                    rows[i * size + k]
                        .abs()
                        .total_cmp(&rows[j * size + k].abs())
                })
                .unwrap_or(k);
            let value = rows[pivot * size + k];
            // Also a value that is no number.
            if value.is_nan() || value.abs() <= 1e-14 * largest {
                return Err(AeroError::Singular);
            }
            if pivot != k {
                order.swap(pivot, k);
                for c in 0..size {
                    rows.swap(pivot * size + c, k * size + c);
                }
            }
            let (above, below) = rows.split_at_mut((k + 1) * size);
            let head = &above[k * size + k..(k + 1) * size];
            for row in below.chunks_exact_mut(size) {
                let factor = row[k] / head[0];
                row[k] = factor;
                if factor != 0.0 {
                    for (value, up) in row[k + 1..].iter_mut().zip(&head[1..]) {
                        *value -= factor * up;
                    }
                }
            }
        }
        Ok(Self { size, rows, order })
    }

    /// The solution for one right-hand side.
    pub fn solve(&self, right: &[f64]) -> Vec<f64> {
        let n = self.size;
        let mut x: Vec<f64> = self.order.iter().map(|&i| right[i]).collect();
        for i in 1..n {
            let row = &self.rows[i * n..i * n + i];
            let sum: f64 = row.iter().zip(&x).map(|(a, b)| a * b).sum();
            x[i] -= sum;
        }
        for i in (0..n).rev() {
            let row = &self.rows[i * n + i..(i + 1) * n];
            let sum: f64 = row[1..].iter().zip(&x[i + 1..]).map(|(a, b)| a * b).sum();
            x[i] = (x[i] - sum) / row[0];
        }
        x
    }
}
