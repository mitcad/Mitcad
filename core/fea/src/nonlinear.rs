// SPDX-License-Identifier: MIT
//! Nonlinear static analysis (mitcad#1335 section 11, mitcad#3279): large
//! displacements and plasticity.
//!
//! - **Large displacements:** the total Lagrangian formulation on the
//!   tet10 element (Bathe, "Finite Element Procedures", section 6.2.3;
//!   Belytschko, Liu and Moran, "Nonlinear Finite Elements for Continua
//!   and Structures", chapter 4): the Green–Lagrange strain and the second
//!   Piola–Kirchhoff stress over the undeformed mesh, the tangent its
//!   material and geometric (initial stress) parts. A pressure follows
//!   the deformed faces (its direction and the area it acts on). The other
//!   loads keep their direction; a moment keeps its size too, and the point
//!   of a remote load or a point mass goes with the faces that carry it
//!   (`carried.rs`). A part turns on a pin that holds it radially only: its
//!   nodes there move on their circle. The other supports keep their
//!   directions. The follower pressure's own stiffness is
//!   not in the tangent, which keeps it symmetric for both linear solvers:
//!   where pressures turn far, Newton's iterations converge linearly
//!   instead of quadratically.
//! - **Plasticity:** von Mises plasticity with isotropic hardening
//!   ([`crate::plasticity`]): bilinear or a stress–strain curve, the
//!   radial return mapping and its consistent tangent; with large
//!   displacements on the logarithmic strain (`log_strain.rs`), so that a
//!   curve of true stresses is read as it is and a pulled part has its
//!   limit load.
//! - **Load steps:** the load case's loads and prescribed displacements
//!   rise in proportion from nothing to their full values over the steps;
//!   each step is solved by Newton–Raphson iterations to a relative
//!   residual (the out-of-balance forces over the forces acting). A step
//!   that does not converge (its residual does not fall, an element turns
//!   inside out, the stiffness turns singular) is halved, as often as the
//!   settings allow; once its steps converge easily again they grow back.
//!   When a step cannot be solved even at its smallest, the analysis keeps
//!   the steps solved so far and says in words how far the load was
//!   carried.
//!
//! The results are kept per step (the end of each of the settings' equal
//! steps, and the last state reached when the analysis stopped early) as
//! the static results' cases: displacements, the total strain (the
//! Green–Lagrange strain with large displacements), the Cauchy stress and
//! the reactions; besides them the equivalent plastic strain, the load
//! factor of each step and every step's residual per iteration (the
//! convergence history).

use mitcad_vec3::{self as v3, Vec3};

use crate::amg::NearNullSpace;
use crate::analysis::{self, Checked, Reaction, Slot, StaticResult, StaticSolution};
use crate::applied::Applied;
use crate::carried::{self, CarriedLoad};
use crate::constraints::NodeBasis;
use crate::contacts::Ties;
use crate::control::{Control, Stage};
use crate::element::{self, GAUSS4};
use crate::error::FeaError;
use crate::face_part::{self, Liquid, LoadArea, PartLoad};
use crate::loads;
use crate::log_strain::LogStrain;
use crate::material::Elastic;
use crate::mesh::{Mesh, TET10_EDGES};
use crate::plasticity::{self, Hardening, PointState, YieldCurve};
use crate::point_mass;
use crate::setup::{LoadKind, StaticProblem, SupportKind};
use crate::solver::{self, Method, SolverSettings};
use crate::sparse::CsrMatrix;
use crate::tensor::SymTensor;

/// The most load steps an analysis is set to.
pub const MAX_STEPS: usize = 100;
/// The most Newton iterations a step may be given.
pub const MAX_ITERATIONS: usize = 200;
/// The most times a step may be halved.
pub const MAX_BISECTIONS: usize = 20;

/// A nonlinear analysis' settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct NonlinearSettings {
    /// Large displacements (the total Lagrangian formulation, a follower
    /// pressure); else small displacements and strains (plasticity only).
    pub large_displacements: bool,
    /// The equal load steps the load is applied in (1 to [`MAX_STEPS`]).
    pub steps: usize,
    /// Newton iterations a step may take before it is halved.
    pub max_iterations: usize,
    /// How many times a step may be halved before the analysis stops.
    pub max_bisections: usize,
    /// The relative residual a step converges to.
    pub tolerance: f64,
    /// The load case applied (an index into the problem's load cases, or
    /// the one case of every load when it has none).
    pub load_case: usize,
}

impl Default for NonlinearSettings {
    fn default() -> Self {
        Self {
            large_displacements: true,
            steps: 10,
            max_iterations: 25,
            max_bisections: 8,
            tolerance: 1e-6,
            load_case: 0,
        }
    }
}

impl NonlinearSettings {
    fn check(&self) -> Result<(), FeaError> {
        if !(1..=MAX_STEPS).contains(&self.steps) {
            return Err(FeaError::Setup(format!(
                "a nonlinear analysis takes 1 to {MAX_STEPS} load steps"
            )));
        }
        if !(1..=MAX_ITERATIONS).contains(&self.max_iterations) {
            return Err(FeaError::Setup(format!(
                "a load step takes 1 to {MAX_ITERATIONS} iterations"
            )));
        }
        if self.max_bisections > MAX_BISECTIONS {
            return Err(FeaError::Setup(format!(
                "a load step may be halved at most {MAX_BISECTIONS} times"
            )));
        }
        if !(self.tolerance.is_finite() && self.tolerance > 0.0 && self.tolerance < 1.0) {
            return Err(FeaError::Setup(
                "the nonlinear analysis' tolerance must be between 0 and 1".to_string(),
            ));
        }
        Ok(())
    }
}

/// One load increment tried: from and to which load factor, the relative
/// residual of each iteration (the first before any correction), and
/// whether it converged.
#[derive(Clone, Debug, PartialEq)]
pub struct Increment {
    /// The load factor it started from.
    pub from: f64,
    /// The load factor it went to.
    pub to: f64,
    /// The relative residual of each iteration.
    pub residuals: Vec<f64>,
    /// Whether it converged (else it was halved, or the analysis stopped).
    pub converged: bool,
}

/// A nonlinear analysis' values besides its steps' fields.
#[derive(Clone, Debug, PartialEq)]
pub struct NonlinearSummary {
    /// Whether displacements were large.
    pub large_displacements: bool,
    /// The load case applied.
    pub load_case: String,
    /// The load factor of each kept step (1: the full load).
    pub factors: Vec<f64>,
    /// Every increment tried, in order: the convergence history.
    pub increments: Vec<Increment>,
    /// Why the analysis stopped before the full load, in words; none when
    /// it carried all of it.
    pub stopped: Option<String>,
}

/// A solved nonlinear analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct NonlinearSolution {
    /// The load factors, the convergence history, why it stopped.
    pub summary: NonlinearSummary,
    /// Each kept step's results as a case named [`step_name`].
    pub steps: StaticSolution,
    /// Each kept step's equivalent plastic strain at every element's ten
    /// nodes (unaveraged); empty when no body is plastic.
    pub plastic_strain: Vec<Vec<[f64; 10]>>,
}

/// The name of kept step `index` (from 0) as its results' case.
pub fn step_name(index: usize) -> String {
    format!("Step {}", index + 1)
}

/// What a results file keeps of a nonlinear analysis besides its steps'
/// fields.
#[derive(Clone, Debug, PartialEq)]
pub struct NonlinearResults {
    /// The load factors, the convergence history, why it stopped.
    pub summary: NonlinearSummary,
    /// Each kept step's equivalent plastic strain (see
    /// [`NonlinearSolution::plastic_strain`]).
    pub plastic_strain: Vec<Vec<[f64; 10]>>,
}

impl NonlinearResults {
    /// The equivalent plastic strain of step `step` averaged at the nodes;
    /// none when no body is plastic.
    pub fn nodal_plastic_strain(&self, mesh: &Mesh, step: usize) -> Option<Vec<f64>> {
        let values = self.plastic_strain.get(step)?;
        let mut sums = vec![0.0; mesh.nodes.len()];
        let mut counts = vec![0usize; mesh.nodes.len()];
        for (element, element_values) in mesh.elements.iter().zip(values) {
            for (node, value) in element.nodes.iter().zip(element_values) {
                sums[*node] += value;
                counts[*node] += 1;
            }
        }
        for (sum, count) in sums.iter_mut().zip(counts) {
            if count > 0 {
                *sum /= count as f64;
            }
        }
        Some(sums)
    }

    /// The equivalent plastic strain of step `step` at a located point
    /// (the element's own field); none when no body is plastic.
    pub fn plastic_strain_at(&self, step: usize, location: crate::probe::Location) -> Option<f64> {
        let values = self.plastic_strain.get(step)?.get(location.element)?;
        let n = element::shape(location.natural);
        Some(
            n.iter()
                .zip(values)
                .map(|(n, v)| n * v)
                .sum::<f64>()
                .max(0.0),
        )
    }
}

/// Checks a nonlinear analysis' set-up without solving: the linear
/// analysis' pre-check, the settings and every plastic body's hardening.
/// `hardening` is empty (no body plastic) or one entry per body.
pub fn precheck_nonlinear(
    problem: &StaticProblem,
    hardening: &[Option<Hardening>],
    settings: &NonlinearSettings,
) -> Result<(), FeaError> {
    Model::check(problem, hardening, settings).map(|_| ())
}

/// Solves a nonlinear static analysis of `problem`'s load case
/// `settings.load_case`, the bodies with a `hardening` plastic (it is
/// empty, or one entry per body).
pub fn solve_nonlinear(
    problem: &StaticProblem,
    hardening: &[Option<Hardening>],
    settings: &NonlinearSettings,
    solver: &SolverSettings,
    control: &Control,
) -> Result<NonlinearSolution, FeaError> {
    control.report(Stage::Check, 0.0);
    let model = Model::check(problem, hardening, settings)?;
    control.report(Stage::Check, 1.0);
    let system = System::of(problem, &model.checked, settings.large_displacements)?;
    let loading = Loading::of(problem, &model, settings)?;
    let near = analysis::rigid_modes(
        &problem.mesh,
        &system.bases,
        &system.equations,
        system.count,
    );
    let run = Run {
        problem,
        model: &model,
        system: &system,
        loading: &loading,
        settings,
        solver,
        near: &near,
        control,
    };
    run.steps()
}

/// What the check gives.
struct Model {
    checked: Checked,
    curves: Vec<Option<YieldCurve>>,
    plastic: bool,
    case: usize,
}

impl Model {
    fn check(
        problem: &StaticProblem,
        hardening: &[Option<Hardening>],
        settings: &NonlinearSettings,
    ) -> Result<Self, FeaError> {
        settings.check()?;
        let checked = analysis::checked(problem)?;
        if !hardening.is_empty() && hardening.len() != problem.bodies.len() {
            return Err(FeaError::Setup(format!(
                "the plastic materials are of {} bodies, the analysis has {}",
                hardening.len(),
                problem.bodies.len()
            )));
        }
        let mut curves = Vec::with_capacity(problem.bodies.len());
        for (index, body) in problem.bodies.iter().enumerate() {
            curves.push(match hardening.get(index).and_then(Option::as_ref) {
                Some(hardening) => {
                    let material = &problem.materials[body.material];
                    let youngs = material.youngs_modulus.unwrap_or(0.0);
                    Some(hardening.yield_curve(youngs, &material.name)?)
                }
                None => None,
            });
        }
        if settings.load_case >= checked.cases.len() {
            return Err(FeaError::Setup(
                "the load case asked for is not one of the study's load cases".to_string(),
            ));
        }
        let plastic = curves.iter().any(Option::is_some);
        Ok(Self {
            checked,
            curves,
            plastic,
            case: settings.load_case,
        })
    }
}

/// The equations of the free components and the tangent's pattern, as the
/// linear analysis numbers them (a node a bonded contact ties follows the
/// nodes it is tied to).
struct System<'a> {
    /// Each node's basis on the bodies as they were.
    bases: Vec<NodeBasis>,
    /// The nodes that turn on a pin (large displacements).
    on_pins: Vec<OnPin>,
    ties: &'a Ties,
    equations: Vec<[Option<usize>; 3]>,
    count: usize,
    owner: Vec<(usize, usize)>,
    pattern: CsrMatrix,
}

/// A node of a hole or a shaft that a pin holds radially and lets turn. With
/// large displacements it moves on its circle about the pin's axis, not along
/// its first tangent: its free component is the length of the arc.
struct OnPin {
    node: usize,
    radius: f64,
    /// Outwards from the axis, around it and along it, as the node was.
    radial: Vec3,
    around: Vec3,
    axis: Vec3,
    /// The arc's place among the node's components, and its equation.
    component: usize,
    equation: usize,
}

impl OnPin {
    /// The directions outwards and around where the arc `x` has taken it.
    fn directions(&self, x: &[f64]) -> (Vec3, Vec3) {
        let (sin, cos) = (x[self.equation] / self.radius).sin_cos();
        (
            v3::add_scaled(v3::scale(self.radial, cos), self.around, sin),
            v3::add_scaled(v3::scale(self.around, cos), self.radial, -sin),
        )
    }

    /// The nodes of `problem` that turn on a pin, `bases` made ready for
    /// them (the radius first, then what holds them along the axis). One
    /// that another support holds across the axis, or a contact ties, keeps
    /// its directions.
    fn find(problem: &StaticProblem, checked: &Checked, bases: &mut [NodeBasis]) -> Vec<Self> {
        /// The cosine within which two directions are one (0.3°).
        const SAME: f64 = 0.999_99;
        let mesh = &problem.mesh;
        let mut found: Vec<Self> = Vec::new();
        let mut taken = vec![false; mesh.nodes.len()];
        for support in &problem.supports {
            let SupportKind::Pin {
                axis,
                radial: true,
                tangential: false,
                ..
            } = &support.kind
            else {
                continue;
            };
            let Some(along) = v3::unit(axis.direction) else {
                continue;
            };
            for node in support.selection.nodes(mesh) {
                let from = v3::sub(mesh.nodes[node], axis.origin);
                let out = v3::add_scaled(from, along, -v3::dot(from, along));
                let Some(radial) = v3::unit(out) else {
                    continue;
                };
                let alone = checked.constraints.directions[node].iter().all(|(d, _)| {
                    v3::dot(*d, along).abs() > SAME || v3::dot(*d, radial).abs() > SAME
                });
                let basis = &mut bases[node];
                if taken[node] || !alone || checked.ties.is_tied(node) || basis.fixed > 2 {
                    continue;
                }
                taken[node] = true;
                let around = v3::cross(along, radial);
                let mut held = [0.0; 3];
                if basis.fixed == 2 {
                    // Moved along the axis by a support, or held there.
                    held[1] = v3::dot(basis.to_global(basis.values), along);
                }
                *basis = NodeBasis {
                    axes: if basis.fixed == 2 {
                        [radial, along, around]
                    } else {
                        [radial, around, along]
                    },
                    global: false,
                    fixed: basis.fixed,
                    values: held,
                };
                found.push(Self {
                    node,
                    radius: v3::norm(out),
                    radial,
                    around,
                    axis: along,
                    component: basis.fixed,
                    equation: 0,
                });
            }
        }
        found
    }
}

impl<'a> System<'a> {
    fn of(problem: &StaticProblem, checked: &'a Checked, large: bool) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        let mut bases = checked.constraints.bases.clone();
        let mut on_pins = if large {
            OnPin::find(problem, checked, &mut bases)
        } else {
            Vec::new()
        };
        let ties = &checked.ties;
        let (equations, count) = analysis::numbered(&checked.constraints, ties);
        if count == 0 {
            return Err(FeaError::Setup(
                "the supports hold every node: nothing is left to move".to_string(),
            ));
        }
        // As many components are held as before, so the numbers fit the new
        // bases; the arc is always free.
        on_pins.retain_mut(|pin| match equations[pin.node][pin.component] {
            Some(equation) => {
                pin.equation = equation;
                true
            }
            None => false,
        });
        let mut owner = vec![(0, 0); count];
        for (node, numbers) in equations.iter().enumerate() {
            for (component, number) in numbers.iter().enumerate() {
                if let Some(number) = number {
                    owner[*number] = (node, component);
                }
            }
        }
        // Every free component of a node against every free component of
        // the nodes it shares an element with (a tied node standing for the
        // nodes it is tied to), as in the linear analysis.
        let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); mesh.nodes.len()];
        let mut independent: Vec<usize> = Vec::with_capacity(64);
        for element in &mesh.elements {
            independent.clear();
            for &node in &element.nodes {
                independent.extend(ties.expand(node).map(|(m, _)| m));
            }
            independent.sort_unstable();
            independent.dedup();
            for &a in &independent {
                neighbours[a].extend_from_slice(&independent);
            }
        }
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); count];
        for (node, list) in neighbours.iter_mut().enumerate() {
            list.sort_unstable();
            list.dedup();
            let cols: Vec<usize> = list
                .iter()
                .flat_map(|&other| equations[other].iter().flatten().copied())
                .collect();
            for number in equations[node].iter().flatten() {
                rows[*number] = cols.clone();
            }
        }
        Ok(Self {
            bases,
            on_pins,
            ties,
            equations,
            count,
            owner,
            pattern: CsrMatrix::from_pattern(rows),
        })
    }

    /// The nodes' bases where `x` has taken them.
    fn bases_at(&self, x: &[f64]) -> Vec<NodeBasis> {
        let mut bases = self.bases.clone();
        for pin in &self.on_pins {
            let (outward, around) = pin.directions(x);
            bases[pin.node].axes[0] = outward;
            bases[pin.node].axes[pin.component] = around;
        }
        bases
    }

    /// Every node's displacement from the free components `x` with the
    /// prescribed ones at `scale` times their full values.
    fn displacements(&self, x: &[f64], scale: f64) -> Vec<Vec3> {
        let mut u: Vec<Vec3> = self
            .bases
            .iter()
            .zip(&self.equations)
            .map(|(basis, numbers)| {
                let mut local = [0.0; 3];
                for component in 0..3 {
                    local[component] = match numbers[component] {
                        Some(number) => x[number],
                        None => scale * basis.values[component],
                    };
                }
                basis.to_global(local)
            })
            .collect();
        for pin in &self.on_pins {
            let (outward, _) = pin.directions(x);
            // Along the axis as found; across it on the circle.
            let along = v3::dot(u[pin.node], pin.axis);
            let across = v3::scale(v3::sub(outward, pin.radial), pin.radius);
            u[pin.node] = v3::add_scaled(across, pin.axis, along);
        }
        for (node, parts) in self.ties.parts.iter().enumerate() {
            if let Some(parts) = parts {
                let basis = &self.bases[node];
                let mut follows = [0.0; 3];
                for &(m, weight) in parts {
                    follows = v3::add_scaled(follows, u[m], weight);
                }
                let mut moved = analysis::project(&analysis::free_projector(basis), follows);
                for k in 0..basis.fixed {
                    moved = v3::add_scaled(moved, basis.axes[k], scale * basis.values[k]);
                }
                u[node] = moved;
            }
        }
        u
    }

    /// Nodal forces (global) on the equations in the nodes' `bases`
    /// ([`Self::bases_at`]): a tied node's free part to the nodes it is
    /// tied to.
    fn to_equations(&self, bases: &[NodeBasis], forces: &[Vec3]) -> Vec<f64> {
        let mut out = vec![0.0; self.count];
        for (node, force) in forces.iter().enumerate() {
            let force = if self.ties.is_tied(node) {
                analysis::project(&analysis::free_projector(&bases[node]), *force)
            } else {
                *force
            };
            for (m, weight) in self.ties.expand(node) {
                let local = bases[m].to_local(v3::scale(force, weight));
                for (component, number) in self.equations[m].iter().enumerate() {
                    if let Some(number) = number {
                        out[*number] += local[component];
                    }
                }
            }
        }
        out
    }
}

/// The load case's loads at their full values: the dead ones as nodal
/// forces, the pressures that follow the deformed faces (large
/// displacements) by their faces.
struct Loading {
    dead: Vec<Vec3>,
    follower: Vec<(Vec<u32>, f64)>,
    /// The pressures on a part of the faces and those of liquids
    /// (mitcad#6151) with their factors: they follow the faces too.
    parts: Vec<PartPressure>,
    /// Moments, remote loads and the pull on point masses, carried by the
    /// faces as they move.
    carried: Vec<CarriedLoad>,
}

/// A pressure on a part of the faces (mitcad#6151).
struct PartPressure {
    faces: Vec<u32>,
    area: Option<LoadArea>,
    pressure: f64,
    liquid: Option<Liquid>,
}

impl Loading {
    fn of(
        problem: &StaticProblem,
        model: &Model,
        settings: &NonlinearSettings,
    ) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        let density =
            |body: usize| problem.materials[problem.bodies[body].material].required_density();
        let mut dead = vec![[0.0; 3]; mesh.nodes.len()];
        let mut follower = Vec::new();
        let mut parts = Vec::new();
        let mut carried = Vec::new();
        for (load, factor) in &model.checked.cases[model.case].loads {
            // Also refuses a load that selects nothing.
            let forces = loads::forces_of(mesh, &problem.loads, *load, &density)?;
            let load = &problem.loads[*load];
            let mut add = |forces: Vec<Vec3>| {
                for (sum, force) in dead.iter_mut().zip(forces) {
                    *sum = v3::add_scaled(*sum, force, *factor);
                }
            };
            match &load.kind {
                LoadKind::Pressure { faces, pressure } if settings.large_displacements => {
                    follower.push((faces.clone(), pressure * factor));
                }
                LoadKind::OnPart {
                    faces,
                    area,
                    load: PartLoad::Pressure { pressure, liquid },
                } if settings.large_displacements => parts.push(PartPressure {
                    faces: faces.clone(),
                    area: area.clone(),
                    pressure: pressure * factor,
                    liquid: liquid.map(|l| Liquid {
                        per_depth: l.per_depth * factor,
                        ..l
                    }),
                }),
                LoadKind::Moment {
                    faces,
                    axis,
                    moment,
                } if settings.large_displacements => {
                    let direction = v3::unit(axis.direction).unwrap_or([0.0; 3]);
                    carried.push(CarriedLoad {
                        name: load.name.clone(),
                        faces: faces.clone(),
                        point: axis.origin,
                        force: [0.0; 3],
                        moment: v3::scale(direction, moment * factor),
                    });
                }
                LoadKind::Remote {
                    faces,
                    point,
                    force,
                    moment,
                } if settings.large_displacements => carried.push(CarriedLoad {
                    name: load.name.clone(),
                    faces: faces.clone(),
                    point: *point,
                    force: v3::scale(*force, *factor),
                    moment: v3::scale(*moment, *factor),
                }),
                // The point masses it pulls move with their faces.
                LoadKind::Gravity { .. } | LoadKind::Rotation { .. }
                    if settings.large_displacements =>
                {
                    add(loads::nodal_forces(mesh, load, &density)?);
                    for mut pull in point_mass::pulls(&problem.loads, load)? {
                        pull.force = v3::scale(pull.force, *factor);
                        pull.moment = v3::scale(pull.moment, *factor);
                        carried.push(pull);
                    }
                }
                _ => add(forces),
            }
        }
        Ok(Self {
            dead,
            follower,
            parts,
            carried,
        })
    }

    /// The mesh with its nodes displaced by `u`.
    fn moved(mesh: &Mesh, u: &[Vec3]) -> Mesh {
        let mut moved = mesh.clone();
        for (x, u) in moved.nodes.iter_mut().zip(u) {
            *x = v3::add(*x, *u);
        }
        moved
    }

    /// The stiffness the carried loads have of their own at load factor
    /// `factor` on the mesh displaced by `u` ([`crate::carried`]).
    fn turning(
        &self,
        mesh: &Mesh,
        u: &[Vec3],
        factor: f64,
    ) -> Result<Vec<carried::Turning>, FeaError> {
        let mut turning = Vec::new();
        if self.carried.is_empty() {
            return Ok(turning);
        }
        let moved = Self::moved(mesh, u);
        for load in &self.carried {
            turning.extend(load.turning(mesh, &moved, factor)?);
        }
        Ok(turning)
    }

    /// The nodal forces at load factor `factor` on the mesh displaced by
    /// `u`: a pressure `p` acts as the traction `−p n` on the deformed
    /// faces, a moment and a load at a point as the deformed faces carry
    /// them. An error when the deformed faces cannot carry a moment.
    fn external(&self, mesh: &Mesh, u: &[Vec3], factor: f64) -> Result<Vec<Vec3>, FeaError> {
        let mut forces: Vec<Vec3> = self.dead.iter().map(|f| v3::scale(*f, factor)).collect();
        for (faces, pressure) in &self.follower {
            for face in mesh.faces_tagged(faces) {
                let nodes = mesh.face_nodes(face);
                let x = nodes.map(|node| v3::add(mesh.nodes[node], u[node]));
                for point in element::surface_points(&x) {
                    let traction = v3::scale(point.normal, -pressure * factor);
                    for (node, n) in nodes.iter().zip(point.shape) {
                        forces[*node] = v3::add_scaled(forces[*node], traction, n * point.area);
                    }
                }
            }
        }
        if !self.parts.is_empty() {
            let moved: Vec<Vec3> = mesh
                .nodes
                .iter()
                .zip(u)
                .map(|(x, u)| v3::add(*x, *u))
                .collect();
            for part in &self.parts {
                let liquid = part.liquid.map(|l| Liquid {
                    per_depth: l.per_depth * factor,
                    ..l
                });
                face_part::on_pressed(
                    mesh,
                    &part.faces,
                    part.area.as_ref(),
                    part.pressure * factor,
                    liquid.as_ref(),
                    Some(&moved),
                    &mut loads::Out::Nodes(&mut forces),
                );
            }
        }
        if !self.carried.is_empty() {
            let moved = Self::moved(mesh, u);
            for load in &self.carried {
                load.add(mesh, &moved, factor, &mut forces)?;
            }
        }
        Ok(forces)
    }
}

/// The follower pressure's nodal forces of a load on `mesh` displaced by
/// `u` (for tests and checks: a pressure `p` on the deformed faces).
pub fn follower_pressure_forces(
    mesh: &Mesh,
    faces: &[u32],
    pressure: f64,
    u: &[Vec3],
) -> Vec<Vec3> {
    Loading {
        dead: vec![[0.0; 3]; mesh.nodes.len()],
        follower: vec![(faces.to_vec(), pressure)],
        parts: Vec::new(),
        carried: Vec::new(),
    }
    .external(mesh, u, 1.0)
    // Only a moment is refused by the faces that carry it.
    .unwrap_or_default()
}

/// What an element gives at a displacement: its internal forces, its
/// tangent, its integration points' new states, Cauchy stresses and
/// strains.
struct Response {
    force: [f64; 30],
    stiffness: [[f64; 30]; 30],
    states: [PointState; 4],
    stress: [[f64; 6]; 4],
    strain: [[f64; 6]; 4],
}

/// Why an element cannot give its response.
enum Trouble {
    /// Flat in the undeformed mesh.
    Flat,
    /// Turned inside out by the displacement.
    Inverted,
}

fn dot6(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The Cauchy stress `F S Fᵀ / J` of the second Piola–Kirchhoff stress
/// `s` (tensor components).
fn cauchy(f: &[[f64; 3]; 3], s: &[f64; 6], det: f64) -> [f64; 6] {
    let sm = [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]];
    let mut fs = [[0.0; 3]; 3];
    for i in 0..3 {
        for j in 0..3 {
            fs[i][j] = (0..3).map(|k| f[i][k] * sm[k][j]).sum();
        }
    }
    let entry = |i: usize, j: usize| (0..3).map(|k| fs[i][k] * f[j][k]).sum::<f64>() / det;
    [
        entry(0, 0),
        entry(1, 1),
        entry(2, 2),
        entry(0, 1),
        entry(1, 2),
        entry(2, 0),
    ]
}

/// The element's response to the nodes' displacements `u` from the
/// converged states `committed`, its tangent only when `tangent`.
fn respond(
    points: &[Vec3; 10],
    u: &[Vec3; 10],
    large: bool,
    elastic: Elastic,
    curve: Option<&YieldCurve>,
    committed: &[PointState; 4],
    tangent: bool,
) -> Result<Response, Trouble> {
    let mut out = Response {
        force: [0.0; 30],
        stiffness: [[0.0; 30]; 30],
        states: *committed,
        stress: [[0.0; 6]; 4],
        strain: [[0.0; 6]; 4],
    };
    for (point, (xi, weight)) in GAUSS4.iter().enumerate() {
        let geometry = element::geometry_at(points, *xi).ok_or(Trouble::Flat)?;
        let dv = weight * geometry.det;
        let g = &geometry.gradients;
        // h[i][j] = ∂u_i/∂X_j
        let mut h = [[0.0; 3]; 3];
        for (ua, ga) in u.iter().zip(g) {
            for i in 0..3 {
                for j in 0..3 {
                    h[i][j] += ua[i] * ga[j];
                }
            }
        }
        let mut f = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
        let strain = if large {
            for i in 0..3 {
                for j in 0..3 {
                    f[i][j] += h[i][j];
                }
            }
            // E = ½ (H + Hᵀ + Hᵀ H)
            let c = |a: usize, b: usize| h[0][a] * h[0][b] + h[1][a] * h[1][b] + h[2][a] * h[2][b];
            [
                h[0][0] + 0.5 * c(0, 0),
                h[1][1] + 0.5 * c(1, 1),
                h[2][2] + 0.5 * c(2, 2),
                0.5 * (h[0][1] + h[1][0] + c(0, 1)),
                0.5 * (h[1][2] + h[2][1] + c(1, 2)),
                0.5 * (h[2][0] + h[0][2] + c(2, 0)),
            ]
        } else {
            [
                h[0][0],
                h[1][1],
                h[2][2],
                0.5 * (h[0][1] + h[1][0]),
                0.5 * (h[1][2] + h[2][1]),
                0.5 * (h[2][0] + h[0][2]),
            ]
        };
        let det_f = det3(&f);
        if large && !(det_f.is_finite() && det_f > 0.0) {
            return Err(Trouble::Inverted);
        }
        // The law reads true stresses over logarithmic strains.
        let (update, s, pulled) = if large {
            let log = LogStrain::of(&strain).ok_or(Trouble::Inverted)?;
            let update = plasticity::update(elastic, curve, log.strain, &committed[point]);
            let (s, d) = log.pull_back(&update.stress, &update.tangent, tangent);
            (update, s, d)
        } else {
            let update = plasticity::update(elastic, curve, strain, &committed[point]);
            (update, update.stress, update.tangent)
        };
        out.states[point] = update.state;
        // The strain's variation by node a's component i, on the
        // engineering components: B = sym(Fᵀ ∇N) (F the identity with
        // small displacements).
        let mut b = [[0.0; 6]; 30];
        for (a, ga) in g.iter().enumerate() {
            for (i, fi) in f.iter().enumerate() {
                b[3 * a + i] = [
                    fi[0] * ga[0],
                    fi[1] * ga[1],
                    fi[2] * ga[2],
                    fi[0] * ga[1] + fi[1] * ga[0],
                    fi[1] * ga[2] + fi[2] * ga[1],
                    fi[2] * ga[0] + fi[0] * ga[2],
                ];
            }
        }
        for (force, row) in out.force.iter_mut().zip(&b) {
            *force += dv * dot6(row, &s);
        }
        if tangent {
            let d = &pulled;
            let mut db = [[0.0; 6]; 30];
            for (column, bc) in db.iter_mut().zip(&b) {
                for i in 0..6 {
                    column[i] = dot6(&d[i], bc);
                }
            }
            for (row, br) in out.stiffness.iter_mut().zip(&b) {
                for (value, column) in row.iter_mut().zip(&db) {
                    *value += dv * dot6(br, column);
                }
            }
            if large {
                // The initial stress part: ∇Naᵀ S ∇Nb on each component.
                let sm = [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]];
                for a in 0..10 {
                    let sga = sm.map(|row| v3::dot(row, g[a]));
                    for bn in 0..10 {
                        let value = dv * v3::dot(g[bn], sga);
                        for i in 0..3 {
                            out.stiffness[3 * a + i][3 * bn + i] += value;
                        }
                    }
                }
            }
        }
        out.stress[point] = if large { cauchy(&f, &s, det_f) } else { s };
        out.strain[point] = strain;
    }
    Ok(out)
}

/// The integration rule's points in volume coordinates: point k has
/// `L_k = A` and the others `B` (see [`GAUSS4`]).
const RULE_A: f64 = 0.585_410_196_624_968_5;
const RULE_B: f64 = 0.138_196_601_125_010_5;

/// Values at the four integration points extrapolated to the ten nodes:
/// the linear field through them at the corners (point k lies nearest
/// corner k), the mid-edge nodes between their corners.
fn to_nodes(values: &[f64; 4]) -> [f64; 10] {
    let sum: f64 = values.iter().sum();
    let mut nodes = [0.0; 10];
    for k in 0..4 {
        nodes[k] = (values[k] - RULE_B * sum) / (RULE_A - RULE_B);
    }
    for (edge, [a, b]) in TET10_EDGES.iter().enumerate() {
        nodes[4 + edge] = 0.5 * (nodes[*a] + nodes[*b]);
    }
    nodes
}

fn tensors_to_nodes(values: &[[f64; 6]; 4]) -> [SymTensor; 10] {
    let mut out = [SymTensor::default(); 10];
    for component in 0..6 {
        let nodes = to_nodes(&values.map(|v| v[component]));
        for (tensor, value) in out.iter_mut().zip(nodes) {
            tensor.0[component] = value;
        }
    }
    out
}

/// Why an evaluation stopped: the analysis must stop, or the increment
/// failed and may be halved.
enum Failure {
    Fatal(FeaError),
    Diverged(String),
}

impl From<FeaError> for Failure {
    fn from(error: FeaError) -> Self {
        Failure::Fatal(error)
    }
}

/// The elements' responses assembled: the internal forces per node, the
/// tangent on the equations and the right-hand side the prescribed
/// components' increment gives, the integration points' new states.
struct Evaluation {
    internal: Vec<Vec3>,
    matrix: Option<CsrMatrix>,
    prescribed: Vec<f64>,
    states: Vec<[PointState; 4]>,
}

/// A step's fields: per element the strain and stress at the ten nodes,
/// the equivalent plastic strain.
struct Fields {
    strain: Vec<[SymTensor; 10]>,
    stress: Vec<[SymTensor; 10]>,
    plastic: Vec<[f64; 10]>,
}

/// A converged increment.
#[derive(Clone)]
struct Converged {
    x: Vec<f64>,
    u: Vec<Vec3>,
    states: Vec<[PointState; 4]>,
    residual: Vec<Vec3>,
    iterations: usize,
}

enum Outcome {
    Converged(Box<Converged>),
    Failed(String),
}

/// What the solve keeps between increments.
struct State {
    x: Vec<f64>,
    states: Vec<[PointState; 4]>,
    method: Method,
    memory: u64,
    /// The device the last linear solve ran on (mitcad#3882).
    device: String,
    linear_iterations: usize,
}

struct Run<'a> {
    problem: &'a StaticProblem,
    model: &'a Model,
    system: &'a System<'a>,
    loading: &'a Loading,
    settings: &'a NonlinearSettings,
    solver: &'a SolverSettings,
    near: &'a NearNullSpace,
    control: &'a Control<'a>,
}

impl Run<'_> {
    fn mesh(&self) -> &Mesh {
        &self.problem.mesh
    }

    fn elastic(&self, body: usize) -> Elastic {
        self.model.checked.elastic[body]
    }

    /// The elements' responses at `u`, the nodes in `bases`, from the
    /// converged `committed` states; the tangent when `tangent`, the
    /// prescribed components' increment `prescribed_step` (a load factor's
    /// difference) moved to the right-hand side.
    fn evaluate(
        &self,
        u: &[Vec3],
        bases: &[NodeBasis],
        committed: &[[PointState; 4]],
        tangent: bool,
        prescribed_step: f64,
    ) -> Result<Evaluation, Failure> {
        let mesh = self.mesh();
        let system = self.system;
        let large = self.settings.large_displacements;
        let mut internal = vec![[0.0; 3]; mesh.nodes.len()];
        let mut matrix = tangent.then(|| system.pattern.clone());
        let mut prescribed = vec![0.0; system.count];
        let mut states = Vec::with_capacity(mesh.elements.len());
        let mut slots: [Vec<(Slot, f64)>; 30] = std::array::from_fn(|_| Vec::new());
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 256 == 0 {
                self.control.check()?;
            }
            let points = mesh.element_points(index);
            let ue = tet.nodes.map(|node| u[node]);
            let mut response = respond(
                &points,
                &ue,
                large,
                self.elastic(tet.body),
                self.model.curves[tet.body].as_ref(),
                &committed[index],
                tangent,
            )
            .map_err(|trouble| match trouble {
                Trouble::Flat => {
                    Failure::Fatal(FeaError::InvalidMesh(format!("element {index} is flat")))
                }
                Trouble::Inverted => Failure::Diverged("an element turned inside out".to_string()),
            })?;
            // The elastic supports' springs on its faces (mitcad#6151),
            // along the faces' normals as they were.
            let springs = &self.model.checked.constraints.springs;
            springs.add_to(index, &mut response.stiffness);
            let sprung = springs.element_force(index, &ue);
            for (a, node) in tet.nodes.iter().enumerate() {
                let force = [
                    response.force[3 * a],
                    response.force[3 * a + 1],
                    response.force[3 * a + 2],
                ];
                internal[*node] = v3::add(internal[*node], v3::add(force, sprung[a]));
            }
            states.push(response.states);
            let Some(matrix) = matrix.as_mut() else {
                continue;
            };
            let k = &response.stiffness;
            analysis::element_slots(
                &tet.nodes,
                bases,
                &system.equations,
                system.ties,
                &mut slots,
            );
            for a in 0..30 {
                for &(slot_a, ca) in &slots[a] {
                    let Slot::Equation(row) = slot_a else {
                        continue;
                    };
                    for b in 0..30 {
                        let kab = ca * k[a][b];
                        if kab == 0.0 {
                            continue;
                        }
                        for &(slot_b, cb) in &slots[b] {
                            match slot_b {
                                Slot::Equation(col) => matrix.add(row, col, kab * cb),
                                Slot::Prescribed(value) => {
                                    prescribed[row] -= kab * cb * value * prescribed_step;
                                }
                            }
                        }
                    }
                }
            }
        }
        Ok(Evaluation {
            internal,
            matrix,
            prescribed,
            states,
        })
    }

    /// One load increment from `from` to `to` by Newton's iterations,
    /// from the converged state `state`.
    fn increment(
        &self,
        state: &mut State,
        from: f64,
        to: f64,
    ) -> Result<(Outcome, Vec<f64>), FeaError> {
        let mesh = self.mesh();
        let system = self.system;
        let name = |number: usize| system.owner[number];
        let mut x = state.x.clone();
        let mut residuals = Vec::new();
        let limit = self.settings.max_iterations;
        // The largest forces met on the way. A part that only turns on its
        // pin ends without any, and rounding is all that is left of them.
        let mut most = 0.0f64;
        for iteration in 0..=limit {
            let first = iteration == 0;
            // The predictor starts from the converged displacement; the
            // prescribed components' increment is its right-hand side.
            let scale = if first { from } else { to };
            let u = system.displacements(&x, scale);
            let bases = system.bases_at(&x);
            let mut evaluation = match self.evaluate(
                &u,
                &bases,
                &state.states,
                iteration < limit,
                if first { to - from } else { 0.0 },
            ) {
                Ok(evaluation) => evaluation,
                Err(Failure::Fatal(e)) => return Err(e),
                Err(Failure::Diverged(why)) => return Ok((Outcome::Failed(why), residuals)),
            };
            let external = match self.loading.external(mesh, &u, to) {
                Ok(external) => external,
                // They could as they were (`Loading::of`).
                Err(why) => return Ok((Outcome::Failed(why.to_string()), residuals)),
            };
            let residual: Vec<Vec3> = evaluation
                .internal
                .iter()
                .zip(&external)
                .map(|(f, p)| v3::sub(*f, *p))
                .collect();
            let r = system.to_equations(&bases, &residual);
            let size = norm(&r);
            let acting = norm(&system.to_equations(&bases, &external)).max(
                evaluation
                    .internal
                    .iter()
                    .map(|f| v3::dot(*f, *f))
                    .sum::<f64>()
                    .sqrt(),
            );
            most = most.max(acting).max(norm(&evaluation.prescribed));
            let acting = acting.max(1e-6 * most);
            let relative = if acting > 0.0 {
                size / acting
            } else if size == 0.0 {
                0.0
            } else {
                f64::INFINITY
            };
            residuals.push(relative);
            if !relative.is_finite() || relative > 1e10 {
                return Ok((
                    Outcome::Failed("the out-of-balance forces grew without bound".to_string()),
                    residuals,
                ));
            }
            if !first && relative <= self.settings.tolerance {
                return Ok((
                    Outcome::Converged(Box::new(Converged {
                        x,
                        u,
                        states: evaluation.states,
                        residual,
                        iterations: iteration,
                    })),
                    residuals,
                ));
            }
            let Some(mut matrix) = evaluation.matrix.take() else {
                break;
            };
            // The circle's own part of the tangent: where the pin pushes a
            // node, its direction turns with the arc.
            for pin in &system.on_pins {
                let push = v3::dot(residual[pin.node], bases[pin.node].axes[0]);
                matrix.add(pin.equation, pin.equation, -push / pin.radius);
            }
            let right: Vec<f64> = r
                .iter()
                .zip(&evaluation.prescribed)
                .map(|(r, p)| p - r)
                .collect();
            // The loads that turn with their faces have a stiffness too.
            let turning = self.loading.turning(mesh, &u, to)?;
            let columns: Vec<Vec<f64>> = turning
                .iter()
                .flat_map(|t| &t.unit_moments)
                .map(|forces| system.to_equations(&bases, forces))
                .collect();
            let blocks: Vec<[Vec3; 3]> = turning.iter().map(|t| t.d).collect();
            let solved =
                solver::prepare_with(matrix, self.solver, self.control, &name, Some(self.near))
                    .and_then(|prepared| {
                        state.method = prepared.method();
                        state.memory = state.memory.max(prepared.memory());
                        prepared.device().clone_into(&mut state.device);
                        let (dx, mut iterations) = prepared.solve(&right, self.control)?;
                        if columns.is_empty() {
                            return Ok((Some(dx), iterations));
                        }
                        let dx = carried::corrected(dx, &columns, &blocks, &mut |b| {
                            let (z, more) = prepared.solve(b, self.control)?;
                            iterations += more;
                            Ok(z)
                        })?;
                        Ok((dx, iterations))
                    });
            let (dx, iterations) = match solved {
                Ok((Some(dx), iterations)) => (dx, iterations),
                Ok((None, _)) | Err(FeaError::Singular { .. }) => {
                    return Ok((
                        Outcome::Failed(
                            "the stiffness became singular: the structure may have collapsed, or a material yielded through"
                                .to_string(),
                        ),
                        residuals,
                    ));
                }
                Err(e @ FeaError::NotConverged { .. }) => {
                    return Ok((Outcome::Failed(e.to_string()), residuals));
                }
                Err(e) => return Err(e),
            };
            state.linear_iterations += iterations;
            for (value, delta) in x.iter_mut().zip(dx) {
                *value += delta;
            }
        }
        Ok((
            Outcome::Failed(format!(
                "the out-of-balance forces did not fall below the tolerance in {limit} iterations"
            )),
            residuals,
        ))
    }

    /// The fields of a converged state: `u` from the states before the
    /// increment, `committed`.
    fn fields(&self, u: &[Vec3], committed: &[[PointState; 4]]) -> Result<Fields, FeaError> {
        let mesh = self.mesh();
        let large = self.settings.large_displacements;
        let mut fields = Fields {
            strain: Vec::with_capacity(mesh.elements.len()),
            stress: Vec::with_capacity(mesh.elements.len()),
            plastic: Vec::new(),
        };
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 1024 == 0 {
                self.control.check()?;
            }
            let points = mesh.element_points(index);
            let ue = tet.nodes.map(|node| u[node]);
            let response = respond(
                &points,
                &ue,
                large,
                self.elastic(tet.body),
                self.model.curves[tet.body].as_ref(),
                &committed[index],
                false,
            )
            .map_err(|_| FeaError::InvalidMesh(format!("element {index} is flat or inverted")))?;
            fields.strain.push(tensors_to_nodes(&response.strain));
            fields.stress.push(tensors_to_nodes(&response.stress));
            if self.model.plastic {
                fields
                    .plastic
                    .push(to_nodes(&response.states.map(|s| s.alpha)).map(|v| v.max(0.0)));
            }
        }
        Ok(fields)
    }

    /// The reactions of each support from the nodes' out-of-balance forces
    /// (internal less external), their moments about the origin from the
    /// deformed places with large displacements, a pin's along the
    /// directions the converged `x` has turned its nodes to.
    fn reactions(&self, x: &[f64], u: &[Vec3], residual: &[Vec3]) -> Vec<Reaction> {
        let mesh = self.mesh();
        let constraints = &self.model.checked.constraints;
        let bases = &self.system.bases;
        let mut turned = constraints.directions.clone();
        for pin in &self.system.on_pins {
            let (outward, _) = pin.directions(x);
            for (direction, _) in &mut turned[pin.node] {
                if v3::dot(*direction, pin.axis).abs() < 0.5 {
                    *direction = outward;
                }
            }
        }
        let mut nodal = residual.to_vec();
        // A tied node passes its free part on to the held nodes it follows.
        for (node, parts) in self.system.ties.parts.iter().enumerate() {
            let Some(parts) = parts else {
                continue;
            };
            let passed = analysis::project(&analysis::free_projector(&bases[node]), residual[node]);
            for &(m, weight) in parts {
                if bases[m].fixed > 0 {
                    nodal[m] = v3::add_scaled(nodal[m], passed, weight);
                }
            }
        }
        let mut reactions: Vec<Reaction> = self
            .problem
            .supports
            .iter()
            .map(|support| Reaction {
                support: support.name.clone(),
                force: [0.0; 3],
                moment: [0.0; 3],
            })
            .collect();
        for (node, directions) in turned.iter().enumerate() {
            if directions.is_empty() {
                continue;
            }
            let place = if self.settings.large_displacements {
                v3::add(mesh.nodes[node], u[node])
            } else {
                mesh.nodes[node]
            };
            for (support, force) in analysis::split(nodal[node], directions) {
                let entry = &mut reactions[support];
                entry.force = v3::add(entry.force, force);
                entry.moment = v3::add(entry.moment, v3::cross(place, force));
            }
        }
        constraints.springs.add_reactions(
            mesh,
            u,
            |node| {
                if self.settings.large_displacements {
                    v3::add(mesh.nodes[node], u[node])
                } else {
                    mesh.nodes[node]
                }
            },
            &mut reactions,
        );
        reactions
    }

    /// The load steps: every increment, halved on failure, the results of
    /// each kept step.
    fn steps(&self) -> Result<NonlinearSolution, FeaError> {
        let settings = self.settings;
        let mesh = self.mesh();
        let mut state = State {
            x: vec![0.0; self.system.count],
            states: vec![[PointState::default(); 4]; mesh.elements.len()],
            method: Method::Direct,
            memory: 0,
            device: "CPU".to_owned(),
            linear_iterations: 0,
        };
        let planned = 1.0 / settings.steps as f64;
        let mut lambda = 0.0f64;
        let mut size = planned;
        let mut halvings = 0usize;
        let mut easy = 0usize;
        let mut boundary = 1usize;
        let mut iterations_since = 0usize;
        let mut increments = Vec::new();
        let mut factors = Vec::new();
        let mut cases = Vec::new();
        let mut plastic = Vec::new();
        let mut stopped = None;
        // The last converged state not yet kept (to keep when stopping).
        let mut pending: Option<(Box<Converged>, Vec<[PointState; 4]>)> = None;
        while boundary <= settings.steps {
            let target = if boundary == settings.steps {
                1.0
            } else {
                boundary as f64 * planned
            };
            let mut to = lambda + size;
            if to >= target - 1e-9 * planned {
                to = target;
            }
            self.control.report(Stage::Solve, lambda);
            let (outcome, residuals) = self.increment(&mut state, lambda, to)?;
            let converged = matches!(outcome, Outcome::Converged(_));
            increments.push(Increment {
                from: lambda,
                to,
                residuals,
                converged,
            });
            match outcome {
                Outcome::Converged(done) => {
                    iterations_since += done.iterations;
                    let before = std::mem::replace(&mut state.states, done.states.clone());
                    state.x = done.x.clone();
                    lambda = to;
                    if to == target {
                        self.keep(
                            &done,
                            &before,
                            lambda,
                            iterations_since,
                            &mut factors,
                            &mut cases,
                            &mut plastic,
                        )?;
                        iterations_since = 0;
                        boundary += 1;
                        pending = None;
                    } else {
                        pending = Some((done.clone(), before));
                    }
                    // Grow back after two easy increments.
                    if done.iterations * 3 <= settings.max_iterations {
                        easy += 1;
                    } else {
                        easy = 0;
                    }
                    if easy >= 2 && halvings > 0 {
                        size *= 2.0;
                        halvings -= 1;
                        easy = 0;
                    }
                }
                Outcome::Failed(why) => {
                    if halvings >= settings.max_bisections {
                        stopped = Some(format!(
                            "the load was carried only to {} % of its full value: the step from {} % to {} % did not converge, even halved {halvings} times ({why})",
                            percent(lambda),
                            percent(lambda),
                            percent(to),
                        ));
                        break;
                    }
                    size *= 0.5;
                    halvings += 1;
                    easy = 0;
                }
            }
        }
        if let Some((done, before)) = pending.take()
            && stopped.is_some()
        {
            self.keep(
                &done,
                &before,
                lambda,
                iterations_since,
                &mut factors,
                &mut cases,
                &mut plastic,
            )?;
        }
        if cases.is_empty() {
            return Err(FeaError::Setup(stopped.unwrap_or_else(|| {
                "the nonlinear analysis kept no load step".to_string()
            })));
        }
        self.control.report(Stage::Solve, 1.0);
        Ok(NonlinearSolution {
            summary: NonlinearSummary {
                large_displacements: settings.large_displacements,
                load_case: self.model.checked.cases[self.model.case].name.clone(),
                factors,
                increments,
                stopped,
            },
            steps: StaticSolution {
                cases,
                method: state.method,
                dofs: self.system.count,
                memory: state.memory,
                device: state.device.clone(),
            },
            plastic_strain: plastic,
        })
    }

    /// Keeps a converged state as a step's results.
    // The step's parts, each its own output list.
    #[allow(clippy::too_many_arguments)]
    fn keep(
        &self,
        done: &Converged,
        before: &[[PointState; 4]],
        factor: f64,
        iterations: usize,
        factors: &mut Vec<f64>,
        cases: &mut Vec<StaticResult>,
        plastic: &mut Vec<Vec<[f64; 10]>>,
    ) -> Result<(), FeaError> {
        self.control.report(Stage::Recovery, factor);
        let fields = self.fields(&done.u, before)?;
        let reactions = self.reactions(&done.x, &done.u, &done.residual);
        // The loads at the step, on the deformed body when the reactions
        // are (mitcad#6149).
        let nodes = &self.mesh().nodes;
        let forces = self.loading.external(self.mesh(), &done.u, factor)?;
        let applied = if self.settings.large_displacements {
            Applied::of_displaced(nodes, &done.u, &forces)
        } else {
            Applied::of(nodes, &forces)
        };
        cases.push(StaticResult {
            load_case: step_name(cases.len()),
            displacement: done.u.clone(),
            strain: fields.strain,
            stress: fields.stress,
            reactions,
            iterations,
            applied,
        });
        if self.model.plastic {
            plastic.push(fields.plastic);
        }
        factors.push(factor);
        Ok(())
    }
}

/// A load factor as a percentage with at most two decimals ("80",
/// "83.33").
fn percent(factor: f64) -> String {
    let value = (factor * 10_000.0).round() / 100.0;
    format!("{value}")
}

fn norm(values: &[f64]) -> f64 {
    values.iter().map(|v| v * v).sum::<f64>().sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extrapolation_is_exact_for_linear_fields() {
        // A linear field a + b ξ + c η + d ζ at the points and the nodes.
        let field = |xi: [f64; 3]| 3.0 + 2.0 * xi[0] - 5.0 * xi[1] + 0.5 * xi[2];
        let at_points = GAUSS4.map(|(xi, _)| field(xi));
        let nodes = to_nodes(&at_points);
        for (value, xi) in nodes.iter().zip(element::NODE_NATURAL) {
            assert!((value - field(xi)).abs() < 1e-12, "{value} {}", field(xi));
        }
    }

    #[test]
    fn cauchy_of_a_rotation_is_the_rotated_stress() {
        // F a rotation by 90° about Z: S11 becomes σ22.
        let f = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let sigma = cauchy(&f, &[100.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.0);
        assert!((sigma[1] - 100.0).abs() < 1e-12 && sigma[0].abs() < 1e-12);
    }
}
