// SPDX-License-Identifier: MIT
//! The matrix-free voxel system of topology optimisation (mitcad#1335
//! section 13) and its solve on a compute backend (mitcad#3282).
//!
//! A design space on a structured grid of cubic voxels, each a trilinear
//! hexahedron (eight nodes, three displacements each) whose stiffness is
//! the one element matrix `K₀` of the grid's voxel times the voxel's own
//! factor (SIMP's `E_min/E₀ + ρᵖ (1 − E_min/E₀)`, the caller's). The
//! system matrix is never assembled: its product with a vector is summed
//! node by node over the voxels around each node (Andreassen, Clausen,
//! Schevenels, Lazarov and Sigmund, "Efficient topology optimization in
//! MATLAB using 88 lines of code", 2011, for the element and the factor;
//! the node-wise product needs no atomic sums, so the GPU runs it as the
//! CPU does). Held displacements are zero: their rows and columns are the
//! identity's, so the system stays symmetric positive definite.
//!
//! Numbering: node `(i, j, k)` is `i + (nx + 1) (j + (ny + 1) k)`, its
//! displacement components `3 node + c`; voxel `(i, j, k)` is
//! `i + nx (j + ny k)`; a voxel's local node `dx + 2 dy + 4 dz` (its
//! corner's offsets along X, Y, Z), its local components `3 local + c`.
//!
//! [`VoxelSolver`] solves the system with conjugate gradients
//! preconditioned by its diagonal on the backend chosen
//! ([`crate::compute`]): on the CPU in f64, or on the GPU in f32 inside
//! the CPU's outer method in f64, to the same tolerance; it starts from
//! the previous solution when given one (an optimisation's iterations
//! change the factors a little at a time).

use std::sync::Arc;

use crate::compute::{self, InnerSolve, InnerSolver, Precision};
use crate::control::Control;
use crate::error::FeaError;
use crate::solver::SolverSettings;

/// A structured grid of cubic voxels.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct VoxelGrid {
    /// Voxels along X, Y and Z.
    pub cells: [usize; 3],
    /// The voxels' edge length.
    pub size: f64,
}

impl VoxelGrid {
    /// The grid's nodes.
    pub fn node_count(&self) -> usize {
        (self.cells[0] + 1) * (self.cells[1] + 1) * (self.cells[2] + 1)
    }

    /// The grid's voxels.
    pub fn cell_count(&self) -> usize {
        self.cells[0] * self.cells[1] * self.cells[2]
    }

    /// The number of node `(i, j, k)`.
    pub fn node(&self, at: [usize; 3]) -> usize {
        at[0] + (self.cells[0] + 1) * (at[1] + (self.cells[1] + 1) * at[2])
    }

    /// The number of voxel `(i, j, k)`.
    pub fn cell(&self, at: [usize; 3]) -> usize {
        at[0] + self.cells[0] * (at[1] + self.cells[1] * at[2])
    }

    /// The position `(i, j, k)` of node `node`.
    pub fn node_at(&self, node: usize) -> [usize; 3] {
        let nx = self.cells[0] + 1;
        let ny = self.cells[1] + 1;
        [node % nx, (node / nx) % ny, node / (nx * ny)]
    }
}

/// A voxel system: the grid, the voxel's element matrix, each voxel's
/// factor on it and the held displacements.
#[derive(Clone, Debug)]
pub struct VoxelSystem {
    grid: VoxelGrid,
    element: Vec<f64>,
    factors: Vec<f64>,
    /// Per node, bit `c` set: component `c` held.
    held: Vec<u8>,
}

impl VoxelSystem {
    /// A system of the grid with the isotropic material (Young's modulus
    /// and Poisson's ratio of the solid), each voxel's factor on its
    /// stiffness (0 to 1; a small positive minimum keeps the system
    /// positive definite) and per node the components held at zero.
    pub fn new(
        grid: VoxelGrid,
        youngs_modulus: f64,
        poisson_ratio: f64,
        factors: Vec<f64>,
        held: &[[bool; 3]],
    ) -> Result<Self, FeaError> {
        let refuse = |text: &str| Err(FeaError::Setup(text.to_owned()));
        if grid.cells.contains(&0) {
            return refuse("the voxel grid has no voxels");
        }
        if !(grid.size.is_finite() && grid.size > 0.0) {
            return refuse("the voxel grid has no voxel size");
        }
        if !(youngs_modulus.is_finite() && youngs_modulus > 0.0)
            || !(poisson_ratio > -1.0 && poisson_ratio < 0.5)
        {
            return Err(FeaError::Material(
                "the voxel grid's material needs a positive Young's modulus and a Poisson's ratio between -1 and 0.5"
                    .to_owned(),
            ));
        }
        if factors.len() != grid.cell_count() {
            return refuse("the voxel grid does not have a stiffness factor for every voxel");
        }
        if factors.iter().any(|f| !(f.is_finite() && *f >= 0.0)) {
            return refuse(
                "the voxel grid has a voxel whose stiffness factor is not a number of 0 or more",
            );
        }
        if held.len() != grid.node_count() {
            return refuse(
                "the voxel grid does not say for every node which displacements are held",
            );
        }
        let held = held
            .iter()
            .map(|h| u8::from(h[0]) | (u8::from(h[1]) << 1) | (u8::from(h[2]) << 2))
            .collect();
        Ok(Self {
            grid,
            element: hex8_stiffness(grid.size, youngs_modulus, poisson_ratio),
            factors,
            held,
        })
    }

    /// The grid.
    pub fn grid(&self) -> &VoxelGrid {
        &self.grid
    }

    /// The unknowns: three per node (held ones included, as identity
    /// rows).
    pub fn dofs(&self) -> usize {
        3 * self.grid.node_count()
    }

    /// The voxel's element matrix (24 × 24, row-major, the local
    /// numbering of the module's note).
    pub fn element(&self) -> &[f64] {
        &self.element
    }

    /// Each voxel's stiffness factor.
    pub fn factors(&self) -> &[f64] {
        &self.factors
    }

    /// Per node the held components (bit `c`: component `c`; the GPU
    /// backend's copy).
    #[cfg_attr(not(feature = "gpu"), allow(dead_code))]
    pub(crate) fn held_bits(&self) -> &[u8] {
        &self.held
    }

    /// Whether unknown `dof` is held.
    pub fn is_held(&self, dof: usize) -> bool {
        self.held[dof / 3] & (1 << (dof % 3)) != 0
    }

    /// `y = K x` without the matrix, node by node on the machine's cores.
    pub fn apply(&self, x: &[f64], y: &mut [f64]) {
        let nodes = self.grid.node_count();
        let threads = std::thread::available_parallelism().map_or(1, |n| n.get());
        let chunk = nodes.div_ceil(threads).max(2048);
        std::thread::scope(|scope| {
            for (index, out) in y.chunks_mut(3 * chunk).enumerate() {
                let first = index * chunk;
                scope.spawn(move || {
                    for (offset, values) in out.chunks_mut(3).enumerate() {
                        values.copy_from_slice(&self.node_product(first + offset, x));
                    }
                });
            }
        });
    }

    /// The node's three rows of `K x`.
    fn node_product(&self, node: usize, x: &[f64]) -> [f64; 3] {
        let held = self.held[node];
        if held == 7 {
            return [x[3 * node], x[3 * node + 1], x[3 * node + 2]];
        }
        let [nx, ny, nz] = self.grid.cells;
        let [i, j, k] = self.grid.node_at(node);
        let mut sum = [0.0; 3];
        for local in 0..8 {
            let offset = [local & 1, (local >> 1) & 1, (local >> 2) & 1];
            // The voxel in which this node is the local node `local`.
            if i < offset[0] || j < offset[1] || k < offset[2] {
                continue;
            }
            let cell = [i - offset[0], j - offset[1], k - offset[2]];
            if cell[0] >= nx || cell[1] >= ny || cell[2] >= nz {
                continue;
            }
            let factor = self.factors[self.grid.cell(cell)];
            if factor == 0.0 {
                continue;
            }
            for other in 0..8 {
                let corner = self.grid.node([
                    cell[0] + (other & 1),
                    cell[1] + ((other >> 1) & 1),
                    cell[2] + ((other >> 2) & 1),
                ]);
                let bits = self.held[corner];
                let value = |c: usize| {
                    if bits & (1 << c) != 0 {
                        0.0
                    } else {
                        x[3 * corner + c]
                    }
                };
                let xb = [value(0), value(1), value(2)];
                for (c, sum) in sum.iter_mut().enumerate() {
                    let row = (3 * local + c) * 24 + 3 * other;
                    *sum += factor
                        * (self.element[row] * xb[0]
                            + self.element[row + 1] * xb[1]
                            + self.element[row + 2] * xb[2]);
                }
            }
        }
        for (c, sum) in sum.iter_mut().enumerate() {
            if held & (1 << c) != 0 {
                *sum = x[3 * node + c];
            }
        }
        sum
    }

    /// The system's diagonal (1 on held rows).
    pub fn diagonal(&self) -> Vec<f64> {
        let [nx, ny, nz] = self.grid.cells;
        let mut diagonal = vec![0.0; self.dofs()];
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let factor = self.factors[self.grid.cell([i, j, k])];
                    for local in 0..8 {
                        let node = self.grid.node([
                            i + (local & 1),
                            j + ((local >> 1) & 1),
                            k + ((local >> 2) & 1),
                        ]);
                        for c in 0..3 {
                            let row = 3 * local + c;
                            diagonal[3 * node + c] += factor * self.element[row * 24 + row];
                        }
                    }
                }
            }
        }
        for (dof, value) in diagonal.iter_mut().enumerate() {
            if self.is_held(dof) {
                *value = 1.0;
            }
        }
        diagonal
    }

    /// The inverse of the diagonal (zero where the diagonal is: a node of
    /// voxels with factor 0 only, which no force reaches).
    pub(crate) fn inverse_diagonal(&self) -> Vec<f64> {
        self.diagonal()
            .into_iter()
            .map(|d| if d > 0.0 { 1.0 / d } else { 0.0 })
            .collect()
    }
}

/// The stiffness matrix of a cubic trilinear hexahedron of edge `size` and
/// an isotropic material: 24 × 24, row-major, by 2 × 2 × 2 Gauss
/// quadrature (exact for the cube), the local numbering of the module's
/// note.
pub fn hex8_stiffness(size: f64, youngs_modulus: f64, poisson_ratio: f64) -> Vec<f64> {
    let nu = poisson_ratio;
    let c = youngs_modulus / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let (normal, cross, shear) = (c * (1.0 - nu), c * nu, c * (1.0 - 2.0 * nu) / 2.0);
    // Voigt order xx, yy, zz, yz, xz, xy with engineering shears.
    let d = [
        [normal, cross, cross, 0.0, 0.0, 0.0],
        [cross, normal, cross, 0.0, 0.0, 0.0],
        [cross, cross, normal, 0.0, 0.0, 0.0],
        [0.0, 0.0, 0.0, shear, 0.0, 0.0],
        [0.0, 0.0, 0.0, 0.0, shear, 0.0],
        [0.0, 0.0, 0.0, 0.0, 0.0, shear],
    ];
    let gauss = 1.0 / 3f64.sqrt();
    let to_space = 2.0 / size;
    let weight = (size / 2.0).powi(3);
    let sign = |bit: usize| if bit == 1 { 1.0 } else { -1.0 };
    let mut k = vec![0.0; 576];
    for point in 0..8 {
        let at = [
            gauss * sign(point & 1),
            gauss * sign((point >> 1) & 1),
            gauss * sign((point >> 2) & 1),
        ];
        let mut b = [[0.0; 24]; 6];
        for local in 0..8 {
            let s = [
                sign(local & 1),
                sign((local >> 1) & 1),
                sign((local >> 2) & 1),
            ];
            let f = [1.0 + at[0] * s[0], 1.0 + at[1] * s[1], 1.0 + at[2] * s[2]];
            let dx = 0.125 * s[0] * f[1] * f[2] * to_space;
            let dy = 0.125 * s[1] * f[0] * f[2] * to_space;
            let dz = 0.125 * s[2] * f[0] * f[1] * to_space;
            let col = 3 * local;
            b[0][col] = dx;
            b[1][col + 1] = dy;
            b[2][col + 2] = dz;
            b[3][col + 1] = dz;
            b[3][col + 2] = dy;
            b[4][col] = dz;
            b[4][col + 2] = dx;
            b[5][col] = dy;
            b[5][col + 1] = dx;
        }
        let mut db = [[0.0; 24]; 6];
        for r in 0..6 {
            for col in 0..24 {
                db[r][col] = (0..6).map(|s| d[r][s] * b[s][col]).sum();
            }
        }
        for row in 0..24 {
            for col in 0..24 {
                let value: f64 = (0..6).map(|r| b[r][row] * db[r][col]).sum();
                k[row * 24 + col] += value * weight;
            }
        }
    }
    k
}

/// Conjugate gradients preconditioned by the diagonal, in f64 on the CPU
/// (the CPU backend's inner solve of a voxel system).
pub(crate) struct CpuVoxelPcg {
    system: Arc<VoxelSystem>,
    inverse: Vec<f64>,
}

impl CpuVoxelPcg {
    pub(crate) fn new(system: Arc<VoxelSystem>) -> Self {
        let inverse = system.inverse_diagonal();
        Self { system, inverse }
    }
}

impl InnerSolver for CpuVoxelPcg {
    fn solve(
        &self,
        r: &[f64],
        tolerance: f64,
        max_iterations: usize,
        control: &Control,
    ) -> Result<InnerSolve, FeaError> {
        compute::pcg(
            r,
            tolerance,
            max_iterations,
            control.cancel_flag(),
            |x, y| self.system.apply(x, y),
            |r, z| {
                for ((z, r), inverse) in z.iter_mut().zip(r).zip(&self.inverse) {
                    *z = r * inverse;
                }
            },
        )
    }

    fn memory(&self) -> u64 {
        0
    }
}

/// A voxel system ready to solve, on the backend chosen for it.
pub struct VoxelSolver {
    system: Arc<VoxelSystem>,
    inner: Box<dyn InnerSolver>,
    precision: Precision,
    device: String,
    tolerance: f64,
    max_iterations: usize,
}

impl VoxelSolver {
    /// Prepares the solves of `system`: the backend `settings.compute` and
    /// the control's preference choose (the solver's tolerance and
    /// iteration limit are `settings`' too).
    pub fn new(
        system: VoxelSystem,
        settings: &SolverSettings,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let system = Arc::new(system);
        let dofs = system.dofs();
        let (inner, precision, device) =
            compute::prepare(dofs, settings.compute, control, |backend| {
                backend.voxel(&system, control)
            })?;
        Ok(Self {
            system,
            inner,
            precision,
            device,
            tolerance: settings.tolerance,
            max_iterations: settings.max_iterations.unwrap_or((10 * dofs).max(1000)),
        })
    }

    /// The system.
    pub fn system(&self) -> &VoxelSystem {
        &self.system
    }

    /// The device that iterates: `CPU`, or the GPU's name.
    pub fn device(&self) -> &str {
        &self.device
    }

    /// The precision of its iterations.
    pub fn precision(&self) -> Precision {
        self.precision
    }

    /// Solves `K u = f` to the relative residual tolerance, from `start`
    /// when given (the forces on held components are taken as zero); also
    /// returns the iterations.
    pub fn solve(
        &self,
        forces: &[f64],
        start: Option<&[f64]>,
        control: &Control,
    ) -> Result<(Vec<f64>, usize), FeaError> {
        let dofs = self.system.dofs();
        if forces.len() != dofs || start.is_some_and(|s| s.len() != dofs) {
            return Err(FeaError::Setup(
                "the forces or the start of a voxel solve do not match its grid".to_owned(),
            ));
        }
        let b: Vec<f64> = forces
            .iter()
            .enumerate()
            .map(|(dof, f)| if self.system.is_held(dof) { 0.0 } else { *f })
            .collect();
        let start: Option<Vec<f64>> = start.map(|s| {
            s.iter()
                .enumerate()
                .map(|(dof, u)| if self.system.is_held(dof) { 0.0 } else { *u })
                .collect()
        });
        let system = &self.system;
        compute::solve(
            &|x, y| system.apply(x, y),
            &b,
            start.as_deref(),
            self.inner.as_ref(),
            self.precision,
            self.tolerance,
            self.max_iterations,
            control,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_element_is_symmetric_and_free_of_rigid_motions() {
        let k = hex8_stiffness(2.0, 1000.0, 0.3);
        for row in 0..24 {
            for col in 0..24 {
                let (a, b) = (k[row * 24 + col], k[col * 24 + row]);
                assert!((a - b).abs() <= 1e-9 * a.abs().max(1.0));
            }
        }
        // Translations and rotations about the centre strain nothing.
        let corner = |local: usize| {
            [
                2.0 * (local & 1) as f64 - 1.0,
                2.0 * ((local >> 1) & 1) as f64 - 1.0,
                2.0 * ((local >> 2) & 1) as f64 - 1.0,
            ]
        };
        let mut motions: Vec<Vec<f64>> = Vec::new();
        for axis in 0..3 {
            motions.push((0..24).map(|d| f64::from(d % 3 == axis)).collect());
            let mut rotation = vec![0.0; 24];
            for local in 0..8 {
                let p = corner(local);
                let (a, b) = ((axis + 1) % 3, (axis + 2) % 3);
                rotation[3 * local + a] = -p[b];
                rotation[3 * local + b] = p[a];
            }
            motions.push(rotation);
        }
        for motion in motions {
            for row in 0..24 {
                let force: f64 = (0..24).map(|col| k[row * 24 + col] * motion[col]).sum();
                assert!(force.abs() < 1e-9, "row {row}: {force}");
            }
        }
    }

    #[test]
    fn a_stretched_cube_carries_the_uniaxial_stress() {
        // u = (ε x, −ν ε y, −ν ε z) on the cube [0, h]³: σxx = E ε, the
        // other stresses zero, so the face x = h carries E ε h² over its
        // four nodes and the other faces' nodes nothing along their
        // normals.
        let (size, e, nu, strain) = (3.0, 200.0, 0.25, 1e-3);
        let k = hex8_stiffness(size, e, nu);
        let mut u = [0.0; 24];
        for local in 0..8 {
            let p = [
                size * (local & 1) as f64,
                size * ((local >> 1) & 1) as f64,
                size * ((local >> 2) & 1) as f64,
            ];
            u[3 * local] = strain * p[0];
            u[3 * local + 1] = -nu * strain * p[1];
            u[3 * local + 2] = -nu * strain * p[2];
        }
        for local in 0..8 {
            let force = |c: usize| -> f64 {
                (0..24)
                    .map(|col| k[(3 * local + c) * 24 + col] * u[col])
                    .sum()
            };
            let expected = if local & 1 == 1 { 1.0 } else { -1.0 } * e * strain * size * size / 4.0;
            assert!((force(0) - expected).abs() < 1e-9 * expected.abs());
            assert!(force(1).abs() < 1e-9 && force(2).abs() < 1e-9);
        }
    }

    #[test]
    fn the_matrix_free_product_matches_the_assembled_one() {
        let grid = VoxelGrid {
            cells: [3, 2, 2],
            size: 1.5,
        };
        let factors: Vec<f64> = (0..grid.cell_count())
            .map(|c| 0.1 + (c % 5) as f64 / 5.0)
            .collect();
        let mut held = vec![[false; 3]; grid.node_count()];
        held[0] = [true; 3];
        held[5] = [false, true, false];
        let system = VoxelSystem::new(grid, 100.0, 0.3, factors.clone(), &held).expect("valid");
        let n = system.dofs();
        // The assembled matrix of the free unknowns, identity on held ones.
        let mut dense = vec![0.0; n * n];
        let k = system.element();
        for cz in 0..2 {
            for cy in 0..2 {
                for cx in 0..3 {
                    let factor = factors[grid.cell([cx, cy, cz])];
                    let nodes: Vec<usize> = (0..8)
                        .map(|l| {
                            grid.node([cx + (l & 1), cy + ((l >> 1) & 1), cz + ((l >> 2) & 1)])
                        })
                        .collect();
                    for a in 0..24 {
                        for b in 0..24 {
                            let (row, col) = (3 * nodes[a / 3] + a % 3, 3 * nodes[b / 3] + b % 3);
                            dense[row * n + col] += factor * k[a * 24 + b];
                        }
                    }
                }
            }
        }
        for dof in 0..n {
            if system.is_held(dof) {
                for other in 0..n {
                    dense[dof * n + other] = 0.0;
                    dense[other * n + dof] = 0.0;
                }
                dense[dof * n + dof] = 1.0;
            }
        }
        let x: Vec<f64> = (0..n).map(|i| ((i * 37) % 11) as f64 - 5.0).collect();
        let mut y = vec![0.0; n];
        system.apply(&x, &mut y);
        for row in 0..n {
            let expected: f64 = (0..n).map(|col| dense[row * n + col] * x[col]).sum();
            assert!((y[row] - expected).abs() < 1e-9 * expected.abs().max(1.0));
            let diagonal = system.diagonal()[row];
            assert!((diagonal - dense[row * n + row]).abs() < 1e-9 * diagonal.abs());
        }
    }
}
