// SPDX-License-Identifier: MIT
//! A large sparse LDLᵀ factorisation on the machine's cores (mitcad#7082).
//!
//! The library (faer) factorises a supernode (columns of one pattern, kept
//! as a dense block) after another on one core. Its analysis, the places of
//! the factor's values and its dense kernels are used here as they are; only
//! who calculates what is ours:
//!
//! - **Branches side by side:** a supernode needs only those below it in the
//!   elimination tree. Branches with a small share of the work each are
//!   calculated side by side, each on one core.
//! - **The top one by one:** the few large supernodes above them hold most of
//!   the work. Each is cut into panels of [`PANEL`] columns: what the earlier
//!   supernodes take from them, and what each panel takes from the later
//!   ones, is calculated panel by panel side by side.
//!
//! (Liu, "The multifrontal method for sparse matrix solution: theory and
//! practice", SIAM Review 34, 1992, for the tree; Ng and Peyton, "Block
//! sparse Cholesky algorithms on advanced uniprocessor computers", SIAM J.
//! Sci. Comput. 14, 1993, for the left-looking supernodes.)
//!
//! How the work is cut depends on the pattern alone, and each panel takes
//! its shares in the supernodes' order, so the factor is the same to the bit
//! on any number of threads. The solves with it are shared the same way
//! ([`solve`]).

use std::sync::atomic::{AtomicUsize, Ordering};

use faer::dyn_stack::{MemBuffer, MemStack};
use faer::linalg::cholesky::ldlt::factor::{
    LdltError, LdltRegularization, cholesky_in_place, cholesky_in_place_scratch,
};
use faer::linalg::matmul::matmul;
use faer::linalg::triangular_solve::solve_unit_lower_triangular_in_place;
use faer::prelude::{Reborrow, ReborrowMut};
use faer::sparse::linalg::cholesky::supernodal::SymbolicSupernodalCholesky;
use faer::{Accum, MatMut, MatRef, Par, Spec};
use rayon::prelude::*;

use crate::control::CancelFlag;
use crate::parallel;

mod solve;

/// The columns of a panel.
const PANEL: usize = 64;

/// The rows below a panel's triangle that are solved at a time.
const ROWS: usize = 256;

/// A branch calculated on one core has at most this share of the work.
const BRANCH_SHARE: f64 = 1.0 / 32.0;

/// The multiplications that make a thread worth having: some hundredths of a
/// second.
const WORK_PER_THREAD: f64 = 2.5e8;

/// The group of a supernode at the top, which is in none.
const TOP: usize = usize::MAX;

/// How the factorisation of matrices of one pattern is shared.
pub(crate) struct Sharing {
    /// Where each entry of the lower triangle goes in the factor's values.
    target: Vec<usize>,
    /// The earlier supernodes that take a share from each supernode, in
    /// their order, each with its first row there (a place in its pattern):
    /// supernode `s` has `reaching[reach_start[s]..reach_start[s + 1]]`.
    reach_start: Vec<usize>,
    reaching: Vec<(usize, usize)>,
    /// The supernodes of the branches calculated side by side, ascending.
    groups: Vec<Vec<usize>>,
    /// Each supernode's group ([`TOP`]: none) and its place in it.
    group_of: Vec<usize>,
    place_of: Vec<usize>,
    /// The supernodes above the branches, ascending.
    top: Vec<usize>,
    work: f64,
    /// Where the supernodes' rows are in a solve's vectors.
    places: solve::Places,
}

/// `f(item)` of every item: side by side in a pool ([`parallel::in_pool`]),
/// elsewhere one after another.
fn each<T: Send>(items: Vec<T>, f: impl Fn(T) + Sync + Send) {
    if items.len() > 1 && rayon::current_thread_index().is_some() {
        items.into_par_iter().with_max_len(1).for_each(f);
    } else {
        items.into_iter().for_each(f);
    }
}

impl Sharing {
    /// The sharing for the factor `raw` of matrices whose lower triangle by
    /// columns is `col_ptr` and `row_idx`; `order[new]` is the old equation.
    /// None when the pattern is not what the sharing builds on: the library
    /// then factorises it.
    pub(crate) fn of(
        raw: &SymbolicSupernodalCholesky<usize>,
        col_ptr: &[usize],
        row_idx: &[usize],
        order: &[usize],
    ) -> Option<Self> {
        let count = raw.n_supernodes();
        let (begin, end) = (raw.supernode_begin(), raw.supernode_end());
        let mut supernode_of = vec![0; order.len()];
        for s in 0..count {
            supernode_of[begin[s]..end[s]].fill(s);
        }
        let target = targets(raw, &supernode_of, col_ptr, row_idx, order)?;

        // Who reaches whom: the rows of a pattern ascend, so those of one
        // supernode are beside each other.
        let mut reach_start = vec![0; count + 1];
        for_reached(raw, &supernode_of, |_, s, _| reach_start[s + 1] += 1);
        for s in 0..count {
            reach_start[s + 1] += reach_start[s];
        }
        let mut next = reach_start.clone();
        let mut reaching = vec![(0, 0); reach_start[count]];
        for_reached(raw, &supernode_of, |d, s, from| {
            reaching[next[s]] = (d, from);
            next[s] += 1;
        });

        // The work of each branch: a supernode's own and that of those below
        // it, which come before it.
        let parent = |s: usize| raw.supernode(s).pattern().first().map(|&r| supernode_of[r]);
        let mut branch = vec![0.0; count];
        let mut work = 0.0;
        for s in 0..count {
            let below = raw.supernode(s).pattern().len();
            let own: f64 = (1..=end[s] - begin[s])
                .map(|k| ((below + k) as f64).powi(2))
                .sum();
            work += own;
            branch[s] += own;
            if let Some(parent) = parent(s) {
                branch[parent] += branch[s];
            }
        }

        // Whole branches together until they make a share; those above them
        // are the top.
        let most = work * BRANCH_SHARE;
        let mut group_of = vec![TOP; count];
        let (mut groups, mut gathered) = (0, f64::INFINITY);
        for s in (0..count).rev() {
            if branch[s] > most {
                continue;
            }
            let above = parent(s).map_or(TOP, |parent| group_of[parent]);
            group_of[s] = if above != TOP {
                above
            } else {
                if gathered + branch[s] > most {
                    groups += 1;
                    gathered = 0.0;
                }
                gathered += branch[s];
                groups - 1
            };
        }
        let mut sharing = Self {
            target,
            reach_start,
            reaching,
            groups: vec![Vec::new(); groups],
            place_of: vec![0; count],
            top: Vec::new(),
            group_of,
            work,
            places: solve::Places::default(),
        };
        for s in 0..count {
            let group = sharing.group_of[s];
            if group == TOP {
                sharing.top.push(s);
                continue;
            }
            // A branch must be on its own.
            let own_branch = |&(d, _): &(usize, usize)| sharing.group_of[d] == group;
            if !sharing.reaching(s).iter().all(own_branch) {
                return None;
            }
            sharing.place_of[s] = sharing.groups[group].len();
            sharing.groups[group].push(s);
        }
        sharing.places = solve::Places::of(raw, &sharing.groups, &sharing.group_of, &supernode_of);
        Some(sharing)
    }

    /// The threads the factorisation is worth.
    pub(crate) fn threads(&self) -> usize {
        parallel::workers((self.work / 1e6) as usize, (WORK_PER_THREAD / 1e6) as usize)
    }

    fn reaching(&self, s: usize) -> &[(usize, usize)] {
        &self.reaching[self.reach_start[s]..self.reach_start[s + 1]]
    }

    /// Calculates the factor's `values` (zeros on entry) of the matrix whose
    /// lower triangle's entry `k` is `matrix[source[k]]`, on the threads of
    /// the pool it is called in. Gives the first pivot that is zero or not
    /// finite, if any: those before it are final then. Once `stop` is set it
    /// ends soon, the values unfinished.
    pub(crate) fn factor(
        &self,
        raw: &SymbolicSupernodalCholesky<usize>,
        source: &[usize],
        matrix: &[f64],
        values: &mut [f64],
        stop: CancelFlag<'_>,
    ) -> Option<usize> {
        for (&target, &source) in self.target.iter().zip(source) {
            values[target] += matrix[source];
        }
        let failed = AtomicUsize::new(usize::MAX);
        let starts = raw.col_ptr_for_val();

        // Each branch with its supernodes' values.
        let mut branches: Vec<(&[usize], Vec<&mut [f64]>)> = self
            .groups
            .iter()
            .map(|group| (group.as_slice(), Vec::with_capacity(group.len())))
            .collect();
        let mut rest = &mut *values;
        for (s, &group) in self.group_of.iter().enumerate() {
            let (own, tail) = std::mem::take(&mut rest).split_at_mut(starts[s + 1] - starts[s]);
            rest = tail;
            if group != TOP {
                branches[group].1.push(own);
            }
        }
        each(branches, |(supernodes, mut parts)| {
            let mut places = vec![0; raw.nrows()];
            for (at, &s) in supernodes.iter().enumerate() {
                if stop.check().is_err() {
                    return;
                }
                let (done, own) = parts.split_at_mut(at);
                let done: &[&mut [f64]] = done;
                let of = |d: usize| -> &[f64] { &done[self.place_of[d]][..] };
                if let Err(index) = self.supernode(raw, s, &of, own[0], &mut places) {
                    failed.fetch_min(index, Ordering::Relaxed);
                    return;
                }
            }
        });

        let mut places = vec![0; raw.nrows()];
        for &s in &self.top {
            // Those before a pivot that failed are finished all the same.
            let after_failure = failed.load(Ordering::Relaxed) < raw.supernode_begin()[s];
            if after_failure || stop.check().is_err() {
                break;
            }
            let (done, own) = values.split_at_mut(starts[s]);
            let done: &[f64] = done;
            let of = |d: usize| -> &[f64] { &done[starts[d]..starts[d + 1]] };
            let own = &mut own[..starts[s + 1] - starts[s]];
            if let Err(index) = self.supernode(raw, s, &of, own, &mut places) {
                failed.fetch_min(index, Ordering::Relaxed);
                break;
            }
        }
        Some(failed.into_inner()).filter(|&index| index != usize::MAX)
    }

    /// Calculates supernode `s`, its values `own` (the matrix' on entry),
    /// from the finished ones that reach it (`done`). `places` is a
    /// workspace of a number for each equation. The error is the pivot that
    /// is zero or not finite.
    fn supernode<'v>(
        &self,
        raw: &SymbolicSupernodalCholesky<usize>,
        s: usize,
        done: &(impl Fn(usize) -> &'v [f64] + Sync),
        own: &mut [f64],
        places: &mut [usize],
    ) -> Result<(), usize> {
        let (begin, end) = (raw.supernode_begin()[s], raw.supernode_end()[s]);
        let pattern = raw.supernode(s).pattern();
        let height = end - begin + pattern.len();
        // The rows' places in the block; the rows of those that reach it are
        // among them.
        for (place, row) in (begin..end).chain(pattern.iter().copied()).enumerate() {
            places[row] = place;
        }
        let places: &[usize] = places;
        let reaching = self.reaching(s);
        if !reaching.is_empty() {
            let panels: Vec<(usize, &mut [f64])> =
                own.chunks_mut(PANEL * height).enumerate().collect();
            each(panels, |(at, panel)| {
                let first = begin + at * PANEL;
                let last = (first + PANEL).min(end);
                let (mut scaled, mut product) = (Vec::new(), Vec::new());
                for &(d, from) in reaching {
                    let rows = &raw.supernode(d).pattern()[from..];
                    let above = rows.partition_point(|&row| row < first);
                    let rows = &rows[above..];
                    let width = rows.partition_point(|&row| row < last);
                    if width == 0 {
                        continue;
                    }
                    let depth = raw.supernode_end()[d] - raw.supernode_begin()[d];
                    let all = depth + raw.supernode(d).pattern().len();
                    let block = MatRef::from_column_major_slice(done(d), all, depth);
                    let lower = block.subrows(depth + from + above, rows.len());
                    let pivots = block.subrows(0, depth);
                    scale(&mut scaled, lower, pivots, width);
                    product.clear();
                    product.resize(rows.len() * width, 0.0);
                    matmul(
                        MatMut::from_column_major_slice_mut(&mut product, rows.len(), width),
                        Accum::Replace,
                        lower,
                        MatRef::from_column_major_slice(&scaled, depth, width),
                        1.0,
                        Par::Seq,
                    );
                    for (&column, taken) in rows.iter().zip(product.chunks_exact(rows.len())) {
                        let start = (column - first) * height;
                        let column = &mut panel[start..start + height];
                        for (&row, taken) in rows.iter().zip(taken) {
                            column[places[row]] -= taken;
                        }
                    }
                }
            });
        }
        eliminate(own, height, end - begin).map_err(|index| begin + index)
    }
}

/// `f(d, s, from)` for each supernode `d` and each later one `s` its pattern
/// has rows in, the first of them at `from` in the pattern.
fn for_reached(
    raw: &SymbolicSupernodalCholesky<usize>,
    supernode_of: &[usize],
    mut f: impl FnMut(usize, usize, usize),
) {
    for d in 0..raw.n_supernodes() {
        let mut last = usize::MAX;
        for (from, &row) in raw.supernode(d).pattern().iter().enumerate() {
            if supernode_of[row] != last {
                last = supernode_of[row];
                f(d, last, from);
            }
        }
    }
}

/// Where each entry of a lower triangle goes in the factor's values; none
/// when the factor has no place for one.
fn targets(
    raw: &SymbolicSupernodalCholesky<usize>,
    supernode_of: &[usize],
    col_ptr: &[usize],
    row_idx: &[usize],
    order: &[usize],
) -> Option<Vec<usize>> {
    let mut place = vec![0; order.len()];
    for (new, &old) in order.iter().enumerate() {
        place[old] = new;
    }
    let mut target = Vec::with_capacity(row_idx.len());
    for (old, column) in col_ptr.windows(2).enumerate() {
        for &other in &row_idx[column[0]..column[1]] {
            let (a, b) = (place[old], place[other]);
            let (col, row) = (a.min(b), a.max(b));
            let s = supernode_of[col];
            let (begin, end) = (raw.supernode_begin()[s], raw.supernode_end()[s]);
            let pattern = raw.supernode(s).pattern();
            let down = if row < end {
                row - begin
            } else {
                end - begin + pattern.binary_search(&row).ok()?
            };
            let height = end - begin + pattern.len();
            target.push(raw.col_ptr_for_val()[s] + (col - begin) * height + down);
        }
    }
    Some(target)
}

/// `D Lᵀ` of the first `width` rows of `lower` into `out`, by columns; D is
/// the diagonal of `pivots`.
fn scale(out: &mut Vec<f64>, lower: MatRef<f64>, pivots: MatRef<f64>, width: usize) {
    out.clear();
    for row in 0..width {
        out.extend((0..lower.ncols()).map(|k| lower[(row, k)] * pivots[(k, k)]));
    }
}

/// Factorises a supernode's dense block of `width` columns and `height`
/// rows, a triangle with the rows below it, in place: panel after panel, what
/// each takes from the later ones side by side. The error is the column whose
/// pivot is zero or not finite.
fn eliminate(own: &mut [f64], height: usize, width: usize) -> Result<(), usize> {
    for from in (0..width).step_by(PANEL) {
        let columns = PANEL.min(width - from);
        let (panel, later) = own[from * height..].split_at_mut(columns * height);
        let block = MatMut::from_column_major_slice_mut(&mut *panel, height, columns);
        let (_, block) = block.split_at_row_mut(from);
        let (mut triangle, below) = block.split_at_row_mut(columns);
        let mut workspace = MemBuffer::new(cholesky_in_place_scratch::<f64>(
            columns,
            Par::Seq,
            Spec::default(),
        ));
        cholesky_in_place(
            triangle.rb_mut(),
            LdltRegularization::default(),
            Par::Seq,
            MemStack::new(&mut workspace),
            Spec::default(),
        )
        .map_err(|LdltError::ZeroPivot { index }| from + index)?;
        for column in 1..columns {
            for row in 0..column {
                triangle[(row, column)] = 0.0;
            }
        }
        let triangle = triangle.rb();
        let inverse: Vec<f64> = (0..columns).map(|k| 1.0 / triangle[(k, k)]).collect();
        let mut parts = Vec::new();
        let mut rest = below;
        while rest.nrows() > 0 {
            let rows = rest.nrows().min(ROWS);
            let (part, tail) = rest.split_at_row_mut(rows);
            parts.push(part);
            rest = tail;
        }
        each(parts, |mut part| {
            solve_unit_lower_triangular_in_place(triangle, part.rb_mut().transpose_mut(), Par::Seq);
            for (column, inverse) in inverse.iter().enumerate() {
                for row in 0..part.nrows() {
                    part[(row, column)] *= inverse;
                }
            }
        });

        // What the panel takes from each later one.
        let panel = MatRef::from_column_major_slice(&*panel, height, columns);
        let pivots = panel.subrows(from, columns);
        let later: Vec<(usize, &mut [f64])> =
            later.chunks_mut(PANEL * height).enumerate().collect();
        each(later, |(ahead, target)| {
            let first = from + columns + ahead * PANEL;
            let wide = target.len() / height;
            let lower = panel.subrows(first, height - first);
            let mut scaled = Vec::new();
            scale(&mut scaled, lower, pivots, wide);
            let target = MatMut::from_column_major_slice_mut(target, height, wide);
            matmul(
                target.subrows_mut(first, height - first),
                Accum::Add,
                lower,
                MatRef::from_column_major_slice(&scaled, columns, wide),
                -1.0,
                Par::Seq,
            );
        });
    }
    Ok(())
}

#[cfg(test)]
impl Sharing {
    /// The branches calculated side by side, and the columns of the widest
    /// supernode above them.
    pub(crate) fn shape(&self, raw: &SymbolicSupernodalCholesky<usize>) -> (usize, usize) {
        let wide = |&s: &usize| raw.supernode_end()[s] - raw.supernode_begin()[s];
        (
            self.groups.len(),
            self.top.iter().map(wide).max().unwrap_or(0),
        )
    }
}
