// SPDX-License-Identifier: MIT
//! The voxel grid's linear solver (mitcad#1335 section 13, mitcad#3281):
//! conjugate gradients preconditioned by a geometric multigrid V-cycle,
//! matrix-free on the voxels, started from the previous solution.
//!
//! - **The operator** on the finest level is never assembled: each voxel
//!   adds its part to its eight nodes, its 24×24 matrix being the
//!   reference voxel's scaled by the voxel's modulus (`operator.rs`).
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
//!   The grid is halved only until a level is cheap to factorise
//!   (Cholesky, [`halvings_to_factor`]): its exact solution in place of
//!   more levels, of which those of a long body, halved along it alone,
//!   smooth badly. A coarsest level too large for that is solved by
//!   Jacobi-preconditioned conjugate gradients to a fixed tolerance, which
//!   is why the outer iteration is the flexible variant (Polak–Ribière's β;
//!   Notay, "Flexible conjugate gradients", 2000).
//! - **Smoothing** is a polynomial of degree two of `D⁻¹ A` (`D` each
//!   node's 3×3 diagonal block), the Chebyshev polynomial of the fourth
//!   kind over the eigenvalues up to `λ`, the best of its degree for a
//!   V-cycle (Lottes, "Optimal polynomial smoothers for multigrid
//!   V-cycles", 2023): the work of two damped Jacobi sweeps, half as much
//!   again off the smooth errors. The same one before and after the coarse
//!   correction, so the V-cycle is symmetric and positive definite (Amir,
//!   Aage and Lazarov, "On multigrid-CG for efficient topology
//!   optimization", 2014). `λ`, the largest eigenvalue, is estimated by
//!   power iteration with a margin; from one design to the next the
//!   iteration goes on from where it was ([`Roughest`]).
//! - **The start** of a design's solution is the best combination of the
//!   last designs' ([`Hierarchy::start`]).

use super::band::Band;
use super::grid::VoxelGrid;
use super::hex::{HexMatrix, HexModes, corner};
use super::operator::{for_lines, multiply_dense, multiply_scaled, workers};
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
pub(super) type Dense = [f64; 576];

/// The free directions of a voxel's corners (none: all of them).
type Held = [Option<[[f64; 3]; 3]>; 8];

/// The voxel matrix with its corners' held directions taken out, `P K P`.
fn held_matrix(k: &Dense, free: &Held) -> Dense {
    let mut m = *k;
    for (a, p) in free.iter().enumerate() {
        let Some(p) = p else {
            continue;
        };
        for c in 0..24 {
            let v = mul3(p, std::array::from_fn(|r| m[(3 * a + r) * 24 + c]));
            for r in 0..3 {
                m[(3 * a + r) * 24 + c] = v[r];
            }
        }
        // P is symmetric.
        for row in m.as_chunks_mut::<24>().0 {
            let v = mul3(p, std::array::from_fn(|c| row[3 * a + c]));
            row[3 * a..3 * a + 3].copy_from_slice(&v);
        }
    }
    m
}

/// The coarsest level is factorised when its banded Cholesky takes at most
/// this many multiplications (`n · bw²`).
const BAND_WORK: f64 = 2e8;
/// A grid is halved until its coarsest level's factor takes at most this
/// many multiplications (`n · bw²`, twice what it does take) per voxel of
/// the finest level: that of about eight V-cycles' products there, fewer
/// than a design's solution needs.
const FACTOR_WORK_PER_VOXEL: f64 = 16e3;

/// The width in unknowns of the band of a level of `cells` voxels, its
/// nodes numbered as [`band_order`] does: a voxel's nodes lie within one
/// step along every axis.
fn band_width(cells: [usize; 3]) -> usize {
    let mut dims = cells.map(|c| c + 1);
    dims.sort_unstable();
    3 * (1 + dims[0] + dims[0] * dims[1]) + 2
}

/// The multiplications of a level's factor, `n · bw²`.
fn band_work(cells: [usize; 3]) -> f64 {
    let nodes: usize = cells.iter().map(|c| c + 1).product();
    (3 * nodes) as f64 * (band_width(cells) as f64).powi(2)
}

/// The halvings the multigrid of a grid of `cells` voxels is worth, of the
/// `halvings` it can take: no more once a level is cheap to factorise
/// (mitcad#6868). The coarse correction is then exact, so the V-cycle is no
/// worse than with more levels below it, and usually better: a grid whose
/// short axes have run out is halved on along the longest one alone, where
/// the ever longer voxels are coupled least and the smoother leaves the
/// errors the next level cannot hold.
pub fn halvings_to_factor(cells: [usize; 3], halvings: [usize; 3]) -> [usize; 3] {
    let voxels: usize = cells.iter().product();
    let most = BAND_WORK.min(FACTOR_WORK_PER_VOXEL * voxels as f64);
    let depth = halvings.into_iter().max().unwrap_or(0);
    (1..=depth)
        .map(|level| halvings.map(|h| h.min(level)))
        .find(|taken| band_work(std::array::from_fn(|d| cells[d] >> taken[d])) <= most)
        .unwrap_or(halvings)
}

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
    (position, band_width(cells))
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
    /// The largest eigenvalue of `D⁻¹ A`, with a margin.
    largest: f64,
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
    /// The banded Cholesky factor, the nodes in the order `position`; an
    /// unknown nothing holds is left at 0.
    Factor { position: Vec<usize>, band: Band },
    /// Too large to factorise: conjugate gradients on the level.
    Iterate,
}

/// The vector each level's operator makes largest beside its diagonal, as a
/// hierarchy's power iterations left it: the next design's, whose moduli
/// differ a little, start from it and need a third of the steps
/// (mitcad#6549). None yet: from a vector of every component.
#[derive(Default)]
pub struct Roughest(Vec<Vec<f64>>);

impl Roughest {
    fn of_level(&mut self, level: usize) -> &mut Vec<f64> {
        if self.0.len() <= level {
            self.0.resize(level + 1, Vec::new());
        }
        &mut self.0[level]
    }
}

/// The solutions of the designs before the last one, the latest first
/// (mitcad#6868): [`Hierarchy::start`] combines them.
#[derive(Clone, Debug, Default)]
pub struct Earlier(Vec<Vec<f64>>);

/// How many of them are kept.
const EARLIER: usize = 2;

/// The multigrid hierarchy of one design (one set of voxel moduli).
pub struct Hierarchy<'a> {
    k0: &'a HexMatrix,
    modes: HexModes,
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
    // The finest level's vectors: the solution of each case and the last
    // designs', the right-hand side, the iteration's and the smoother's
    // eight vectors, the product's and the roughest one, the moduli and
    // design arrays (about twelve numbers per voxel).
    total += nodes(cells) * 3 * 8 * (12 + (2 + EARLIER as u64) * cases as u64);
    total += grid.cell_count() as u64 * 8 * 12;
    for level in 1..=halvings.into_iter().max().unwrap_or(0) {
        for d in 0..3 {
            if level <= halvings[d] {
                cells[d] /= 2;
            }
        }
        let count = (cells[0] * cells[1] * cells[2]) as u64;
        total += count * 576 * 8 + nodes(cells) * 3 * 8 * 9;
    }
    let n = nodes(cells) * 3;
    let bw = band_width(cells);
    if band_work(cells) <= BAND_WORK {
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

/// `Wᵀ M`, `W` the interpolation from the corners of a coarse voxel that
/// groups `factor` voxels per axis to those of its child at `offset`: an
/// axis after the other, along which the child's one corner is a coarse
/// corner and its other one lies midway between two.
fn gather_rows(m: &mut Dense, factor: [usize; 3], offset: [usize; 3]) {
    let rows = m.as_chunks_mut::<24>().0;
    for d in 0..3 {
        if factor[d] == 1 {
            continue;
        }
        let bit = 1usize << d;
        for a in (0..8usize).filter(|a| a & bit == 0) {
            for r in 0..3 {
                let (i, j) = (3 * a + r, 3 * (a | bit) + r);
                let (low, high) = (rows[i], rows[j]);
                if offset[d] == 0 {
                    rows[i] = std::array::from_fn(|c| low[c] + 0.5 * high[c]);
                    rows[j] = high.map(|v| 0.5 * v);
                } else {
                    rows[i] = low.map(|v| 0.5 * v);
                    rows[j] = std::array::from_fn(|c| 0.5 * low[c] + high[c]);
                }
            }
        }
    }
}

/// `Wᵀ M W` of a symmetric `M` (see [`gather_rows`]): the rows gathered,
/// then those of the transposed.
fn gathered(m: &Dense, factor: [usize; 3], offset: [usize; 3]) -> Dense {
    let mut out = *m;
    gather_rows(&mut out, factor, offset);
    for r in 0..24 {
        for c in r + 1..24 {
            out.swap(24 * r + c, 24 * c + r);
        }
    }
    gather_rows(&mut out, factor, offset);
    out
}

/// The coarse voxels worth a thread when their matrices are made.
const MATRICES_PER_THREAD: usize = 512;

/// The fine nodes (with weights) of coarse index `i` along an axis.
fn fine_of(i: usize, factor: usize, fine_nodes: usize) -> [(usize, f64); 3] {
    let none = (0, 0.0);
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

/// The coarse nodes (with weights) fine index `i` lies between along an
/// axis.
fn coarse_of(i: usize, factor: usize) -> [(usize, f64); 2] {
    if factor == 1 {
        [(i, 1.0), (0, 0.0)]
    } else if i.is_multiple_of(2) {
        [(i / 2, 1.0), (0, 0.0)]
    } else {
        [(i / 2, 0.5), (i / 2 + 1, 0.5)]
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
        let mut roughest = Roughest::default();
        Self::following(
            grid,
            halvings,
            k0,
            modulus,
            supports,
            held_scale,
            &mut roughest,
            control,
        )
    }

    /// The same in a row of designs on one grid: `roughest` is the last
    /// one's, and becomes this one's.
    #[allow(clippy::too_many_arguments)]
    pub fn following(
        grid: &VoxelGrid,
        halvings: [usize; 3],
        k0: &'a HexMatrix,
        modulus: &'a [f64],
        supports: &'a NodeSupports,
        held_scale: f64,
        roughest: &mut Roughest,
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
                largest: 1.0,
            });
            cells = std::array::from_fn(|d| cells[d] / factor[d]);
        }
        let mut hierarchy = Self {
            k0,
            modes: HexModes::of(k0),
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
        control.check()?;
        hierarchy.coarsest = hierarchy.factor_coarsest();
        // A factorised level is not smoothed.
        let smoothed = match hierarchy.coarsest {
            Coarsest::Factor { .. } => hierarchy.levels.len() - 1,
            Coarsest::Iterate => hierarchy.levels.len(),
        };
        for level in 0..smoothed {
            control.check()?;
            hierarchy.levels[level].diagonal = hierarchy.diagonal(level);
            let largest = hierarchy.largest_eigenvalue(level, roughest.of_level(level));
            hierarchy.levels[level].largest = largest;
        }
        Ok(hierarchy)
    }

    /// The number of levels.
    pub fn depth(&self) -> usize {
        self.levels.len()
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
        // The finest level's children are the reference voxel's Galerkin
        // matrix of their offset, scaled by their modulus: without held
        // corners one for all, with them one per pattern of supports. The
        // pattern met last at each offset is kept, as neighbours mostly
        // have the same (every voxel of a face that slides).
        let reference: Dense = std::array::from_fn(|i| self.k0[i / 24][i % 24]);
        let clean: Vec<Dense> = if level == 1 {
            offsets
                .iter()
                .map(|&o| gathered(&reference, factor, o))
                .collect()
        } else {
            Vec::new()
        };
        let count = coarse_cells[0] * coarse_cells[1] * coarse_cells[2];
        let build = |index: usize, last: &mut [Option<(Held, Dense)>]| -> Dense {
            let coarse = coarse_grid.cell_coords(index);
            let mut out = [0.0; 576];
            for (n, o) in offsets.iter().enumerate() {
                let child: [usize; 3] = std::array::from_fn(|d| coarse[d] * factor[d] + o[d]);
                let child_index = fine_grid.cell_index(child);
                match &fine.op {
                    Op::Fine => {
                        let free: Held = fine_grid
                            .cell_nodes(child)
                            .map(|node| self.supports.of(node).copied());
                        let matrix = if free.iter().all(Option::is_none) {
                            &clean[n]
                        } else {
                            if last[n].as_ref().is_none_or(|(of, _)| *of != free) {
                                let held = held_matrix(&reference, &free);
                                last[n] = Some((free, gathered(&held, factor, *o)));
                            }
                            match &last[n] {
                                Some((_, held)) => held,
                                None => &clean[n],
                            }
                        };
                        let e = self.modulus[child_index];
                        for (value, add) in out.iter_mut().zip(matrix) {
                            *value += e * add;
                        }
                    }
                    Op::Dense(matrices) => {
                        let matrix = gathered(&matrices[child_index], factor, *o);
                        for (value, add) in out.iter_mut().zip(&matrix) {
                            *value += add;
                        }
                    }
                }
            }
            out
        };
        let mut matrices = vec![[0.0; 576]; count];
        let fill = |first: usize, part: &mut [Dense]| {
            let mut last: Vec<Option<(Held, Dense)>> = vec![None; offsets.len()];
            for (i, m) in part.iter_mut().enumerate() {
                *m = build(first + i, &mut last);
            }
        };
        let threads = workers(self.threads, count, MATRICES_PER_THREAD);
        if threads == 1 {
            fill(0, &mut matrices);
        } else {
            let per = count.div_ceil(threads);
            std::thread::scope(|scope| {
                for (t, part) in matrices.chunks_mut(per).enumerate() {
                    let fill = &fill;
                    scope.spawn(move || fill(t * per, part));
                }
            });
        }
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
        let mut blocks = vec![[[0.0; 3]; 3]; grid.node_count()];
        for cell in 0..grid.cell_count() {
            for (a, node) in grid
                .cell_nodes(grid.cell_coords(cell))
                .into_iter()
                .enumerate()
            {
                for (r, row) in blocks[node].iter_mut().enumerate() {
                    for (c, value) in row.iter_mut().enumerate() {
                        *value += match &lv.op {
                            Op::Fine => self.modulus[cell] * self.k0[3 * a + r][3 * a + c],
                            Op::Dense(m) => m[cell][(3 * a + r) * 24 + 3 * a + c],
                        };
                    }
                }
            }
        }
        blocks
            .into_iter()
            .enumerate()
            .map(|(n, mut block)| {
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
        match &lv.op {
            Op::Dense(matrices) => multiply_dense(lv.cells, matrices, self.threads, x, y),
            Op::Fine => {
                let fine = |x: &[f64], y: &mut [f64]| {
                    multiply_scaled(lv.cells, &self.modes, self.modulus, self.threads, x, y);
                };
                if self.supports.nodes.is_empty() {
                    fine(x, y);
                    return;
                }
                // P K P x + s (I − P) x.
                let mut free = x.to_vec();
                self.supports.project(&mut free);
                fine(&free, y);
                self.supports.project(y);
                for &node in &self.supports.nodes {
                    for i in 3 * node..3 * node + 3 {
                        y[i] += self.held_scale * (x[i] - free[i]);
                    }
                }
            }
        }
    }

    /// The largest eigenvalue of `D⁻¹ A` on `level` with a fifth's margin,
    /// by fifteen power iterations, or by five more from the last design's
    /// vector `v`, which becomes this one's.
    fn largest_eigenvalue(&self, level: usize, v: &mut Vec<f64>) -> f64 {
        let n = self.levels[level].grid().node_count() * 3;
        // A start with every component, the same each time.
        let every = |i: usize| 1.0 + 0.5 * ((i as f64) * 0.618_033_988_7).fract();
        let norm = dot(v, v).sqrt();
        let rounds = if v.len() == n && norm.is_finite() && norm > 0.0 {
            // A tenth of it beside the last vector: what has grown since
            // then, elsewhere in the design, is found as well.
            let share = 0.1 * norm / (n as f64).sqrt();
            for (i, x) in v.iter_mut().enumerate() {
                *x += share * every(i);
            }
            5
        } else {
            *v = (0..n).map(every).collect();
            15
        };
        let mut w = vec![0.0; n];
        let mut lambda: f64 = 1.0;
        for _ in 0..rounds {
            let norm = dot(v, v).sqrt();
            if norm == 0.0 || !norm.is_finite() {
                break;
            }
            v.iter_mut().for_each(|x| *x /= norm);
            self.apply(level, v, &mut w);
            self.scale_by_diagonal(level, &mut w);
            lambda = dot(&w, &w).sqrt();
            std::mem::swap(v, &mut w);
        }
        if lambda.is_finite() && lambda > 0.0 {
            1.2 * lambda
        } else {
            v.clear();
            8.0 / 3.0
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
        if last == 0 || band_work(lv.cells) > BAND_WORK {
            return Coarsest::Iterate;
        }
        let Op::Dense(matrices) = &lv.op else {
            return Coarsest::Iterate;
        };
        let mut band = Band::new(n, bw);
        for (cell, m) in matrices.iter().enumerate() {
            let nodes = grid.cell_nodes(grid.cell_coords(cell));
            for r in 0..24 {
                let row = 3 * position[nodes[r / 3]] + r % 3;
                for c in 0..24 {
                    let col = 3 * position[nodes[c / 3]] + c % 3;
                    if col <= row {
                        band.add(row, col, m[r * 24 + c]);
                    }
                }
            }
        }
        band.factorise();
        Coarsest::Factor { position, band }
    }

    /// Solves the coarsest level.
    fn solve_coarsest(&self, b: &[f64], x: &mut [f64]) {
        let last = self.levels.len() - 1;
        match &self.coarsest {
            Coarsest::Factor { position, band } => {
                // The right-hand side in the band's order.
                let mut y = vec![0.0; b.len()];
                for (node, &p) in position.iter().enumerate() {
                    y[3 * p..3 * p + 3].copy_from_slice(&b[3 * node..3 * node + 3]);
                }
                band.solve(&mut y);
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

    /// Smooths `x`, whose residual is `r`: the two steps of the fourth-kind
    /// Chebyshev iteration (Lottes 2023),
    /// `d₀ = 4/3 (λD)⁻¹ r₀`, `d₁ = 1/5 d₀ + 12/5 (λD)⁻¹ r₁`. Leaves the last
    /// step in `d` and the residual before it in `r`.
    fn smooth(&self, level: usize, r: &mut [f64], x: &mut [f64], d: &mut [f64], work: &mut [f64]) {
        let scale = 1.0 / self.levels[level].largest;
        d.copy_from_slice(r);
        self.scale_by_diagonal(level, d);
        for (d, x) in d.iter_mut().zip(x.iter_mut()) {
            *d *= 4.0 / 3.0 * scale;
            *x += *d;
        }
        self.apply(level, d, work);
        axpy(r, -1.0, work);
        work.copy_from_slice(r);
        self.scale_by_diagonal(level, work);
        for ((d, x), w) in d.iter_mut().zip(x.iter_mut()).zip(work.iter()) {
            *d = 0.2 * *d + 2.4 * scale * w;
            *x += *d;
        }
    }

    /// One V-cycle from zero: `x ≈ A⁻¹ b` on `level`.
    fn vcycle(&self, level: usize, b: &[f64], x: &mut [f64]) {
        if level + 1 == self.levels.len() {
            self.solve_coarsest(b, x);
            return;
        }
        let n = b.len();
        let mut r = b.to_vec();
        let mut d = vec![0.0; n];
        let mut work = vec![0.0; n];
        x.fill(0.0);
        self.smooth(level, &mut r, x, &mut d, &mut work);
        // The residual to the coarser level.
        self.apply(level, &d, &mut work);
        axpy(&mut r, -1.0, &work);
        let coarse_n = self.levels[level + 1].grid().node_count() * 3;
        let mut rc = vec![0.0; coarse_n];
        self.restrict(level, &r, &mut rc);
        let mut xc = vec![0.0; coarse_n];
        self.vcycle(level + 1, &rc, &mut xc);
        self.prolong_add(level, &xc, x);
        self.apply(level, x, &mut work);
        for ((r, b), w) in r.iter_mut().zip(b).zip(&work) {
            *r = b - w;
        }
        self.smooth(level, &mut r, x, &mut d, &mut work);
    }

    /// `rc = Πᵀ r` from `level` to `level + 1`: the lines of nodes around a
    /// coarse line summed, then the nodes along it.
    fn restrict(&self, level: usize, r: &[f64], rc: &mut [f64]) {
        let factor = self.levels[level].factor;
        let dims = self.levels[level].grid().node_dims();
        let coarse = self.levels[level + 1].grid().node_dims();
        let width = 3 * dims[0];
        for_lines(rc, 3 * coarse[0], r.len() / 3, self.threads, &|| {
            let mut sums = vec![0.0; width];
            move |line: usize, out: &mut [f64]| {
                sums.fill(0.0);
                for (k, wk) in fine_of(line / coarse[1], factor[2], dims[2]) {
                    for (j, wj) in fine_of(line % coarse[1], factor[1], dims[1]) {
                        let start = width * (j + dims[1] * k);
                        if wj * wk > 0.0 {
                            axpy(&mut sums, wj * wk, &r[start..start + width]);
                        }
                    }
                }
                if factor[0] == 1 {
                    out.copy_from_slice(&sums);
                    return;
                }
                let sums = sums.as_chunks::<3>().0;
                for (i, value) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    *value = sums[2 * i];
                    let before = (2 * i).checked_sub(1);
                    for side in [before, Some(2 * i + 1)].into_iter().flatten() {
                        if let Some(sum) = sums.get(side) {
                            axpy(value, 0.5, sum);
                        }
                    }
                }
            }
        });
    }

    /// `x += Π xc` from `level + 1` to `level`: the coarse lines a line of
    /// nodes lies between, then along it.
    fn prolong_add(&self, level: usize, xc: &[f64], x: &mut [f64]) {
        let factor = self.levels[level].factor;
        let dims = self.levels[level].grid().node_dims();
        let coarse = self.levels[level + 1].grid().node_dims();
        let width = 3 * coarse[0];
        let nodes = x.len() / 3;
        for_lines(x, 3 * dims[0], nodes, self.threads, &|| {
            let mut sums = vec![0.0; width];
            move |line: usize, out: &mut [f64]| {
                sums.fill(0.0);
                for (k, wk) in coarse_of(line / dims[1], factor[2]) {
                    for (j, wj) in coarse_of(line % dims[1], factor[1]) {
                        let start = width * (j + coarse[1] * k);
                        if wj * wk > 0.0 {
                            axpy(&mut sums, wj * wk, &xc[start..start + width]);
                        }
                    }
                }
                if factor[0] == 1 {
                    axpy(out, 1.0, &sums);
                    return;
                }
                let sums = sums.as_chunks::<3>().0;
                for (i, value) in out.as_chunks_mut::<3>().0.iter_mut().enumerate() {
                    if i.is_multiple_of(2) {
                        axpy(value, 1.0, &sums[i / 2]);
                    } else {
                        axpy(value, 0.5, &sums[i / 2]);
                        axpy(value, 0.5, &sums[i / 2 + 1]);
                    }
                }
            }
        });
    }

    /// `y = A x` on the finest level.
    pub fn multiply(&self, x: &[f64], y: &mut [f64]) {
        self.apply(0, x, y);
    }

    /// A start for [`Self::solve`] from the last designs' solutions
    /// (mitcad#6868): `x`, the last one's, becomes the combination of it and
    /// the `earlier` ones nearest to this design's solution in the energy
    /// norm (Fischer, "Projection techniques for iterative solution of
    /// Ax = b with successive right-hand sides", 1998), and joins them. The
    /// designs change little by little, so their solutions' steps foretell
    /// the next one. Never farther away than the last solution, which is
    /// one of the combinations. `b` has no held part, nor have they.
    pub fn start(&self, b: &[f64], x: &mut [f64], earlier: &mut Earlier) {
        if x.iter().all(|v| *v == 0.0) {
            return;
        }
        // The last solution and the steps that led to it.
        let mut directions = vec![x.to_vec()];
        earlier.0.insert(0, x.to_vec());
        for pair in earlier.0.windows(2) {
            let step = pair[0].iter().zip(&pair[1]).map(|(new, old)| new - old);
            directions.push(step.collect());
        }
        earlier.0.truncate(EARLIER);
        // Each made conjugate to those before it, and the energy lowered
        // along it.
        let mut done: Vec<(Vec<f64>, Vec<f64>, f64)> = Vec::new();
        let mut best = vec![0.0; x.len()];
        for mut direction in directions {
            let mut product = vec![0.0; x.len()];
            self.apply(0, &direction, &mut product);
            let whole = dot(&direction, &product);
            for (before, its_product, energy) in &done {
                let share = dot(&direction, its_product) / energy;
                axpy(&mut direction, -share, before);
                axpy(&mut product, -share, its_product);
            }
            let energy = dot(&direction, &product);
            // Next to nothing of its own: rounding would be left.
            if energy.is_nan() || energy <= 1e-10 * whole {
                continue;
            }
            axpy(&mut best, dot(&direction, b) / energy, &direction);
            done.push((direction, product, energy));
        }
        if !done.is_empty() {
            x.copy_from_slice(&best);
        }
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
            let rz_new = dot(&r, &z);
            let beta = ((rz_new - dot(&r, &z_old)) / rz).max(0.0);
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

/// `aᵀ b`, eight sums side by side.
#[inline(always)]
pub(crate) fn dot(a: &[f64], b: &[f64]) -> f64 {
    let (a, a_rest) = a.as_chunks::<8>();
    let (b, b_rest) = b.as_chunks::<8>();
    let mut sums = [0.0; 8];
    for (a, b) in a.iter().zip(b) {
        for ((sum, x), y) in sums.iter_mut().zip(a).zip(b) {
            *sum += x * y;
        }
    }
    let rest: f64 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    sums.iter().sum::<f64>() + rest
}

fn axpy(y: &mut [f64], alpha: f64, x: &[f64]) {
    for (yi, xi) in y.iter_mut().zip(x) {
        *yi += alpha * xi;
    }
}

#[cfg(test)]
mod tests {
    use super::super::hex;
    use super::*;

    fn sequence(count: usize, seed: f64) -> Vec<f64> {
        (0..count)
            .map(|i| ((i as f64 + seed) * 0.618_033_988_749_895).fract())
            .collect()
    }

    /// A grid with a sliding face, a fixed one, a node held obliquely and
    /// free voxels side by side.
    fn held_grid() -> (VoxelGrid, NodeSupports) {
        let grid = VoxelGrid {
            origin: [0.0; 3],
            size: 1.0,
            cells: [8, 4, 4],
        };
        let mut supports = NodeSupports::new(grid.node_count());
        for i in 0..=8 {
            for j in 0..=4 {
                supports.hold(grid.node_index([i, j, 0]), &[[0.0, 0.0, 1.0]]);
            }
        }
        for j in 0..=4 {
            for k in 0..=4 {
                supports.hold(
                    grid.node_index([0, j, k]),
                    &[[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                );
            }
        }
        let s = 0.5f64.sqrt();
        supports.hold(grid.node_index([5, 3, 4]), &[[s, 0.0, s]]);
        (grid, supports)
    }

    /// The V-cycle is symmetric and positive definite, as conjugate
    /// gradients need it: the smoother before and after the coarse
    /// correction is the same.
    #[test]
    fn the_v_cycle_is_symmetric_and_positive() {
        let (grid, supports) = held_grid();
        let modulus: Vec<f64> = sequence(grid.cell_count(), 0.3)
            .iter()
            .map(|v| 1e-3 + v * v * v)
            .collect();
        let k0 = hex::stiffness(1.0, 0.3);
        let hierarchy = Hierarchy::new(
            &grid,
            [2, 1, 2],
            &k0,
            &modulus,
            &supports,
            k0[0][0],
            &Control::none(),
        )
        .unwrap();
        let n = 3 * grid.node_count();
        let [a, b] = [0.2, 0.9]
            .map(|seed| -> Vec<f64> { sequence(n, seed).iter().map(|v| v - 0.5).collect() });
        let cycle = |v: &[f64]| {
            let mut out = vec![0.0; n];
            hierarchy.vcycle(0, v, &mut out);
            out
        };
        let (ma, mb) = (cycle(&a), cycle(&b));
        let (aa, bb) = (dot(&a, &ma), dot(&b, &mb));
        assert!(aa > 0.0 && bb > 0.0, "{aa} {bb}");
        let (ab, ba) = (dot(&a, &mb), dot(&b, &ma));
        assert!((ab - ba).abs() < 1e-10 * (aa * bb).sqrt(), "{ab} and {ba}");
    }

    /// The largest eigenvalue found from the last design's vector is the
    /// one found from the beginning, but for the estimates' own spread,
    /// also after the stiff voxels have changed places. (The smoother needs
    /// it no nearer: it converges to 1.25 times the value it is given.)
    #[test]
    fn the_estimates_go_on_from_design_to_design() {
        let (grid, supports) = held_grid();
        let k0 = hex::stiffness(1.0, 0.3);
        let mut roughest = Roughest::default();
        for seed in [0.3, 0.35, 0.7] {
            let modulus: Vec<f64> = sequence(grid.cell_count(), seed)
                .iter()
                .map(|v| 1e-6 + v * v * v)
                .collect();
            let scale = k0[0][0];
            let control = Control::none();
            let halvings = [2, 1, 2];
            let fresh =
                Hierarchy::new(&grid, halvings, &k0, &modulus, &supports, scale, &control).unwrap();
            let next = Hierarchy::following(
                &grid,
                halvings,
                &k0,
                &modulus,
                &supports,
                scale,
                &mut roughest,
                &control,
            )
            .unwrap();
            for (level, (a, b)) in fresh.levels.iter().zip(&next.levels).enumerate() {
                let ratio = b.largest / a.largest;
                assert!(
                    (0.7..1.3).contains(&ratio),
                    "design {seed}, level {level}: {} and {}",
                    a.largest,
                    b.largest
                );
            }
        }
    }

    /// The start from the last designs' solutions is no farther from the
    /// next design's than the last solution is, in the energy norm, and
    /// much nearer when the designs change evenly.
    #[test]
    fn the_start_is_nearer_than_the_last_solution() {
        let (grid, supports) = held_grid();
        let k0 = hex::stiffness(1.0, 0.3);
        let from = sequence(grid.cell_count(), 0.3);
        let to = sequence(grid.cell_count(), 0.7);
        let mut b: Vec<f64> = sequence(3 * grid.node_count(), 0.2);
        b.iter_mut().for_each(|v| *v -= 0.5);
        supports.project(&mut b);
        let mut x = vec![0.0; b.len()];
        let mut earlier = Earlier::default();
        for design in 0..5 {
            let share = 0.02 * design as f64;
            let modulus: Vec<f64> = from
                .iter()
                .zip(&to)
                .map(|(a, b)| 0.1 + a + share * (b - a))
                .collect();
            let hierarchy = Hierarchy::new(
                &grid,
                [2, 1, 2],
                &k0,
                &modulus,
                &supports,
                k0[0][0],
                &Control::none(),
            )
            .unwrap();
            let last = x.clone();
            hierarchy.start(&b, &mut x, &mut earlier);
            let start = x.clone();
            hierarchy
                .solve(&b, &mut x, 1e-12, 500, &Control::none())
                .unwrap();
            let distance = |v: &[f64]| {
                let off: Vec<f64> = v.iter().zip(&x).map(|(a, b)| a - b).collect();
                let mut product = vec![0.0; off.len()];
                hierarchy.multiply(&off, &mut product);
                dot(&off, &product).sqrt()
            };
            let (near, far) = (distance(&start), distance(&last));
            match design {
                0 => assert!(near == far, "nothing to start from"),
                1 | 2 => assert!(near <= far, "design {design}: {near} and {far}"),
                _ => assert!(near < 0.2 * far, "design {design}: {near} and {far}"),
            }
        }
        assert_eq!(earlier.0.len(), EARLIER);
    }

    /// A grid is halved until a level is cheap to factorise, and no
    /// farther; one that never gets there as far as it can be.
    #[test]
    fn a_grid_is_halved_until_a_level_is_cheap_to_factorise() {
        // Long and flat, long and thin, a block, a large block.
        for (cells, most, expected) in [
            ([160, 56, 1], [5, 3, 0], [2, 2, 0]),
            ([64, 20, 4], [6, 2, 2], [1, 1, 1]),
            ([16, 16, 16], [4, 4, 4], [2, 2, 2]),
            ([128, 64, 64], [7, 6, 6], [4, 4, 4]),
            ([256, 256, 256], [1, 1, 1], [1, 1, 1]),
            ([5, 5, 5], [0, 0, 0], [0, 0, 0]),
        ] {
            assert_eq!(halvings_to_factor(cells, most), expected, "{cells:?}");
        }
        for cells in [[4, 2, 7], [8, 8, 1], [3, 9, 5]] {
            let (position, bw) = band_order(cells);
            let grid = VoxelGrid {
                origin: [0.0; 3],
                size: 1.0,
                cells,
            };
            let farthest = (0..grid.cell_count())
                .map(|cell| {
                    let places = grid
                        .cell_nodes(grid.cell_coords(cell))
                        .map(|node| position[node]);
                    3 * (places.iter().max().unwrap() - places.iter().min().unwrap()) + 2
                })
                .max();
            assert_eq!(farthest, Some(bw), "{cells:?}");
        }
    }

    /// A coarse level's product is the finer level's between the
    /// interpolation and its transpose, whatever the voxels' corners are
    /// held in (mitcad#6549: a voxel takes over its neighbour's matrix when
    /// their supports are the same).
    #[test]
    fn a_coarse_level_is_the_finer_one_interpolated() {
        let (grid, supports) = held_grid();
        let modulus = sequence(grid.cell_count(), 0.3);
        let k0 = hex::stiffness(1.0, 0.3);
        let hierarchy = Hierarchy::new(
            &grid,
            [2, 1, 2],
            &k0,
            &modulus,
            &supports,
            k0[0][0],
            &Control::none(),
        )
        .unwrap();
        assert_eq!(hierarchy.depth(), 3);
        for level in 0..2 {
            let size = |level: usize| 3 * hierarchy.levels[level].grid().node_count();
            let coarse = sequence(size(level + 1), 0.8);
            let mut direct = vec![0.0; coarse.len()];
            hierarchy.apply(level + 1, &coarse, &mut direct);
            let mut fine = vec![0.0; size(level)];
            hierarchy.prolong_add(level, &coarse, &mut fine);
            let mut product = vec![0.0; fine.len()];
            hierarchy.apply(level, &fine, &mut product);
            let mut through = vec![0.0; coarse.len()];
            hierarchy.restrict(level, &product, &mut through);
            for (i, (a, b)) in direct.iter().zip(&through).enumerate() {
                assert!((a - b).abs() < 1e-12, "level {level}, {i}: {a} and {b}");
            }
        }
    }
}
