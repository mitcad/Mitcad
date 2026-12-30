// SPDX-License-Identifier: MIT
//! A part as printed by fused filament (the Print Strength study,
//! mitcad#5986): each element's material from the shell and the infill,
//! and the two safety factors of a printed part.
//!
//! The method and its default values follow the filaSim theory manual
//! (CNC Kitchen, `docs/theory-manual.md` of github.com/CNCKitchen/filaSim,
//! read for its formulas only; filaSim's code is AGPL-3.0 and none of it is
//! used here). Each formula names the manual's section:
//!
//! - the infill's effective stiffness `E_eff / E₀ = c · ρⁿ`, capped at the
//!   stiffest an isotropic infill can be ([`infill_ratio`]), with `c` and
//!   `n` per pattern (manual §4.3, after Gibson and
//!   Ashby, *Cellular Solids*, 2nd ed., Cambridge University Press 1997,
//!   ch. 5 and 13); the infill is the printed solid scaled by it (§4.3,
//!   whose solid is isotropic), so that at 100 % it is the solid (§4.6);
//! - an element partly in the shell takes the volume (Voigt) blend
//!   `f · solid + (1 − f) · infill` of its covered fraction `f` (§4.4);
//! - the allowables scale by the infill's strength, the shell carrying full
//!   strength (§4.7); the manual takes the stiffness' factor for it, a
//!   first estimate that tests of printed gyroid do not bear out: the
//!   strength has laws of its own here ([`GYROID`]);
//! - the material's safety factor `σ_t · rel / σ_vM` (§4.7);
//! - the layer adhesion's `(⟨σ_zz⟩₊ / (σ_t,z · rel))² + (τ / (τ_z · rel))²
//!   = 1 / SF²`, `τ = √(σ_yz² + σ_zx²)` in the build direction's frame,
//!   compression not delaminating, `τ_z` by default `0.6 · σ_t,z` (§4.7);
//! - across the layers a level section of an element holds by its walls and
//!   infill only: its top and bottom layers lie over the infill, not beside
//!   it, so the force passes through both. The volume's share is an upper
//!   bound for parts side by side (Voigt), not for parts in series (Reuss;
//!   the manual's §4.4 trusts it for the stiffness only). Over a hollow (0 %,
//!   or a pattern that carries nothing) there is no infill to pass a force
//!   to or to break: an element there counts by its whole shell, as its
//!   stiffness does;
//! - every safety factor capped at 10 (§4.7, `SF_CAP`).
//!
//! Where the manual is silent, the choice and its source:
//!
//! - the solid is transversely isotropic about the build direction (the
//!   manual's solid is isotropic, its §4.8 plans this): the compliance of
//!   a transversely isotropic material (R. M. Jones, *Mechanics of
//!   Composite Materials*, 2nd ed., Taylor & Francis 1999, §2.2), with the
//!   material's in-plane and Z moduli, its Poisson's ratio in the plane
//!   and from the plane to the build direction, and the shear modulus in
//!   planes holding the build direction from Saint-Venant's approximation
//!   `1/G_z = 1/E_p + 1/E_z + 2ν/E_p` (S. G. Lekhnitskii, *Theory of
//!   Elasticity of an Anisotropic Body*, Holden-Day 1963, §10), which is
//!   the isotropic shear modulus when `E_z = E_p`;
//! - the infill's Poisson's ratio is the material's (the manual gives
//!   none; Gibson and Ashby, ch. 5, give ν near 1/3 for open cells, about
//!   the filaments' own).

use crate::analysis::StaticResult;
use crate::element::Constitutive;
use crate::mesh::Mesh;
use crate::tensor::SymTensor;
use crate::topology::infill::InfillResults;

/// The cap of every safety factor (manual §4.7).
pub const SAFETY_CAP: f64 = 10.0;

/// `τ_z / σ_t,z` when the shear strength along the layers is not given
/// (manual §4.7: an uncalibrated default).
pub const SHEAR_TO_TENSION: f64 = 0.6;

/// The density up to which the infill's laws with a constant below 1 are
/// taken: they are of open cells, measured or derived below it.
const OPEN_CELLS: f64 = 0.7;

/// The least stiffness and strength of an infill beside the solid's (manual
/// §4.6): one of 0 % or of a pattern that carries nothing leaves no node
/// without a stiffness, and the strength goes with it, so that such a place
/// is judged by its strain.
pub const INFILL_FLOOR: f64 = 1e-6;

/// A share of the solid's value by the relative density, `c · ρⁿ`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Power {
    pub c: f64,
    pub n: f64,
}

impl Power {
    /// The share at relative density `rho` (0 to 1): 1 at 1, where a slicer
    /// prints solid lines whatever the pattern. A law with `c` below 1 goes
    /// there from [`OPEN_CELLS`] on by the exponential law of porous solids,
    /// `exp(−b (1 − ρ))` (E. Ryshkewitch, J. Am. Ceram. Soc. 36 (1953) 65;
    /// W. Duckworth, the same, 68), `b` from its value there.
    fn at(self, rho: f64) -> f64 {
        if rho >= 1.0 {
            1.0
        } else if self.c >= 1.0 || self.c <= 0.0 || rho <= OPEN_CELLS {
            (self.c * rho.max(0.0).powf(self.n)).min(1.0)
        } else {
            self.dense().powf((1.0 - rho) / (1.0 - OPEN_CELLS))
        }
    }

    /// Its value where the open cells end.
    fn dense(self) -> f64 {
        self.c * OPEN_CELLS.powf(self.n)
    }

    /// The slope of [`Power::at`].
    fn slope(self, rho: f64) -> f64 {
        if rho <= 0.0 || rho >= 1.0 || self.c <= 0.0 {
            0.0
        } else if self.c >= 1.0 || rho <= OPEN_CELLS {
            self.c * self.n * rho.powf(self.n - 1.0)
        } else {
            -self.dense().ln() / (1.0 - OPEN_CELLS) * self.at(rho)
        }
    }
}

/// An infill pattern's laws: its stiffness (Gibson–Ashby constants, manual
/// §4.3), the strength of its material, and its strength across the layers,
/// each beside the solid's.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct InfillLaw {
    pub stiffness: Power,
    pub strength: Power,
    pub layers: Power,
}

/// The strength of an open foam's plastic collapse, `0.3 ρ^1.5` (Gibson
/// and Ashby, *Cellular Solids*, 2nd ed., ch. 5): for the patterns that
/// cross in every direction, of which no tests were found.
const FOAM_STRENGTH: Power = Power { c: 0.3, n: 1.5 };

/// Gyroid. Its stiffness is the manual's `ρ^1.5` (§4.3): the published
/// tests lie on both sides of it. Its strength is a quarter of that, `0.25
/// ρ^1.5`: gyroid sliced and printed as infill was measured 1.8 to 4.6
/// times weaker than the raw plastic's strength times `ρ^1.5` (Manzur et
/// al., BMC Biomed. Eng. 2026, 10.1186/s42490-026-00126-7, 3.18 MPa at 20
/// %; Metzner et al., the same journal 2022, 10.1186/s42490-022-00063-1,
/// Table 2), and the published laws give `0.179 ρ^1.5` to `0.536 ρ^1.45`
/// (Computation 12 (2024) 248, §1).
pub const GYROID: InfillLaw = InfillLaw {
    stiffness: Power { c: 1.0, n: 1.5 },
    strength: Power { c: 0.25, n: 1.5 },
    layers: Power { c: 0.25, n: 1.5 },
};

/// Upright walls crossing at right angles, `t/l = ρ/2`, in their weakest
/// direction, 45° to them, in every direction: slicers turn the infill by
/// 45°, so a bar along an axis meets it. The walls bend: the stiffness is
/// `2 (t/l)³` and the strength `(t/l)²` (Gibson and Ashby, *Cellular
/// Solids*, 2nd ed., ch. 4, a honeycomb with `h = 0` and `θ = 45°`). Across
/// the layers the lines of two layers meet over `ρ²` of the area where each
/// layer turns, and over more where the walls stand on each other.
const GRID: InfillLaw = InfillLaw {
    stiffness: Power { c: 0.25, n: 3.0 },
    strength: Power { c: 0.25, n: 2.0 },
    layers: Power { c: 1.0, n: 2.0 },
};

/// Upright hexagonal cells, `ρ = (2/√3) t/l`: `(4/√3) (t/l)³` and `(2/3)
/// (t/l)²` in the layers' plane (Gibson and Ashby, ch. 4), across them as
/// the grid.
const HONEYCOMB: InfillLaw = InfillLaw {
    stiffness: Power { c: 1.5, n: 3.0 },
    strength: Power { c: 0.5, n: 2.0 },
    layers: Power { c: 1.0, n: 2.0 },
};

/// Lines side by side carry next to nothing across themselves, and lightning
/// is made to hold up the top layers only.
const NOTHING: InfillLaw = InfillLaw {
    stiffness: Power { c: 0.0, n: 1.0 },
    strength: Power { c: 0.0, n: 1.0 },
    layers: Power { c: 0.0, n: 1.0 },
};

/// The laws of an infill pattern by its print settings name: gyroid, cubic
/// and the triangles by the manual's stiffness (§4.3: n 1.5, 1.8 and 2.0),
/// the patterns with a weak direction by that direction's everywhere.
/// The second value says whether the pattern has laws of its own here; any
/// other takes the grid's, the weakest of those that carry.
pub fn infill_law(pattern: &str) -> (InfillLaw, bool) {
    let of = |n: f64| InfillLaw {
        stiffness: Power { c: 1.0, n },
        strength: FOAM_STRENGTH,
        layers: FOAM_STRENGTH,
    };
    match pattern.trim().to_ascii_lowercase().as_str() {
        "gyroid" => (GYROID, true),
        "cubic" => (of(1.8), true),
        "triangles" | "stars" => (of(2.0), true),
        "honeycomb" => (HONEYCOMB, true),
        "grid" | "rectilinear" | "line" => (GRID, true),
        "concentric" | "alignedrectilinear" | "hilbertcurve" | "archimedeanchords"
        | "octagramspiral" | "spiralinset" | "lightning" | "supportcubic" => (NOTHING, true),
        _ => (GRID, false),
    }
}

/// Whether an infill of this law carries anything.
pub fn infill_carries(law: InfillLaw) -> bool {
    law.stiffness.c > 0.0
}

/// The stiffest an infill alike in every direction can be at relative
/// density `rho`: the upper bound of Z. Hashin and S. Shtrikman (J. Mech.
/// Phys. Solids 11 (1963) 127) for a solid with voids, `ρ / (2 − ρ)` for
/// Young's modulus at Poisson's ratio 1/3 and within 1 % of it from 0.3 to
/// 0.4.
fn stiffest(rho: f64) -> f64 {
    rho / (2.0 - rho)
}

/// The infill's stiffness relative to the solid at relative density
/// `density` (0 to 1): the law's, never over the bound of an isotropic
/// infill ([`stiffest`]) nor under [`INFILL_FLOOR`] (manual §4.3).
pub fn infill_ratio(law: InfillLaw, density: f64) -> f64 {
    let rho = density.clamp(0.0, 1.0);
    law.stiffness.at(rho).min(stiffest(rho)).max(INFILL_FLOOR)
}

/// The slope of [`infill_ratio`] by the density; zero at solid.
pub fn infill_slope(law: InfillLaw, density: f64) -> f64 {
    let rho = density.clamp(0.0, 1.0);
    if rho >= 1.0 {
        0.0
    } else if law.stiffness.at(rho) <= stiffest(rho) {
        law.stiffness.slope(rho)
    } else {
        2.0 / ((2.0 - rho) * (2.0 - rho))
    }
}

/// The density whose stiffness is `ratio` ([`infill_ratio`] turned round,
/// by halving).
pub fn infill_density_of(law: InfillLaw, ratio: f64) -> f64 {
    let (mut low, mut high) = (0.0, 1.0);
    for _ in 0..60 {
        let middle = 0.5 * (low + high);
        if infill_ratio(law, middle) < ratio {
            low = middle;
        } else {
            high = middle;
        }
    }
    0.5 * (low + high)
}

/// The strength of the infill's material relative to the solid's.
pub fn infill_strength(law: InfillLaw, density: f64) -> f64 {
    law.strength.at(density.clamp(0.0, 1.0)).max(INFILL_FLOOR)
}

/// The infill's strength across the layers relative to the solid's.
pub fn infill_layer_strength(law: InfillLaw, density: f64) -> f64 {
    law.layers.at(density.clamp(0.0, 1.0)).max(INFILL_FLOOR)
}

/// The slope of [`infill_strength`] by the density; zero at solid.
pub fn infill_strength_slope(law: InfillLaw, density: f64) -> f64 {
    law.strength.slope(density.clamp(0.0, 1.0))
}

/// The slope of [`infill_layer_strength`] by the density; zero at solid.
pub fn infill_layer_slope(law: InfillLaw, density: f64) -> f64 {
    law.layers.slope(density.clamp(0.0, 1.0))
}

/// The relative factor of an element `fraction` in the shell, the rest
/// infill of relative stiffness or strength `infill`: `f + (1 − f) ·
/// infill` (manual §4.4).
pub fn blended(fraction: f64, infill: f64) -> f64 {
    let f = fraction.clamp(0.0, 1.0);
    f + (1.0 - f) * infill
}

/// The solid printed material: transversely isotropic about the build
/// direction (see the module's notes).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintedSolid {
    /// Young's modulus in the layers' plane, MPa.
    pub modulus: f64,
    /// Young's modulus along the build direction, MPa.
    pub modulus_z: f64,
    /// Poisson's ratio.
    pub poisson: f64,
}

impl PrintedSolid {
    /// Whether the constants make a stable material.
    pub fn check(&self) -> Result<(), String> {
        let PrintedSolid {
            modulus,
            modulus_z,
            poisson,
        } = *self;
        if !(modulus > 0.0 && modulus_z > 0.0 && modulus.is_finite() && modulus_z.is_finite()) {
            return Err("the moduli must be positive".to_owned());
        }
        // Positive definite: |ν| < 1 in the plane, and the coupling to the
        // build direction small enough (Jones §2.4).
        let ratio = modulus_z / modulus;
        if !(poisson > -1.0 && poisson < 0.5 && 2.0 * poisson * poisson * ratio < 1.0 - poisson) {
            return Err("Poisson's ratio makes no stable material with these moduli".to_owned());
        }
        Ok(())
    }

    /// The stiffness `D` in the frame whose third axis is the build
    /// direction: the inverse of the compliance (Jones §2.2), Voigt order
    /// (11, 22, 33, 12, 23, 31), engineering shears.
    pub fn local(&self) -> Constitutive {
        let (e, ez, nu) = (self.modulus, self.modulus_z, self.poisson);
        let gz = 1.0 / (1.0 / e + 1.0 / ez + 2.0 * nu / e);
        let g = e / (2.0 * (1.0 + nu));
        // The normal block's compliance: the strain along the build
        // direction of a stress in the plane is ν σ / E (ν₁₃ = ν), and
        // symmetry gives ν₃₁ = ν E_z / E.
        let s = [
            [1.0 / e, -nu / e, -nu / e],
            [-nu / e, 1.0 / e, -nu / e],
            [-nu / e, -nu / e, 1.0 / ez],
        ];
        let c = invert3(s);
        let mut d = [[0.0; 6]; 6];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = c[i][j];
            }
        }
        d[3][3] = g; // γ12, in the layers' plane
        d[4][4] = gz; // γ23
        d[5][5] = gz; // γ31
        d
    }

    /// The stiffness in global coordinates with the build direction
    /// `build` (a unit vector or not).
    pub fn global(&self, build: [f64; 3]) -> Constitutive {
        rotate(&self.local(), build)
    }
}

/// An element's material: the solid with the covered fraction `fraction`
/// of the shell, the rest infill of relative stiffness `infill`, blended
/// by volume (manual §4.4). The infill is the printed solid scaled (§4.3),
/// softer across the layers as the shell is: at 100 % it is the solid.
pub fn element_material(
    solid: &PrintedSolid,
    build: [f64; 3],
    fraction: f64,
    infill: f64,
) -> Constitutive {
    let share = blended(fraction, infill.clamp(0.0, 1.0));
    solid
        .global(build)
        .map(|row| row.map(|value| share * value))
}

/// The material's safety factor (manual §4.7): the tensile strength
/// scaled by the element's relative factor over the von Mises stress,
/// capped.
pub fn material_safety(stress: &SymTensor, tensile: f64, relative: f64) -> f64 {
    let vm = stress.von_mises();
    if vm <= 0.0 {
        return SAFETY_CAP;
    }
    (tensile * relative / vm).min(SAFETY_CAP)
}

/// The stress across the layers and the shear along them, in the build
/// direction's frame.
fn on_layer(stress: &SymTensor, build: [f64; 3]) -> (f64, f64) {
    let b = unit(build);
    let [xx, yy, zz, xy, yz, zx] = stress.0;
    let t = [
        xx * b[0] + xy * b[1] + zx * b[2],
        xy * b[0] + yy * b[1] + yz * b[2],
        zx * b[0] + yz * b[1] + zz * b[2],
    ];
    let normal = t[0] * b[0] + t[1] * b[1] + t[2] * b[2];
    let shear = [0, 1, 2].map(|i| t[i] - normal * b[i]);
    let tau = (shear[0] * shear[0] + shear[1] * shear[1] + shear[2] * shear[2]).sqrt();
    (normal, tau)
}

/// The material's safety factor on a level section of which the share
/// `layers` holds: the tensile strength over the von Mises stress of what
/// passes through it, pressed or pulled, capped.
pub fn section_safety(stress: &SymTensor, build: [f64; 3], tensile: f64, layers: f64) -> f64 {
    let (normal, tau) = on_layer(stress, build);
    let passing = (normal * normal + 3.0 * tau * tau).sqrt();
    if passing <= 0.0 {
        return SAFETY_CAP;
    }
    (tensile * layers / passing).min(SAFETY_CAP)
}

/// The layer adhesion's safety factor (manual §4.7): tension across the
/// layers and shear along them in the build direction's frame,
/// `(⟨σ_zz⟩₊/(σ_t,z rel))² + (τ/(τ_z rel))² = 1/SF²`, capped.
pub fn layer_safety(
    stress: &SymTensor,
    build: [f64; 3],
    tensile_z: f64,
    shear_z: f64,
    relative: f64,
) -> f64 {
    let (normal, tau) = on_layer(stress, build);
    let tension = normal.max(0.0) / (tensile_z * relative);
    let sliding = tau / (shear_z * relative);
    let q = tension * tension + sliding * sliding;
    if q <= 0.0 {
        return SAFETY_CAP;
    }
    (1.0 / q.sqrt()).min(SAFETY_CAP)
}

fn unit(v: [f64; 3]) -> [f64; 3] {
    let length = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
    if length > 0.0 {
        v.map(|x| x / length)
    } else {
        [0.0, 0.0, 1.0]
    }
}

fn invert3(m: [[f64; 3]; 3]) -> [[f64; 3]; 3] {
    let det = m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0]);
    let cof =
        |r0: usize, r1: usize, c0: usize, c1: usize| m[r0][c0] * m[r1][c1] - m[r0][c1] * m[r1][c0];
    [
        [
            cof(1, 2, 1, 2) / det,
            -cof(0, 2, 1, 2) / det,
            cof(0, 1, 1, 2) / det,
        ],
        [
            -cof(1, 2, 0, 2) / det,
            cof(0, 2, 0, 2) / det,
            -cof(0, 1, 0, 2) / det,
        ],
        [
            cof(1, 2, 0, 1) / det,
            -cof(0, 2, 0, 1) / det,
            cof(0, 1, 0, 1) / det,
        ],
    ]
}

/// The Voigt index of a pair of tensor indices (11, 22, 33, 12, 23, 31).
fn voigt(i: usize, j: usize) -> usize {
    match (i.min(j), i.max(j)) {
        (0, 0) => 0,
        (1, 1) => 1,
        (2, 2) => 2,
        (0, 1) => 3,
        (1, 2) => 4,
        _ => 5,
    }
}

/// `d` given in a frame whose third axis is `build`, in global
/// coordinates: `C'_pqrs = A_pi A_qj A_rk A_sl C_ijkl` with `A`'s columns
/// the frame's axes. With engineering shears the Voigt `D` holds the
/// tensor's components directly.
fn rotate(d: &Constitutive, build: [f64; 3]) -> Constitutive {
    let e3 = unit(build);
    // Any first axis normal to the build direction: the material is the
    // same about it.
    let helper = if e3[0].abs() < 0.9 {
        [1.0, 0.0, 0.0]
    } else {
        [0.0, 1.0, 0.0]
    };
    let dot = helper[0] * e3[0] + helper[1] * e3[1] + helper[2] * e3[2];
    let e1 = unit([0, 1, 2].map(|i| helper[i] - dot * e3[i]));
    let e2 = [
        e3[1] * e1[2] - e3[2] * e1[1],
        e3[2] * e1[0] - e3[0] * e1[2],
        e3[0] * e1[1] - e3[1] * e1[0],
    ];
    let a = [
        [e1[0], e2[0], e3[0]],
        [e1[1], e2[1], e3[1]],
        [e1[2], e2[2], e3[2]],
    ];
    let c = |i: usize, j: usize, k: usize, l: usize| d[voigt(i, j)][voigt(k, l)];
    let mut out = [[0.0; 6]; 6];
    let pairs = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];
    for (row, &(p, q)) in pairs.iter().enumerate() {
        for (col, &(r, s)) in pairs.iter().enumerate() {
            let mut sum = 0.0;
            for i in 0..3 {
                for j in 0..3 {
                    let aij = a[p][i] * a[q][j];
                    if aij == 0.0 {
                        continue;
                    }
                    for k in 0..3 {
                        for l in 0..3 {
                            sum += aij * a[r][k] * a[s][l] * c(i, j, k, l);
                        }
                    }
                }
            }
            out[row][col] = sum;
        }
    }
    out
}

/// How a part is printed (manual §4.4): walls of `wall_loops` lines of
/// `line_width` along its sides, `top_layers` and `bottom_layers` of
/// `layer_height` under its top and over its bottom faces, the rest infill
/// of `infill_density` (0 to 1) in `infill_pattern`, layers stacked along
/// `build`.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintLayout {
    pub layer_height: f64,
    pub line_width: f64,
    pub wall_loops: u32,
    pub top_layers: u32,
    pub bottom_layers: u32,
    pub infill_density: f64,
    pub infill_pattern: String,
    pub build: [f64; 3],
}

impl PrintLayout {
    /// The walls' thickness: the first line's width and, for every further
    /// one, the lines' spacing. A line is printed as a flat strip with round
    /// ends, `layer_height` high; the slicer sets the next so close that the
    /// two fill the gap their round ends leave between them, `layer_height ·
    /// (1 − π/4)` nearer than a width (mitcad#6645).
    pub fn wall_thickness(&self) -> f64 {
        if self.wall_loops == 0 {
            return 0.0;
        }
        let overlap = self.layer_height * (1.0 - std::f64::consts::FRAC_PI_4);
        let spacing = (self.line_width - overlap).max(0.0);
        self.line_width + f64::from(self.wall_loops - 1) * spacing
    }

    /// The top skin's thickness: `top_layers · layer_height` (manual §4.4).
    pub fn top_thickness(&self) -> f64 {
        f64::from(self.top_layers) * self.layer_height
    }

    /// The bottom skin's thickness (manual §4.4).
    pub fn bottom_thickness(&self) -> f64 {
        f64::from(self.bottom_layers) * self.layer_height
    }

    /// The shell's three thicknesses.
    pub(crate) fn thicknesses(&self) -> Thicknesses {
        Thicknesses {
            wall: self.wall_thickness(),
            top: self.top_thickness(),
            bottom: self.bottom_thickness(),
        }
    }

    /// Why the values make no print, if they do not.
    pub fn check(&self) -> Result<(), String> {
        if !(self.layer_height > 0.0 && self.layer_height.is_finite()) {
            return Err("the layer height must be positive".to_owned());
        }
        if !(self.line_width > 0.0 && self.line_width.is_finite()) {
            return Err("the line width must be positive".to_owned());
        }
        if !(0.0..=1.0).contains(&self.infill_density) {
            return Err("the infill density must be from 0 to 100 %".to_owned());
        }
        let b = self.build;
        let length = (b[0] * b[0] + b[1] * b[1] + b[2] * b[2]).sqrt();
        if !(length > 0.0 && length.is_finite()) {
            return Err("the build direction must not be zero".to_owned());
        }
        Ok(())
    }
}

/// A body's printed material and its strengths (MPa): the solid's
/// stiffness, the tensile strength in the layers' plane and across them,
/// the shear strength along the layers, and its density (g/cm³).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintedBody {
    pub solid: PrintedSolid,
    pub tensile: f64,
    pub tensile_z: f64,
    pub shear_z: f64,
    pub density: f64,
}

/// What a solved printed part keeps beside its static results: the build
/// direction, each element's covered fraction of the shell and its strength
/// beside the solid's (manual §4.4), the infill density, whether the infill
/// pattern has laws of its own ([`infill_law`]), and each body's strengths
/// and density.
#[derive(Clone, Debug, PartialEq)]
pub struct PrintedResults {
    pub build: [f64; 3],
    pub fraction: Vec<f64>,
    pub relative: Vec<f64>,
    /// Each element's strength across the layers beside the solid's: its
    /// walls' share whole (its whole shell's over a hollow), the rest its
    /// infill's; none for one wholly in a
    /// top or bottom skin, whose neighbours decide at the nodes they share.
    pub layers: Vec<Option<f64>>,
    pub infill_density: f64,
    pub calibrated: bool,
    pub bodies: Vec<PrintedStrength>,
    /// Each element's infill density when it differs by place (infill
    /// zones, mitcad#6068); empty: `infill_density` everywhere.
    pub infill: Vec<f64>,
    /// What the study's infill optimisation found (mitcad#6068); its
    /// chosen design is the printed part these results are of.
    pub optimised: Option<Box<InfillResults>>,
}

/// A body's strengths (MPa) and density (g/cm³) in the results.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PrintedStrength {
    pub tensile: f64,
    pub tensile_z: f64,
    pub shear_z: f64,
    pub density: f64,
}

/// Which of a printed part's safety factors (manual §4.7).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PrintedSafety {
    /// The material's: `σ_t · rel / σ_vM`.
    Material,
    /// The layer adhesion's.
    Layer,
    /// The lower of the two, the part's (manual §4.7: `SF = min`).
    Worst,
}

impl PrintedSafety {
    /// By its quantity name: `material_safety`, `layer_safety`,
    /// `print_safety`.
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "material_safety" => Some(Self::Material),
            "layer_safety" => Some(Self::Layer),
            "print_safety" => Some(Self::Worst),
            _ => None,
        }
    }
}

/// Boundary triangles in a uniform grid, for the distances from a point to
/// those near it.
struct TriangleGrid {
    cell: f64,
    cells: std::collections::HashMap<[i64; 3], Vec<usize>>,
    triangles: Vec<[[f64; 3]; 3]>,
}

impl TriangleGrid {
    fn new(triangles: Vec<[[f64; 3]; 3]>, radius: f64) -> Self {
        // Cells no smaller than the distance asked (a query then looks at
        // a few cells) nor than the triangles' mean size (a triangle then
        // lies in a few cells).
        let mean = if triangles.is_empty() {
            radius
        } else {
            triangles
                .iter()
                .map(|t| {
                    (0..3)
                        .map(|k| {
                            let low = t[0][k].min(t[1][k]).min(t[2][k]);
                            let high = t[0][k].max(t[1][k]).max(t[2][k]);
                            high - low
                        })
                        .fold(0.0, f64::max)
                })
                .sum::<f64>()
                / triangles.len() as f64
        };
        let cell = radius.max(mean).max(1e-6);
        let mut cells: std::collections::HashMap<[i64; 3], Vec<usize>> =
            std::collections::HashMap::new();
        for (index, t) in triangles.iter().enumerate() {
            let low: [i64; 3] =
                std::array::from_fn(|k| (t[0][k].min(t[1][k]).min(t[2][k]) / cell).floor() as i64);
            let high: [i64; 3] =
                std::array::from_fn(|k| (t[0][k].max(t[1][k]).max(t[2][k]) / cell).floor() as i64);
            for x in low[0]..=high[0] {
                for y in low[1]..=high[1] {
                    for z in low[2]..=high[2] {
                        cells.entry([x, y, z]).or_default().push(index);
                    }
                }
            }
        }
        Self {
            cell,
            cells,
            triangles,
        }
    }

    /// Gives each triangle of the cells within `radius` of `p`, by its
    /// index and the squared distance from `p` to it, to `found`.
    fn visit(&self, p: [f64; 3], radius: f64, mut found: impl FnMut(usize, f64)) {
        if self.triangles.is_empty() || radius <= 0.0 {
            return;
        }
        let low: [i64; 3] = std::array::from_fn(|k| ((p[k] - radius) / self.cell).floor() as i64);
        let high: [i64; 3] = std::array::from_fn(|k| ((p[k] + radius) / self.cell).floor() as i64);
        for x in low[0]..=high[0] {
            for y in low[1]..=high[1] {
                for z in low[2]..=high[2] {
                    let Some(list) = self.cells.get(&[x, y, z]) else {
                        continue;
                    };
                    for &index in list {
                        let [a, b, c] = self.triangles[index];
                        found(index, triangle_distance_squared(p, a, b, c));
                    }
                }
            }
        }
    }
}

/// The squared distance from `p` to the triangle `a b c`: the closest
/// point by its Voronoi region (C. Ericson, *Real-Time Collision
/// Detection*, Morgan Kaufmann 2005, §5.1.5).
fn triangle_distance_squared(p: [f64; 3], a: [f64; 3], b: [f64; 3], c: [f64; 3]) -> f64 {
    let sub = |u: [f64; 3], v: [f64; 3]| [u[0] - v[0], u[1] - v[1], u[2] - v[2]];
    let dot = |u: [f64; 3], v: [f64; 3]| u[0] * v[0] + u[1] * v[1] + u[2] * v[2];
    let at = |s: f64, u: [f64; 3], t: f64, v: [f64; 3]| {
        [
            a[0] + s * u[0] + t * v[0],
            a[1] + s * u[1] + t * v[1],
            a[2] + s * u[2] + t * v[2],
        ]
    };
    let ab = sub(b, a);
    let ac = sub(c, a);
    let ap = sub(p, a);
    let d1 = dot(ab, ap);
    let d2 = dot(ac, ap);
    let closest = if d1 <= 0.0 && d2 <= 0.0 {
        a
    } else {
        let bp = sub(p, b);
        let d3 = dot(ab, bp);
        let d4 = dot(ac, bp);
        if d3 >= 0.0 && d4 <= d3 {
            b
        } else {
            let vc = d1 * d4 - d3 * d2;
            if vc <= 0.0 && d1 >= 0.0 && d3 <= 0.0 {
                at(d1 / (d1 - d3), ab, 0.0, ac)
            } else {
                let cp = sub(p, c);
                let d5 = dot(ab, cp);
                let d6 = dot(ac, cp);
                if d6 >= 0.0 && d5 <= d6 {
                    c
                } else {
                    let vb = d5 * d2 - d1 * d6;
                    if vb <= 0.0 && d2 >= 0.0 && d6 <= 0.0 {
                        at(0.0, ab, d2 / (d2 - d6), ac)
                    } else {
                        let va = d3 * d6 - d5 * d4;
                        if va <= 0.0 && (d4 - d3) >= 0.0 && (d5 - d6) >= 0.0 {
                            let w = (d4 - d3) / ((d4 - d3) + (d5 - d6));
                            [
                                b[0] + w * (c[0] - b[0]),
                                b[1] + w * (c[1] - b[1]),
                                b[2] + w * (c[2] - b[2]),
                            ]
                        } else {
                            let denominator = va + vb + vc;
                            if denominator.abs() < f64::MIN_POSITIVE {
                                a
                            } else {
                                at(vb / denominator, ab, vc / denominator, ac)
                            }
                        }
                    }
                }
            }
        }
    };
    let d = sub(p, closest);
    dot(d, d)
}

/// The order of the lattice of points an element is sampled at: the
/// points of barycentric coordinates `(i, j, k, l) / N`, `i + j + k + l =
/// N` (35 points for `N = 4`).
const SAMPLE_ORDER: usize = 4;

/// Each element's covered fraction of the shell (manual §4.4): the share
/// of its volume within the walls' and the skins' thickness of the faces
/// they lie along ([`ShellBands::shell`]).
pub fn shell_fractions(mesh: &Mesh, layout: &PrintLayout) -> Vec<f64> {
    element_shells(mesh, layout)
        .iter()
        .map(|shell| shell.whole)
        .collect()
}

/// Each element's shares of the shell.
fn element_shells(mesh: &Mesh, layout: &PrintLayout) -> Vec<ElementShell> {
    let bands = ShellBands::new(mesh, layout.build, layout.thicknesses());
    let pieces = Pieces::new();
    mesh.elements
        .iter()
        .map(|element| {
            bands.shell(
                &pieces,
                &element_corners(mesh, element),
                layout.thicknesses(),
            )
        })
        .collect()
}

/// The shell of a print in a mesh's elements, kept for the prints of other
/// infills (mitcad#7781): it follows the walls, the skins and the build
/// direction, not the infill. Each element's takes the distances from up to 36
/// of its points to the faces near them, and a search for the lightest print
/// tries up to some forty prints of one shell.
#[derive(Clone, Debug)]
pub struct PrintShell {
    build: [f64; 3],
    thickness: Thicknesses,
    shells: Vec<ElementShell>,
}

impl PrintShell {
    /// The shell of the print `layout` in the elements of `mesh`.
    fn new(mesh: &Mesh, layout: &PrintLayout) -> Self {
        Self {
            build: layout.build,
            thickness: layout.thicknesses(),
            shells: element_shells(mesh, layout),
        }
    }

    /// Whether the print `layout` has this shell, in the same mesh.
    fn is_of(&self, layout: &PrintLayout) -> bool {
        self.build == layout.build && self.thickness == layout.thicknesses()
    }
}

/// A share this near 1 is the whole element.
const WHOLE: f64 = 1.0 - 1e-9;

/// An element's shares in the shell: by its walls, and by its walls and
/// skins together.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ElementShell {
    pub wall: f64,
    pub whole: f64,
}

/// An element's corners.
fn element_corners(mesh: &Mesh, element: &crate::mesh::Tet10) -> [[f64; 3]; 4] {
    std::array::from_fn(|c| mesh.nodes[element.nodes[c]])
}

/// The point of barycentric coordinates `weights` in an element.
fn sample_point(corners: &[[f64; 3]; 4], weights: &[f64; 4]) -> [f64; 3] {
    std::array::from_fn(|k| (0..4).map(|c| weights[c] * corners[c][k]).sum::<f64>())
}

/// An element cut twice into eight: its lattice points' barycentric
/// coordinates ([`SAMPLE_ORDER`]) and the 64 pieces of equal volume between
/// them, by their corners among the points.
struct Pieces {
    points: Vec<[f64; 4]>,
    pieces: Vec<[usize; 4]>,
}

impl Pieces {
    fn new() -> Self {
        let n = SAMPLE_ORDER;
        let mut whole = [[0usize; 4]; 4];
        for (i, corner) in whole.iter_mut().enumerate() {
            corner[i] = n;
        }
        let mut lattice: Vec<[usize; 4]> = Vec::new();
        let pieces = eighths(whole)
            .into_iter()
            .flat_map(eighths)
            .map(|piece| {
                piece.map(|corner| {
                    lattice
                        .iter()
                        .position(|p| *p == corner)
                        .unwrap_or_else(|| {
                            lattice.push(corner);
                            lattice.len() - 1
                        })
                })
            })
            .collect();
        Self {
            points: lattice
                .into_iter()
                .map(|p| p.map(|x| x as f64 / n as f64))
                .collect(),
            pieces,
        }
    }

    /// Each point's weight in the mean over the element: a quarter of every
    /// piece it is a corner of, exact for what changes evenly.
    fn weights(&self) -> Vec<f64> {
        let mut weights = vec![0.0; self.points.len()];
        let one = 0.25 / self.pieces.len() as f64;
        for corner in self.pieces.iter().flatten() {
            weights[*corner] += one;
        }
        weights
    }
}

/// A tetrahedron's eight pieces of equal volume: one at each corner, and
/// the octahedron between them in four round one of its diagonals.
fn eighths([a, b, c, d]: [[usize; 4]; 4]) -> [[[usize; 4]; 4]; 8] {
    let middle =
        |p: [usize; 4], q: [usize; 4]| -> [usize; 4] { std::array::from_fn(|k| (p[k] + q[k]) / 2) };
    let (ab, bc, ca) = (middle(a, b), middle(b, c), middle(c, a));
    let (ad, bd, cd) = (middle(a, d), middle(b, d), middle(c, d));
    [
        [a, ab, ca, ad],
        [b, ab, bc, bd],
        [c, bc, ca, cd],
        [d, ad, bd, cd],
        [ab, cd, bc, bd],
        [ab, cd, bd, ad],
        [ab, cd, ad, ca],
        [ab, cd, ca, bc],
    ]
}

/// The share of a tetrahedron's volume where a value that changes evenly
/// between its corners' `values` is below `limit` (the share of states
/// below an energy: P. E. Bloechl, O. Jepsen, O. K. Andersen, Phys. Rev. B
/// 49 (1994) 16223, appendix A).
fn share_below(mut values: [f64; 4], limit: f64) -> f64 {
    values.sort_unstable_by(f64::total_cmp);
    let [a, b, c, d] = values;
    if limit <= a {
        0.0
    } else if limit >= d {
        1.0
    } else if limit < b {
        (limit - a).powi(3) / ((b - a) * (c - a) * (d - a))
    } else if limit < c {
        let x = limit - b;
        let first = b - a;
        (first * first + 3.0 * first * x + 3.0 * x * x
            - ((c - a) + (d - b)) / ((c - b) * (d - b)) * x.powi(3))
            / ((c - a) * (d - a))
    } else {
        1.0 - (d - limit).powi(3) / ((d - a) * (d - b) * (d - c))
    }
}

/// The three thicknesses of a shell: its walls', its top skin's and its
/// bottom skin's (manual §4.4).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Thicknesses {
    pub wall: f64,
    pub top: f64,
    pub bottom: f64,
}

impl Thicknesses {
    /// The largest of the three.
    fn largest(self) -> f64 {
        self.wall.max(self.top).max(self.bottom)
    }
}

/// How a boundary face lies in the print: the sine of its angle from level
/// (1 an upright face, 0 a level one) and the cosine, positive on a face
/// that looks along the build direction.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Slope {
    across: f64,
    along: f64,
}

impl Slope {
    fn new(normal: [f64; 3], build: [f64; 3]) -> Self {
        let n = unit(normal);
        let b = unit(build);
        let along = (n[0] * b[0] + n[1] * b[1] + n[2] * b[2]).clamp(-1.0, 1.0);
        Self {
            across: (1.0 - along * along).max(0.0).sqrt(),
            along,
        }
    }

    /// The shell's thicknesses square to the face (mitcad#6645): its walls
    /// are `thickness.wall` thick in the layers' plane, its skins as thick
    /// along the build direction, so on a face at the angle `θ` from level
    /// `wall · sin θ` and `skin · cos θ`. The two lie over each other, so
    /// the shell there is the thicker one.
    fn thicknesses(self, thickness: Thicknesses) -> (f64, f64) {
        let skin = if self.along >= 0.0 {
            thickness.top
        } else {
            thickness.bottom
        };
        (thickness.wall * self.across, skin * self.along.abs())
    }
}

/// Which band of the shell a point's depth is under: the faces where the
/// walls make the shell, the top and the bottom faces where the skins do,
/// and every face's walls, also where a skin is thicker.
const BAND_WALL: usize = 0;
const BAND_TOP: usize = 1;
const BAND_BOTTOM: usize = 2;
const BAND_SIDES: usize = 3;

/// A shell thinner than this (mm) on a face is none: rounding on a level or
/// an upright one.
const NO_SHELL: f64 = 1e-6;

/// A mesh's boundary with how each face lies in the print, for the shell's
/// covered fraction of a set of points.
pub(crate) struct ShellBands {
    faces: TriangleGrid,
    slopes: Vec<Slope>,
}

impl ShellBands {
    /// The boundary of `mesh` printed along `build`, for thicknesses of
    /// about `thickness` (larger ones take longer, no more).
    pub(crate) fn new(mesh: &Mesh, build: [f64; 3], thickness: Thicknesses) -> Self {
        let mut faces = Vec::new();
        let mut slopes = Vec::new();
        for (element, local) in crate::surface::outer_faces(mesh) {
            let nodes = mesh.elements[element].nodes;
            let face = crate::mesh::TET10_FACES[local];
            let t = [
                mesh.nodes[nodes[face[0]]],
                mesh.nodes[nodes[face[1]]],
                mesh.nodes[nodes[face[2]]],
            ];
            let u = [t[1][0] - t[0][0], t[1][1] - t[0][1], t[1][2] - t[0][2]];
            let v = [t[2][0] - t[0][0], t[2][1] - t[0][1], t[2][2] - t[0][2]];
            let normal = [
                u[1] * v[2] - u[2] * v[1],
                u[2] * v[0] - u[0] * v[2],
                u[0] * v[1] - u[1] * v[0],
            ];
            faces.push(t);
            slopes.push(Slope::new(normal, build));
        }
        Self {
            faces: TriangleGrid::new(faces, thickness.largest()),
            slopes,
        }
    }

    /// How far `p` is from the inner side of each band of the shell (below
    /// zero inside it), at most `reach`.
    fn depths(&self, p: [f64; 3], reach: f64, thickness: Thicknesses) -> [f64; 4] {
        let mut least = [reach; 4];
        let far = reach + thickness.largest();
        self.faces.visit(p, far, |index, squared| {
            if squared >= far * far {
                return;
            }
            let distance = squared.sqrt();
            let slope = self.slopes[index];
            let (wall, skin) = slope.thicknesses(thickness);
            if wall > NO_SHELL {
                least[BAND_SIDES] = least[BAND_SIDES].min(distance - wall);
            }
            let (band, thick) = if wall >= skin {
                (BAND_WALL, wall)
            } else if slope.along >= 0.0 {
                (BAND_TOP, skin)
            } else {
                (BAND_BOTTOM, skin)
            };
            if thick > NO_SHELL {
                least[band] = least[band].min(distance - thick);
            }
        });
        least
    }

    /// An element's shares of the shell: the volume within the walls'
    /// thickness of a face they make the shell of, and within the skins' of
    /// a top or bottom face, joined piece by piece as `1 − (1 − f_w)(1 −
    /// f_s)` (manual §4.4). In each of its 64 pieces the distance to the
    /// faces is taken as even between the corners, so that the share is
    /// exact beside a flat face however thin the band is.
    fn shell(
        &self,
        pieces: &Pieces,
        corners: &[[f64; 3]; 4],
        thickness: Thicknesses,
    ) -> ElementShell {
        let mut longest = 0.0f64;
        for i in 0..4 {
            for j in 0..i {
                let squared: f64 = (0..3)
                    .map(|k| (corners[i][k] - corners[j][k]).powi(2))
                    .sum();
                longest = longest.max(squared.sqrt());
            }
        }
        // No band reaches the element, whose points are all within its
        // longest edge of its centre.
        let centre = self.depths(sample_point(corners, &[0.25; 4]), longest, thickness);
        if centre.iter().all(|depth| *depth >= longest) {
            return ElementShell::default();
        }
        // A piece is within half the longest edge: beyond that from the band
        // the distance does not matter.
        let depths: Vec<[f64; 4]> = pieces
            .points
            .iter()
            .map(|w| self.depths(sample_point(corners, w), 0.5 * longest, thickness))
            .collect();
        let mut sum = ElementShell::default();
        for piece in &pieces.pieces {
            let covered = |band: usize| share_below(piece.map(|corner| depths[corner][band]), 0.0);
            // Opposite skins add and clamp (manual §4.4).
            let skin = (covered(BAND_TOP) + covered(BAND_BOTTOM)).min(1.0);
            sum.wall += covered(BAND_SIDES);
            sum.whole += 1.0 - (1.0 - covered(BAND_WALL)) * (1.0 - skin);
        }
        let count = pieces.pieces.len() as f64;
        ElementShell {
            wall: sum.wall / count,
            whole: sum.whole / count,
        }
    }

    /// The shares of a cube of side `size` about `centre` (mitcad#6068),
    /// joined as [`ShellBands::shell`]: a cube wholly inside or outside
    /// every band by its centre's distance at once, any other the mean of
    /// its `3 × 3 × 3` cells' (the manual's §4.5 samples a cell so), each
    /// covered as far as the band's inner side, a plane at that distance,
    /// reaches through it: exact for faces along the grid however thin the
    /// band is.
    pub(crate) fn cube_shell(
        &self,
        centre: [f64; 3],
        size: f64,
        thickness: Thicknesses,
    ) -> ElementShell {
        let half = size * 3f64.sqrt() / 2.0;
        let middle = self.depths(centre, half, thickness);
        if middle.iter().all(|depth| *depth >= half) {
            return ElementShell::default();
        }
        if middle[BAND_SIDES] <= -half {
            return ElementShell {
                wall: 1.0,
                whole: 1.0,
            };
        }
        let cell = size / 3.0;
        let (mut wall, mut skin, mut sides) = (0.0, 0.0, 0.0);
        for i in 0..27 {
            let step = [i % 3, (i / 3) % 3, i / 9];
            let p = std::array::from_fn(|d| centre[d] + (step[d] as f64 - 1.0) * cell);
            let cover = self
                .depths(p, cell, thickness)
                .map(|depth| (0.5 - depth / cell).clamp(0.0, 1.0));
            wall += cover[BAND_WALL];
            // Opposite skins add and clamp (manual §4.4).
            skin += (cover[BAND_TOP] + cover[BAND_BOTTOM]).min(1.0);
            sides += cover[BAND_SIDES];
        }
        let inside = middle[..BAND_SIDES].iter().any(|depth| *depth <= -half);
        ElementShell {
            wall: sides / 27.0,
            whole: if inside {
                1.0
            } else {
                1.0 - (1.0 - wall / 27.0) * (1.0 - skin / 27.0)
            },
        }
    }
}

/// An element's infill: its mean density, and its mean stiffness and
/// strength relative to the solid's (the law's mean, not the law of the
/// mean: an element across two zones takes each zone's by its volume, as
/// §4.4's blend).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ElementInfill {
    pub density: f64,
    pub ratio: f64,
    pub strength: f64,
    pub layers: f64,
}

impl ElementInfill {
    /// Of one density everywhere.
    pub fn uniform(law: InfillLaw, density: f64) -> Self {
        Self {
            density,
            ratio: infill_ratio(law, density),
            strength: infill_strength(law, density),
            layers: infill_layer_strength(law, density),
        }
    }
}

/// Each element's infill when its density differs by place (mitcad#6068):
/// the means of `density` there over the element's volume.
pub fn element_infills(
    mesh: &Mesh,
    law: InfillLaw,
    density: &dyn Fn([f64; 3]) -> f64,
) -> Vec<ElementInfill> {
    let pieces = Pieces::new();
    let weights = pieces.weights();
    mesh.elements
        .iter()
        .map(|element| {
            let corners = element_corners(mesh, element);
            let mut mean = ElementInfill {
                density: 0.0,
                ratio: 0.0,
                strength: 0.0,
                layers: 0.0,
            };
            for (point, weight) in pieces.points.iter().zip(&weights) {
                let rho = density(sample_point(&corners, point)).clamp(0.0, 1.0);
                let there = ElementInfill::uniform(law, rho);
                mean.density += weight * there.density;
                mean.ratio += weight * there.ratio;
                mean.strength += weight * there.strength;
                mean.layers += weight * there.layers;
            }
            mean
        })
        .collect()
}

/// Each element's material and the results' printed part: the shell
/// fractions ([`shell_fractions`]), the infill's relative stiffness by its
/// pattern (§4.3) and each element's blend (§4.4) of its body's printed
/// solid. `bodies` are by the mesh's body index.
pub fn printed_materials(
    mesh: &Mesh,
    layout: &PrintLayout,
    bodies: &[PrintedBody],
) -> Result<(Vec<Constitutive>, PrintedResults), String> {
    zoned_materials(mesh, layout, bodies, &[])
}

/// [`printed_materials`] with each element's own infill (mitcad#6068,
/// [`element_infills`]); none given: the layout's density everywhere.
pub fn zoned_materials(
    mesh: &Mesh,
    layout: &PrintLayout,
    bodies: &[PrintedBody],
    infills: &[ElementInfill],
) -> Result<(Vec<Constitutive>, PrintedResults), String> {
    zoned_materials_after(&mut None, mesh, layout, bodies, infills)
}

/// [`zoned_materials`] of one of several prints of the same `mesh`
/// (mitcad#7781): `last` is the shell of the print before, none for the first
/// one. It is taken when this print has it too, else this one's is found and
/// left there.
pub fn zoned_materials_after(
    last: &mut Option<PrintShell>,
    mesh: &Mesh,
    layout: &PrintLayout,
    bodies: &[PrintedBody],
    infills: &[ElementInfill],
) -> Result<(Vec<Constitutive>, PrintedResults), String> {
    layout.check()?;
    for body in bodies {
        body.solid.check()?;
        if !(body.tensile > 0.0 && body.tensile_z > 0.0 && body.shear_z > 0.0) {
            return Err("the strengths must be positive".to_owned());
        }
    }
    let (law, calibrated) = infill_law(&layout.infill_pattern);
    let uniform = ElementInfill::uniform(law, layout.infill_density);
    let shell = last
        .take()
        .filter(|shell| shell.is_of(layout))
        .unwrap_or_else(|| PrintShell::new(mesh, layout));
    let shells = &last.insert(shell).shells;
    let mut materials = Vec::with_capacity(mesh.elements.len());
    let mut relative = Vec::with_capacity(mesh.elements.len());
    let mut layers = Vec::with_capacity(mesh.elements.len());
    for (index, (element, shell)) in mesh.elements.iter().zip(shells).enumerate() {
        let body = bodies
            .get(element.body)
            .ok_or_else(|| format!("no printed material for body {}", element.body))?;
        let infill = infills.get(index).unwrap_or(&uniform);
        materials.push(element_material(
            &body.solid,
            layout.build,
            shell.whole,
            infill.ratio,
        ));
        relative.push(blended(shell.whole, infill.strength));
        let in_a_skin = shell.whole >= WHOLE && shell.wall < WHOLE;
        // Only the floor left (a mean over zones may round it up): a hollow,
        // judged by its strain.
        let holds = if infill.layers <= 1.001 * INFILL_FLOOR {
            shell.whole
        } else {
            shell.wall
        };
        layers.push((!in_a_skin).then(|| blended(holds, infill.layers)));
    }
    Ok((
        materials,
        PrintedResults {
            build: unit(layout.build),
            fraction: shells.iter().map(|shell| shell.whole).collect(),
            relative,
            layers,
            infill_density: layout.infill_density,
            calibrated,
            bodies: bodies
                .iter()
                .map(|b| PrintedStrength {
                    tensile: b.tensile,
                    tensile_z: b.tensile_z,
                    shear_z: b.shear_z,
                    density: b.density,
                })
                .collect(),
            infill: infills.iter().map(|i| i.density).collect(),
            optimised: None,
        },
    ))
}

impl PrintedResults {
    /// Each node's relative factor: the mean of its elements'.
    pub fn nodal_relative(&self, mesh: &Mesh) -> Vec<f64> {
        let mut sums = vec![0.0; mesh.nodes.len()];
        let mut counts = vec![0usize; mesh.nodes.len()];
        for (element, &rel) in mesh.elements.iter().zip(&self.relative) {
            for &node in &element.nodes {
                sums[node] += rel;
                counts[node] += 1;
            }
        }
        sums.iter()
            .zip(&counts)
            .map(|(sum, &n)| if n > 0 { sum / n as f64 } else { 1.0 })
            .collect()
    }

    /// Each node's strength across the layers beside the solid's: the mean
    /// of its elements' that are not wholly in a top or bottom skin (the
    /// stress across a level face is the same on both sides of it, and the
    /// weaker side breaks), whole where all are.
    pub fn nodal_layers(&self, mesh: &Mesh) -> Vec<f64> {
        let mut sums = vec![(0.0, 0usize); mesh.nodes.len()];
        for (element, layers) in mesh.elements.iter().zip(&self.layers) {
            if let Some(layers) = layers {
                for &node in &element.nodes {
                    sums[node].0 += layers;
                    sums[node].1 += 1;
                }
            }
        }
        sums.iter()
            .map(|&(sum, n)| if n > 0 { sum / n as f64 } else { 1.0 })
            .collect()
    }

    /// Whether the elements are too large for the shell: less than half of
    /// its volume is in elements that lie wholly in it. The shell is then
    /// blended with the infill beside it, which tells the deflection and the
    /// stresses only roughly.
    pub fn coarse(&self, mesh: &Mesh) -> bool {
        if self.infill.is_empty() && self.infill_density >= 1.0 {
            return false;
        }
        let (mut shell, mut resolved) = (0.0, 0.0);
        for (index, &f) in self.fraction.iter().enumerate() {
            let volume = f * crate::element::volume(&mesh.element_points(index));
            shell += volume;
            if f >= WHOLE {
                resolved += volume;
            }
        }
        shell > 0.0 && resolved < 0.5 * shell
    }

    /// A safety factor at each node of a load case's results, from the
    /// averaged stress and the node's relative factors (manual §4.7): the
    /// layer adhesion's by the strength across the layers, the material's
    /// the lower of the whole element's and of its level section's.
    pub fn node_safety(
        &self,
        mesh: &Mesh,
        result: &StaticResult,
        which: PrintedSafety,
    ) -> Vec<f64> {
        let stress = result.nodal_stress(mesh);
        let relative = self.nodal_relative(mesh);
        let layers = self.nodal_layers(mesh);
        let bodies = mesh.node_bodies();
        stress
            .iter()
            .enumerate()
            .map(|(node, tensor)| {
                let Some(body) = self.bodies.get(bodies[node]) else {
                    return SAFETY_CAP;
                };
                let (rel, across) = (relative[node], layers[node]);
                let material = || {
                    let whole = material_safety(tensor, body.tensile, rel);
                    // In solid plastic there is no weaker section.
                    if across < rel {
                        whole.min(section_safety(tensor, self.build, body.tensile, across))
                    } else {
                        whole
                    }
                };
                let layer =
                    || layer_safety(tensor, self.build, body.tensile_z, body.shear_z, across);
                match which {
                    PrintedSafety::Material => material(),
                    PrintedSafety::Layer => layer(),
                    PrintedSafety::Worst => material().min(layer()),
                }
            })
            .collect()
    }

    /// The lowest safety factor over every load case, with its node and
    /// case index.
    pub fn min_safety(
        &self,
        mesh: &Mesh,
        cases: &[StaticResult],
        which: PrintedSafety,
    ) -> Option<(usize, usize, f64)> {
        let mut best: Option<(usize, usize, f64)> = None;
        for (case, result) in cases.iter().enumerate() {
            for (node, value) in self
                .node_safety(mesh, result, which)
                .into_iter()
                .enumerate()
            {
                if best.is_none_or(|(_, _, low)| value < low) {
                    best = Some((case, node, value));
                }
            }
        }
        best
    }

    /// The lowest safety factor of each node over every load case, whatever
    /// breaks first, at most [`SAFETY_CAP`].
    pub fn lowest_by_node(&self, mesh: &Mesh, cases: &[StaticResult]) -> Vec<f64> {
        let mut lowest = vec![SAFETY_CAP; mesh.nodes.len()];
        for result in cases {
            let factors = self.node_safety(mesh, result, PrintedSafety::Worst);
            for (low, factor) in lowest.iter_mut().zip(factors) {
                *low = low.min(factor);
            }
        }
        lowest
    }

    /// The printed part's mass in grams: each element's volume times its
    /// solid share (the shell's fraction full, the rest at the infill
    /// density) times its body's density.
    pub fn mass(&self, mesh: &Mesh) -> f64 {
        mesh.elements
            .iter()
            .zip(&self.fraction)
            .enumerate()
            .map(|(index, (element, &f))| {
                let points: [[f64; 3]; 10] = std::array::from_fn(|k| mesh.nodes[element.nodes[k]]);
                let infill = self.infill.get(index).copied();
                let share = f + (1.0 - f) * infill.unwrap_or(self.infill_density);
                let density = self.bodies.get(element.body).map_or(0.0, |b| b.density);
                // mm³ · g/cm³ = 1e-3 g.
                crate::element::volume(&points) * share * density * 1e-3
            })
            .sum()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::element::isotropic_constitutive;
    use crate::material::Elastic;

    fn close(a: &Constitutive, b: &Constitutive, tolerance: f64) -> bool {
        a.iter()
            .flatten()
            .zip(b.iter().flatten())
            .all(|(x, y)| (x - y).abs() <= tolerance)
    }

    #[test]
    fn equal_moduli_make_the_isotropic_material_in_any_build_direction() {
        let solid = PrintedSolid {
            modulus: 3000.0,
            modulus_z: 3000.0,
            poisson: 0.35,
        };
        let iso = isotropic_constitutive(Elastic {
            lambda: 3000.0 * 0.35 / (1.35 * 0.3),
            mu: 3000.0 / 2.7,
        });
        for build in [[0.0, 0.0, 1.0], [1.0, 0.0, 0.0], [1.0, 2.0, -0.5]] {
            assert!(close(&solid.global(build), &iso, 1e-6), "{build:?}");
        }
    }

    #[test]
    fn the_build_direction_carries_the_z_modulus() {
        let solid = PrintedSolid {
            modulus: 3000.0,
            modulus_z: 2000.0,
            poisson: 0.3,
        };
        solid.check().unwrap();
        // A uniaxial stress along the build direction: strain σ / E_z.
        for build in [[0.0, 0.0, 1.0], [0.0, 1.0, 0.0]] {
            let d = solid.global(build);
            let axis = if build[2] == 1.0 { 2 } else { 1 };
            // Compliance by solving D e = σ for σ = unit along the axis.
            let s = invert6(d);
            assert!((s[axis][axis] - 1.0 / 2000.0).abs() < 1e-12, "{build:?}");
            let other = if axis == 2 { 0 } else { 2 };
            assert!((s[other][other] - 1.0 / 3000.0).abs() < 1e-12);
        }
    }

    /// Gyroid sliced and printed as infill: 3.18 MPa at 20 % (Manzur et al.
    /// 2026), and at 30 to 50 % 2.8 to 4.6 times under the raw PLA's 65 MPa
    /// times `ρ^1.5` along the layers (Metzner et al. 2022): PLA printed at
    /// 52.3 MPa is counted no stronger than the measured values, and no
    /// weaker than the lowest published law, `0.179 ρ^1.5`.
    #[test]
    fn gyroid_is_counted_no_stronger_than_it_was_measured() {
        let (gyroid, _) = infill_law("gyroid");
        assert!(52.3 * infill_strength(gyroid, 0.2) < 3.18);
        for rho in [0.3f64, 0.4, 0.5] {
            let strength = 52.3 * infill_strength(gyroid, rho);
            assert!(strength < 65.0 * rho.powf(1.5) / 4.6 + 1e-9, "{rho}");
            assert!(
                infill_strength(gyroid, rho) > 0.179 * rho.powf(1.5),
                "{rho}"
            );
        }
    }

    /// No infill alike in every direction is stiffer than the bound of
    /// Hashin and Shtrikman: a third of the solid at 50 %, 0.539 at 70 %
    /// (Poisson's ratio 1/3).
    #[test]
    fn no_infill_is_stiffer_than_an_isotropic_one_can_be() {
        let (k, g) = (
            1.0 / (3.0 * (1.0 - 2.0 / 3.0)),
            1.0 / (2.0 * (1.0 + 1.0 / 3.0)),
        );
        for pattern in ["gyroid", "cubic", "triangles", "grid"] {
            let (law, _) = infill_law(pattern);
            for step in 1..100 {
                let rho = f64::from(step) / 100.0;
                let bulk = k + (1.0 - rho) / (-1.0 / k + 3.0 * rho / (3.0 * k + 4.0 * g));
                let shear = g
                    + (1.0 - rho)
                        / (-1.0 / g + 6.0 * rho * (k + 2.0 * g) / (5.0 * g * (3.0 * k + 4.0 * g)));
                let bound = 9.0 * bulk * shear / (3.0 * bulk + shear);
                assert!(
                    infill_ratio(law, rho) <= bound * (1.0 + 1e-9),
                    "{pattern} at {rho}"
                );
            }
            assert_eq!(infill_ratio(law, 1.0), 1.0);
            assert_eq!(infill_strength(law, 1.0), 1.0);
        }
        let (gyroid, _) = infill_law("gyroid");
        assert!((infill_ratio(gyroid, 0.7) - 0.539).abs() < 1e-3);
    }

    /// Gibson and Ashby, ch. 4: a square grid of walls `t/l = ρ/2` pulled
    /// at 45° to them has `2 (t/l)³ = 0.0020` of the solid's stiffness and
    /// `(t/l)² = 0.010` of its strength at 20 %; a hexagonal one `(4/√3)
    /// (t/l)³` and `(2/3) (t/l)²`, `t/l = (√3/2) ρ`.
    #[test]
    fn grid_and_honeycomb_are_as_weak_as_their_walls_bend() {
        let (grid, known) = infill_law("grid");
        assert!(known);
        assert!((infill_ratio(grid, 0.2) - 0.0020).abs() < 1e-12);
        assert!((infill_strength(grid, 0.2) - 0.010).abs() < 1e-12);
        let (honeycomb, _) = infill_law("honeycomb");
        let wall = 3.0f64.sqrt() / 2.0 * 0.2;
        let stiffness = 4.0 / 3.0f64.sqrt() * wall.powi(3);
        assert!((infill_ratio(honeycomb, 0.2) - stiffness).abs() < 1e-12);
        assert!((infill_strength(honeycomb, 0.2) - 2.0 / 3.0 * wall * wall).abs() < 1e-12);
        // A post 100 × 100 mm with walls of 0.9 mm around 20 % grid, pulled
        // beside its lines: 1 − 0.982² of shell and 0.0020 inside.
        let shell = 1.0 - 0.982f64.powi(2);
        let post = blended(shell, infill_ratio(grid, 0.2));
        assert!((post - 0.0376).abs() < 1e-4, "{post}");
        // At 100 % a slicer prints it solid.
        assert_eq!(infill_ratio(grid, 1.0), 1.0);
        assert_eq!(infill_strength(grid, 1.0), 1.0);
        assert!(infill_ratio(grid, 0.999) > 0.98);
    }

    #[test]
    fn lines_side_by_side_and_lightning_carry_nothing() {
        for pattern in ["concentric", "alignedrectilinear", "lightning"] {
            let (law, _) = infill_law(pattern);
            assert!(!infill_carries(law), "{pattern}");
            assert_eq!(infill_ratio(law, 0.3), INFILL_FLOOR, "{pattern}");
            assert_eq!(infill_ratio(law, 1.0), 1.0, "{pattern}");
        }
        assert!(infill_carries(infill_law("grid").0));
    }

    #[test]
    fn the_laws_slope_and_inverse_are_theirs() {
        for pattern in ["gyroid", "cubic", "triangles", "grid"] {
            let (law, _) = infill_law(pattern);
            for rho in [0.1, 0.25, 0.36, 0.45, 0.65, 0.8, 0.95] {
                let step = 1e-6;
                let by_steps =
                    (infill_ratio(law, rho + step) - infill_ratio(law, rho - step)) / (2.0 * step);
                let slope = infill_slope(law, rho);
                assert!(
                    (slope - by_steps).abs() < 1e-5 * by_steps,
                    "{pattern} at {rho}: {slope} {by_steps}"
                );
                let back = infill_density_of(law, infill_ratio(law, rho));
                assert!((back - rho).abs() < 1e-9, "{pattern} at {rho}: {back}");
            }
        }
    }

    /// The volume of a tetrahedron cut parallel to a face, `1 − (1 −
    /// t/h)³`: 0.143 where the band is a twentieth of the height, 0.271 at a
    /// tenth, 0.561 at 0.24.
    #[test]
    fn a_thin_band_covers_its_volume_of_a_tetrahedron() {
        let pieces = Pieces::new();
        assert_eq!((pieces.points.len(), pieces.pieces.len()), (35, 64));
        assert!((pieces.weights().iter().sum::<f64>() - 1.0).abs() < 1e-12);
        let covered = |weight: &dyn Fn(&[f64; 4]) -> f64, limit: f64| {
            let values: Vec<f64> = pieces.points.iter().map(weight).collect();
            let sum: f64 = pieces
                .pieces
                .iter()
                .map(|piece| share_below(piece.map(|c| values[c]), limit))
                .sum();
            sum / 64.0
        };
        for ratio in [0.02, 0.05, 0.1, 0.24, 0.3, 0.5, 0.9] {
            let by_hand = 1.0 - (1.0f64 - ratio).powi(3);
            // From each face, whose opposite corner has the weight 1.
            for corner in 0..4 {
                let share = covered(&|w| w[corner], ratio);
                assert!((share - by_hand).abs() < 1e-9, "{ratio}: {share} {by_hand}");
            }
        }
        // Halfway between two opposite edges lies half the volume.
        let share = covered(&|w| w[0] + w[1], 0.5);
        assert!((share - 0.5).abs() < 1e-9, "{share}");
    }

    #[test]
    fn the_infill_law_and_blend_follow_the_reference() {
        let (gyroid, known) = infill_law("gyroid");
        assert!(known);
        assert!((infill_ratio(gyroid, 0.2) - 0.2f64.powf(1.5)).abs() < 1e-15);
        assert_eq!(infill_ratio(gyroid, 1.0), 1.0);
        // A pattern without laws of its own takes the grid's.
        let (other, known) = infill_law("quartercubic");
        assert!(!known);
        assert_eq!(other, infill_law("grid").0);
        assert!((blended(0.25, 0.1) - (0.25 + 0.75 * 0.1)).abs() < 1e-15);
    }

    #[test]
    fn the_layer_adhesion_takes_tension_across_and_shear_along_the_layers() {
        // 20 MPa across the layers, σ_t,z 25: SF 1.25; compression: capped.
        let pull = SymTensor([0.0, 0.0, 20.0, 0.0, 0.0, 0.0]);
        assert!((layer_safety(&pull, [0.0, 0.0, 1.0], 25.0, 15.0, 1.0) - 1.25).abs() < 1e-12);
        let push = SymTensor([0.0, 0.0, -20.0, 0.0, 0.0, 0.0]);
        assert_eq!(
            layer_safety(&push, [0.0, 0.0, 1.0], 25.0, 15.0, 1.0),
            SAFETY_CAP
        );
        // Along the layers the same tension does not delaminate.
        let along = SymTensor([20.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(
            layer_safety(&along, [0.0, 0.0, 1.0], 25.0, 15.0, 1.0),
            SAFETY_CAP
        );
        // Shear along the layers: τ 6 against τ_z 15 and tension 20/25.
        let both = SymTensor([0.0, 0.0, 20.0, 0.0, 6.0, 0.0]);
        let expected = 1.0 / ((20.0f64 / 25.0).powi(2) + (6.0f64 / 15.0).powi(2)).sqrt();
        assert!((layer_safety(&both, [0.0, 0.0, 1.0], 25.0, 15.0, 1.0) - expected).abs() < 1e-12);
        // The material's: σ_t · rel / σ_vM.
        assert!((material_safety(&along, 50.0, 1.0) - 2.5).abs() < 1e-12);
        assert!((material_safety(&along, 50.0, 0.2) - 0.5).abs() < 1e-12);
    }

    fn invert6(d: Constitutive) -> Constitutive {
        let mut a = d;
        let mut inv = [[0.0; 6]; 6];
        for (i, row) in inv.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        for col in 0..6 {
            let pivot = (col..6)
                .max_by(|&x, &y| a[x][col].abs().total_cmp(&a[y][col].abs()))
                .unwrap();
            a.swap(col, pivot);
            inv.swap(col, pivot);
            let p = a[col][col];
            for j in 0..6 {
                a[col][j] /= p;
                inv[col][j] /= p;
            }
            for r in 0..6 {
                if r != col {
                    let factor = a[r][col];
                    for j in 0..6 {
                        a[r][j] -= factor * a[col][j];
                        inv[r][j] -= factor * inv[col][j];
                    }
                }
            }
        }
        inv
    }
}
