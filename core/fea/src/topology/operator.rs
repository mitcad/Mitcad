// SPDX-License-Identifier: MIT
//! The product of the voxel grid's stiffness with a vector (mitcad#6549),
//! what a topology optimisation spends most of its time on: voxel by voxel
//! along the grid's lines, each voxel's corners read once, multiplied and
//! added to its nodes.
//!
//! - **The finest level** takes a line of voxels at a time ([`VoxelLine`])
//!   through [`HexModes`], the reference voxel's matrix in the sign
//!   patterns of the corners (72 multiplications a voxel instead of 576).
//! - **A coarse level** has one dense 24×24 matrix per voxel.
//! - **Threads:** each worker owns the nodes of whole lines, a box of them
//!   across Y and Z, and goes through the voxels that touch its lines, in
//!   the grid's order, adding only to its own nodes. Voxels between two
//!   workers are multiplied by both, so no worker waits for another and the
//!   result is the same to the bit however many there are.
//! - **Registers:** what a worker does is compiled for AVX as well, with the
//!   same results to the bit (`wide.rs`).

use super::hex::{HexModes, VoxelLine};
use super::multigrid::Dense;
use super::wide::widest;

/// The fewest nodes worth a thread of their own: below it, starting the
/// thread takes longer than what it saves.
pub(super) const NODES_PER_THREAD: usize = 4096;

/// The number of workers for `items` when `each` of them are worth a
/// thread.
pub(super) fn workers(threads: usize, items: usize, each: usize) -> usize {
    threads.min(items / each).max(1)
}

/// The lines of nodes (along X) a worker owns: those with Y and Z indices
/// from `low` up to `high`, Y fastest.
struct Lines<'a> {
    low: [usize; 2],
    high: [usize; 2],
    rows: Vec<&'a mut [f64]>,
}

impl Lines<'_> {
    /// The values of the nodes of line `(j, k)`, when it is one of these.
    fn get(&mut self, j: usize, k: usize) -> Option<&mut [f64]> {
        let [j0, k0] = self.low;
        let [j1, k1] = self.high;
        if j < j0 || j >= j1 || k < k0 || k >= k1 {
            return None;
        }
        Some(&mut *self.rows[(j - j0) + (j1 - j0) * (k - k0)])
    }

    /// The lines of voxels `(j, k)` that touch a line of these, in order.
    fn voxel_lines(&self, cells: [usize; 3]) -> impl Iterator<Item = (usize, usize)> + use<> {
        let js = self.low[0].saturating_sub(1)..self.high[0].min(cells[1]);
        let ks = self.low[1].saturating_sub(1)..self.high[1].min(cells[2]);
        ks.flat_map(move |k| js.clone().map(move |j| (j, k)))
    }
}

/// Clears `y` (three values per node of a grid of `cells` voxels) and lets
/// `work` add to it, the lines shared out to the workers.
fn on_lines(
    cells: [usize; 3],
    threads: usize,
    y: &mut [f64],
    work: &(dyn Fn(&mut Lines<'_>) + Sync),
) {
    y.fill(0.0);
    let dims = cells.map(|c| c + 1);
    // Shared out along the longer of Y and Z: the fewest voxels between
    // two workers.
    let split = usize::from(dims[2] > dims[1]);
    let length = dims[1 + split];
    let nodes = dims[0] * dims[1] * dims[2];
    let per = length.div_ceil(workers(threads, nodes, NODES_PER_THREAD));
    let mut parts: Vec<Lines<'_>> = (0..length.div_ceil(per))
        .map(|t| {
            let mut low = [0; 2];
            let mut high = [dims[1], dims[2]];
            low[split] = t * per;
            high[split] = ((t + 1) * per).min(length);
            Lines {
                low,
                high,
                rows: Vec::new(),
            }
        })
        .collect();
    for (r, row) in y.chunks_mut(3 * dims[0]).enumerate() {
        let at = [r % dims[1], r / dims[1]];
        parts[at[split] / per].rows.push(row);
    }
    let Some((first, rest)) = parts.split_first_mut() else {
        return;
    };
    if rest.is_empty() {
        work(first);
        return;
    }
    std::thread::scope(|scope| {
        for part in rest {
            scope.spawn(move || work(part));
        }
        work(first);
    });
}

/// The four lines of nodes around the line of voxels `(j, k)`, of the
/// vector `x`: at `(j, k)`, `(j + 1, k)`, `(j, k + 1)`, `(j + 1, k + 1)`.
fn lines_around(x: &[f64], cells: [usize; 3], j: usize, k: usize) -> [&[f64]; 4] {
    let width = 3 * (cells[0] + 1);
    std::array::from_fn(|b| {
        let start = width * (j + (b & 1) + (cells[1] + 1) * (k + (b >> 1)));
        &x[start..start + width]
    })
}

/// `y = Σ modulus K₀ x` over the voxels of a grid, `K₀` the reference
/// voxel's matrix.
pub(super) fn multiply_scaled(
    cells: [usize; 3],
    modes: &HexModes,
    modulus: &[f64],
    threads: usize,
    x: &[f64],
    y: &mut [f64],
) {
    on_lines(cells, threads, y, &|lines| {
        add_scaled(lines, cells, modes, modulus, x);
    });
}

widest! {
    /// A worker's part of [`multiply_scaled`].
    fn add_scaled(
        lines: &mut Lines<'_>,
        cells: [usize; 3],
        modes: &HexModes,
        modulus: &[f64],
        x: &[f64],
    ) = add_scaled_lines;
}

#[inline(always)]
fn add_scaled_lines(
    lines: &mut Lines<'_>,
    cells: [usize; 3],
    modes: &HexModes,
    modulus: &[f64],
    x: &[f64],
) {
    let nx = cells[0];
    let mut voxels = VoxelLine::new(nx);
    for (j, k) in lines.voxel_lines(cells) {
        let line = nx * (j + cells[1] * k);
        voxels.read(lines_around(x, cells, j, k));
        voxels.multiply(modes, &modulus[line..line + nx]);
        for b in 0..4 {
            if let Some(row) = lines.get(j + (b & 1), k + (b >> 1)) {
                voxels.add_to(b, row);
            }
        }
    }
}

/// Each voxel's `uᵀ K₀ u` (the reference voxel's matrix, modulus 1).
pub(super) fn energies(cells: [usize; 3], modes: &HexModes, threads: usize, u: &[f64]) -> Vec<f64> {
    let [nx, ny, nz] = cells;
    let count = nx * ny * nz;
    let mut out = vec![0.0; count];
    for_lines(&mut out, nx, count, threads, &|| {
        let mut voxels = VoxelLine::new(nx);
        move |line: usize, values: &mut [f64]| {
            let around = lines_around(u, cells, line % ny, line / ny);
            line_energies(&mut voxels, around, modes, values);
        }
    });
    out
}

widest! {
    /// The energies of a line of voxels between the lines of nodes `around`.
    fn line_energies(
        voxels: &mut VoxelLine,
        around: [&[f64]; 4],
        modes: &HexModes,
        values: &mut [f64],
    ) = line_energies_of;
}

#[inline(always)]
fn line_energies_of(
    voxels: &mut VoxelLine,
    around: [&[f64]; 4],
    modes: &HexModes,
    values: &mut [f64],
) {
    voxels.read(around);
    voxels.energies(modes, values);
}

/// Fills `out` a line of `width` values at a time, in parallel when the
/// work is large (`nodes`, the nodes or voxels gone through): each worker
/// makes itself a function of the line's number and its values, which holds
/// what it works with. The values do not depend on the threads.
pub(super) fn for_lines<F: FnMut(usize, &mut [f64])>(
    out: &mut [f64],
    width: usize,
    nodes: usize,
    threads: usize,
    worker: &(impl Fn() -> F + Sync),
) {
    let lines = out.len() / width;
    let per = lines
        .div_ceil(workers(threads, nodes, NODES_PER_THREAD))
        .max(1);
    let fill = |first: usize, part: &mut [f64]| {
        let mut one = worker();
        for (l, values) in part.chunks_exact_mut(width).enumerate() {
            one(first + l, values);
        }
    };
    if per >= lines {
        fill(0, out);
        return;
    }
    std::thread::scope(|scope| {
        for (t, part) in out.chunks_mut(per * width).enumerate() {
            let fill = &fill;
            scope.spawn(move || fill(t * per, part));
        }
    });
}

/// `y = Σ K x` over the voxels of a grid, each with its own symmetric
/// matrix.
pub(super) fn multiply_dense(
    cells: [usize; 3],
    matrices: &[Dense],
    threads: usize,
    x: &[f64],
    y: &mut [f64],
) {
    on_lines(cells, threads, y, &|lines| {
        add_dense(lines, cells, matrices, x);
    });
}

widest! {
    /// A worker's part of [`multiply_dense`].
    fn add_dense(
        lines: &mut Lines<'_>,
        cells: [usize; 3],
        matrices: &[Dense],
        x: &[f64],
    ) = add_dense_lines;
}

#[inline(always)]
fn add_dense_lines(lines: &mut Lines<'_>, cells: [usize; 3], matrices: &[Dense], x: &[f64]) {
    let nx = cells[0];
    for (j, k) in lines.voxel_lines(cells) {
        let from = lines_around(x, cells, j, k);
        let line = nx * (j + cells[1] * k);
        for (i, matrix) in matrices[line..line + nx].iter().enumerate() {
            let mut u = [0.0; 24];
            for a in 0..8 {
                let start = 3 * (i + (a & 1));
                u[3 * a..3 * a + 3].copy_from_slice(&from[a >> 1][start..start + 3]);
            }
            // The matrix is symmetric: its rows are its columns.
            let mut f = [0.0; 24];
            for (column, value) in matrix.as_chunks::<24>().0.iter().zip(u) {
                for (sum, entry) in f.iter_mut().zip(column) {
                    *sum += entry * value;
                }
            }
            for a in 0..8 {
                let start = 3 * (i + (a & 1));
                if let Some(row) = lines.get(j + ((a >> 1) & 1), k + (a >> 2)) {
                    for (sum, add) in row[start..start + 3].iter_mut().zip(&f[3 * a..]) {
                        *sum += add;
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::grid::VoxelGrid;
    use super::super::hex;
    use super::*;

    fn sequence(count: usize, seed: f64) -> Vec<f64> {
        (0..count)
            .map(|i| ((i as f64 + seed) * 0.618_033_988_749_895 + seed * 0.3).fract() - 0.5)
            .collect()
    }

    /// The products and the voxels' energies against the sums over every
    /// voxel written out.
    #[test]
    fn the_products_are_the_voxels_sums() {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 0.5,
            cells: [11, 3, 4],
        };
        let k0 = hex::stiffness(0.5, 0.3);
        let modulus: Vec<f64> = sequence(grid.cell_count(), 0.21)
            .iter()
            .map(|v| 1e-9 + v.abs())
            .collect();
        let x = sequence(3 * grid.node_count(), 0.7);
        let mut expected = vec![0.0; x.len()];
        for cell in 0..grid.cell_count() {
            let nodes = grid.cell_nodes(grid.cell_coords(cell));
            for r in 0..24 {
                for c in 0..24 {
                    expected[3 * nodes[r / 3] + r % 3] +=
                        modulus[cell] * k0[r][c] * x[3 * nodes[c / 3] + c % 3];
                }
            }
        }
        let same = |y: &[f64], what: &str| {
            for (i, (a, b)) in y.iter().zip(&expected).enumerate() {
                assert!((a - b).abs() < 1e-13, "{what}, {i}: {a} and {b}");
            }
        };
        let mut y = vec![7.0; x.len()];
        multiply_scaled(grid.cells, &HexModes::of(&k0), &modulus, 1, &x, &mut y);
        same(&y, "one matrix");
        let matrices: Vec<Dense> = modulus
            .iter()
            .map(|e| std::array::from_fn(|i| e * k0[i / 24][i % 24]))
            .collect();
        y.fill(7.0);
        multiply_dense(grid.cells, &matrices, 1, &x, &mut y);
        same(&y, "a matrix each");
        let energies = energies(grid.cells, &HexModes::of(&k0), 1, &x);
        assert_eq!(energies.len(), grid.cell_count());
        for (cell, energy) in energies.iter().enumerate() {
            let nodes = grid.cell_nodes(grid.cell_coords(cell));
            let u = std::array::from_fn(|i| x[3 * nodes[i / 3] + i % 3]);
            let expected = hex::energy(&k0, &u);
            assert!(
                (energy - expected).abs() < 1e-13,
                "voxel {cell}: {energy} and {expected}"
            );
        }
    }

    /// The same bits in the processor's widest registers and in the plain
    /// ones.
    #[test]
    fn the_registers_do_not_change_the_products() {
        let cells = [13, 4, 3];
        let k0 = hex::stiffness(1.0, 0.3);
        let modes = HexModes::of(&k0);
        let modulus: Vec<f64> = sequence(13 * 4 * 3, 0.4).iter().map(|v| v.abs()).collect();
        let x = sequence(3 * 14 * 5 * 4, 0.9);
        let (mut wide, mut plain) = (vec![0.0; x.len()], vec![0.0; x.len()]);
        multiply_scaled(cells, &modes, &modulus, 1, &x, &mut wide);
        on_lines(cells, 1, &mut plain, &|lines| {
            add_scaled_lines(lines, cells, &modes, &modulus, &x);
        });
        assert!(wide == plain, "one matrix");
        let matrices: Vec<Dense> = modulus
            .iter()
            .map(|e| std::array::from_fn(|i| e * k0[i / 24][i % 24]))
            .collect();
        multiply_dense(cells, &matrices, 1, &x, &mut wide);
        on_lines(cells, 1, &mut plain, &|lines| {
            add_dense_lines(lines, cells, &matrices, &x);
        });
        assert!(wide == plain, "a matrix each");
        let mut voxels = VoxelLine::new(13);
        let around = lines_around(&x, cells, 2, 1);
        let (mut wide, mut plain) = (vec![0.0; 13], vec![0.0; 13]);
        line_energies(&mut voxels, around, &modes, &mut wide);
        line_energies_of(&mut voxels, around, &modes, &mut plain);
        assert!(wide == plain, "the energies");
    }

    /// The same bits with one worker and with several, the lines shared out
    /// along Y (a flat grid) and along Z.
    #[test]
    fn the_threads_do_not_change_the_products() {
        let k0 = hex::stiffness(1.0, 0.3);
        let modes = HexModes::of(&k0);
        for cells in [[60, 99, 1], [30, 9, 40]] {
            let grid = VoxelGrid {
                origin: [0.0; 3],
                size: 1.0,
                cells,
            };
            let nodes = grid.node_count();
            assert!(workers(8, nodes, NODES_PER_THREAD) > 1, "{nodes} nodes");
            let modulus: Vec<f64> = sequence(grid.cell_count(), 0.4)
                .iter()
                .map(|v| v.abs())
                .collect();
            let x = sequence(3 * nodes, 0.9);
            let (mut one, mut many) = (vec![0.0; x.len()], vec![0.0; x.len()]);
            multiply_scaled(cells, &modes, &modulus, 1, &x, &mut one);
            multiply_scaled(cells, &modes, &modulus, 8, &x, &mut many);
            assert!(one == many, "{cells:?}: one matrix");
            let [alone, shared] = [1, 8].map(|threads| energies(cells, &modes, threads, &x));
            assert!(alone == shared, "{cells:?}: the energies");
            let matrices: Vec<Dense> = modulus
                .iter()
                .map(|e| std::array::from_fn(|i| e * k0[i / 24][i % 24]))
                .collect();
            multiply_dense(cells, &matrices, 1, &x, &mut one);
            multiply_dense(cells, &matrices, 8, &x, &mut many);
            assert!(one == many, "{cells:?}: a matrix each");
        }
    }
}
