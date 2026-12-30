// SPDX-License-Identifier: MIT
//! The matrix in memory and its factors: Gauss's elimination with partial
//! pivoting in blocks (Golub and Van Loan, "Matrix Computations", 3.4), the
//! blocks' products by faer, shared among the cores by columns.

use faer::linalg::matmul::matmul;
use faer::{Accum, MatMut, MatRef, Par};
use rayon::prelude::*;

use super::assemble::{Near, Sources};
use crate::Complex;
use crate::control::Brake;
use crate::error::{AcousticsError, setup};

/// The columns of a block.
const BLOCK: usize = 64;

/// The bytes of such a matrix.
pub(super) fn bytes(count: usize) -> u64 {
    16 * (count as u64) * (count as u64)
}

/// A factorised matrix, by columns.
pub(super) struct Factors {
    n: usize,
    values: Vec<Complex>,
    /// At each step the row it was swapped with.
    swaps: Vec<usize>,
}

/// The matrix before the pressure, by columns.
pub(super) fn matrix(
    sources: &Sources<'_>,
    near: &Near,
    brake: Brake<'_>,
) -> Result<Vec<Complex>, AcousticsError> {
    let n = sources.count();
    let mut values: Vec<Complex> = Vec::new();
    if values.try_reserve_exact(n * n).is_err() {
        return Err(AcousticsError::Memory {
            needed: bytes(n),
            limit: brake.memory,
        });
    }
    values.resize(n * n, Complex::new(0.0, 0.0));
    values
        .par_chunks_exact_mut(n)
        .enumerate()
        .for_each(|(column, values)| {
            if brake.pressed() {
                return;
            }
            for image in &sources.part.images {
                for (row, value) in values.iter_mut().enumerate() {
                    *value += sources.far(image, row, column)[0];
                }
            }
        });
    brake.check()?;
    for row in 0..n {
        near.row(row, &mut |column, value| values[column * n + row] += value);
    }
    Ok(values)
}

impl Factors {
    pub(super) fn new(
        mut values: Vec<Complex>,
        n: usize,
        brake: Brake<'_>,
    ) -> Result<Self, AcousticsError> {
        let mut swaps = Vec::with_capacity(n);
        for first in (0..n).step_by(BLOCK) {
            brake.check()?;
            let end = (first + BLOCK).min(n);
            let width = end - first;
            let (head, rest) = values.split_at_mut(end * n);
            let (before, panel) = head.split_at_mut(first * n);
            for step in first..end {
                let local = step - first;
                let (left, right) = panel.split_at_mut((local + 1) * n);
                let column = &mut left[local * n..];
                let Some(pivot) = (step..n)
                    .max_by(|a, b| column[*a].norm_sqr().total_cmp(&column[*b].norm_sqr()))
                else {
                    break;
                };
                if column[pivot].is_nan() || column[pivot].norm_sqr() == 0.0 {
                    return setup("the radiation has no solution on this outer surface");
                }
                swaps.push(pivot);
                column.swap(step, pivot);
                let inverse = column[step].inv();
                column[step + 1..].iter_mut().for_each(|v| *v *= inverse);
                // The columns of the panel after this one.
                let column = &left[local * n..];
                right.par_chunks_exact_mut(n).for_each(|other| {
                    other.swap(step, pivot);
                    let factor = other[step];
                    for (v, l) in other[step + 1..].iter_mut().zip(&column[step + 1..]) {
                        *v -= factor * l;
                    }
                });
                for earlier in left[..local * n].chunks_exact_mut(n) {
                    earlier.swap(step, pivot);
                }
            }
            let turned = &swaps[first..end];
            let turn = |column: &mut [Complex]| {
                for (local, pivot) in turned.iter().enumerate() {
                    column.swap(first + local, *pivot);
                }
            };
            before.par_chunks_exact_mut(n).for_each(turn);
            let panel = &*panel;
            // The rest, some columns to a thread at a time.
            rest.par_chunks_mut(n * BLOCK).for_each(|some| {
                let columns = some.len() / n;
                let mut top = vec![Complex::new(0.0, 0.0); width * columns];
                for (column, top) in some.chunks_exact_mut(n).zip(top.chunks_exact_mut(width)) {
                    turn(column);
                    let part = &mut column[first..end];
                    for step in 0..width {
                        let value = part[step];
                        let below = &panel[step * n + first + step + 1..step * n + end];
                        for (v, l) in part[step + 1..].iter_mut().zip(below) {
                            *v -= value * l;
                        }
                    }
                    top.copy_from_slice(part);
                }
                let below = n - end;
                if below == 0 {
                    return;
                }
                matmul(
                    MatMut::from_column_major_slice_with_stride_mut(
                        &mut some[end..],
                        below,
                        columns,
                        n,
                    ),
                    Accum::Add,
                    MatRef::from_column_major_slice_with_stride(&panel[end..], below, width, n),
                    MatRef::from_column_major_slice(&top, width, columns),
                    Complex::new(-1.0, 0.0),
                    Par::Seq,
                );
            });
        }
        Ok(Self { n, values, swaps })
    }

    /// Solves for one right-hand side.
    pub(super) fn solve(&self, mut x: Vec<Complex>) -> Vec<Complex> {
        let n = self.n;
        for (step, pivot) in self.swaps.iter().enumerate() {
            x.swap(step, *pivot);
        }
        for step in 0..n {
            let value = x[step];
            let column = &self.values[step * n + step + 1..(step + 1) * n];
            for (v, l) in x[step + 1..].iter_mut().zip(column) {
                *v -= value * l;
            }
        }
        for step in (0..n).rev() {
            let column = &self.values[step * n..step * n + step + 1];
            let value = x[step] / column[step];
            x[step] = value;
            for (v, u) in x[..step].iter_mut().zip(column) {
                *v -= value * u;
            }
        }
        x
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_blocks_solve_a_system() {
        for n in [1, 5, 64, 150] {
            // Numbers without a pattern, and none large on the diagonal.
            let entry = |i: usize, j: usize| {
                let t = ((i * 131 + j * 733 + i * j * 7) % 1009) as f64;
                Complex::from_polar(1.0 + t / 1009.0, 0.7 * t)
            };
            let values: Vec<Complex> = (0..n * n).map(|at| entry(at % n, at / n)).collect();
            let wanted: Vec<Complex> = (0..n).map(|i| Complex::new(i as f64, 1.0)).collect();
            let b: Vec<Complex> = (0..n)
                .map(|i| (0..n).map(|j| entry(i, j) * wanted[j]).sum())
                .collect();
            let factors = Factors::new(values, n, Brake::default()).expect("regular");
            for (found, wanted) in factors.solve(b).iter().zip(&wanted) {
                assert!(
                    (found - wanted).norm() < 1e-7 * n as f64,
                    "{found} for {wanted}"
                );
            }
        }
    }
}
