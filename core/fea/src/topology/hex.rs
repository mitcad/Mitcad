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
