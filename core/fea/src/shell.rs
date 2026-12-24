// SPDX-License-Identifier: MIT
//! The MITC4 shell element (mitcad#1335 section 12, phase 6): Dvorkin and
//! Bathe's four-node shell of mixed interpolated tensorial components
//! ("A continuum mechanics based four-node shell element for general
//! nonlinear analysis", Engineering Computations 1, 1984; Bathe, "Finite
//! Element Procedures", section 5.4), linear.
//!
//! The geometry is the mid-surface's bilinear patch and a director (the
//! normal) at every node; the displacement adds to the mid-surface's the
//! director turned by the node's rotation, `u = Σ h_k (u_k + ζ t/2 θ_k ×
//! n_k)`. The transverse shear strains are not taken from the
//! displacements at the integration points but interpolated from their
//! values at the middles of the element's sides (the tying points), which
//! removes shear locking: thin plates and shells bend as Kirchhoff's
//! theory says, thick ones shear as Mindlin's. The stress is plane in the
//! shell's layers, the transverse shear with Reissner's factor 5/6. The
//! rotations are global (three per node), so shells meet at any angle and
//! join beams directly; the rotation about the normal (the drilling
//! rotation), which the formulation does not resist, gets a small
//! stiffness of its own.

use mitcad_vec3::{self as v3, Vec3};

use crate::tensor::SymTensor;

/// The natural coordinates of the nodes, counter-clockwise.
pub const CORNERS: [[f64; 2]; 4] = [[-1.0, -1.0], [1.0, -1.0], [1.0, 1.0], [-1.0, 1.0]];

const GAUSS: [f64; 2] = [-0.577_350_269_189_625_8, 0.577_350_269_189_625_8];

/// Reissner's transverse shear factor.
pub const SHEAR_FACTOR: f64 = 5.0 / 6.0;

/// The drilling stiffness, as a fraction of the element's in-plane shear
/// stiffness `G t A`: small enough not to stiffen the shell, large enough
/// to keep a flat shell's system regular.
pub const DRILLING: f64 = 1e-4;

/// A shell element's data.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellGeometry {
    /// The mid-surface's corners, counter-clockwise about the normal.
    pub points: [Vec3; 4],
    /// The unit director at each corner.
    pub directors: [Vec3; 4],
    /// The thickness.
    pub thickness: f64,
}

/// Young's modulus and Poisson's ratio.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellMaterial {
    /// Young's modulus.
    pub e: f64,
    /// Poisson's ratio.
    pub nu: f64,
}

fn shape(r: f64, s: f64) -> ([f64; 4], [[f64; 2]; 4]) {
    let mut h = [0.0; 4];
    let mut d = [[0.0; 2]; 4];
    for (k, c) in CORNERS.iter().enumerate() {
        h[k] = 0.25 * (1.0 + r * c[0]) * (1.0 + s * c[1]);
        d[k] = [
            0.25 * c[0] * (1.0 + s * c[1]),
            0.25 * c[1] * (1.0 + r * c[0]),
        ];
    }
    (h, d)
}

/// `θ ↦ θ × n` as a matrix.
fn turn(n: Vec3) -> [[f64; 3]; 3] {
    // θ × n = −n × θ
    [[0.0, n[2], -n[1]], [-n[2], 0.0, n[0]], [n[1], -n[0], 0.0]]
}

/// The covariant base vectors and the displacement derivatives (3 × 24
/// each, per degree of freedom) at (r, s, ζ).
struct Kinematics {
    g: [Vec3; 3],
    du: [[[f64; 24]; 3]; 3],
}

fn kinematics(geo: &ShellGeometry, r: f64, s: f64, zeta: f64) -> Kinematics {
    let (h, d) = shape(r, s);
    let half = geo.thickness / 2.0;
    let mut g = [[0.0; 3]; 3];
    let mut du = [[[0.0; 24]; 3]; 3];
    for k in 0..4 {
        let x = geo.points[k];
        let n = geo.directors[k];
        let w = turn(n);
        for c in 0..3 {
            g[0][c] += d[k][0] * (x[c] + zeta * half * n[c]);
            g[1][c] += d[k][1] * (x[c] + zeta * half * n[c]);
            g[2][c] += h[k] * half * n[c];
        }
        // ∂u/∂r, ∂u/∂s, ∂u/∂ζ by component c and degree of freedom.
        let factors = [
            (d[k][0], zeta * half * d[k][0]),
            (d[k][1], zeta * half * d[k][1]),
            (0.0, half * h[k]),
        ];
        for (i, (translation, rotation)) in factors.iter().enumerate() {
            for c in 0..3 {
                du[i][c][6 * k + c] += translation;
                for m in 0..3 {
                    du[i][c][6 * k + 3 + m] += rotation * w[c][m];
                }
            }
        }
    }
    Kinematics { g, du }
}

/// The covariant strain `½(g_i·u,j + g_j·u,i)` as a row over the degrees
/// of freedom.
fn covariant(kin: &Kinematics, i: usize, j: usize) -> [f64; 24] {
    let mut row = [0.0; 24];
    for dof in 0..24 {
        let mut value = 0.0;
        for c in 0..3 {
            value += kin.g[i][c] * kin.du[j][c][dof] + kin.g[j][c] * kin.du[i][c][dof];
        }
        row[dof] = 0.5 * value;
    }
    row
}

/// The local Cartesian axes at a point (1 along g_r, 3 normal to the
/// layer) and the contravariant base vectors' components in them.
fn frame(g: &[Vec3; 3]) -> Option<([Vec3; 3], [[f64; 3]; 3], f64)> {
    let e3 = v3::unit(v3::cross(g[0], g[1]))?;
    let e1 = v3::unit(g[0])?;
    let e2 = v3::cross(e3, e1);
    let m = [
        [g[0][0], g[1][0], g[2][0]],
        [g[0][1], g[1][1], g[2][1]],
        [g[0][2], g[1][2], g[2][2]],
    ];
    let (inverse, det) = crate::element::inverse3(m)?;
    if det <= 0.0 {
        return None;
    }
    // Row i of the inverse is the contravariant g^i.
    let mut c = [[0.0; 3]; 3];
    for i in 0..3 {
        for (a, e) in [e1, e2, e3].iter().enumerate() {
            c[i][a] = inverse[i][0] * e[0] + inverse[i][1] * e[1] + inverse[i][2] * e[2];
        }
    }
    Some(([e1, e2, e3], c, det))
}

/// The strain-displacement rows (ε11, ε22, γ12, γ13, γ23 in the local
/// axes) at (r, s, ζ), with the transverse shear tied, the local axes and
/// the Jacobian's determinant.
fn strain_rows(
    geo: &ShellGeometry,
    r: f64,
    s: f64,
    zeta: f64,
) -> Option<([[f64; 24]; 5], [Vec3; 3], f64)> {
    let kin = kinematics(geo, r, s, zeta);
    let err = covariant(&kin, 0, 0);
    let ess = covariant(&kin, 1, 1);
    let ers = covariant(&kin, 0, 1);
    // Tying: e_rζ from the sides s = ±1, e_sζ from the sides r = ±1.
    let e_rz_a = covariant(&kinematics(geo, 0.0, 1.0, zeta), 0, 2);
    let e_rz_c = covariant(&kinematics(geo, 0.0, -1.0, zeta), 0, 2);
    let e_sz_d = covariant(&kinematics(geo, 1.0, 0.0, zeta), 1, 2);
    let e_sz_b = covariant(&kinematics(geo, -1.0, 0.0, zeta), 1, 2);
    let mut erz = [0.0; 24];
    let mut esz = [0.0; 24];
    for dof in 0..24 {
        erz[dof] = 0.5 * (1.0 + s) * e_rz_a[dof] + 0.5 * (1.0 - s) * e_rz_c[dof];
        esz[dof] = 0.5 * (1.0 + r) * e_sz_d[dof] + 0.5 * (1.0 - r) * e_sz_b[dof];
    }
    let (axes, c, det) = frame(&kin.g)?;
    // ε_ab = Σ_ij e_ij c_ia c_jb (e_ζζ left out: plane stress).
    let cart = |a: usize, b: usize| {
        let mut row = [0.0; 24];
        for dof in 0..24 {
            row[dof] = err[dof] * c[0][a] * c[0][b]
                + ess[dof] * c[1][a] * c[1][b]
                + ers[dof] * (c[0][a] * c[1][b] + c[1][a] * c[0][b])
                + erz[dof] * (c[0][a] * c[2][b] + c[2][a] * c[0][b])
                + esz[dof] * (c[1][a] * c[2][b] + c[2][a] * c[1][b]);
        }
        row
    };
    let e11 = cart(0, 0);
    let e22 = cart(1, 1);
    let e12 = cart(0, 1);
    let e13 = cart(0, 2);
    let e23 = cart(1, 2);
    Some((
        [
            e11,
            e22,
            e12.map(|v| 2.0 * v),
            e13.map(|v| 2.0 * v),
            e23.map(|v| 2.0 * v),
        ],
        axes,
        det,
    ))
}

/// The layer's material matrix for (ε11, ε22, γ12, γ13, γ23).
fn material_matrix(m: ShellMaterial) -> [[f64; 5]; 5] {
    let c = m.e / (1.0 - m.nu * m.nu);
    let g = m.e / (2.0 * (1.0 + m.nu));
    let mut d = [[0.0; 5]; 5];
    d[0][0] = c;
    d[1][1] = c;
    d[0][1] = c * m.nu;
    d[1][0] = c * m.nu;
    d[2][2] = g;
    d[3][3] = SHEAR_FACTOR * g;
    d[4][4] = SHEAR_FACTOR * g;
    d
}

/// The element's mid-surface area.
pub fn area(geo: &ShellGeometry) -> f64 {
    let mut area = 0.0;
    for &r in &GAUSS {
        for &s in &GAUSS {
            let kin = kinematics(geo, r, s, 0.0);
            area += v3::norm(v3::cross(kin.g[0], kin.g[1]));
        }
    }
    area
}

/// The element's 24 × 24 stiffness (per node: three displacements, three
/// rotations, global), 2 × 2 × 2 Gauss points; `None` for a degenerate
/// element.
pub fn stiffness(geo: &ShellGeometry, material: ShellMaterial) -> Option<[[f64; 24]; 24]> {
    let d = material_matrix(material);
    let mut k = [[0.0; 24]; 24];
    for &r in &GAUSS {
        for &s in &GAUSS {
            for &zeta in &GAUSS {
                let (b, _, det) = strain_rows(geo, r, s, zeta)?;
                // K += Bᵀ D B det
                let mut db = [[0.0; 24]; 5];
                for i in 0..5 {
                    for dof in 0..24 {
                        db[i][dof] = (0..5).map(|m| d[i][m] * b[m][dof]).sum();
                    }
                }
                for p in 0..24 {
                    for q in p..24 {
                        let value: f64 = (0..5).map(|i| b[i][p] * db[i][q]).sum();
                        k[p][q] += value * det;
                    }
                }
            }
        }
    }
    // The drilling stiffness at each node about its director.
    let g = material.e / (2.0 * (1.0 + material.nu));
    let drilling = DRILLING * g * geo.thickness * area(geo) / 4.0;
    for (node, n) in geo.directors.iter().enumerate() {
        for a in 0..3 {
            for b in 0..3 {
                k[6 * node + 3 + a][6 * node + 3 + b] += drilling * n[a] * n[b];
            }
        }
    }
    for p in 0..24 {
        for q in 0..p {
            k[p][q] = k[q][p];
        }
    }
    if k.iter().flatten().all(|v| v.is_finite()) {
        Some(k)
    } else {
        None
    }
}

/// The nodal forces of a pressure `p` on the mid-surface, positive pushing
/// against the normal (onto the side the normal points out of).
pub fn pressure_forces(geo: &ShellGeometry, p: f64) -> [Vec3; 4] {
    let mut forces = [[0.0; 3]; 4];
    for &r in &GAUSS {
        for &s in &GAUSS {
            let kin = kinematics(geo, r, s, 0.0);
            let normal = v3::cross(kin.g[0], kin.g[1]);
            let (h, _) = shape(r, s);
            for k in 0..4 {
                forces[k] = v3::add_scaled(forces[k], normal, -p * h[k]);
            }
        }
    }
    forces
}

/// The nodal forces of a load `q` per area of the mid-surface.
pub fn area_forces(geo: &ShellGeometry, q: Vec3) -> [Vec3; 4] {
    let mut forces = [[0.0; 3]; 4];
    for &r in &GAUSS {
        for &s in &GAUSS {
            let kin = kinematics(geo, r, s, 0.0);
            let da = v3::norm(v3::cross(kin.g[0], kin.g[1]));
            let (h, _) = shape(r, s);
            for k in 0..4 {
                forces[k] = v3::add_scaled(forces[k], q, h[k] * da);
            }
        }
    }
    forces
}

/// The stresses at the element's corners on its bottom (ζ = −1) and top
/// (ζ = +1) faces, global components: the layers' in-plane stresses (the
/// transverse shear vanishes on a face).
pub fn face_stresses(
    geo: &ShellGeometry,
    material: ShellMaterial,
    u: &[f64; 24],
) -> Option<[[SymTensor; 2]; 4]> {
    let d = material_matrix(material);
    let mut out = [[SymTensor::default(); 2]; 4];
    for (k, corner) in CORNERS.iter().enumerate() {
        for (side, zeta) in [-1.0, 1.0].into_iter().enumerate() {
            let (b, axes, _) = strain_rows(geo, corner[0], corner[1], zeta)?;
            let strain: [f64; 5] = b.map(|row| row.iter().zip(u).map(|(a, x)| a * x).sum());
            let local: [f64; 3] =
                std::array::from_fn(|i| (0..5).map(|m| d[i][m] * strain[m]).sum());
            out[k][side] = to_global(&axes, local);
        }
    }
    Some(out)
}

/// A plane stress (σ11, σ22, σ12 in the axes `e`) as a global tensor.
fn to_global(e: &[Vec3; 3], s: [f64; 3]) -> SymTensor {
    let local = [[s[0], s[2], 0.0], [s[2], s[1], 0.0], [0.0, 0.0, 0.0]];
    let mut g = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            let mut value = 0.0;
            for a in 0..3 {
                for b in 0..3 {
                    value += e[a][i] * local[a][b] * e[b][j];
                }
            }
            g[i][j] = value;
        }
    }
    SymTensor([g[0][0], g[1][1], g[2][2], g[0][1], g[1][2], g[2][0]])
}

/// Splits a triangle (corners counter-clockwise) into three
/// quadrilaterals at its centroid and the middles of its sides: their
/// corners as indices into `[a, b, c, ab, bc, ca, centroid]`.
pub const TRIANGLE_QUADS: [[usize; 4]; 3] = [[0, 3, 6, 5], [1, 4, 6, 3], [2, 5, 6, 4]];
