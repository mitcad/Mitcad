// SPDX-License-Identifier: MIT
//! Rubber in the nonlinear analysis (mitcad#6434): the neo-Hookean,
//! Mooney–Rivlin and Yeoh laws, their constants from a tensile test or a
//! Shore A hardness, and the element that keeps the volume without growing
//! too stiff.
//!
//! **The laws** (Mooney 1940; Rivlin 1948; Yeoh, Rubber Chem. Technol. 66
//! (1993); Holzapfel, "Nonlinear Solid Mechanics", chapter 6): the energy
//! per undeformed volume
//! `W = C10 (Ī1 − 3) + C01 (Ī2 − 3) + C20 (Ī1 − 3)² + C30 (Ī1 − 3)³ + K/2 (J − 1)²`
//! of the invariants of the strain with its change of volume taken out,
//! `Ī1 = J^(−2/3) I1` and `Ī2 = J^(−4/3) I2`. The small-strain shear modulus
//! is `2 (C10 + C01)`.
//!
//! **The element** ([`respond`]): the mixed tet10 of displacements and one
//! pressure per element (Simo, Taylor and Pister 1985; the mean dilatation
//! of Nagtegaal, Parks and Rice 1974; stable for this element: Brezzi and
//! Fortin, "Mixed and Hybrid Finite Element Methods", chapter VI). The
//! pressure `p = K (θ − 1)` follows the element's own change of volume
//! `θ = ∫ J dV / V` and is condensed out, so the system keeps its unknowns
//! and stays symmetric. The displacement element would hold the volume at
//! every integration point and lock as Poisson's ratio nears 0.5.
//!
//! **The pressure is an unknown of its own in the iterations** ([`Swelling`]):
//! a correction changes it by the change of volume the correction itself
//! gives, `p + Δp = K (θ − 1) + K Δθ` with `Δθ` linear, and the next
//! tangent's initial stress takes that pressure. Taken from the deformed
//! element instead, it would answer the square of the correction with the
//! bulk modulus, a thousand times the shear stiffness, and every correction
//! but the smallest would look like a step away from balance. Both have the
//! same solution, where `p = K (θ − 1)`.
//!
//! **The fit** ([`fit`]): linear least squares of the nominal stress of an
//! incompressible bar over its stretch, each point weighed by its own
//! stress. **Shore A** ([`shore_a_modulus`]): Gent's relation (A. N. Gent,
//! "On the relation between indentation hardness and Young's modulus",
//! Rubber Chem. Technol. 31 (1958)), a rough estimate.

use mitcad_vec3::Vec3;

use crate::element::{self, GAUSS4};
use crate::error::FeaError;
use crate::nonlinear::{Response, Trouble, cauchy, det3, displacement_gradient, dot6, strain_rows};
use crate::plasticity::PointState;

/// The bulk modulus of a rubber whose material gives none (MPa): solid
/// rubbers lie between about 1500 and 2500 MPa.
pub const BULK_MODULUS: f64 = 2000.0;

/// The Shore A hardnesses the estimate is taken for.
pub const SHORE_A_RANGE: [f64; 2] = [20.0, 95.0];

/// Which law, without its constants.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RubberKind {
    /// One constant; good to a stretch of about 1.5.
    #[default]
    NeoHookean,
    /// Two constants; good to a stretch of about 2.
    MooneyRivlin,
    /// Three constants; follows the stiffening at large stretches.
    Yeoh,
}

/// A rubber's law with its constants (in the analysis' stress unit).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RubberLaw {
    /// `W = C10 (Ī1 − 3)`.
    NeoHookean {
        /// Half the shear modulus.
        c10: f64,
    },
    /// `W = C10 (Ī1 − 3) + C01 (Ī2 − 3)`.
    MooneyRivlin {
        /// The first constant.
        c10: f64,
        /// The second constant.
        c01: f64,
    },
    /// `W = C10 (Ī1 − 3) + C20 (Ī1 − 3)² + C30 (Ī1 − 3)³`.
    Yeoh {
        /// Half the shear modulus.
        c10: f64,
        /// The second constant (negative as a rule).
        c20: f64,
        /// The third constant.
        c30: f64,
    },
}

/// A body's rubber as the analysis reads it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rubber {
    /// The law.
    pub law: RubberLaw,
    /// The bulk modulus `K`.
    pub bulk_modulus: f64,
}

/// The nominal stresses the laws are held to in [`RubberLaw::stable_to`]:
/// a bar pulled, a sheet stretched both ways, a wide strip pulled.
#[derive(Clone, Copy)]
enum Mode {
    Bar,
    Sheet,
    Strip,
}

impl RubberLaw {
    /// Which law it is.
    pub fn kind(self) -> RubberKind {
        match self {
            Self::NeoHookean { .. } => RubberKind::NeoHookean,
            Self::MooneyRivlin { .. } => RubberKind::MooneyRivlin,
            Self::Yeoh { .. } => RubberKind::Yeoh,
        }
    }

    /// `[C10, C01, C20, C30]`, 0 for those it has not.
    pub fn constants(self) -> [f64; 4] {
        match self {
            Self::NeoHookean { c10 } => [c10, 0.0, 0.0, 0.0],
            Self::MooneyRivlin { c10, c01 } => [c10, c01, 0.0, 0.0],
            Self::Yeoh { c10, c20, c30 } => [c10, 0.0, c20, c30],
        }
    }

    /// The shear modulus at small strains, `2 (C10 + C01)`.
    pub fn shear_modulus(self) -> f64 {
        let [c10, c01, _, _] = self.constants();
        2.0 * (c10 + c01)
    }

    /// The nominal stress (force over the undeformed section) of an
    /// incompressible bar at `stretch`.
    pub fn bar_stress(self, stretch: f64) -> f64 {
        self.nominal(Mode::Bar, stretch)
    }

    /// The nominal stress of an incompressible sheet stretched by `stretch`
    /// both ways.
    pub fn sheet_stress(self, stretch: f64) -> f64 {
        self.nominal(Mode::Sheet, stretch)
    }

    fn nominal(self, mode: Mode, l: f64) -> f64 {
        let [c10, c01, c20, c30] = self.constants();
        // Ī1 − 3, the stretches' part and what multiplies C01.
        let (x, part, second) = match mode {
            Mode::Bar => (l * l + 2.0 / l - 3.0, l - l.powi(-2), 1.0 / l),
            Mode::Sheet => (2.0 * l * l + l.powi(-4) - 3.0, l - l.powi(-5), l * l),
            Mode::Strip => (l * l + l.powi(-2) - 2.0, l - l.powi(-3), 1.0),
        };
        2.0 * part * (c10 + 2.0 * c20 * x + 3.0 * c30 * x * x + c01 * second)
    }

    /// Whether the stress grows with the stretch up to `stretch`, pulled as
    /// a bar, as a wide strip and as a sheet (the sheet to the same `Ī1` as
    /// the bar): else the rubber would give way by itself.
    pub fn stable_to(self, stretch: f64) -> bool {
        const PLACES: usize = 200;
        let stretch = stretch.max(1.05);
        // The sheet's stretch of the bar's Ī1, about 2 λ² = λ² + 2/λ.
        let sheet = (0.5 * (stretch * stretch + 2.0 / stretch)).sqrt().max(1.02);
        [
            (Mode::Bar, stretch),
            (Mode::Strip, stretch),
            (Mode::Sheet, sheet),
        ]
        .into_iter()
        .all(|(mode, end)| {
            let at = |k: usize| self.nominal(mode, 1.0 + (end - 1.0) * k as f64 / PLACES as f64);
            (0..PLACES).all(|k| at(k + 1) > at(k))
        })
    }

    /// Why the constants cannot be used, in words (`name` the material's).
    pub fn check(self, name: &str) -> Result<(), FeaError> {
        if self.constants().iter().any(|c| !c.is_finite()) {
            return Err(FeaError::Material(format!(
                "the rubber constants of {name} must be numbers"
            )));
        }
        if self.shear_modulus() <= 0.0 {
            return Err(FeaError::Material(format!(
                "the rubber constants of {name} give no stiffness: C10 (with C01) must be positive"
            )));
        }
        Ok(())
    }
}

impl Rubber {
    /// The bulk modulus of a Poisson's ratio `nu` below 0.5 with the law's
    /// shear modulus.
    pub fn bulk_of(law: RubberLaw, nu: f64) -> f64 {
        2.0 * law.shear_modulus() * (1.0 + nu) / (3.0 * (1.0 - 2.0 * nu))
    }

    /// Young's modulus and Poisson's ratio at small strains.
    pub fn small_strain(&self) -> (f64, f64) {
        let (k, mu) = (self.bulk_modulus, self.law.shear_modulus());
        (
            9.0 * k * mu / (3.0 * k + mu),
            (3.0 * k - 2.0 * mu) / (2.0 * (3.0 * k + mu)),
        )
    }

    /// Why it cannot be used, in words (`name` the material's).
    pub fn check(&self, name: &str) -> Result<(), FeaError> {
        self.law.check(name)?;
        if !(self.bulk_modulus.is_finite() && self.bulk_modulus > self.law.shear_modulus()) {
            return Err(FeaError::Material(format!(
                "the bulk modulus of {name} must be larger than its shear modulus: a rubber keeps its volume"
            )));
        }
        Ok(())
    }
}

/// A law fitted to a tensile test.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RubberFit {
    /// The law with the constants found.
    pub law: RubberLaw,
    /// The largest deviation from a point, a share of that point's stress
    /// (of a twentieth of the largest one for smaller stresses).
    pub deviation: f64,
    /// The lowest and the highest stretch measured (1: undeformed).
    pub range: [f64; 2],
}

/// The constants of the law `kind` that follow the points `[stretch, nominal
/// stress]` of a bar pulled (or pressed: stretches below 1, stresses below
/// 0), in words what is wrong when they cannot.
pub fn fit(kind: RubberKind, points: &[[f64; 2]]) -> Result<RubberFit, FeaError> {
    let refuse = |text: &str| Err(FeaError::Material(text.to_string()));
    if points
        .iter()
        .any(|[stretch, stress]| !(stretch.is_finite() && *stretch > 0.0 && stress.is_finite()))
    {
        return refuse("each stretch of the curve must be above 0 and each stress a number");
    }
    let loaded: Vec<[f64; 2]> = points
        .iter()
        .copied()
        .filter(|[stretch, _]| (stretch - 1.0).abs() > 1e-9)
        .collect();
    if loaded
        .iter()
        .any(|[stretch, stress]| (stretch - 1.0) * stress <= 0.0)
    {
        return refuse(
            "the stress of the curve must be above 0 where the rubber is pulled and below 0 where it is pressed",
        );
    }
    let count = match kind {
        RubberKind::NeoHookean => 1,
        RubberKind::MooneyRivlin => 2,
        RubberKind::Yeoh => 3,
    };
    if loaded.len() < count {
        return Err(FeaError::Material(format!(
            "the curve needs at least {count} points away from the undeformed rubber for this law"
        )));
    }
    let largest = loaded.iter().map(|p| p[1].abs()).fold(0.0, f64::max);
    let scale = |stress: f64| stress.abs().max(0.05 * largest);
    // The stress of each constant alone at 1.
    let parts = |stretch: f64| -> [f64; 3] {
        let one = |law: RubberLaw| law.bar_stress(stretch);
        let first = one(RubberLaw::NeoHookean { c10: 1.0 });
        match kind {
            RubberKind::NeoHookean => [first, 0.0, 0.0],
            RubberKind::MooneyRivlin => [
                first,
                one(RubberLaw::MooneyRivlin { c10: 0.0, c01: 1.0 }),
                0.0,
            ],
            RubberKind::Yeoh => [
                first,
                one(RubberLaw::Yeoh {
                    c10: 0.0,
                    c20: 1.0,
                    c30: 0.0,
                }),
                one(RubberLaw::Yeoh {
                    c10: 0.0,
                    c20: 0.0,
                    c30: 1.0,
                }),
            ],
        }
    };
    // The normal equations, each constant scaled by its column's size.
    let rows: Vec<([f64; 3], f64)> = loaded
        .iter()
        .map(|[stretch, stress]| {
            let weight = 1.0 / scale(*stress);
            (parts(*stretch).map(|v| v * weight), stress * weight)
        })
        .collect();
    let size: [f64; 3] = std::array::from_fn(|i| {
        rows.iter()
            .map(|(row, _)| row[i] * row[i])
            .sum::<f64>()
            .sqrt()
            .max(f64::MIN_POSITIVE)
    });
    let mut a = [[0.0; 4]; 3];
    for (row, right) in &rows {
        for i in 0..count {
            for j in 0..count {
                a[i][j] += row[i] * row[j] / (size[i] * size[j]);
            }
            a[i][3] += row[i] * right / size[i];
        }
    }
    let Some(found) = solve_small(&mut a, count) else {
        return refuse(
            "the points of the curve lie too close together for this law: measure further or take a law with fewer constants",
        );
    };
    let c: [f64; 3] = std::array::from_fn(|i| found[i] / size[i]);
    let law = match kind {
        RubberKind::NeoHookean => RubberLaw::NeoHookean { c10: c[0] },
        RubberKind::MooneyRivlin => RubberLaw::MooneyRivlin {
            c10: c[0],
            c01: c[1],
        },
        RubberKind::Yeoh => RubberLaw::Yeoh {
            c10: c[0],
            c20: c[1],
            c30: c[2],
        },
    };
    let range = [
        points.iter().map(|p| p[0]).fold(1.0, f64::min),
        points.iter().map(|p| p[0]).fold(1.0, f64::max),
    ];
    if law.shear_modulus() <= 0.0 || !law.stable_to(range[1]) {
        return refuse(
            "with the constants that follow the curve the rubber would give way by itself: take another law",
        );
    }
    let deviation = loaded
        .iter()
        .map(|[stretch, stress]| (law.bar_stress(*stretch) - stress).abs() / scale(*stress))
        .fold(0.0, f64::max);
    Ok(RubberFit {
        law,
        deviation,
        range,
    })
}

/// The solution of `count` equations by elimination with pivoting, the
/// right-hand side in the last column; none when they are as good as
/// dependent.
fn solve_small(a: &mut [[f64; 4]; 3], count: usize) -> Option<[f64; 3]> {
    for k in 0..count {
        let pivot = (k..count).max_by(|&i, &j| a[i][k].abs().total_cmp(&a[j][k].abs()))?;
        a.swap(k, pivot);
        if a[k][k].abs() < 1e-10 {
            return None;
        }
        for i in k + 1..count {
            let factor = a[i][k] / a[k][k];
            for j in k..4 {
                a[i][j] -= factor * a[k][j];
            }
        }
    }
    let mut x = [0.0; 3];
    for k in (0..count).rev() {
        let known: f64 = (k + 1..count).map(|j| a[k][j] * x[j]).sum();
        x[k] = (a[k][3] - known) / a[k][k];
    }
    Some(x)
}

/// Young's modulus (MPa) estimated from a Shore A hardness by Gent's
/// relation; none outside [`SHORE_A_RANGE`].
pub fn shore_a_modulus(hardness: f64) -> Option<f64> {
    let [low, high] = SHORE_A_RANGE;
    (low..=high)
        .contains(&hardness)
        .then(|| 0.0981 * (56.0 + 7.62336 * hardness) / (0.137505 * (254.0 - 2.54 * hardness)))
}

/// The neo-Hookean law of a Shore A hardness (`C10 = E / 6`): a rough
/// estimate. None outside [`SHORE_A_RANGE`].
pub fn shore_a_law(hardness: f64) -> Option<RubberLaw> {
    shore_a_modulus(hardness).map(|e| RubberLaw::NeoHookean { c10: e / 6.0 })
}

/// The components' places: xx, yy, zz, xy, yz, zx.
const PLACES: [(usize, usize); 6] = [(0, 0), (1, 1), (2, 2), (0, 1), (1, 2), (2, 0)];
/// The unit tensor's components.
const UNIT: [f64; 6] = [1.0, 1.0, 1.0, 0.0, 0.0, 0.0];

type Matrix = [[f64; 3]; 3];
type Tangent = [[f64; 6]; 6];

/// `½ (A_ik A_jl + A_il A_jk)` for the components `ij` and `kl`.
fn squared(a: &Matrix, ij: usize, kl: usize) -> f64 {
    let ((i, j), (k, l)) = (PLACES[ij], PLACES[kl]);
    0.5 * (a[i][k] * a[j][l] + a[i][l] * a[j][k])
}

/// The second Piola–Kirchhoff stress of the law without its change of
/// volume and its derivative by the Green–Lagrange strain (engineering
/// components): `c` is `FᵀF`, `inverse` its inverse, `det` its determinant.
fn without_volume(c: &Matrix, inverse: &Matrix, det: f64, k: &[f64; 4]) -> ([f64; 6], Tangent) {
    let [c10, c01, c20, c30] = *k;
    let cv = PLACES.map(|(i, j)| c[i][j]);
    let ci = PLACES.map(|(i, j)| inverse[i][j]);
    let first = cv[0] + cv[1] + cv[2];
    let square: f64 = (0..6)
        .map(|a| if a < 3 { 1.0 } else { 2.0 } * cv[a] * cv[a])
        .sum();
    let second = 0.5 * (first * first - square);
    let j1 = det.powf(-1.0 / 3.0);
    let j2 = j1 * j1;
    let x = j1 * first - 3.0;
    let w1 = c10 + 2.0 * c20 * x + 3.0 * c30 * x * x;
    let w11 = 2.0 * c20 + 6.0 * c30 * x;
    // ∂Ī1/∂C, ∂I2/∂C and ∂Ī2/∂C.
    let a1: [f64; 6] = std::array::from_fn(|a| j1 * (UNIT[a] - first / 3.0 * ci[a]));
    let m: [f64; 6] = std::array::from_fn(|a| first * UNIT[a] - cv[a]);
    let a2: [f64; 6] = std::array::from_fn(|a| j2 * (m[a] - 2.0 / 3.0 * second * ci[a]));
    let stress = std::array::from_fn(|a| 2.0 * (w1 * a1[a] + c01 * a2[a]));
    const ONE: Matrix = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    let tangent = std::array::from_fn(|a| {
        std::array::from_fn(|b| {
            let both = squared(inverse, a, b);
            let d1 = j1
                * (first / 9.0 * ci[a] * ci[b] - (UNIT[a] * ci[b] + ci[a] * UNIT[b]) / 3.0
                    + first / 3.0 * both);
            let d2 = j2
                * (UNIT[a] * UNIT[b]
                    - squared(&ONE, a, b)
                    - 2.0 / 3.0 * (ci[a] * m[b] + m[a] * ci[b])
                    + 2.0 / 3.0 * second * both
                    + 4.0 / 9.0 * second * ci[a] * ci[b]);
            4.0 * (w11 * a1[a] * a1[b] + w1 * d1 + c01 * d2)
        })
    });
    (stress, tangent)
}

/// An element's change of volume at a displacement.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Swelling {
    /// The undeformed volume.
    pub(crate) volume: f64,
    /// The bulk modulus.
    pub(crate) bulk: f64,
    /// `K (θ − 1)` of the deformed element, with which its forces are.
    pub(crate) pressure: f64,
    /// The deformed volume's derivative by each node's displacements: the
    /// element's forces per pressure.
    pub(crate) by_displacement: [f64; 30],
}

impl Swelling {
    /// The change of pressure the displacements `du` give, linear in them:
    /// `K Δθ`.
    pub(crate) fn pressure_change(&self, du: &[Vec3; 10]) -> f64 {
        self.bulk / self.volume * self.work(du)
    }

    /// The change of the volume by `du`, linear in them.
    pub(crate) fn work(&self, du: &[Vec3; 10]) -> f64 {
        self.by_displacement
            .iter()
            .zip(du.iter().flatten())
            .map(|(a, b)| a * b)
            .sum()
    }
}

/// The element's response to the nodes' displacements `u` (see the module):
/// as [`crate::nonlinear`]'s own, the Cauchy stress with the element's
/// pressure and the Green–Lagrange strain. The tangent's initial stress is
/// with the pressure `held`, or with the deformed element's own.
pub(crate) fn respond(
    points: &[Vec3; 10],
    u: &[Vec3; 10],
    rubber: &Rubber,
    committed: &[PointState; 4],
    held: Option<f64>,
    tangent: bool,
) -> Result<Response, Trouble> {
    struct Place {
        dv: f64,
        gradients: [Vec3; 10],
        f: Matrix,
        det: f64,
    }
    let mut places = Vec::with_capacity(4);
    let (mut volume, mut now) = (0.0, 0.0);
    for (xi, weight) in &GAUSS4 {
        let geometry = element::geometry_at(points, *xi).ok_or(Trouble::Flat)?;
        let dv = weight * geometry.det;
        let mut f = displacement_gradient(u, &geometry.gradients);
        for (i, row) in f.iter_mut().enumerate() {
            row[i] += 1.0;
        }
        let det = det3(&f);
        if !(det.is_finite() && det > 0.0) {
            return Err(Trouble::Inverted);
        }
        volume += dv;
        now += dv * det;
        places.push(Place {
            dv,
            gradients: geometry.gradients,
            f,
            det,
        });
    }
    let pressure = rubber.bulk_modulus * (now / volume - 1.0);
    let constants = rubber.law.constants();
    let mut out = Response {
        force: [0.0; 30],
        stiffness: [[0.0; 30]; 30],
        states: *committed,
        stress: [[0.0; 6]; 4],
        strain: [[0.0; 6]; 4],
        swelling: None,
    };
    let initial = held.unwrap_or(pressure);
    // The change of the element's volume with each displacement.
    let mut swelling = [0.0; 30];
    for (point, place) in places.iter().enumerate() {
        let Place {
            dv,
            gradients: g,
            f,
            det,
        } = place;
        let mut c = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                c[i][j] = (0..3).map(|k| f[k][i] * f[k][j]).sum();
            }
        }
        let (inverse, square) = element::inverse3(c).ok_or(Trouble::Inverted)?;
        let (iso, mut d) = without_volume(&c, &inverse, square, &constants);
        let spread = PLACES.map(|(i, j)| det * inverse[i][j]);
        let s: [f64; 6] = std::array::from_fn(|a| iso[a] + pressure * spread[a]);
        let b = strain_rows(f, g);
        for ((force, swell), row) in out.force.iter_mut().zip(&mut swelling).zip(&b) {
            *force += dv * dot6(row, &s);
            *swell += dv * dot6(row, &spread);
        }
        if tangent {
            for (a, row) in d.iter_mut().enumerate() {
                for (e, value) in row.iter_mut().enumerate() {
                    *value += initial
                        * (spread[a] * spread[e] / det - 2.0 * det * squared(&inverse, a, e));
                }
            }
            let s: [f64; 6] = std::array::from_fn(|a| iso[a] + initial * spread[a]);
            out.add_stiffness(*dv, &b, &d, g, &s);
        }
        out.stress[point] = cauchy(f, &s, *det);
        out.strain[point] = PLACES.map(|(i, j)| 0.5 * (c[i][j] - if i == j { 1.0 } else { 0.0 }));
    }
    if tangent {
        let factor = rubber.bulk_modulus / volume;
        for (row, a) in out.stiffness.iter_mut().zip(&swelling) {
            for (value, b) in row.iter_mut().zip(&swelling) {
                *value += factor * a * b;
            }
        }
    }
    out.swelling = Some(Swelling {
        volume,
        bulk: rubber.bulk_modulus,
        pressure,
        by_displacement: swelling,
    });
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    const LAWS: [RubberLaw; 3] = [
        RubberLaw::NeoHookean { c10: 0.5 },
        RubberLaw::MooneyRivlin {
            c10: 0.35,
            c01: 0.15,
        },
        RubberLaw::Yeoh {
            c10: 0.5,
            c20: -0.03,
            c30: 0.004,
        },
    ];

    /// The element's tangent is its forces' derivative, and symmetric.
    #[test]
    fn the_tangent_is_the_forces_derivative() {
        let corners = [
            [0.0, 0.0, 0.0],
            [1.0, 0.1, 0.0],
            [0.1, 0.9, 0.1],
            [0.0, 0.2, 1.1],
        ];
        let mut points = [[0.0; 3]; 10];
        points[..4].copy_from_slice(&corners);
        for (mid, [a, b]) in crate::mesh::TET10_EDGES.iter().enumerate() {
            points[4 + mid] = std::array::from_fn(|k| 0.5 * (corners[*a][k] + corners[*b][k]));
        }
        // Displacements without a pattern, a few hundredths of the size.
        let mut u = [[0.0; 3]; 10];
        for (a, row) in u.iter_mut().enumerate() {
            for (i, value) in row.iter_mut().enumerate() {
                *value = 0.04 * ((7 * a + 3 * i + 1) as f64).sin();
            }
        }
        let at = |rubber: &Rubber, u: &[Vec3; 10], tangent: bool| {
            respond(&points, u, rubber, &Default::default(), None, tangent)
                .ok()
                .expect("not inverted")
        };
        for law in LAWS {
            let rubber = Rubber {
                law,
                bulk_modulus: 1000.0,
            };
            let k = at(&rubber, &u, true).stiffness;
            let largest = k.iter().flatten().fold(0.0f64, |m, v| m.max(v.abs()));
            for column in 0..30 {
                let h = 1e-6;
                let (mut plus, mut minus) = (u, u);
                plus[column / 3][column % 3] += h;
                minus[column / 3][column % 3] -= h;
                let (up, down) = (
                    at(&rubber, &plus, false).force,
                    at(&rubber, &minus, false).force,
                );
                for row in 0..30 {
                    let slope = (up[row] - down[row]) / (2.0 * h);
                    assert!(
                        (slope - k[row][column]).abs() < 1e-7 * largest,
                        "{law:?}, {row} {column}: {slope} {}",
                        k[row][column]
                    );
                    assert!((k[row][column] - k[column][row]).abs() < 1e-10 * largest);
                }
            }
        }
    }

    /// The pressure a small displacement brings is the deformed element's,
    /// and only the initial stress of the tangent takes the pressure held.
    #[test]
    fn a_correction_brings_its_pressure() {
        let mut points = [[0.0; 3]; 10];
        for k in 0..3 {
            points[k + 1][k] = 1.0;
        }
        for (mid, [a, b]) in crate::mesh::TET10_EDGES.iter().enumerate() {
            points[4 + mid] = std::array::from_fn(|k| 0.5 * (points[*a][k] + points[*b][k]));
        }
        let rubber = Rubber {
            law: LAWS[0],
            bulk_modulus: 1000.0,
        };
        let moved = |size: f64| -> [Vec3; 10] {
            std::array::from_fn(|a| {
                std::array::from_fn(|i| size * ((5 * a + 2 * i + 1) as f64).cos())
            })
        };
        let at = |u: &[Vec3; 10], held: Option<f64>| {
            respond(&points, u, &rubber, &Default::default(), held, true)
                .ok()
                .expect("not inverted")
        };
        let (from, step) = (moved(0.02), moved(1e-7));
        let to: [Vec3; 10] = std::array::from_fn(|a| mitcad_vec3::add(from[a], step[a]));
        let there = |u: &[Vec3; 10]| at(u, None).swelling.expect("rubber");
        let before = there(&from);
        let brought = before.pressure + before.pressure_change(&step);
        assert!((there(&to).pressure - brought).abs() < 1e-7);
        let (own, held) = (at(&from, None), at(&from, Some(brought + 1.0)));
        assert!(own.force == held.force && own.stiffness != held.stiffness);
        assert!(at(&from, Some(before.pressure)).stiffness == own.stiffness);
    }

    /// Points made by a law give its constants back.
    #[test]
    fn a_fit_finds_the_constants_the_points_were_made_with() {
        for law in LAWS {
            let points: Vec<[f64; 2]> = (0..=12)
                .map(|k| 1.0 + 0.1 * f64::from(k))
                .map(|stretch| [stretch, law.bar_stress(stretch)])
                .collect();
            let found = fit(law.kind(), &points).expect("fits");
            for (a, b) in found.law.constants().iter().zip(law.constants()) {
                assert!((a - b).abs() < 1e-9, "{found:?} {law:?}");
            }
            assert!(found.deviation < 1e-9);
            assert!((found.range[1] - 2.2).abs() < 1e-12);
        }
    }

    /// Treloar's vulcanised natural rubber (Trans. Faraday Soc. 40 (1944)),
    /// pulled to 3 times its length: the neo-Hookean law leaves its points
    /// further than Yeoh's, and both are said by how much.
    #[test]
    fn a_law_with_more_constants_follows_measured_points_closer() {
        let points = [
            [1.12, 0.14],
            [1.24, 0.23],
            [1.39, 0.32],
            [1.61, 0.41],
            [1.89, 0.50],
            [2.17, 0.59],
            [2.42, 0.68],
            [3.01, 0.86],
        ];
        let neo = fit(RubberKind::NeoHookean, &points).expect("fits");
        let yeoh = fit(RubberKind::Yeoh, &points).expect("fits");
        assert!(yeoh.deviation < neo.deviation, "{yeoh:?} {neo:?}");
        assert!((0.15..0.25).contains(&neo.law.constants()[0]), "{neo:?}");
    }

    #[test]
    fn curves_that_cannot_be_fitted_are_refused_in_words() {
        let words = |kind, points: &[[f64; 2]]| fit(kind, points).expect_err("refused").to_string();
        assert!(words(RubberKind::Yeoh, &[[1.0, 0.0], [1.5, 1.0]]).contains("at least 3 points"));
        assert!(
            words(RubberKind::NeoHookean, &[[1.5, -1.0]]).contains("where the rubber is pulled")
        );
        assert!(words(RubberKind::NeoHookean, &[[0.0, -1.0]]).contains("above 0"));
        // A stress that falls away: no stable constants.
        let falling = [[1.1, 0.5], [1.5, 0.6], [2.0, 0.3], [2.5, 0.05]];
        assert!(words(RubberKind::Yeoh, &falling).contains("give way by itself"));
    }

    #[test]
    fn small_strains_and_hardness_give_the_moduli() {
        let law = RubberLaw::NeoHookean { c10: 0.5 };
        let rubber = Rubber {
            law,
            bulk_modulus: Rubber::bulk_of(law, 0.4995),
        };
        let (e, nu) = rubber.small_strain();
        assert!((nu - 0.4995).abs() < 1e-12 && (e - 2.0 * 1.4995).abs() < 1e-9);
        // Gent's relation: about 5.5 MPa at 70 Shore A, growing.
        let e70 = shore_a_modulus(70.0).expect("in range");
        assert!((5.0..6.0).contains(&e70), "{e70}");
        assert!(shore_a_modulus(80.0) > Some(e70));
        assert!(shore_a_law(99.0).is_none());
    }

    #[test]
    fn constants_that_give_way_are_known() {
        for law in LAWS {
            assert!(law.check("Rubber").is_ok() && law.stable_to(2.0), "{law:?}");
        }
        assert!(RubberLaw::NeoHookean { c10: 0.0 }.check("Rubber").is_err());
        let soft = RubberLaw::Yeoh {
            c10: 0.5,
            c20: -0.2,
            c30: 0.0,
        };
        assert!(!soft.stable_to(2.0));
    }
}
