// SPDX-License-Identifier: MIT
//! The voxel element of the topology optimisation (mitcad#3281): the
//! trilinear eight-node brick, a cube of side `h`, isotropic linear
//! elastic, integrated with 2×2×2 Gauss points (exact for the cube; the
//! element of the SIMP papers' 3D codes). Every voxel of a grid has the
//! same matrix up to its modulus, so the optimisation keeps one matrix
//! for Young's modulus 1 and scales it per voxel.
//!
//! Local corner `a = i + 2 j + 4 k` lies at `(i, j, k) h` from the
//! voxel's lowest corner (`i`, `j`, `k` 0 or 1); its degrees of freedom are
//! `3 a`, `3 a + 1`, `3 a + 2` (X, Y, Z).

/// A voxel's 24×24 stiffness matrix, row-major by degree of freedom.
pub type HexMatrix = [[f64; 24]; 24];

pub use mitcad_voxel::grid::corner;

/// The stiffness matrix of a cube of side `h` with Young's modulus 1 and
/// Poisson's ratio `nu`. For three-dimensional elasticity the matrix
/// scales with `h` (and with the modulus).
pub fn stiffness(h: f64, nu: f64) -> HexMatrix {
    let lambda = nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let mu = 1.0 / (2.0 * (1.0 + nu));
    let g = 1.0 / 3f64.sqrt();
    let mut k = [[0.0; 24]; 24];
    // The Jacobian of the cube is diagonal h/2; dN/dx = (2/h) dN/dξ, the
    // volume element (h/2)³, every Gauss weight 1.
    let det = (h / 2.0).powi(3);
    for gp in 0..8 {
        let [gi, gj, gk] = corner(gp);
        let xi = [
            if gi == 0 { -g } else { g },
            if gj == 0 { -g } else { g },
            if gk == 0 { -g } else { g },
        ];
        // The shape functions' derivatives in x, y, z at the point.
        let mut d = [[0.0; 3]; 8];
        for (a, da) in d.iter_mut().enumerate() {
            let s = corner(a).map(|c| if c == 0 { -1.0 } else { 1.0 });
            let f = [1.0 + s[0] * xi[0], 1.0 + s[1] * xi[1], 1.0 + s[2] * xi[2]];
            *da = [
                s[0] * f[1] * f[2] / 8.0 * 2.0 / h,
                f[0] * s[1] * f[2] / 8.0 * 2.0 / h,
                f[0] * f[1] * s[2] / 8.0 * 2.0 / h,
            ];
        }
        // B (6×24), Voigt order xx, yy, zz, xy, yz, zx with engineering
        // shears.
        let mut b = [[0.0; 24]; 6];
        for (a, da) in d.iter().enumerate() {
            let c = 3 * a;
            b[0][c] = da[0];
            b[1][c + 1] = da[1];
            b[2][c + 2] = da[2];
            b[3][c] = da[1];
            b[3][c + 1] = da[0];
            b[4][c + 1] = da[2];
            b[4][c + 2] = da[1];
            b[5][c] = da[2];
            b[5][c + 2] = da[0];
        }
        // D B.
        let mut db = [[0.0; 24]; 6];
        for col in 0..24 {
            let volumetric = lambda * (b[0][col] + b[1][col] + b[2][col]);
            for row in 0..3 {
                db[row][col] = volumetric + 2.0 * mu * b[row][col];
            }
            for row in 3..6 {
                db[row][col] = mu * b[row][col];
            }
        }
        for r in 0..24 {
            for c in 0..24 {
                let mut sum = 0.0;
                for s in 0..6 {
                    sum += b[s][r] * db[s][c];
                }
                k[r][c] += sum * det;
            }
        }
    }
    // Exactly symmetric.
    for r in 0..24 {
        for c in r + 1..24 {
            let mean = 0.5 * (k[r][c] + k[c][r]);
            k[r][c] = mean;
            k[c][r] = mean;
        }
    }
    k
}

/// The stiffness matrix of a cube in the sign patterns of its corners
/// (mitcad#6549), for fast products. Pattern `p` (three bits, an axis
/// each) gives corner `a` the sign `(−1)^|p ∧ a|`. The cube and its
/// isotropic material mirror onto themselves across the three planes
/// through its centre, so a displacement along axis `d` in pattern `p`
/// only meets those with the same `p ⊕ 2ᵈ`: the 24×24 matrix falls apart
/// into eight 3×3 blocks, exactly. A product is the sums of the patterns
/// (additions only), the blocks, and the sums back ([`VoxelLine`]).
#[derive(Clone, Debug)]
pub struct HexModes {
    /// Block `q` couples pattern `q ⊕ 2ᵈ` along each axis `d`.
    blocks: [[[f64; 3]; 3]; 8],
}

impl HexModes {
    /// Of a cube's matrix as [`stiffness`] gives it.
    pub fn of(k: &HexMatrix) -> Self {
        let sign = |p: usize, a: usize| {
            if (p & a).count_ones().is_multiple_of(2) {
                1.0
            } else {
                -1.0
            }
        };
        let mut blocks = [[[0.0; 3]; 3]; 8];
        for (q, block) in blocks.iter_mut().enumerate() {
            for (r, row) in block.iter_mut().enumerate() {
                for (c, value) in row.iter_mut().enumerate() {
                    let mut sum = 0.0;
                    for a in 0..8 {
                        for b in 0..8 {
                            sum += sign(q ^ (1 << r), a)
                                * k[3 * a + r][3 * b + c]
                                * sign(q ^ (1 << c), b);
                        }
                    }
                    // An eighth for the patterns' sums each way.
                    *value = sum / 64.0;
                }
            }
        }
        Self { blocks }
    }
}

/// The sums of four corners' values in the sign patterns across Y and Z:
/// corner `b` (`j + 2 k`) has the sign `(−1)^|p ∧ b|` in pattern `p`. Twice
/// is four times the values.
#[inline(always)]
fn across([a, b, c, d]: [f64; 4]) -> [f64; 4] {
    let (ab, cd) = (a + b, c + d);
    let (a_b, c_d) = (a - b, c - d);
    [ab + cd, a_b + c_d, ab - cd, a_b - c_d]
}

/// Four lines of `nodes` values, one after the other, cut apart.
#[inline(always)]
fn four(lines: &mut [f64], nodes: usize) -> [&mut [f64]; 4] {
    let (a, rest) = lines.split_at_mut(nodes);
    let (b, rest) = rest.split_at_mut(nodes);
    let (c, rest) = rest.split_at_mut(nodes);
    [a, b, c, &mut rest[..nodes]]
}

/// Where block `q` of [`HexModes`] finds its displacement along `d` in a
/// [`VoxelLine`]: which of the twelve lines, and whether the pattern's sign
/// turns along X.
#[inline(always)]
fn place(q: usize, d: usize) -> (usize, bool) {
    let pattern = q ^ (1 << d);
    (4 * d + (pattern >> 1), pattern & 1 == 1)
}

/// The products of a line of voxels along X with [`HexModes`]
/// (mitcad#6549). The sums across Y and Z are the nodes' of the four lines
/// around it, made once for the two voxels a node lies between; only those
/// along X are each voxel's own. Every step goes over the whole line, on
/// values one after the other. Its functions are inlined into the callers'
/// two versions, for plain and for wide registers (`wide.rs`).
pub struct VoxelLine {
    /// The nodes of a line: one more than the voxels.
    nodes: usize,
    /// The nodes' sums across Y and Z: per axis, per pattern, along the
    /// line.
    sums: Vec<f64>,
    /// The forces in the same places.
    forces: Vec<f64>,
    /// A block's three values of each voxel.
    ends: [Vec<f64>; 3],
}

impl VoxelLine {
    /// For lines of `voxels` voxels.
    pub fn new(voxels: usize) -> Self {
        let nodes = voxels + 1;
        Self {
            nodes,
            sums: vec![0.0; 12 * nodes],
            forces: vec![0.0; 12 * nodes],
            ends: std::array::from_fn(|_| vec![0.0; voxels]),
        }
    }

    /// Takes the displacements of the lines of nodes around the voxels
    /// (three values a node): at `(j, k)`, `(j + 1, k)`, `(j, k + 1)` and
    /// `(j + 1, k + 1)`.
    #[inline(always)]
    pub fn read(&mut self, from: [&[f64]; 4]) {
        let nodes = self.nodes;
        let from = from.map(|line| &line.as_chunks::<3>().0[..nodes]);
        for (d, sums) in self.sums.chunks_exact_mut(4 * nodes).enumerate() {
            let [a, b, c, e] = four(sums, nodes);
            for n in 0..nodes {
                [a[n], b[n], c[n], e[n]] = across(from.map(|line| line[n][d]));
            }
        }
    }

    /// Block `q`'s three values of each voxel into `ends`.
    #[inline(always)]
    fn block_values(&mut self, q: usize) {
        for (d, ends) in self.ends.iter_mut().enumerate() {
            let (line, turns) = place(q, d);
            let sums = &self.sums[line * self.nodes..(line + 1) * self.nodes];
            let pairs = ends.iter_mut().zip(sums.iter().zip(&sums[1..]));
            if turns {
                pairs.for_each(|(end, (low, high))| *end = low - high);
            } else {
                pairs.for_each(|(end, (low, high))| *end = low + high);
            }
        }
    }

    /// The voxels' forces `modulus K u` of the displacements read, summed
    /// on the nodes: [`Self::add_to`] gives them.
    #[inline(always)]
    pub fn multiply(&mut self, modes: &HexModes, modulus: &[f64]) {
        let nodes = self.nodes;
        self.forces.fill(0.0);
        for (q, k) in modes.blocks.iter().enumerate() {
            self.block_values(q);
            let [xs, ys, zs] = &mut self.ends;
            let voxels = xs.iter_mut().zip(ys).zip(zs).zip(modulus);
            for (((x, y), z), e) in voxels {
                let u = [*x, *y, *z];
                *x = e * (k[0][0] * u[0] + k[0][1] * u[1] + k[0][2] * u[2]);
                *y = e * (k[1][0] * u[0] + k[1][1] * u[1] + k[1][2] * u[2]);
                *z = e * (k[2][0] * u[0] + k[2][1] * u[1] + k[2][2] * u[2]);
            }
            for (d, ends) in self.ends.iter().enumerate() {
                let (line, turns) = place(q, d);
                let forces = &mut self.forces[line * nodes..(line + 1) * nodes];
                for (force, end) in forces.iter_mut().zip(ends) {
                    *force += end;
                }
                let high = forces[1..].iter_mut().zip(ends);
                if turns {
                    high.for_each(|(force, end)| *force -= end);
                } else {
                    high.for_each(|(force, end)| *force += end);
                }
            }
        }
        for forces in self.forces.chunks_exact_mut(4 * nodes) {
            let [a, b, c, e] = four(forces, nodes);
            for n in 0..nodes {
                [a[n], b[n], c[n], e[n]] = across([a[n], b[n], c[n], e[n]]);
            }
        }
    }

    /// Adds the forces on line `b` of the four lines of nodes (in the order
    /// of [`Self::read`]) to `row`.
    #[inline(always)]
    pub fn add_to(&self, b: usize, row: &mut [f64]) {
        let nodes = self.nodes;
        let [x, y, z] =
            std::array::from_fn(|d| &self.forces[(4 * d + b) * nodes..(4 * d + b + 1) * nodes]);
        let values = row.as_chunks_mut::<3>().0.iter_mut();
        for (value, ((x, y), z)) in values.zip(x.iter().zip(y).zip(z)) {
            value[0] += x;
            value[1] += y;
            value[2] += z;
        }
    }

    /// Each voxel's `uᵀ K u` of the displacements read, for modulus 1.
    #[inline(always)]
    pub fn energies(&mut self, modes: &HexModes, out: &mut [f64]) {
        out.fill(0.0);
        for (q, k) in modes.blocks.iter().enumerate() {
            self.block_values(q);
            let [xs, ys, zs] = &self.ends;
            for (((x, y), z), energy) in xs.iter().zip(ys).zip(zs).zip(out.iter_mut()) {
                *energy += x * (k[0][0] * x + k[0][1] * y + k[0][2] * z)
                    + y * (k[1][0] * x + k[1][1] * y + k[1][2] * z)
                    + z * (k[2][0] * x + k[2][1] * y + k[2][2] * z);
            }
        }
    }
}

/// `uᵀ K u` of a voxel's displacements.
pub fn energy(k: &HexMatrix, u: &[f64; 24]) -> f64 {
    let mut sum = 0.0;
    for r in 0..24 {
        let mut row = 0.0;
        for c in 0..24 {
            row += k[r][c] * u[c];
        }
        sum += u[r] * row;
    }
    sum
}

/// The von Mises stress at a voxel's centre for Young's modulus `e`.
pub fn centre_von_mises(h: f64, e: f64, nu: f64, u: &[f64; 24]) -> f64 {
    let lambda = e * nu / ((1.0 + nu) * (1.0 - 2.0 * nu));
    let mu = e / (2.0 * (1.0 + nu));
    // At the centre dN_a/dx = s_x / (4 h).
    let mut strain = [0.0; 6];
    for a in 0..8 {
        let s = corner(a).map(|c| if c == 0 { -1.0 } else { 1.0 });
        let d = s.map(|v| v / (4.0 * h));
        let ua = [u[3 * a], u[3 * a + 1], u[3 * a + 2]];
        strain[0] += d[0] * ua[0];
        strain[1] += d[1] * ua[1];
        strain[2] += d[2] * ua[2];
        strain[3] += d[1] * ua[0] + d[0] * ua[1];
        strain[4] += d[2] * ua[1] + d[1] * ua[2];
        strain[5] += d[2] * ua[0] + d[0] * ua[2];
    }
    let volumetric = lambda * (strain[0] + strain[1] + strain[2]);
    let sxx = volumetric + 2.0 * mu * strain[0];
    let syy = volumetric + 2.0 * mu * strain[1];
    let szz = volumetric + 2.0 * mu * strain[2];
    let sxy = mu * strain[3];
    let syz = mu * strain[4];
    let szx = mu * strain[5];
    (0.5 * ((sxx - syy).powi(2) + (syy - szz).powi(2) + (szz - sxx).powi(2))
        + 3.0 * (sxy * sxy + syz * syz + szx * szx))
        .sqrt()
}
