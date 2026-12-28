// SPDX-License-Identifier: MIT
//! Solves with a large factor on the machine's cores (mitcad#7084), shared
//! as its factorisation is ([`Sharing`]):
//!
//! - **Forwards** (`L y = b`) the branches of the elimination tree side by
//!   side, each on a vector of its own: its unknowns, then what it takes from
//!   the rows above it. Those shares are added up in the branches' order, and
//!   the large supernodes above follow one after another, the rows each
//!   reaches side by side.
//! - **Backwards** (`Lᵀ x = D⁻¹ y`) the other way round: the large ones
//!   first, the columns of each side by side, then the branches.
//!
//! How the work is cut depends on the pattern alone, so a solution is the
//! same to the bit on any number of threads.

use faer::linalg::matmul::matmul;
use faer::linalg::triangular_solve::{
    solve_unit_lower_triangular_in_place, solve_unit_upper_triangular_in_place,
};
use faer::prelude::{Reborrow, ReborrowMut};
use faer::sparse::linalg::cholesky::supernodal::SymbolicSupernodalCholesky;
use faer::{Accum, MatMut, MatRef, Par};

use super::{Sharing, each};
use crate::parallel;

/// The columns of a supernode solved at a time.
const COLUMNS: usize = 256;

/// The factor's values one part of a supernode reads: some hundredths of a
/// millisecond of work.
const PART: usize = 1 << 16;

/// The factor's values that make a thread worth starting (some milliseconds
/// of reading).
const VALUES_PER_THREAD: usize = 1_000_000;

/// Where the supernodes find their rows in the vectors they are solved in: a
/// branch's in the branch's own, those of the top in the whole one.
#[derive(Default)]
pub(super) struct Places {
    /// The place of each row of the supernodes' patterns, laid out as the
    /// analysis lays the rows out.
    row: Vec<usize>,
    /// Each supernode's first unknown.
    first: Vec<usize>,
    branches: Vec<Branch>,
}

/// The vector of a group of branches: `own` unknowns, then one value for each
/// row above them that they reach, ascending.
struct Branch {
    own: usize,
    above: Vec<usize>,
}

impl Branch {
    fn height(&self) -> usize {
        self.own + self.above.len()
    }
}

impl Places {
    /// For the supernodes in `groups` (`group_of` each supernode); those of
    /// a group reach only each other and the top.
    pub(super) fn of(
        raw: &SymbolicSupernodalCholesky<usize>,
        groups: &[Vec<usize>],
        group_of: &[usize],
        supernode_of: &[usize],
    ) -> Self {
        let (begin, end) = (raw.supernode_begin(), raw.supernode_end());
        let mut row = raw.row_idx().to_vec();
        let mut first = begin.to_vec();
        let mut branches = Vec::with_capacity(groups.len());
        for (group, supernodes) in groups.iter().enumerate() {
            let inside = |row: usize| group_of[supernode_of[row]] == group;
            let mut own = 0;
            let mut above = Vec::new();
            for &s in supernodes {
                first[s] = own;
                own += end[s] - begin[s];
                let pattern = raw.supernode(s).pattern();
                above.extend(pattern.iter().copied().filter(|&row| !inside(row)));
            }
            above.sort_unstable();
            above.dedup();
            for &s in supernodes {
                for place in &mut row[pattern_range(raw, s)] {
                    let reached = *place;
                    *place = if inside(reached) {
                        let other = supernode_of[reached];
                        first[other] + reached - begin[other]
                    } else {
                        own + above.partition_point(|&row| row < reached)
                    };
                }
            }
            branches.push(Branch { own, above });
        }
        Self {
            row,
            first,
            branches,
        }
    }

    /// The numbers these places and one solve's vectors hold.
    fn numbers(&self) -> usize {
        let above: usize = self.branches.iter().map(|b| b.above.len()).sum();
        let own: usize = self.branches.iter().map(|b| b.own).sum();
        self.row.len() + self.first.len() + 2 * above + own
    }
}

/// Where the rows of supernode `s` are among all the patterns' rows.
fn pattern_range(raw: &SymbolicSupernodalCholesky<usize>, s: usize) -> std::ops::Range<usize> {
    let start = raw.col_ptr_for_row_idx()[s];
    start..start + raw.supernode(s).pattern().len()
}

/// The factor and the right-hand sides' number, which every step needs.
struct Factor<'a> {
    raw: &'a SymbolicSupernodalCholesky<usize>,
    values: &'a [f64],
    places: &'a Places,
    sides: usize,
}

impl Sharing {
    /// The bytes a solve needs beside the factor and its right-hand side.
    pub(crate) fn solve_memory(&self) -> u64 {
        self.places.numbers() as u64 * 8
    }

    /// The threads a solve of `sides` right-hand sides is worth.
    pub(crate) fn solve_threads(
        &self,
        raw: &SymbolicSupernodalCholesky<usize>,
        sides: usize,
    ) -> usize {
        // Read once forwards and once backwards.
        parallel::workers(2 * raw.len_val() * sides, VALUES_PER_THREAD)
    }

    /// Solves `L D Lᵀ X = B` in place on the threads of the pool it is called
    /// in: `x` is `sides` right-hand sides one after another, their rows in
    /// elimination order, and `values` the factor's.
    pub(crate) fn solve(
        &self,
        raw: &SymbolicSupernodalCholesky<usize>,
        values: &[f64],
        x: &mut [f64],
        sides: usize,
    ) {
        if x.is_empty() {
            return;
        }
        let rows = raw.nrows();
        let (begin, end) = (raw.supernode_begin(), raw.supernode_end());
        let factor = Factor {
            raw,
            values,
            places: &self.places,
            sides,
        };
        let branches = &self.places.branches;
        let first = &self.places.first;

        // Forwards: the branches, their shares of the rows above, the top.
        let whole: &[f64] = x;
        let mut vectors: Vec<Vec<f64>> = vec![Vec::new(); branches.len()];
        let work: Vec<_> = self.groups.iter().zip(branches).zip(&mut vectors).collect();
        each(work, |((supernodes, branch), vector)| {
            let height = branch.height();
            vector.resize(height * sides, 0.0);
            for (own, whole) in vector
                .chunks_exact_mut(height)
                .zip(whole.chunks_exact(rows))
            {
                for &s in supernodes {
                    let from = &whole[begin[s]..end[s]];
                    own[first[s]..first[s] + from.len()].copy_from_slice(from);
                }
            }
            let mut block = Vec::new();
            for &s in supernodes {
                factor.forwards(s, vector, height, &mut block);
            }
        });
        for (branch, vector) in branches.iter().zip(&vectors) {
            for (whole, own) in x
                .chunks_exact_mut(rows)
                .zip(vector.chunks_exact(branch.height()))
            {
                for (&row, share) in branch.above.iter().zip(&own[branch.own..]) {
                    whole[row] += share;
                }
            }
        }
        let mut block = Vec::new();
        for &s in &self.top {
            factor.forwards(s, x, rows, &mut block);
        }

        // Backwards: the top, the rows above each branch, the branches.
        for &s in self.top.iter().rev() {
            factor.backwards(s, x, rows, &mut block);
        }
        let whole: &[f64] = x;
        let work: Vec<_> = self.groups.iter().zip(branches).zip(&mut vectors).collect();
        each(work, |((supernodes, branch), vector)| {
            let height = branch.height();
            for (own, whole) in vector
                .chunks_exact_mut(height)
                .zip(whole.chunks_exact(rows))
            {
                for (value, &row) in own[branch.own..].iter_mut().zip(&branch.above) {
                    *value = whole[row];
                }
            }
            let mut block = Vec::new();
            for &s in supernodes.iter().rev() {
                factor.backwards(s, vector, height, &mut block);
            }
        });
        for ((supernodes, branch), vector) in self.groups.iter().zip(branches).zip(&vectors) {
            for (whole, own) in x
                .chunks_exact_mut(rows)
                .zip(vector.chunks_exact(branch.height()))
            {
                for &s in supernodes {
                    let to = &mut whole[begin[s]..end[s]];
                    let size = to.len();
                    to.copy_from_slice(&own[first[s]..first[s] + size]);
                }
            }
        }
    }
}

impl Factor<'_> {
    /// Supernode `s`: its values, a dense block of its columns, its first
    /// unknown and the places of the rows below its triangle.
    fn supernode(&self, s: usize) -> (MatRef<'_, f64>, usize, &[usize]) {
        let below = &self.places.row[pattern_range(self.raw, s)];
        let width = self.raw.supernode_end()[s] - self.raw.supernode_begin()[s];
        let starts = self.raw.col_ptr_for_val();
        let own = &self.values[starts[s]..starts[s + 1]];
        let block = MatRef::from_column_major_slice(own, width + below.len(), width);
        (block, self.places.first[s], below)
    }

    /// Solves supernode `s`'s unknowns in `x`, whose right-hand sides are
    /// `height` apart, and takes its share from the rows it reaches. `work`
    /// is a workspace.
    fn forwards(&self, s: usize, x: &mut [f64], height: usize, work: &mut Vec<f64>) {
        let (block, first, below) = self.supernode(s);
        let (rows, width) = (block.nrows(), block.ncols());
        work.clear();
        for side in x.chunks_exact(height) {
            work.extend_from_slice(&side[first..first + width]);
            work.resize(work.len() + below.len(), 0.0);
        }
        forwards(
            block,
            MatMut::from_column_major_slice_mut(work, rows, self.sides),
        );
        for (side, solved) in x.chunks_exact_mut(height).zip(work.chunks_exact(rows)) {
            let (own, shares) = solved.split_at(width);
            side[first..first + width].copy_from_slice(own);
            for (&row, share) in below.iter().zip(shares) {
                side[row] += share;
            }
        }
    }

    /// Solves supernode `s`'s unknowns in `x` from the finished ones of the
    /// rows it reaches, as [`Self::forwards`] the other way round; first
    /// divided by the pivots.
    fn backwards(&self, s: usize, x: &mut [f64], height: usize, work: &mut Vec<f64>) {
        let (block, first, below) = self.supernode(s);
        let (rows, width) = (block.nrows(), block.ncols());
        work.clear();
        for side in x.chunks_exact(height) {
            let own = side[first..first + width].iter().enumerate();
            work.extend(own.map(|(k, value)| value / block[(k, k)]));
            work.extend(below.iter().map(|&row| side[row]));
        }
        backwards(
            block,
            MatMut::from_column_major_slice_mut(work, rows, self.sides),
        );
        for (side, solved) in x.chunks_exact_mut(height).zip(work.chunks_exact(rows)) {
            side[first..first + width].copy_from_slice(&solved[..width]);
        }
    }
}

/// `f(first row, rows)` for the rows of `matrix`, `rows` at a time, side by
/// side.
fn by_rows(matrix: MatMut<'_, f64>, rows: usize, f: impl Fn(usize, MatMut<'_, f64>) + Sync + Send) {
    if matrix.nrows() <= rows {
        if matrix.nrows() > 0 {
            f(0, matrix);
        }
        return;
    }
    let mut parts = Vec::with_capacity(matrix.nrows().div_ceil(rows));
    let (mut from, mut rest) = (0, matrix);
    while rest.nrows() > 0 {
        let taken = rows.min(rest.nrows());
        let (part, tail) = rest.split_at_row_mut(taken);
        parts.push((from, part));
        from += taken;
        rest = tail;
    }
    each(parts, |(from, part)| f(from, part));
}

/// Solves the unit triangle at the top of a supernode's `block` for the first
/// rows of `x`, and takes from the others what the block's rows below it make
/// of them.
fn forwards(block: MatRef<'_, f64>, mut x: MatMut<'_, f64>) {
    let width = block.ncols();
    for from in (0..width).step_by(COLUMNS) {
        let columns = COLUMNS.min(width - from);
        let next = from + columns;
        let (above, below) = x.rb_mut().split_at_row_mut(next);
        let mut solved = above.subrows_mut(from, columns);
        solve_unit_lower_triangular_in_place(
            block.submatrix(from, from, columns, columns),
            solved.rb_mut(),
            Par::Seq,
        );
        let solved = solved.rb();
        by_rows(below, PART / columns, |at, part| {
            let rows = part.nrows();
            matmul(
                part,
                Accum::Add,
                block.submatrix(next + at, from, rows, columns),
                solved,
                -1.0,
                Par::Seq,
            );
        });
    }
}

/// Solves the transposed triangle for the first rows of `x`, from the
/// finished ones after them.
fn backwards(block: MatRef<'_, f64>, mut x: MatMut<'_, f64>) {
    let (height, width) = (block.nrows(), block.ncols());
    for from in (0..width).step_by(COLUMNS).rev() {
        let columns = COLUMNS.min(width - from);
        let next = from + columns;
        let (above, below) = x.rb_mut().split_at_row_mut(next);
        let mut own = above.subrows_mut(from, columns);
        let below = below.rb();
        let left = height - next;
        // None when no rows are left below.
        if let Some(at_a_time) = PART.checked_div(left) {
            by_rows(own.rb_mut(), at_a_time.max(1), |at, part| {
                let rows = part.nrows();
                matmul(
                    part,
                    Accum::Add,
                    block.submatrix(next, from + at, left, rows).transpose(),
                    below,
                    -1.0,
                    Par::Seq,
                );
            });
        }
        solve_unit_upper_triangular_in_place(
            block.submatrix(from, from, columns, columns).transpose(),
            own,
            Par::Seq,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A supernode wider than what is solved at a time and higher than one
    /// part: both ways fulfil their equations, the same to the bit on any
    /// number of threads.
    #[test]
    fn a_wide_supernode_is_solved_in_parts() {
        let (height, width, sides) = (900, 600, 2);
        assert!(width > 2 * COLUMNS && height - COLUMNS > 2 * PART / COLUMNS);
        // Unit triangle, small below it; what is above it is not read.
        let entry = |row: usize, column: usize| match row.cmp(&column) {
            std::cmp::Ordering::Less => f64::NAN,
            std::cmp::Ordering::Equal => 1.0,
            std::cmp::Ordering::Greater => ((row * 7 + column * 3) as f64).sin() / width as f64,
        };
        let values: Vec<f64> = (0..width)
            .flat_map(|column| (0..height).map(move |row| (row, column)))
            .map(|(row, column)| entry(row, column))
            .collect();
        let block = MatRef::from_column_major_slice(&values, height, width);
        let given: Vec<f64> = (0..height * sides)
            .map(|k| (k as f64 * 0.37).cos())
            .collect();
        let on = |threads: usize, solve: fn(MatRef<'_, f64>, MatMut<'_, f64>)| {
            let mut x = given.clone();
            parallel::in_pool_of(threads, || {
                solve(
                    block,
                    MatMut::from_column_major_slice_mut(&mut x, height, sides),
                );
            });
            x
        };
        let there = on(1, forwards);
        let back = on(1, backwards);
        for side in 0..sides {
            let part = side * height..(side + 1) * height;
            let (given, there) = (&given[part.clone()], &there[part.clone()]);
            let back = &back[part];
            for (row, given) in given.iter().enumerate() {
                // L of the solved unknowns, and what is left of the rows below.
                let mut sum: f64 = (0..width.min(row))
                    .map(|column| entry(row, column) * there[column])
                    .sum();
                sum += there[row];
                assert!((sum - given).abs() < 1e-11, "row {row} forwards");
            }
            for (column, given) in given[..width].iter().enumerate() {
                let below = column + 1..height;
                let sum: f64 = below.map(|row| entry(row, column) * back[row]).sum();
                let sum = sum + back[column];
                assert!((sum - given).abs() < 1e-11, "column {column} backwards");
            }
            assert_eq!(back[width..], given[width..]);
        }
        for threads in [2, 3, 8] {
            assert!(on(threads, forwards) == there, "{threads} threads");
            assert!(on(threads, backwards) == back, "{threads} threads");
        }
    }
}
