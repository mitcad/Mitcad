// SPDX-License-Identifier: MIT
//! The CPU backend's multigrid smoother (mitcad#6544): Gauss–Seidel over the
//! blocks of degrees of freedom (a node's components; on a coarse level an
//! aggregate's), each block solved exactly with its own part of the matrix.
//!
//! The blocks are colored so that no two of one color are coupled (greedily,
//! in their own order: Saad, "Iterative Methods for Sparse Linear Systems",
//! 2nd edition, section 12.4). A sweep goes color after color, and the
//! blocks of a color, which cannot change each other, are done side by side
//! on the machine's cores. It is the Gauss–Seidel sweep in the order of the
//! colors, so the result is the same on any number of threads; the backward
//! sweep takes the colors in the opposite order, which with the forward one
//! makes a symmetric smoother, as conjugate gradients need. A sweep over the
//! rows in the matrix' own order, one waiting for the one before, ran on one
//! core and was most of a large study's solve.
//!
//! The sweeps read the matrix from memory far more slowly than they compute
//! with it, so the smoother keeps a copy of its own, small and in the order
//! it is read: the blocks color after color, a dense piece for each
//! neighbour instead of a column for every entry, in single precision, which
//! takes under half of the matrix' own bytes. The preconditioner is then
//! that of a matrix rounded to seven digits, still symmetric; what conjugate
//! gradients solve, and to which residual, is the matrix itself in double
//! precision.

use std::ops::Range;

use crate::amg::Rect;
use crate::parallel;

/// The share of a degree of freedom's own diagonal entry below which what
/// the block's other ones leave of it is rounding: it is not moved.
const DEPENDENT: f64 = 1e-12;

/// A block that another one's rows are coupled to.
#[derive(Clone, Copy)]
struct Near {
    /// Its first degree of freedom, and how many it has.
    first: u32,
    width: u32,
}

/// Where one block's rows are kept: its neighbours in `Smoother::near` (those
/// of the colors before its own, itself, those of the colors after), and
/// their values.
#[derive(Clone, Copy)]
struct Rows {
    start: usize,
    own: usize,
    later: usize,
    end: usize,
    value: usize,
    own_value: usize,
    later_value: usize,
}

/// The blocks of one matrix by color, their rows and each block's inverse.
/// A place is a block's in the order of the colors.
pub(crate) struct Smoother {
    /// The first degree of freedom of the block at each place, and how many
    /// it has.
    blocks: Vec<Near>,
    /// The first place of each color, then the number of blocks.
    color_start: Vec<usize>,
    /// The degrees of freedom of the blocks before each place, then all of
    /// them.
    before: Vec<usize>,
    /// The kept values of the rows before each place, then all of them: what
    /// a color's blocks are shared among the threads by.
    entries: Vec<usize>,
    /// Each place's rows.
    rows: Vec<Rows>,
    near: Vec<Near>,
    /// The rows' values over `scale`: for each neighbour the rows of its
    /// piece one after another.
    values: Vec<f32>,
    /// The matrix' largest entry, so that no matrix' units leave the range
    /// of single precision.
    scale: f64,
    /// The inverses of the diagonal blocks, row by row.
    inverse: Vec<f64>,
    /// Where each place's inverse starts.
    inverse_start: Vec<usize>,
    /// The most degrees of freedom of one block and of one color.
    largest_block: usize,
    largest_color: usize,
}

impl Smoother {
    /// Colors the blocks of `a`, copies their rows and inverts its diagonal
    /// blocks.
    pub(crate) fn new(a: &Rect, block_start: &[usize]) -> Self {
        let blocks = block_start.len().saturating_sub(1);
        let rows_of = |block: usize| block_start[block]..block_start[block + 1];
        let near_of = |block: usize| Near {
            first: block_start[block] as u32,
            width: rows_of(block).len() as u32,
        };
        let block_of = blocks_of(a.rows, block_start);
        let (color, colors) = colors(a, block_start, &block_of);
        // The blocks by color, each color's in their own order.
        let mut color_start = vec![0usize; colors + 1];
        for &c in &color {
            color_start[c + 1] += 1;
        }
        for c in 0..colors {
            color_start[c + 1] += color_start[c];
        }
        let mut next = color_start.clone();
        let mut order = vec![0usize; blocks];
        for (block, &c) in color.iter().enumerate() {
            order[next[c]] = block;
            next[c] += 1;
        }
        let largest = a.value.iter().fold(0.0f64, |most, v| most.max(v.abs()));
        let scale = if largest > 0.0 && largest.is_finite() {
            largest
        } else {
            1.0
        };
        let mut before = Vec::with_capacity(blocks + 1);
        let mut entries = Vec::with_capacity(blocks + 1);
        let mut rows = Vec::with_capacity(blocks);
        let mut near: Vec<Near> = Vec::new();
        let mut values: Vec<f32> = Vec::with_capacity(a.nnz());
        let mut inverse = Vec::new();
        let mut inverse_start = Vec::with_capacity(blocks + 1);
        let mut largest_block = 0;
        let mut freedoms = 0;
        before.push(0);
        entries.push(0);
        inverse_start.push(0);
        // The block that found each one coupled to it last, and how wide the
        // pieces before that one's are.
        let mut seen = vec![usize::MAX; blocks];
        let mut slot = vec![0usize; blocks];
        let mut coupled: Vec<usize> = Vec::new();
        for &block in &order {
            let own = rows_of(block);
            let m = own.len();
            coupled.clear();
            for row in own.clone() {
                for &col in a.row(row).0 {
                    let other = block_of[col as usize];
                    if seen[other] != block {
                        seen[other] = block;
                        coupled.push(other);
                    }
                }
            }
            // Those of the block's own color: itself.
            coupled.sort_unstable_by_key(|&other| (color[other], other));
            let earlier = coupled.partition_point(|&other| color[other] < color[block]);
            let not_later = coupled.partition_point(|&other| color[other] <= color[block]);
            let (first_near, first_value) = (near.len(), values.len());
            let mut width = 0;
            let mut widths = [0; 2];
            for (k, &other) in coupled.iter().enumerate() {
                slot[other] = width;
                width += rows_of(other).len();
                if k < earlier {
                    widths[0] = width;
                }
                if k < not_later {
                    widths[1] = width;
                }
                near.push(near_of(other));
            }
            rows.push(Rows {
                start: first_near,
                own: first_near + earlier,
                later: first_near + not_later,
                end: near.len(),
                value: first_value,
                own_value: first_value + m * widths[0],
                later_value: first_value + m * widths[1],
            });
            values.resize(first_value + m * width, 0.0);
            let mut diagonal = vec![0.0; m * m];
            for (i, row) in own.clone().enumerate() {
                let (cols, stored) = a.row(row);
                for (&col, &value) in cols.iter().zip(stored) {
                    let other = block_of[col as usize];
                    let there = rows_of(other);
                    let j = col as usize - there.start;
                    values[first_value + m * slot[other] + i * there.len() + j] =
                        (value / scale) as f32;
                    if other == block {
                        diagonal[i * m + j] = value;
                    }
                }
            }
            invert(&mut diagonal, m);
            inverse.extend_from_slice(&diagonal);
            inverse_start.push(inverse.len());
            largest_block = largest_block.max(m);
            freedoms += m;
            before.push(freedoms);
            entries.push(values.len());
        }
        let largest_color = (0..colors)
            .map(|c| before[color_start[c + 1]] - before[color_start[c]])
            .max()
            .unwrap_or(0);
        Self {
            blocks: order.iter().map(|&block| near_of(block)).collect(),
            color_start,
            before,
            entries,
            rows,
            near,
            values,
            scale,
            inverse,
            inverse_start,
            largest_block,
            largest_color,
        }
    }

    /// The bytes it holds.
    pub(crate) fn memory(&self) -> u64 {
        let numbers = self.blocks.len()
            + self.color_start.len()
            + self.before.len()
            + self.entries.len()
            + 7 * self.rows.len()
            + self.near.len()
            + self.inverse.len()
            + self.inverse_start.len();
        numbers as u64 * 8 + self.values.len() as u64 * 4
    }

    /// The degrees of freedom of the block at `place`.
    fn freedoms(&self, place: usize) -> Range<usize> {
        let block = self.blocks[place];
        block.first as usize..block.first as usize + block.width as usize
    }

    /// The places of `color`.
    fn places(&self, color: usize) -> Range<usize> {
        self.color_start[color]..self.color_start[color + 1]
    }

    /// `f(part, slice)` for the parts of `places`, side by side when they are
    /// many: each part's slice of `out`, which has `each` numbers for every
    /// degree of freedom of `places` in their order.
    fn share(
        &self,
        places: Range<usize>,
        each: usize,
        out: &mut [f64],
        f: impl Fn(Range<usize>, &mut [f64]) + Sync,
    ) {
        let (first, end) = (places.start, places.end);
        let parts = parallel::split(
            end - first,
            // Its values are half as wide as the matrix'.
            parallel::threads((self.entries[end] - self.entries[first]) / 2),
            |place| self.entries[first + place],
        );
        if parts.len() <= 1 {
            f(places, out);
            return;
        }
        let origin = self.before[first];
        let ends: Vec<usize> = parts
            .iter()
            .map(|part| each * (self.before[first + part.end] - origin))
            .collect();
        parallel::for_parts(out, &ends, |part, out| {
            f(first + parts[part].start..first + parts[part].end, out);
        });
    }

    /// `sum += A x` (over the scale) for one block's rows and its neighbours
    /// `near`, whose values begin at `value`.
    fn add_times(&self, near: Range<usize>, value: usize, x: &[f64], sum: &mut [f64]) {
        let m = sum.len();
        let mut at = value;
        for block in &self.near[near] {
            let (first, width) = (block.first as usize, block.width as usize);
            let values = &self.values[at..at + m * width];
            let x = &x[first..first + width];
            at += m * width;
            if let (3, &[x0, x1, x2]) = (m, x) {
                // Two nodes of a solid body: nearly all of a study's matrix.
                let (rows, _) = values.as_chunks::<3>();
                for (sum, [a, b, c]) in sum.iter_mut().zip(rows) {
                    *sum += f64::from(*a) * x0 + f64::from(*b) * x1 + f64::from(*c) * x2;
                }
            } else {
                for (sum, row) in sum.iter_mut().zip(values.chunks_exact(width)) {
                    *sum += row
                        .iter()
                        .zip(x)
                        .map(|(a, x)| f64::from(*a) * x)
                        .sum::<f64>();
                }
            }
        }
    }

    /// `out` is the inverse of the block at `place` times `left`.
    fn solve_block(&self, place: usize, left: &[f64], out: &mut [f64]) {
        let m = left.len();
        let inverse = &self.inverse[self.inverse_start[place]..self.inverse_start[place + 1]];
        for (i, out) in out.iter_mut().enumerate() {
            *out = inverse[i * m..(i + 1) * m]
                .iter()
                .zip(left)
                .map(|(inverse, left)| inverse * left)
                .sum();
        }
    }

    /// The forward sweep on `A x = b` from `x = 0`, and what it leaves of the
    /// equations, `residual = b − A x`: a block's neighbours of later colors
    /// are still zero when it is solved, so that the sweep and the residual
    /// together read each entry once.
    pub(crate) fn first_sweep(&self, b: &[f64], x: &mut [f64], residual: &mut [f64]) {
        x.fill(0.0);
        // Per block how far it moves, then what is left of its equations.
        let mut out = vec![0.0; 2 * self.largest_color];
        for color in 0..self.color_start.len() - 1 {
            let places = self.places(color);
            let count = self.before[places.end] - self.before[places.start];
            let out = &mut out[..2 * count];
            {
                let x = &*x;
                self.share(places.clone(), 2, out, |places, out| {
                    self.first_moves(b, x, places, out);
                });
            }
            let mut rest = &*out;
            for place in places {
                let own = self.freedoms(place);
                let (moves, tail) = rest.split_at(own.len());
                let (left, tail) = tail.split_at(own.len());
                x[own.clone()].copy_from_slice(moves);
                residual[own].copy_from_slice(left);
                rest = tail;
            }
        }
        // The colors after each block's own.
        let blocks = self.blocks.len();
        let mut later = vec![0.0; self.before[blocks]];
        {
            let x = &*x;
            self.share(0..blocks, 1, &mut later, |places, out| {
                let mut rest = out;
                for place in places {
                    let rows = self.rows[place];
                    let width = self.blocks[place].width as usize;
                    let (sum, tail) = std::mem::take(&mut rest).split_at_mut(width);
                    rest = tail;
                    self.add_times(rows.later..rows.end, rows.later_value, x, sum);
                }
            });
        }
        let mut rest = later.as_slice();
        for place in 0..blocks {
            let own = self.freedoms(place);
            let (sums, tail) = rest.split_at(own.len());
            rest = tail;
            for (residual, sum) in residual[own].iter_mut().zip(sums) {
                *residual -= self.scale * sum;
            }
        }
    }

    /// The blocks at `places` in the first sweep: how far each moves, and
    /// what is left of its equations after it (rounding, and a part of the
    /// block that is not moved).
    fn first_moves(&self, b: &[f64], x: &[f64], places: Range<usize>, out: &mut [f64]) {
        let mut sums = vec![0.0; self.largest_block];
        let mut rest = out;
        for place in places {
            let own = self.freedoms(place);
            let m = own.len();
            let rows = self.rows[place];
            let (moves, tail) = std::mem::take(&mut rest).split_at_mut(m);
            let (left, tail) = tail.split_at_mut(m);
            rest = tail;
            let sum = &mut sums[..m];
            sum.fill(0.0);
            self.add_times(rows.start..rows.own, rows.value, x, sum);
            for ((left, b), sum) in left.iter_mut().zip(&b[own]).zip(&*sum) {
                *left = b - self.scale * sum;
            }
            self.solve_block(place, left, moves);
            // The block's own piece, a row of `m` values for each of its
            // equations (none when the matrix has no diagonal there).
            let piece = &self.values[rows.own_value..rows.later_value];
            for (left, row) in left.iter_mut().zip(piece.chunks_exact(m.max(1))) {
                let sum: f64 = row
                    .iter()
                    .zip(&*moves)
                    .map(|(a, by)| f64::from(*a) * by)
                    .sum();
                *left -= self.scale * sum;
            }
        }
    }

    /// One sweep on `A x = b`, over the colors forward or backward.
    pub(crate) fn sweep(&self, b: &[f64], x: &mut [f64], backward: bool) {
        // How far each degree of freedom of a color moves.
        let mut moves = vec![0.0; self.largest_color];
        let colors = self.color_start.len() - 1;
        for step in 0..colors {
            let places = self.places(if backward { colors - 1 - step } else { step });
            let count = self.before[places.end] - self.before[places.start];
            let moves = &mut moves[..count];
            {
                let x = &*x;
                self.share(places.clone(), 1, moves, |places, out| {
                    self.moves(b, x, places, out);
                });
            }
            let mut rest = &*moves;
            for place in places {
                let own = self.freedoms(place);
                let (by, tail) = rest.split_at(own.len());
                rest = tail;
                for (x, by) in x[own].iter_mut().zip(by) {
                    *x += by;
                }
            }
        }
    }

    /// How far the blocks at `places` move: each block's own inverse times
    /// what is left of its equations at `x`.
    fn moves(&self, b: &[f64], x: &[f64], places: Range<usize>, out: &mut [f64]) {
        let mut sums = vec![0.0; self.largest_block];
        let mut rest = out;
        for place in places {
            let own = self.freedoms(place);
            let rows = self.rows[place];
            let (moves, tail) = std::mem::take(&mut rest).split_at_mut(own.len());
            rest = tail;
            let left = &mut sums[..own.len()];
            left.fill(0.0);
            self.add_times(rows.start..rows.end, rows.value, x, left);
            for (left, b) in left.iter_mut().zip(&b[own]) {
                *left = b - self.scale * *left;
            }
            self.solve_block(place, left, moves);
        }
    }
}

/// The block of each of `rows` degrees of freedom.
fn blocks_of(rows: usize, block_start: &[usize]) -> Vec<usize> {
    let mut block_of = vec![0usize; rows];
    for (block, ends) in block_start.windows(2).enumerate() {
        block_of[ends[0]..ends[1]].fill(block);
    }
    block_of
}

/// A color for each block, no two coupled blocks of one color, and the number
/// of colors: each block in turn takes the first one none of its neighbours
/// has.
fn colors(a: &Rect, block_start: &[usize], block_of: &[usize]) -> (Vec<usize>, usize) {
    const NONE: usize = usize::MAX;
    let blocks = block_start.len().saturating_sub(1);
    let mut color = vec![NONE; blocks];
    // The last block that found each color taken by a neighbour.
    let mut taken: Vec<usize> = Vec::new();
    for block in 0..blocks {
        for row in block_start[block]..block_start[block + 1] {
            for &col in a.row(row).0 {
                let theirs = color[block_of[col as usize]];
                if theirs != NONE {
                    taken[theirs] = block;
                }
            }
        }
        let free = taken
            .iter()
            .position(|&by| by != block)
            .unwrap_or(taken.len());
        if free == taken.len() {
            taken.push(NONE);
        }
        color[block] = free;
    }
    (color, taken.len())
}

/// The inverse of the symmetric positive definite `m` by `m` matrix `a`, in
/// its place, by symmetric elimination. A degree of freedom that depends on
/// the ones before it, or has no positive diagonal entry, is left out: its
/// row and column of the inverse are zero.
fn invert(a: &mut [f64], m: usize) {
    let own: Vec<f64> = (0..m).map(|k| a[k * m + k]).collect();
    let mut left_out = vec![false; m];
    for k in 0..m {
        let pivot = a[k * m + k];
        let usable = own[k] > 0.0 && pivot > DEPENDENT * own[k] && pivot.is_finite();
        if !usable {
            left_out[k] = true;
            continue;
        }
        let row: Vec<f64> = a[k * m..(k + 1) * m].to_vec();
        for i in 0..m {
            for j in 0..m {
                a[i * m + j] = match (i == k, j == k) {
                    (true, true) => -1.0 / pivot,
                    (true, false) => row[j] / pivot,
                    (false, true) => row[i] / pivot,
                    (false, false) => a[i * m + j] - row[i] * row[j] / pivot,
                };
            }
        }
    }
    for i in 0..m {
        for j in 0..m {
            a[i * m + j] = if left_out[i] || left_out[j] {
                0.0
            } else {
                -a[i * m + j]
            };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A symmetric, diagonally dominant matrix of `nodes` nodes of three
    /// components on a line, each coupled to the two on either side.
    fn chain(nodes: usize) -> (Rect, Vec<usize>) {
        let n = 3 * nodes;
        let mut a = Rect {
            rows: n,
            cols: n,
            start: vec![0],
            ..Rect::default()
        };
        for row in 0..n {
            let node = row / 3;
            let near = node.saturating_sub(2)..(node + 3).min(nodes);
            for col in 3 * near.start..3 * near.end {
                a.index.push(col as u32);
                let (i, j) = (row.min(col) as f64, row.max(col) as f64);
                a.value.push(if row == col {
                    20.0 + (row % 5) as f64
                } else {
                    -0.5 - 0.4 * (i + 2.0 * j).sin()
                });
            }
            a.start.push(a.index.len());
        }
        (a, (0..=nodes).map(|node| 3 * node).collect())
    }

    #[test]
    fn coupled_blocks_have_different_colors() {
        let (a, start) = chain(50);
        let (color, colors) = colors(&a, &start, &blocks_of(a.rows, &start));
        assert_eq!(colors, 3);
        for node in 0..50 {
            for other in node + 1..(node + 3).min(50) {
                assert_ne!(color[node], color[other], "{node} and {other}");
            }
        }
    }

    #[test]
    fn a_block_is_inverted_and_a_dependent_part_left_out() {
        let mut a = vec![4.0, 1.0, 0.5, 1.0, 3.0, -0.2, 0.5, -0.2, 2.0];
        let given = a.clone();
        invert(&mut a, 3);
        for i in 0..3 {
            for j in 0..3 {
                let product: f64 = (0..3).map(|k| given[i * 3 + k] * a[k * 3 + j]).sum();
                let unit = if i == j { 1.0 } else { 0.0 };
                assert!((product - unit).abs() < 1e-12, "({i}, {j}): {product}");
            }
        }
        // The second row twice the first; and one without a diagonal.
        let mut a = vec![2.0, 4.0, 4.0, 8.0];
        invert(&mut a, 2);
        assert_eq!(a, [0.5, 0.0, 0.0, 0.0]);
        let mut a = vec![0.0, 0.0, 0.0, 5.0];
        invert(&mut a, 2);
        assert_eq!(a, [0.0, 0.0, 0.0, 0.2]);
    }

    /// Large enough for several threads: the sweep's parts give what one
    /// block after another in the order of the colors gives, to the bit, and
    /// that is what the matrix itself gives but for its rounding.
    #[test]
    fn a_sweep_is_gauss_seidel_in_the_order_of_the_colors() {
        let (a, start) = chain(60_000);
        let smoother = Smoother::new(&a, &start);
        let b: Vec<f64> = (0..a.rows).map(|k| ((k * 7) % 11) as f64 - 5.0).collect();
        for backward in [false, true] {
            let mut x: Vec<f64> = (0..a.rows).map(|k| (k % 3) as f64).collect();
            let mut expected = x.clone();
            smoother.sweep(&b, &mut x, backward);
            let mut order: Vec<usize> = (0..smoother.blocks.len()).collect();
            if backward {
                order.reverse();
            }
            for place in order {
                let own = smoother.freedoms(place);
                let mut moves = [0.0; 3];
                smoother.moves(&b, &expected, place..place + 1, &mut moves);
                let exact: Vec<f64> = own
                    .clone()
                    .map(|row| b[row] - a.row_times(row, &expected))
                    .collect();
                let mut by = [0.0; 3];
                smoother.solve_block(place, &exact, &mut by);
                for ((x, by), exact) in expected[own].iter_mut().zip(moves).zip(by) {
                    assert!((by - exact).abs() < 1e-6, "{by} for {exact}");
                    *x += by;
                }
            }
            assert!(x == expected, "backward {backward}");
        }
    }

    #[test]
    fn the_first_sweep_starts_at_zero_and_leaves_the_residual() {
        // Several threads, and one.
        for nodes in [60_000, 30] {
            let (a, start) = chain(nodes);
            let smoother = Smoother::new(&a, &start);
            let b: Vec<f64> = (0..a.rows).map(|k| ((k * 5) % 13) as f64 - 6.0).collect();
            // What was there before is not read.
            let mut x = vec![7.0; a.rows];
            let mut residual = vec![7.0; a.rows];
            smoother.first_sweep(&b, &mut x, &mut residual);
            let mut swept = vec![0.0; a.rows];
            smoother.sweep(&b, &mut swept, false);
            for row in 0..a.rows {
                assert!((x[row] - swept[row]).abs() < 1e-12, "row {row}");
                let left = b[row] - a.row_times(row, &x);
                assert!(
                    (residual[row] - left).abs() < 1e-5,
                    "row {row}: {} for {left}",
                    residual[row]
                );
            }
        }
    }

    /// Blocks of unlike sizes, as at the nodes a support holds partly, and a
    /// matrix in units far from one.
    #[test]
    fn unlike_blocks_and_units_are_swept_the_same() {
        let (mut a, _) = chain(20);
        let start: Vec<usize> = [0, 1, 3, 3]
            .into_iter()
            .chain((6..=60).step_by(3))
            .collect();
        let b: Vec<f64> = (0..a.rows).map(|k| (k as f64 * 0.7).sin()).collect();
        let mut expected = vec![0.0; a.rows];
        let mut left = vec![0.0; a.rows];
        Smoother::new(&a, &start).first_sweep(&b, &mut expected, &mut left);
        for row in 0..a.rows {
            let exact = b[row] - a.row_times(row, &expected);
            assert!((left[row] - exact).abs() < 1e-5, "row {row}");
        }
        for value in &mut a.value {
            *value *= 1e60;
        }
        let b: Vec<f64> = b.iter().map(|b| b * 1e60).collect();
        let mut x = vec![0.0; a.rows];
        Smoother::new(&a, &start).first_sweep(&b, &mut x, &mut left);
        for (x, expected) in x.iter().zip(&expected) {
            assert!((x - expected).abs() < 1e-6, "{x} for {expected}");
        }
    }

    #[test]
    fn sweeps_there_and_back_solve_the_system() {
        let (a, start) = chain(200);
        let smoother = Smoother::new(&a, &start);
        let wanted: Vec<f64> = (0..a.rows).map(|k| (k as f64 * 0.1).cos()).collect();
        let b: Vec<f64> = (0..a.rows).map(|row| a.row_times(row, &wanted)).collect();
        let mut x = vec![0.0; a.rows];
        for _ in 0..40 {
            smoother.sweep(&b, &mut x, false);
            smoother.sweep(&b, &mut x, true);
        }
        // To the rounding of the smoother's own matrix.
        for (x, wanted) in x.iter().zip(&wanted) {
            assert!((x - wanted).abs() < 1e-5, "{x} for {wanted}");
        }
    }
}
