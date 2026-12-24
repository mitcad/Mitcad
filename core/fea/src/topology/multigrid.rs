// SPDX-License-Identifier: MIT
//! The voxel grid's linear solver (mitcad#1335 section 13, mitcad#3281):
//! conjugate gradients preconditioned by a geometric multigrid V-cycle,
//! matrix-free on the voxels, started from the previous solution.
//!
//! - **The operator** on the finest level is never assembled: a node's
//!   row is gathered from its (up to) eight voxels, each one's 24×24
//!   matrix being the reference voxel's scaled by the voxel's modulus.
//!   Supports hold directions at nodes; with `P` the projector onto each
//!   node's free directions the system solved is
//!   `(P K P + s (I − P)) u = P f`, exact for supports that hold the
//!   displacement at zero in any direction (`s` only scales the held
//!   part, which stays zero).
//! - **Coarse levels** halve the grid along each axis that can be halved
//!   (an axis whose voxels run out keeps its count: semi-coarsening);
//!   their operators are the Galerkin products `Πᵀ A Π` of the trilinear
//!   interpolation `Π`, built voxel by voxel (the interpolation is local
//!   to a coarse voxel), kept as one dense 24×24 matrix per coarse voxel.
//!   The coarsest level is factorised (Cholesky) when it is small, else
//!   solved by Jacobi-preconditioned conjugate gradients to a fixed
//!   tolerance, which is why the outer iteration is the flexible variant
//!   (Polak–Ribière's β; Notay, "Flexible conjugate gradients", 2000).
//! - **Smoothing** is damped block Jacobi (each node's 3×3 diagonal
//!   block), its weight `4 / (3 λ)` from the largest eigenvalue `λ` of
//!   `D⁻¹ A` estimated by power iteration (with a margin), two sweeps
//!   before and after the coarse correction, so the V-cycle is symmetric
//!   and positive definite (Amir, Aage and Lazarov, "On multigrid-CG for
//!   efficient topology optimization", 2014).

use super::grid::VoxelGrid;
use super::hex::{HexMatrix, corner};
use crate::control::Control;
use crate::element::inverse3;
use crate::error::FeaError;

/// Supports on the grid's nodes: the projector onto each held node's free
/// directions.
#[derive(Clone, Debug, Default)]
pub struct NodeSupports {
    /// Per node an index into `free`, or `u32::MAX`.
    pub index: Vec<u32>,
    /// The projectors `I − Σ d dᵀ`.
    pub free: Vec<[[f64; 3]; 3]>,
    /// The nodes in `free`'s order.
    pub nodes: Vec<usize>,
}

impl NodeSupports {
    pub fn new(nodes: usize) -> Self {
        Self {
            index: vec![u32::MAX; nodes],
            free: Vec::new(),
            nodes: Vec::new(),
        }
    }

    /// Holds `node` in the unit directions `held` (orthonormal).
    pub fn hold(&mut self, node: usize, held: &[[f64; 3]]) {
        let mut p = [[0.0; 3]; 3];
        for (r, row) in p.iter_mut().enumerate() {
            row[r] = 1.0;
        }
        for d in held {
            for r in 0..3 {
                for c in 0..3 {
                    p[r][c] -= d[r] * d[c];
                }
            }
        }
        match self.index[node] {
            u32::MAX => {
                self.index[node] = self.free.len() as u32;
                self.free.push(p);
                self.nodes.push(node);
            }
            i => self.free[i as usize] = p,
        }
    }

    fn of(&self, node: usize) -> Option<&[[f64; 3]; 3]> {
        match self.index.get(node) {
            Some(&i) if i != u32::MAX => Some(&self.free[i as usize]),
            _ => None,
        }
    }

    /// Zeroes the held components of a vector.
    pub fn project(&self, v: &mut [f64]) {
        for (p, &node) in self.free.iter().zip(&self.nodes) {
            let x = [v[3 * node], v[3 * node + 1], v[3 * node + 2]];
            let y = mul3(p, x);
            v[3 * node..3 * node + 3].copy_from_slice(&y);
        }
    }
}

fn mul3(m: &[[f64; 3]; 3], x: [f64; 3]) -> [f64; 3] {
    [
        m[0][0] * x[0] + m[0][1] * x[1] + m[0][2] * x[2],
        m[1][0] * x[0] + m[1][1] * x[1] + m[1][2] * x[2],
        m[2][0] * x[0] + m[2][1] * x[1] + m[2][2] * x[2],
    ]
}

/// A dense 24×24 matrix, row-major.
type Dense = [f64; 576];

/// The coarsest level is factorised when its banded Cholesky takes at most
/// this many multiplications (`n · bw²`).
const BAND_WORK: f64 = 2e8;

/// The coarsest level's node numbering for a narrow band: the axes from
/// the one with the fewest nodes (fastest) to the one with the most; the
/// position of each node and the band's width in unknowns.
fn band_order(cells: [usize; 3]) -> (Vec<usize>, usize) {
    let dims = cells.map(|c| c + 1);
    let mut axes = [0usize, 1, 2];
    axes.sort_by_key(|&d| dims[d]);
    let count = dims[0] * dims[1] * dims[2];
    let mut position = vec![0; count];
    for (n, slot) in position.iter_mut().enumerate() {
        let ijk = [
            n % dims[0],
            (n / dims[0]) % dims[1],
            n / (dims[0] * dims[1]),
        ];
        *slot = ijk[axes[0]] + dims[axes[0]] * (ijk[axes[1]] + dims[axes[1]] * ijk[axes[2]]);
    }
    // A voxel's nodes lie within one step along every axis.
    let reach = 1 + dims[axes[0]] + dims[axes[0]] * dims[axes[1]];
    (position, 3 * reach + 2)
}

/// A level's operator.
enum Op {
    /// The finest: the reference voxel times each voxel's modulus.
    Fine,
    /// One Galerkin matrix per voxel.
    Dense(Vec<Dense>),
}

struct Level {
    cells: [usize; 3],
    /// How this level's voxels are grouped into the next coarser level's
    /// (1 or 2 per axis); unused on the coarsest.
    factor: [usize; 3],
    op: Op,
    /// The inverses of the nodes' 3×3 diagonal blocks.
    diagonal: Vec<[[f64; 3]; 3]>,
    /// The Jacobi weight.
    omega: f64,
}

impl Level {
    fn grid(&self) -> VoxelGrid {
        VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: self.cells,
        }
    }
}

enum Coarsest {
    /// The banded lower triangular Cholesky factor in the order
    /// `position`: row `i` holds columns `i − bw ..= i` at
    /// `l[i (bw + 1) + j + bw − i]`; a pivot of an unknown nothing holds is
    /// 0 (the unknown is left at 0).
    Factor {
        n: usize,
        bw: usize,
        position: Vec<usize>,
        l: Vec<f64>,
    },
    /// Too large to factorise: conjugate gradients on the level.
    Iterate,
}

/// The multigrid hierarchy of one design (one set of voxel moduli).
pub struct Hierarchy<'a> {
    k0: &'a HexMatrix,
    modulus: &'a [f64],
    supports: &'a NodeSupports,
    /// The scale of the held part `s (I − P)`.
    held_scale: f64,
    levels: Vec<Level>,
    coarsest: Coarsest,
    threads: usize,
}

/// The memory a hierarchy over `grid` with `halvings` needs, in bytes
/// (the coarse levels' matrices and the vectors of every level).
pub fn memory(grid: &VoxelGrid, halvings: [usize; 3], cases: usize) -> u64 {
    let mut cells = grid.cells;
    let mut total = 0u64;
    let nodes = |c: [usize; 3]| ((c[0] + 1) * (c[1] + 1) * (c[2] + 1)) as u64;
    // The finest level's vectors: the solution of each case, the right-
    // hand side and the iteration's six vectors, the moduli and design
    // arrays (about twelve numbers per voxel).
    total += nodes(cells) * 3 * 8 * (8 + 2 * cases as u64);
    total += grid.cell_count() as u64 * 8 * 12;
    for level in 1..=halvings.into_iter().max().unwrap_or(0) {
        for d in 0..3 {
            if level <= halvings[d] {
                cells[d] /= 2;
            }
        }
        let count = (cells[0] * cells[1] * cells[2]) as u64;
        total += count * 576 * 8 + nodes(cells) * 3 * 8 * 6;
    }
    let n = nodes(cells) * 3;
    let (_, bw) = band_order(cells);
    if n as f64 * (bw * bw) as f64 <= BAND_WORK {
        total += n * (bw as u64 + 1) * 8 + nodes(cells) * 8;
    }
    total
}

/// The number of worker threads.
pub fn thread_count() -> usize {
    std::thread::available_parallelism()
        .map_or(1, |n| n.get())
        .clamp(1, 32)
}

/// Fills `out` (3 values per node) with `row(node)`, in parallel when the
/// level is large.
fn for_nodes(out: &mut [f64], threads: usize, row: &(dyn Fn(usize) -> [f64; 3] + Sync)) {
    let nodes = out.len() / 3;
    if threads <= 1 || nodes < 4096 {
        for (n, y) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
            *y = row(n);
        }
        return;
    }
    let per = nodes.div_ceil(threads);
    std::thread::scope(|scope| {
        for (t, chunk) in out.chunks_mut(3 * per).enumerate() {
            scope.spawn(move || {
                for (i, y) in chunk.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    *y = row(t * per + i);
                }
            });
        }
    });
}

/// The voxels around a node: (voxel index, the node's local corner).
fn around(cells: [usize; 3], node: [usize; 3]) -> impl Iterator<Item = (usize, usize)> {
    (0..8).filter_map(move |a| {
        let c = corner(a);
        let mut cell = [0usize; 3];
        for d in 0..3 {
            if node[d] < c[d] || node[d] - c[d] >= cells[d] {
                return None;
            }
            cell[d] = node[d] - c[d];
        }
        Some((cell[0] + cells[0] * (cell[1] + cells[1] * cell[2]), a))
    })
}

/// The interpolation weights (8 fine corners × 8 coarse corners) of the
/// child voxel at `offset` in a coarse voxel grouping `factor` voxels per
/// axis.
fn child_weights(factor: [usize; 3], offset: [usize; 3]) -> [[f64; 8]; 8] {
    let mut w = [[0.0; 8]; 8];
    for (a, row) in w.iter_mut().enumerate() {
        let fine = corner(a);
        let t: [f64; 3] = std::array::from_fn(|d| (offset[d] + fine[d]) as f64 / factor[d] as f64);
        for (b, value) in row.iter_mut().enumerate() {
            let coarse = corner(b);
            *value = (0..3)
                .map(|d| if coarse[d] == 1 { t[d] } else { 1.0 - t[d] })
                .product();
        }
    }
    w
}

/// `out += scale · Wᵀ M W` with `W` acting on the corners of each of the
/// nine component pairs.
fn add_galerkin(out: &mut Dense, m: &dyn Fn(usize, usize) -> f64, w: &[[f64; 8]; 8], scale: f64) {
    for p in 0..3 {
        for q in 0..3 {
            // T = M_pq W (8×8).
            let mut t = [[0.0; 8]; 8];
            for a in 0..8 {
                for b in 0..8 {
                    let mut sum = 0.0;
                    for c in 0..8 {
                        sum += m(3 * a + p, 3 * c + q) * w[c][b];
                    }
                    t[a][b] = sum;
                }
            }
            for a in 0..8 {
                for b in 0..8 {
                    let mut sum = 0.0;
                    for c in 0..8 {
                        sum += w[c][a] * t[c][b];
                    }
                    out[(3 * a + p) * 24 + 3 * b + q] += scale * sum;
                }
            }
        }
    }
}

impl<'a> Hierarchy<'a> {
    /// The hierarchy of the moduli `modulus` (one per voxel) on `grid`,
    /// halved `halvings[d]` times along axis `d`.
    pub fn new(
        grid: &VoxelGrid,
        halvings: [usize; 3],
        k0: &'a HexMatrix,
        modulus: &'a [f64],
        supports: &'a NodeSupports,
        held_scale: f64,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let threads = thread_count();
        let depth = halvings.into_iter().max().unwrap_or(0);
        let mut levels = Vec::with_capacity(depth + 1);
        let mut cells = grid.cells;
        for level in 0..=depth {
            let factor: [usize; 3] =
                std::array::from_fn(|d| if level < halvings[d] { 2 } else { 1 });
            levels.push(Level {
                cells,
                factor,
                op: Op::Fine,
                diagonal: Vec::new(),
                omega: 1.0,
            });
            cells = std::array::from_fn(|d| cells[d] / factor[d]);
        }
        let mut hierarchy = Self {
            k0,
            modulus,
            supports,
            held_scale,
            levels,
            coarsest: Coarsest::Iterate,
            threads,
        };
        for level in 1..hierarchy.levels.len() {
            control.check()?;
            let matrices = hierarchy.galerkin(level);
            hierarchy.levels[level].op = Op::Dense(matrices);
        }
        for level in 0..hierarchy.levels.len() {
            control.check()?;
            hierarchy.levels[level].diagonal = hierarchy.diagonal(level);
            hierarchy.levels[level].omega = hierarchy.jacobi_weight(level);
        }
        hierarchy.coarsest = hierarchy.factor_coarsest();
        Ok(hierarchy)
    }

    /// The number of levels.
    pub fn depth(&self) -> usize {
        self.levels.len()
    }

    /// The matrix entry `(r, c)` of voxel `cell` on `level` (the finest:
    /// the projected reference voxel times the modulus).
    fn fine_entry(&self, cell: usize, nodes: &[usize; 8], r: usize, c: usize) -> f64 {
        let e = self.modulus[cell];
        let (ra, rp) = (r / 3, r % 3);
        let (ca, cq) = (c / 3, c % 3);
        let pr = self.supports.of(nodes[ra]);
        let pc = self.supports.of(nodes[ca]);
        if pr.is_none() && pc.is_none() {
            return e * self.k0[r][c];
        }
        // (P K P)_{rc} = Σ_{i,j} P_r[rp][i] K[3ra+i][3ca+j] P_c[j][cq].
        let mut sum = 0.0;
        for i in 0..3 {
            let left = pr.map_or(if i == rp { 1.0 } else { 0.0 }, |p| p[rp][i]);
            if left == 0.0 {
                continue;
            }
            for j in 0..3 {
                let right = pc.map_or(if j == cq { 1.0 } else { 0.0 }, |p| p[j][cq]);
                if right != 0.0 {
                    sum += left * self.k0[3 * ra + i][3 * ca + j] * right;
                }
            }
        }
        e * sum
    }

    /// The Galerkin matrices of `level` (≥ 1) from the level above.
    fn galerkin(&self, level: usize) -> Vec<Dense> {
        let fine = &self.levels[level - 1];
        let coarse_cells = self.levels[level].cells;
        let factor = fine.factor;
        let fine_grid = fine.grid();
        let coarse_grid = self.levels[level].grid();
        let offsets: Vec<[usize; 3]> = (0..factor[2])
            .flat_map(|k| (0..factor[1]).flat_map(move |j| (0..factor[0]).map(move |i| [i, j, k])))
            .collect();
        let weights: Vec<[[f64; 8]; 8]> =
            offsets.iter().map(|&o| child_weights(factor, o)).collect();
        // The finest level's clean children: the reference voxel's
        // Galerkin matrix per offset, scaled by the modulus.
        let clean: Vec<Dense> = if level == 1 {
            weights
                .iter()
                .map(|w| {
                    let mut out = [0.0; 576];
                    add_galerkin(&mut out, &|r, c| self.k0[r][c], w, 1.0);
                    out
                })
                .collect()
        } else {
            Vec::new()
        };
        let count = coarse_cells[0] * coarse_cells[1] * coarse_cells[2];
        let build = |index: usize| -> Dense {
            let coarse = coarse_grid.cell_coords(index);
            let mut out = [0.0; 576];
            for (o, w) in offsets.iter().zip(&weights) {
                let child: [usize; 3] = std::array::from_fn(|d| coarse[d] * factor[d] + o[d]);
                let child_index = fine_grid.cell_index(child);
                match &fine.op {
                    Op::Fine => {
                        let nodes = fine_grid.cell_nodes(child);
                        let held = nodes.iter().any(|&n| self.supports.index[n] != u32::MAX);
                        if held {
                            add_galerkin(
                                &mut out,
                                &|r, c| self.fine_entry(child_index, &nodes, r, c),
                                w,
                                1.0,
                            );
                        } else {
                            let e = self.modulus[child_index];
                            let g = &clean[offsets.iter().position(|x| x == o).unwrap_or(0)];
                            for (value, add) in out.iter_mut().zip(g.iter()) {
                                *value += e * add;
                            }
                        }
                    }
                    Op::Dense(matrices) => {
                        let m = &matrices[child_index];
                        add_galerkin(&mut out, &|r, c| m[r * 24 + c], w, 1.0);
                    }
                }
            }
            out
        };
        let mut matrices = vec![[0.0; 576]; count];
        let threads = if count < 512 { 1 } else { self.threads };
        let per = count.div_ceil(threads.max(1)).max(1);
        std::thread::scope(|scope| {
            for (t, chunk) in matrices.chunks_mut(per).enumerate() {
                let build = &build;
                scope.spawn(move || {
                    for (i, m) in chunk.iter_mut().enumerate() {
                        *m = build(t * per + i);
                    }
                });
            }
        });
        // The held part s (I − P) of each held fine node, given to the
        // coarse voxel holding the node.
        if level == 1 {
            for (p, &node) in self.supports.free.iter().zip(&self.supports.nodes) {
                let ijk = fine_grid.node_coords(node);
                let owner: [usize; 3] =
                    std::array::from_fn(|d| (ijk[d] / factor[d]).min(coarse_cells[d] - 1));
                let t: [f64; 3] = std::array::from_fn(|d| {
                    (ijk[d] - owner[d] * factor[d]) as f64 / factor[d] as f64
                });
                let v: [f64; 8] = std::array::from_fn(|b| {
                    let c = corner(b);
                    (0..3)
                        .map(|d| if c[d] == 1 { t[d] } else { 1.0 - t[d] })
                        .product()
                });
                let m = &mut matrices[coarse_grid.cell_index(owner)];
                for a in 0..8 {
                    for b in 0..8 {
                        let vv = v[a] * v[b] * self.held_scale;
                        if vv == 0.0 {
                            continue;
                        }
                        for r in 0..3 {
                            for c in 0..3 {
                                let identity = if r == c { 1.0 } else { 0.0 };
                                m[(3 * a + r) * 24 + 3 * b + c] += vv * (identity - p[r][c]);
                            }
                        }
                    }
                }
            }
        }
        matrices
    }

    /// The inverses of the nodes' diagonal blocks on `level`.
    fn diagonal(&self, level: usize) -> Vec<[[f64; 3]; 3]> {
        let lv = &self.levels[level];
        let grid = lv.grid();
        let nodes = grid.node_count();
        (0..nodes)
            .map(|n| {
                let ijk = grid.node_coords(n);
                let mut block = [[0.0; 3]; 3];
                for (cell, a) in around(lv.cells, ijk) {
                    for r in 0..3 {
                        for c in 0..3 {
                            block[r][c] += match &lv.op {
                                Op::Fine => self.modulus[cell] * self.k0[3 * a + r][3 * a + c],
                                Op::Dense(m) => m[cell][(3 * a + r) * 24 + 3 * a + c],
                            };
                        }
                    }
                }
                if level == 0
                    && let Some(p) = self.supports.of(n)
                {
                    // P D P + s (I − P).
                    let mut projected = [[0.0; 3]; 3];
                    for r in 0..3 {
                        for c in 0..3 {
                            let mut sum = 0.0;
                            for i in 0..3 {
                                for j in 0..3 {
                                    sum += p[r][i] * block[i][j] * p[j][c];
                                }
                            }
                            let identity = if r == c { 1.0 } else { 0.0 };
                            projected[r][c] = sum + self.held_scale * (identity - p[r][c]);
                        }
                    }
                    block = projected;
                }
                match inverse3(block) {
                    Some((inverse, det)) if det > 0.0 => inverse,
                    _ => {
                        let scale = (block[0][0].abs() + block[1][1].abs() + block[2][2].abs())
                            .max(f64::MIN_POSITIVE);
                        let mut inverse = [[0.0; 3]; 3];
                        for (r, row) in inverse.iter_mut().enumerate() {
                            row[r] = 3.0 / scale;
                        }
                        inverse
                    }
                }
            })
            .collect()
    }

    /// `y = A x` on `level`.
    fn apply(&self, level: usize, x: &[f64], y: &mut [f64]) {
        let lv = &self.levels[level];
        let grid = lv.grid();
        let cells = lv.cells;
        let fine = level == 0;
        let row = |n: usize| -> [f64; 3] {
            let ijk = grid.node_coords(n);
            let mut out = [0.0; 3];
            for (cell, a) in around(cells, ijk) {
                let nodes = grid.cell_nodes(grid.cell_coords(cell));
                let mut xe = [0.0; 24];
                for (b, &m) in nodes.iter().enumerate() {
                    let mut v = [x[3 * m], x[3 * m + 1], x[3 * m + 2]];
                    if fine && let Some(p) = self.supports.of(m) {
                        v = mul3(p, v);
                    }
                    xe[3 * b..3 * b + 3].copy_from_slice(&v);
                }
                match &lv.op {
                    Op::Fine => {
                        let e = self.modulus[cell];
                        for r in 0..3 {
                            let k = &self.k0[3 * a + r];
                            let mut sum = 0.0;
                            for c in 0..24 {
                                sum += k[c] * xe[c];
                            }
                            out[r] += e * sum;
                        }
                    }
                    Op::Dense(matrices) => {
                        let m = &matrices[cell];
                        for r in 0..3 {
                            let start = (3 * a + r) * 24;
                            let mut sum = 0.0;
                            for c in 0..24 {
                                sum += m[start + c] * xe[c];
                            }
                            out[r] += sum;
                        }
                    }
                }
            }
            if fine && let Some(p) = self.supports.of(n) {
                let xn = [x[3 * n], x[3 * n + 1], x[3 * n + 2]];
                let px = mul3(p, xn);
                let py = mul3(p, out);
                out = std::array::from_fn(|r| py[r] + self.held_scale * (xn[r] - px[r]));
            }
            out
        };
        for_nodes(y, self.threads, &row);
    }

    /// The Jacobi weight of `level`: `4 / (3 · 1.2 · λ)` with `λ` the
    /// largest eigenvalue of `D⁻¹ A` by fifteen power iterations.
    fn jacobi_weight(&self, level: usize) -> f64 {
        let n = self.levels[level].grid().node_count() * 3;
        // A start with every component, the same each time.
        let mut v: Vec<f64> = (0..n)
            .map(|i| 1.0 + 0.5 * ((i as f64) * 0.618_033_988_7).fract())
            .collect();
        let mut w = vec![0.0; n];
        let mut lambda: f64 = 1.0;
        for _ in 0..15 {
            let norm = dot(&v, &v).sqrt();
            if norm == 0.0 || !norm.is_finite() {
                break;
            }
            v.iter_mut().for_each(|x| *x /= norm);
            self.apply(level, &v, &mut w);
            self.scale_by_diagonal(level, &mut w);
            lambda = dot(&w, &w).sqrt();
            std::mem::swap(&mut v, &mut w);
        }
        if lambda.is_finite() && lambda > 0.0 {
            4.0 / (3.0 * 1.2 * lambda)
        } else {
            0.5
        }
    }

    /// `v ← D⁻¹ v` on `level`.
    fn scale_by_diagonal(&self, level: usize, v: &mut [f64]) {
        let blocks = &self.levels[level].diagonal;
        for (block, x) in blocks.iter().zip(v.as_chunks_mut::<3>().0.iter_mut()) {
            *x = mul3(block, *x);
        }
    }

    /// The coarsest level factorised when it is small enough.
    fn factor_coarsest(&self) -> Coarsest {
        let last = self.levels.len() - 1;
        let lv = &self.levels[last];
        let grid = lv.grid();
        let n = grid.node_count() * 3;
        let (position, bw) = band_order(lv.cells);
        if last == 0 || n as f64 * (bw * bw) as f64 > BAND_WORK {
            return Coarsest::Iterate;
        }
        let Op::Dense(matrices) = &lv.op else {
            return Coarsest::Iterate;
        };
        let width = bw + 1;
        let at = |i: usize, j: usize| i * width + j + bw - i;
        let mut l = vec![0.0; n * width];
        for (cell, m) in matrices.iter().enumerate() {
            let nodes = grid.cell_nodes(grid.cell_coords(cell));
            for r in 0..24 {
                let row = 3 * position[nodes[r / 3]] + r % 3;
                for c in 0..24 {
                    let col = 3 * position[nodes[c / 3]] + c % 3;
                    if col <= row {
                        l[at(row, col)] += m[r * 24 + c];
                    }
                }
            }
        }
        // Cholesky in the band, row by row; a pivot lost to rounding marks
        // an unknown nothing holds (left at 0).
        for i in 0..n {
            let first = i.saturating_sub(bw);
            for j in first..=i {
                let start = first.max(j.saturating_sub(bw));
                let mut s = l[at(i, j)];
                for k in start..j {
                    s -= l[at(i, k)] * l[at(j, k)];
                }
                if j < i {
                    let pivot = l[at(j, j)];
                    l[at(i, j)] = if pivot == 0.0 { 0.0 } else { s / pivot };
                } else {
                    let original = l[at(i, i)].abs().max(f64::MIN_POSITIVE);
                    l[at(i, i)] = if s.is_nan() || s <= 1e-13 * original {
                        0.0
                    } else {
                        s.sqrt()
                    };
                }
            }
        }
        Coarsest::Factor { n, bw, position, l }
    }

    /// Solves the coarsest level.
    fn solve_coarsest(&self, b: &[f64], x: &mut [f64]) {
        let last = self.levels.len() - 1;
        match &self.coarsest {
            Coarsest::Factor { n, bw, position, l } => {
                let (n, bw) = (*n, *bw);
                let width = bw + 1;
                let at = |i: usize, j: usize| i * width + j + bw - i;
                // The right-hand side in the band's order.
                let mut y = vec![0.0; n];
                for (node, &p) in position.iter().enumerate() {
                    y[3 * p..3 * p + 3].copy_from_slice(&b[3 * node..3 * node + 3]);
                }
                // L z = y, then Lᵀ w = z, in place.
                for i in 0..n {
                    let pivot = l[at(i, i)];
                    if pivot == 0.0 {
                        y[i] = 0.0;
                        continue;
                    }
                    let mut s = y[i];
                    for k in i.saturating_sub(bw)..i {
                        s -= l[at(i, k)] * y[k];
                    }
                    y[i] = s / pivot;
                }
                for i in (0..n).rev() {
                    let pivot = l[at(i, i)];
                    if pivot == 0.0 {
                        y[i] = 0.0;
                        continue;
                    }
                    let mut s = y[i];
                    for k in i + 1..(i + bw + 1).min(n) {
                        s -= l[at(k, i)] * y[k];
                    }
                    y[i] = s / pivot;
                }
                for (node, &p) in position.iter().enumerate() {
                    x[3 * node..3 * node + 3].copy_from_slice(&y[3 * p..3 * p + 3]);
                }
            }
            Coarsest::Iterate => {
                // Jacobi-preconditioned CG to a relative residual of 1e-4.
                let n = b.len();
                x.iter_mut().for_each(|v| *v = 0.0);
                let norm_b = dot(b, b).sqrt();
                if norm_b == 0.0 {
                    return;
                }
                let mut r = b.to_vec();
                let mut z = r.clone();
                self.scale_by_diagonal(last, &mut z);
                let mut p = z.clone();
                let mut q = vec![0.0; n];
                let mut rz = dot(&r, &z);
                for _ in 0..200 {
                    self.apply(last, &p, &mut q);
                    let pq = dot(&p, &q);
                    if pq.is_nan() || pq <= 0.0 {
                        break;
                    }
                    let alpha = rz / pq;
                    axpy(x, alpha, &p);
                    axpy(&mut r, -alpha, &q);
                    if dot(&r, &r).sqrt() <= 1e-4 * norm_b {
                        break;
                    }
                    z.copy_from_slice(&r);
                    self.scale_by_diagonal(last, &mut z);
                    let rz_new = dot(&r, &z);
                    let beta = rz_new / rz;
                    rz = rz_new;
                    for (pi, zi) in p.iter_mut().zip(&z) {
                        *pi = zi + beta * *pi;
                    }
                }
            }
        }
    }

    /// `x ← x + ω D⁻¹ (b − A x)`.
    fn smooth(&self, level: usize, b: &[f64], x: &mut [f64], work: &mut [f64]) {
        self.apply(level, x, work);
        for (w, bi) in work.iter_mut().zip(b) {
            *w = bi - *w;
        }
        self.scale_by_diagonal(level, work);
        let omega = self.levels[level].omega;
        axpy(x, omega, work);
    }

    /// One V-cycle from zero: `x ≈ A⁻¹ b` on `level`.
    fn vcycle(&self, level: usize, b: &[f64], x: &mut [f64]) {
        if level + 1 == self.levels.len() {
            self.solve_coarsest(b, x);
            return;
        }
        let n = b.len();
        let mut work = vec![0.0; n];
        // The first sweep from zero needs no product.
        x.copy_from_slice(b);
        self.scale_by_diagonal(level, x);
        let omega = self.levels[level].omega;
        x.iter_mut().for_each(|v| *v *= omega);
        self.smooth(level, b, x, &mut work);
        // The residual to the coarser level.
        self.apply(level, x, &mut work);
        for (w, bi) in work.iter_mut().zip(b) {
            *w = bi - *w;
        }
        let coarse_n = self.levels[level + 1].grid().node_count() * 3;
        let mut rc = vec![0.0; coarse_n];
        self.restrict(level, &work, &mut rc);
        let mut xc = vec![0.0; coarse_n];
        self.vcycle(level + 1, &rc, &mut xc);
        self.prolong_add(level, &xc, x);
        self.smooth(level, b, x, &mut work);
        self.smooth(level, b, x, &mut work);
    }

    /// The fine nodes (with weights) of coarse index `i` along an axis.
    fn fine_of(i: usize, factor: usize, fine_nodes: usize) -> [(usize, f64); 3] {
        let none = (usize::MAX, 0.0);
        if factor == 1 {
            return [(i, 1.0), none, none];
        }
        let centre = 2 * i;
        [
            (centre, 1.0),
            if centre >= 1 { (centre - 1, 0.5) } else { none },
            if centre + 1 < fine_nodes {
                (centre + 1, 0.5)
            } else {
                none
            },
        ]
    }

    /// `rc = Πᵀ r` from `level` to `level + 1`.
    fn restrict(&self, level: usize, r: &[f64], rc: &mut [f64]) {
        let fine = self.levels[level].grid();
        let coarse = self.levels[level + 1].grid();
        let factor = self.levels[level].factor;
        let fine_dims = fine.node_dims();
        let row = |n: usize| -> [f64; 3] {
            let ijk = coarse.node_coords(n);
            let per: [[(usize, f64); 3]; 3] =
                std::array::from_fn(|d| Self::fine_of(ijk[d], factor[d], fine_dims[d]));
            let mut out = [0.0; 3];
            for &(k, wk) in &per[2] {
                if wk == 0.0 {
                    continue;
                }
                for &(j, wj) in &per[1] {
                    if wj == 0.0 {
                        continue;
                    }
                    for &(i, wi) in &per[0] {
                        if wi == 0.0 {
                            continue;
                        }
                        let m = fine.node_index([i, j, k]);
                        let w = wi * wj * wk;
                        for c in 0..3 {
                            out[c] += w * r[3 * m + c];
                        }
                    }
                }
            }
            out
        };
        for_nodes(rc, self.threads, &row);
    }

    /// `x += Π xc` from `level + 1` to `level`.
    fn prolong_add(&self, level: usize, xc: &[f64], x: &mut [f64]) {
        let fine = self.levels[level].grid();
        let coarse = self.levels[level + 1].grid();
        let factor = self.levels[level].factor;
        let coarse_dims = coarse.node_dims();
        let mut add = vec![0.0; x.len()];
        let row = |n: usize| -> [f64; 3] {
            let ijk = fine.node_coords(n);
            let per: [[(usize, f64); 2]; 3] = std::array::from_fn(|d| {
                let i = ijk[d];
                if factor[d] == 1 {
                    [(i, 1.0), (usize::MAX, 0.0)]
                } else if i.is_multiple_of(2) {
                    [(i / 2, 1.0), (usize::MAX, 0.0)]
                } else if i.div_ceil(2) < coarse_dims[d] {
                    [((i - 1) / 2, 0.5), (i.div_ceil(2), 0.5)]
                } else {
                    [((i - 1) / 2, 1.0), (usize::MAX, 0.0)]
                }
            });
            let mut out = [0.0; 3];
            for &(k, wk) in &per[2] {
                if wk == 0.0 {
                    continue;
                }
                for &(j, wj) in &per[1] {
                    if wj == 0.0 {
                        continue;
                    }
                    for &(i, wi) in &per[0] {
                        if wi == 0.0 {
                            continue;
                        }
                        let m = coarse.node_index([i, j, k]);
                        let w = wi * wj * wk;
                        for c in 0..3 {
                            out[c] += w * xc[3 * m + c];
                        }
                    }
                }
            }
            out
        };
        for_nodes(&mut add, self.threads, &row);
        axpy(x, 1.0, &add);
    }

    /// `y = A x` on the finest level.
    pub fn multiply(&self, x: &[f64], y: &mut [f64]) {
        self.apply(0, x, y);
    }

    /// Solves `A x = b` on the finest level from the start `x` to the
    /// relative residual `tolerance` by flexible conjugate gradients with
    /// the V-cycle; the iterations taken. Stops with
    /// [`FeaError::NotConverged`] after `max_iterations`.
    pub fn solve(
        &self,
        b: &[f64],
        x: &mut [f64],
        tolerance: f64,
        max_iterations: usize,
        control: &Control,
    ) -> Result<usize, FeaError> {
        let n = b.len();
        let norm_b = dot(b, b).sqrt();
        if norm_b == 0.0 {
            x.iter_mut().for_each(|v| *v = 0.0);
            return Ok(0);
        }
        let mut r = vec![0.0; n];
        self.apply(0, x, &mut r);
        for (ri, bi) in r.iter_mut().zip(b) {
            *ri = bi - *ri;
        }
        let mut residual = dot(&r, &r).sqrt();
        if residual <= tolerance * norm_b {
            return Ok(0);
        }
        let mut z = vec![0.0; n];
        self.vcycle(0, &r, &mut z);
        let mut p = z.clone();
        let mut q = vec![0.0; n];
        let mut z_old = z.clone();
        let mut rz = dot(&r, &z);
        for iteration in 1..=max_iterations {
            control.check()?;
            self.apply(0, &p, &mut q);
            let pq = dot(&p, &q);
            if pq.is_nan() || pq <= 0.0 || !rz.is_finite() {
                return Err(FeaError::NotConverged {
                    iterations: iteration,
                    residual: residual / norm_b,
                });
            }
            let alpha = rz / pq;
            axpy(x, alpha, &p);
            axpy(&mut r, -alpha, &q);
            residual = dot(&r, &r).sqrt();
            if residual <= tolerance * norm_b {
                return Ok(iteration);
            }
            std::mem::swap(&mut z, &mut z_old);
            self.vcycle(0, &r, &mut z);
            // Polak–Ribière: rᵀ (z − z_old) / rz.
            let mut numerator = 0.0;
            let mut rz_new = 0.0;
            for i in 0..n {
                numerator += r[i] * (z[i] - z_old[i]);
                rz_new += r[i] * z[i];
            }
            let beta = (numerator / rz).max(0.0);
            rz = rz_new;
            for (pi, zi) in p.iter_mut().zip(&z) {
                *pi = zi + beta * *pi;
            }
        }
        Err(FeaError::NotConverged {
            iterations: max_iterations,
            residual: residual / norm_b,
        })
    }
}

pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn axpy(y: &mut [f64], alpha: f64, x: &[f64]) {
    for (yi, xi) in y.iter_mut().zip(x) {
        *yi += alpha * xi;
    }
}
