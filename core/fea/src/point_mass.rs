// SPDX-License-Identifier: MIT
//! Masses at points (mitcad#6151): a motor or a battery that is not
//! modelled, carried by the faces it is fastened to.
//!
//! The faces carry it as they carry a remote load
//! ([`crate::setup::LoadKind::Remote`]'s distributing coupling), so it adds
//! no stiffness. Under gravity and rotation it pulls at its point
//! ([`add_pull`]). In a modal analysis it moves as the faces do on average:
//! the point's motion is `u_p = G u`, where the rows of `G` are the nodal
//! forces of a unit force or moment at the point (the coupling read
//! backwards), and the mass matrix grows by `Gᵀ M_p G`. That is a full
//! matrix over all the faces' nodes but of rank six at most, so it is kept
//! as its rows `R` (`Gᵀ M_p G = Σ r rᵀ`) beside the sparse mass matrix, and
//! a pencil `K − σ (M + R Rᵀ)` is solved with the factor of `K − σ M` by
//! the Sherman–Morrison–Woodbury formula ([`Pencil`]; Golub and Van Loan,
//! "Matrix Computations", section 2.1.4). Its negative eigenvalues, which
//! tell that no mode was missed, follow from the factor's by Haynsworth's
//! inertia additivity (1968). The softening of a turning prestress
//! ([`Turning`]) goes through the same formula: it takes rows of the same
//! kind from `K`. A turning mass' own inertia adds no stiffness there.

use mitcad_vec3::{self as v3, Vec3};

use crate::carried::CarriedLoad;
use crate::control::Control;
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::loads::{Out, remote};
use crate::mesh::Mesh;
use crate::setup::{Load, LoadKind};
use crate::solver::SparseLdlt;

/// A 3×3 matrix times a vector.
fn times(m: &[Vec3; 3], v: Vec3) -> Vec3 {
    m.map(|row| v3::dot(row, v))
}

/// Checks the values of every point mass among `loads`.
pub(crate) fn check(loads: &[Load]) -> Result<(), FeaError> {
    for load in loads {
        let LoadKind::PointMass {
            point,
            mass,
            inertia,
            ..
        } = &load.kind
        else {
            continue;
        };
        let name = &load.name;
        if !(mass.is_finite() && *mass > 0.0 && point.iter().all(|c| c.is_finite())) {
            return Err(FeaError::Setup(format!(
                "load {name}: a point mass needs a point and a positive mass"
            )));
        }
        let flat: Vec<f64> = inertia.iter().flatten().copied().collect();
        let symmetric = (0..3).all(|i| (0..3).all(|j| inertia[i][j] == inertia[j][i]));
        if !flat.iter().all(|v| v.is_finite()) || !symmetric {
            return Err(FeaError::Setup(format!(
                "load {name}: its moments of inertia must be numbers"
            )));
        }
        let (values, _) = symmetric_eigen(&flat, 3);
        let largest = values.last().copied().unwrap_or(0.0).max(0.0);
        if values.iter().any(|v| *v < -1e-9 * largest) {
            return Err(FeaError::Setup(format!(
                "load {name}: its moments of inertia must not be negative"
            )));
        }
    }
    Ok(())
}

/// Adds to the nodal `forces` what `acting` (gravity or a rotation) does to
/// the point masses among `loads` ([`pulls`]). Nothing for another load.
pub(crate) fn add_pull(
    mesh: &Mesh,
    loads: &[Load],
    acting: &Load,
    forces: &mut [Vec3],
) -> Result<(), FeaError> {
    for pull in pulls(loads, acting)? {
        remote(
            mesh,
            &pull.name,
            &pull.faces,
            pull.point,
            pull.force,
            pull.moment,
            &mut Out::Nodes(forces),
        )?;
    }
    Ok(())
}

/// What `acting` (gravity or a rotation) does to the point masses among
/// `loads`: a mass' weight at its point; a turning one's centrifugal force
/// there and, when it has inertia of its own, the couple `−ω × (J ω)` that
/// turns it into the plane of rotation. None for another load.
pub(crate) fn pulls(loads: &[Load], acting: &Load) -> Result<Vec<CarriedLoad>, FeaError> {
    check(loads)?;
    let mut pulls = Vec::new();
    for load in loads {
        let LoadKind::PointMass {
            faces,
            point,
            mass,
            inertia,
        } = &load.kind
        else {
            continue;
        };
        let (force, moment) = match &acting.kind {
            LoadKind::Gravity { acceleration } => (v3::scale(*acceleration, *mass), [0.0; 3]),
            LoadKind::Rotation { axis, speed } => {
                let Some(direction) = v3::unit(axis.direction) else {
                    continue;
                };
                let from = v3::sub(*point, axis.origin);
                let radial = v3::add_scaled(from, direction, -v3::dot(from, direction));
                let turning = v3::scale(direction, *speed);
                (
                    v3::scale(radial, mass * speed * speed),
                    v3::scale(v3::cross(turning, times(inertia, turning)), -1.0),
                )
            }
            _ => return Ok(pulls),
        };
        pulls.push(CarriedLoad {
            name: load.name.clone(),
            faces: faces.clone(),
            point: *point,
            force,
            moment,
        });
    }
    Ok(pulls)
}

/// What the rotations of a load case take from the stiffness (mitcad#6634).
/// In the turning frame a mass that moves by `u` away from the axis is
/// pulled out by `ρ ω² u` more, so the stiffness loses `ω² M` across the
/// axis (W. Carnegie, Journal of Mechanical Engineering Science 1(3),
/// 1959). The Coriolis force is not in it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Turning {
    /// `Σ ω² (I − a aᵀ)` over the rotations about unit axes `a`.
    pub(crate) by: [Vec3; 3],
}

impl Turning {
    /// Of a load case's loads with their factors; none when it turns
    /// nothing.
    pub(crate) fn of(loads: &[Load], case: &[(usize, f64)]) -> Option<Self> {
        let mut by = [[0.0; 3]; 3];
        for (load, factor) in case {
            let LoadKind::Rotation { axis, speed } = &loads[*load].kind else {
                continue;
            };
            let Some(a) = v3::unit(axis.direction) else {
                continue;
            };
            let squared = factor * speed * speed;
            for i in 0..3 {
                for j in 0..3 {
                    let own = if i == j { 1.0 } else { 0.0 };
                    by[i][j] += squared * (own - a[i] * a[j]);
                }
            }
        }
        by.iter()
            .flatten()
            .any(|v| *v != 0.0)
            .then_some(Self { by })
    }

    /// What it adds to an element's stiffness, from its mass `m_ab`
    /// ([`crate::dynamics::mass`]).
    pub(crate) fn element(&self, mass: &[[f64; 10]; 10]) -> [[f64; 30]; 30] {
        let mut k = [[0.0; 30]; 30];
        for a in 0..10 {
            for b in 0..10 {
                for i in 0..3 {
                    for j in 0..3 {
                        k[3 * a + i][3 * b + j] = -mass[a][b] * self.by[i][j];
                    }
                }
            }
        }
        k
    }
}

/// The point masses' part of a mass matrix as its rows: nodal fields `f`
/// with `uᵀ M_p u = Σ (Σ f · u)²`.
#[derive(Clone, Debug, Default)]
pub(crate) struct PointMasses {
    /// Each row over the mesh's nodes.
    pub(crate) fields: Vec<Vec<Vec3>>,
    /// Each row on the equations.
    rows: Vec<Vec<f64>>,
    /// What a turning prestress takes from the stiffness, `Σ s r rᵀ`: each
    /// row with its sign `s`.
    softening: Vec<(f64, Vec<f64>)>,
}

impl PointMasses {
    /// Whether there is any.
    pub(crate) fn any(&self) -> bool {
        !self.rows.is_empty()
    }

    /// The point masses among `loads`; `on_equations` gives a nodal field's
    /// part on each equation.
    pub(crate) fn of(
        mesh: &Mesh,
        loads: &[Load],
        on_equations: &dyn Fn(&[Vec3]) -> Vec<f64>,
    ) -> Result<Self, FeaError> {
        let mut masses = Self::default();
        for load in loads {
            let LoadKind::PointMass {
                faces,
                point,
                mass,
                inertia,
            } = &load.kind
            else {
                continue;
            };
            let mut unit_loads: Vec<(Vec3, Vec3)> = (0..3)
                .map(|c| {
                    let mut force = [0.0; 3];
                    force[c] = mass.sqrt();
                    (force, [0.0; 3])
                })
                .collect();
            let flat: Vec<f64> = inertia.iter().flatten().copied().collect();
            let (values, vectors) = symmetric_eigen(&flat, 3);
            let largest = values.last().copied().unwrap_or(0.0);
            for (value, vector) in values.iter().zip(&vectors) {
                if *value > 1e-12 * largest {
                    let axis = [vector[0], vector[1], vector[2]];
                    unit_loads.push(([0.0; 3], v3::scale(axis, value.sqrt())));
                }
            }
            for (force, moment) in unit_loads {
                let mut field = vec![[0.0; 3]; mesh.nodes.len()];
                remote(
                    mesh,
                    &load.name,
                    faces,
                    *point,
                    force,
                    moment,
                    &mut Out::Nodes(&mut field),
                )?;
                masses.rows.push(on_equations(&field));
                masses.fields.push(field);
            }
        }
        Ok(masses)
    }

    /// Takes from the stiffness what `turning` does to the point masses
    /// among `loads`.
    pub(crate) fn soften(
        &mut self,
        mesh: &Mesh,
        loads: &[Load],
        turning: &Turning,
        on_equations: &dyn Fn(&[Vec3]) -> Vec<f64>,
    ) -> Result<(), FeaError> {
        let flat: Vec<f64> = turning.by.iter().flatten().copied().collect();
        let (values, vectors) = symmetric_eigen(&flat, 3);
        let largest = values.iter().fold(0.0, |m: f64, v| m.max(v.abs()));
        for load in loads {
            let LoadKind::PointMass {
                faces, point, mass, ..
            } = &load.kind
            else {
                continue;
            };
            for (value, vector) in values.iter().zip(&vectors) {
                if value.abs() <= 1e-12 * largest {
                    continue;
                }
                let axis = [vector[0], vector[1], vector[2]];
                let mut field = vec![[0.0; 3]; mesh.nodes.len()];
                remote(
                    mesh,
                    &load.name,
                    faces,
                    *point,
                    v3::scale(axis, (mass * value.abs()).sqrt()),
                    [0.0; 3],
                    &mut Out::Nodes(&mut field),
                )?;
                self.softening.push((value.signum(), on_equations(&field)));
            }
        }
        Ok(())
    }

    /// What is taken from the sparse part of `K − shift · M`, `Σ s r rᵀ`:
    /// each row `r` with its sign `s`.
    fn taken(&self, shift: f64) -> Vec<(f64, Vec<f64>)> {
        let mut taken = self.softening.clone();
        if shift != 0.0 {
            let size = shift.abs().sqrt();
            taken.extend(self.rows.iter().map(|row| {
                let scaled = row.iter().map(|v| size * v).collect();
                (shift.signum(), scaled)
            }));
        }
        taken
    }

    /// Adds `M_p x` to `y`.
    pub(crate) fn add_product(&self, x: &[f64], y: &mut [f64]) {
        for row in &self.rows {
            let along = dot(row, x);
            for (value, r) in y.iter_mut().zip(row) {
                *value += along * r;
            }
        }
    }
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

/// `A − U D Uᵀ` solved with the factor of `A = K − σ M`, `U` the rows and `D`
/// the signs of [`PointMasses::taken`].
pub(crate) struct Pencil {
    factor: SparseLdlt,
    rows: Vec<Vec<f64>>,
    /// The factor's solutions of the rows.
    solved: Vec<Vec<f64>>,
    /// The inverse of `S = D − Uᵀ A⁻¹ U`, by rows.
    inverse: Vec<f64>,
    /// The negative eigenvalues of `S`, and those of `D`.
    negative: (usize, usize),
}

impl Pencil {
    /// Of the factor of `K − shift · M`.
    pub(crate) fn new(
        factor: SparseLdlt,
        shift: f64,
        masses: &PointMasses,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let mut pencil = Self {
            factor,
            rows: Vec::new(),
            solved: Vec::new(),
            inverse: Vec::new(),
            negative: (0, 0),
        };
        let (signs, rows): (Vec<f64>, Vec<Vec<f64>>) = masses.taken(shift).into_iter().unzip();
        if rows.is_empty() {
            return Ok(pencil);
        }
        pencil.rows = rows;
        for row in &pencil.rows {
            pencil.solved.push(pencil.factor.solve(row, control)?);
        }
        let k = pencil.rows.len();
        let mut s = vec![0.0; k * k];
        for i in 0..k {
            for j in 0..k {
                let both = dot(&pencil.rows[i], &pencil.solved[j])
                    + dot(&pencil.rows[j], &pencil.solved[i]);
                let sign = if i == j { signs[i] } else { 0.0 };
                s[i * k + j] = sign - both / 2.0;
            }
        }
        let (values, vectors) = symmetric_eigen(&s, k);
        let largest = values.iter().fold(1.0, |m: f64, v| m.max(v.abs()));
        if values.iter().any(|v| v.abs() <= 1e-13 * largest) {
            // The shift is a natural frequency of the bodies with their
            // point masses; the caller moves it.
            return Err(FeaError::Singular {
                node: 0,
                component: 0,
            });
        }
        pencil.negative = (
            values.iter().filter(|v| **v < 0.0).count(),
            signs.iter().filter(|v| **v < 0.0).count(),
        );
        pencil.inverse = vec![0.0; k * k];
        for (value, vector) in values.iter().zip(&vectors) {
            for i in 0..k {
                for j in 0..k {
                    pencil.inverse[i * k + j] += vector[i] * vector[j] / value;
                }
            }
        }
        Ok(pencil)
    }

    /// The solution for the right-hand side `b`.
    pub(crate) fn solve(&self, b: &[f64], control: &Control) -> Result<Vec<f64>, FeaError> {
        let mut x = self.factor.solve(b, control)?;
        let k = self.rows.len();
        let along: Vec<f64> = self.rows.iter().map(|row| dot(row, &x)).collect();
        for (i, solved) in self.solved.iter().enumerate() {
            let share: f64 = dot(&self.inverse[i * k..(i + 1) * k], &along);
            for (value, w) in x.iter_mut().zip(solved) {
                *value += share * w;
            }
        }
        Ok(x)
    }

    /// The pencil's negative eigenvalues, when the factor has `negative`.
    pub(crate) fn negative(&self, negative: usize) -> usize {
        let (of_s, of_d) = self.negative;
        (negative + of_s).saturating_sub(of_d)
    }
}
