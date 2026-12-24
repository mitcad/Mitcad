// SPDX-License-Identifier: MIT
//! The Timoshenko beam element (mitcad#1335 section 12, phase 6): two
//! nodes of six degrees of freedom each (three displacements and three
//! rotations, global), straight, of one cross-section
//! ([`crate::section::SectionProperties`]).
//!
//! The stiffness is the exact one of a Timoshenko beam with the shear
//! deformation in its bending terms (Przemieniecki, "Theory of Matrix
//! Structural Analysis", section 5.6: `Φ = 12 E I / (G A_s L²)`), so the
//! nodal displacements of a member loaded at its nodes or uniformly along
//! its length are exact and no shear locking occurs. The element works in
//! the section's principal axes: axial force and bending at the centroid,
//! shear and torsion at the shear centre; both may lie off the line of the
//! nodes (the section's origin), and the element's degrees of freedom are
//! carried to the nodes by rigid offsets. An end may be pinned: its two
//! bending moments are released by static condensation (torsion stays
//! held, so a member pinned at both ends does not spin about its axis).

use mitcad_vec3::{self as v3, Vec3};

use crate::section::SectionProperties;

/// A member's local axes: x along it from its first node to its second,
/// 1 and 2 its section's principal axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamAxes {
    /// Along the member.
    pub x: Vec3,
    /// The section's y axis in space (perpendicular to x).
    pub y: Vec3,
    /// The section's z axis in space.
    pub z: Vec3,
    /// Principal axis 1.
    pub e1: Vec3,
    /// Principal axis 2.
    pub e2: Vec3,
}

impl BeamAxes {
    /// The axes of a member from `a` to `b` whose section's y axis points
    /// towards `section_y` (made perpendicular to the member); `None` when
    /// the member has no length or `section_y` runs along it.
    pub fn new(a: Vec3, b: Vec3, section_y: Vec3, section: &SectionProperties) -> Option<Self> {
        let x = v3::unit(v3::sub(b, a))?;
        let y = v3::unit_above(
            v3::sub(section_y, v3::scale(x, v3::dot(section_y, x))),
            1e-9,
        )?;
        let z = v3::cross(x, y);
        let [a1, a2] = section.principal_axes();
        Some(Self {
            x,
            y,
            z,
            e1: v3::combine(y, a1[0], z, a1[1]),
            e2: v3::combine(y, a2[0], z, a2[1]),
        })
    }

    /// A point of the section (y, z) in space, from the node.
    pub fn section_point(&self, p: [f64; 2]) -> Vec3 {
        v3::combine(self.y, p[0], self.z, p[1])
    }
}

/// The section values the element uses, in its principal axes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamStiffness {
    /// Young's modulus.
    pub e: f64,
    /// The shear modulus.
    pub g: f64,
    /// Area.
    pub area: f64,
    /// Second moment for bending about axis 1 (`∫ v² dA`).
    pub i1: f64,
    /// Second moment for bending about axis 2 (`∫ u² dA`).
    pub i2: f64,
    /// Torsion constant.
    pub j: f64,
    /// Shear areas along axes 1 and 2.
    pub shear: [f64; 2],
}

impl BeamStiffness {
    /// The values of `section` for a material of Young's modulus `e` and
    /// Poisson's ratio `nu`.
    pub fn of(section: &SectionProperties, e: f64, nu: f64) -> Self {
        Self {
            e,
            g: e / (2.0 * (1.0 + nu)),
            area: section.area,
            i1: section.principal[0],
            i2: section.principal[1],
            j: section.torsion_constant,
            shear: section.shear_areas,
        }
    }
}

/// The element's stiffness in its local degrees of freedom (per node: the
/// centroid's axial displacement, the shear centre's displacements along
/// axes 1 and 2, the rotations about x, 1 and 2).
pub fn local_stiffness(length: f64, s: &BeamStiffness) -> [[f64; 12]; 12] {
    let l = length;
    let mut k = [[0.0; 12]; 12];
    let axial = s.e * s.area / l;
    k[0][0] = axial;
    k[6][6] = axial;
    k[0][6] = -axial;
    let torsion = s.g * s.j / l;
    k[3][3] = torsion;
    k[9][9] = torsion;
    k[3][9] = -torsion;
    // Bending in the x–1 plane (displacement along 1, rotation about 2).
    let phi = 12.0 * s.e * s.i2 / (s.g * s.shear[0] * l * l);
    let a = s.e * s.i2 / ((1.0 + phi) * l * l * l);
    k[1][1] = 12.0 * a;
    k[1][5] = 6.0 * l * a;
    k[1][7] = -12.0 * a;
    k[1][11] = 6.0 * l * a;
    k[5][5] = (4.0 + phi) * l * l * a;
    k[5][7] = -6.0 * l * a;
    k[5][11] = (2.0 - phi) * l * l * a;
    k[7][7] = 12.0 * a;
    k[7][11] = -6.0 * l * a;
    k[11][11] = (4.0 + phi) * l * l * a;
    // Bending in the x–2 plane (displacement along 2, rotation about 1).
    let phi = 12.0 * s.e * s.i1 / (s.g * s.shear[1] * l * l);
    let b = s.e * s.i1 / ((1.0 + phi) * l * l * l);
    k[2][2] = 12.0 * b;
    k[2][4] = -6.0 * l * b;
    k[2][8] = -12.0 * b;
    k[2][10] = -6.0 * l * b;
    k[4][4] = (4.0 + phi) * l * l * b;
    k[4][8] = 6.0 * l * b;
    k[4][10] = (2.0 - phi) * l * l * b;
    k[8][8] = 12.0 * b;
    k[8][10] = 6.0 * l * b;
    k[10][10] = (4.0 + phi) * l * l * b;
    for i in 0..12 {
        for j in 0..i {
            k[i][j] = k[j][i];
        }
    }
    k
}

/// The local nodal loads of a load `q` per length (local x, 1, 2
/// components) uniform along the element: the forces that hold its ends
/// fixed, reversed.
pub fn uniform_load(length: f64, q: [f64; 3]) -> [f64; 12] {
    let l = length;
    let mut f = [0.0; 12];
    f[0] = q[0] * l / 2.0;
    f[6] = q[0] * l / 2.0;
    f[1] = q[1] * l / 2.0;
    f[5] = q[1] * l * l / 12.0;
    f[7] = q[1] * l / 2.0;
    f[11] = -q[1] * l * l / 12.0;
    f[2] = q[2] * l / 2.0;
    f[4] = -q[2] * l * l / 12.0;
    f[8] = q[2] * l / 2.0;
    f[10] = q[2] * l * l / 12.0;
    f
}

/// The local degrees of freedom an end's pin releases: its bending
/// rotations about axes 1 and 2.
pub fn released_dofs(end: usize) -> [usize; 2] {
    [6 * end + 4, 6 * end + 5]
}

/// Static condensation of the released degrees of freedom `released`:
/// `K − K_kr K_rr⁻¹ K_rk` and `f − K_kr K_rr⁻¹ f_r`, the released rows and
/// columns left zero (their forces are zero at a pin).
pub fn condense(k: &mut [[f64; 12]; 12], f: &mut [f64; 12], released: &[usize]) {
    // One released degree of freedom at a time (Gauss elimination).
    for &r in released {
        let pivot = k[r][r];
        if pivot.abs() <= f64::MIN_POSITIVE {
            continue;
        }
        let row = k[r];
        let fr = f[r];
        for i in 0..12 {
            if i == r {
                continue;
            }
            let factor = k[i][r] / pivot;
            if factor == 0.0 {
                continue;
            }
            for j in 0..12 {
                k[i][j] -= factor * row[j];
            }
            f[i] -= factor * fr;
        }
        for i in 0..12 {
            k[r][i] = 0.0;
            k[i][r] = 0.0;
        }
        f[r] = 0.0;
    }
}

/// The matrix carrying the nodes' degrees of freedom (global displacements
/// and rotations of the points on the member's line) to the element's
/// local ones (centroid axial, shear centre transverse, rotations), for a
/// section whose centroid and shear centre lie at `centroid` and `shear`
/// (section y, z) from the line.
pub fn transformation(axes: &BeamAxes, centroid: [f64; 2], shear: [f64; 2]) -> [[f64; 12]; 12] {
    let rc = axes.section_point(centroid);
    let rs = axes.section_point(shear);
    let rows: [(Vec3, Vec3); 6] = [
        (axes.x, v3::cross(rc, axes.x)),
        (axes.e1, v3::cross(rs, axes.e1)),
        (axes.e2, v3::cross(rs, axes.e2)),
        ([0.0; 3], axes.x),
        ([0.0; 3], axes.e1),
        ([0.0; 3], axes.e2),
    ];
    let mut t = [[0.0; 12]; 12];
    for node in 0..2 {
        for (i, (translation, rotation)) in rows.iter().enumerate() {
            for c in 0..3 {
                t[6 * node + i][6 * node + c] = translation[c];
                t[6 * node + i][6 * node + 3 + c] = rotation[c];
            }
        }
    }
    t
}

/// `Tᵀ K T`.
pub fn to_global(k: &[[f64; 12]; 12], t: &[[f64; 12]; 12]) -> [[f64; 12]; 12] {
    let mut kt = [[0.0; 12]; 12];
    for i in 0..12 {
        for j in 0..12 {
            kt[i][j] = (0..12).map(|m| k[i][m] * t[m][j]).sum();
        }
    }
    let mut out = [[0.0; 12]; 12];
    for i in 0..12 {
        for j in 0..12 {
            out[i][j] = (0..12).map(|m| t[m][i] * kt[m][j]).sum();
        }
    }
    out
}

/// `Tᵀ f`.
pub fn force_to_global(f: &[f64; 12], t: &[[f64; 12]; 12]) -> [f64; 12] {
    let mut out = [0.0; 12];
    for (i, value) in out.iter_mut().enumerate() {
        *value = (0..12).map(|m| t[m][i] * f[m]).sum();
    }
    out
}

/// `T d`.
pub fn to_local(d: &[f64; 12], t: &[[f64; 12]; 12]) -> [f64; 12] {
    let mut out = [0.0; 12];
    for (i, value) in out.iter_mut().enumerate() {
        *value = (0..12).map(|m| t[i][m] * d[m]).sum();
    }
    out
}

/// The internal forces at a section of a member, in its principal axes:
/// what the part beyond the section (towards the second node) exerts on
/// the part before it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BeamForces {
    /// Axial force, positive in tension.
    pub axial: f64,
    /// Shear forces along axes 1 and 2.
    pub shear: [f64; 2],
    /// Torque about the member's axis.
    pub torsion: f64,
    /// Bending moments about axes 1 and 2.
    pub bending: [f64; 2],
}

/// The internal forces at distance `s` from the first node of an element
/// whose local end forces (the forces the nodes exert on the element) are
/// `end` and that carries `q` per length (local).
pub fn forces_at(end: &[f64; 12], q: [f64; 3], s: f64) -> BeamForces {
    let f = [end[0], end[1], end[2]];
    let m = [end[3], end[4], end[5]];
    BeamForces {
        axial: -f[0] - q[0] * s,
        shear: [-f[1] - q[1] * s, -f[2] - q[2] * s],
        torsion: -m[0],
        bending: [
            -m[1] - s * f[2] - s * s / 2.0 * q[2],
            -m[2] + s * f[1] + s * s / 2.0 * q[1],
        ],
    }
}

/// The stresses of a beam's section under its internal forces.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct BeamStress {
    /// The largest normal stress of the outline's corners (axial and
    /// bending).
    pub normal_max: f64,
    /// The smallest (most compressive) one.
    pub normal_min: f64,
    /// The largest shear stress, the torsion's and both shear forces'
    /// largest added (an upper bound).
    pub shear: f64,
    /// `√(σ² + 3τ²)` of the largest normal stress in size and that shear
    /// stress: the combined stress, an upper bound of the von Mises
    /// stress.
    pub equivalent: f64,
}

/// The stresses of `section` under `forces`.
pub fn stress(section: &SectionProperties, forces: &BeamForces) -> BeamStress {
    let mut normal_max = f64::MIN;
    let mut normal_min = f64::MAX;
    for &point in &section.outline {
        let [u, v] = section.principal_coordinates(point);
        let sigma = forces.axial / section.area + forces.bending[0] * v / section.principal[0]
            - forces.bending[1] * u / section.principal[1];
        normal_max = normal_max.max(sigma);
        normal_min = normal_min.min(sigma);
    }
    if section.outline.is_empty() {
        normal_max = forces.axial / section.area;
        normal_min = normal_max;
    }
    let shear = forces.torsion.abs() * section.torsion_stress
        + forces.shear[0].abs() * section.shear_stress[0]
        + forces.shear[1].abs() * section.shear_stress[1];
    let sigma = normal_max.abs().max(normal_min.abs());
    BeamStress {
        normal_max,
        normal_min,
        shear,
        equivalent: (sigma * sigma + 3.0 * shear * shear).sqrt(),
    }
}
