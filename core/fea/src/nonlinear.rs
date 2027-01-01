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
//!   directions. With rubber or contacts that open the follower pressure's
//!   own stiffness is in the tangent, made symmetric
//!   ([`crate::pressure_stiffness`], mitcad#7034). Elsewhere it is left out,
//!   as it may take from the tangent what the iterative solver needs of it:
//!   where pressures turn far, Newton's iterations then converge linearly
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
//!   residual (the out-of-balance forces over the forces acting). A Newton
//!   step that goes too far is shortened by a line search on the work the
//!   out-of-balance forces do along it (mitcad#6794). A step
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
//!
//! - **Plastic bodies** (without rubber and without contacts that open or
//!   slide) have iterations of their own (mitcad#6954, `yielding.rs`): a step
//!   starts where the last one was heading, and a stiffness serves several
//!   iterations while the forces fall fast with it.
//! - **Rubber** (mitcad#6434, [`crate::rubber`]): neo-Hookean,
//!   Mooney–Rivlin and Yeoh laws with the mixed element that keeps the
//!   volume. **Contacts that open and slide** ([`crate::sliding`]) with
//!   large displacements. With either, a step starts where the last one was
//!   heading, a correction that goes past the balance along it is shortened
//!   to it (`Run::share_to_take`), and the direct solver takes a tangent
//!   that is not positive definite.

use std::cell::OnceCell;
use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::Arc;
use std::time::{Duration, Instant};

use mitcad_vec3::{self as v3, Vec3};

use crate::amg::NearNullSpace;
use crate::analysis::{self, Checked, Reaction, Slot, StaticResult, StaticSolution};
use crate::applied::Applied;
use crate::carried::{self, CarriedLoad};
use crate::constraints::NodeBasis;
use crate::contact_analysis::{ContactCase, ContactResults, ContactStatus};
use crate::contacts::{ContactKind, Ties};
use crate::control::{
    ContactRound, Control, IncrementEnd, LoadStep, LoopProgress, RoundIteration, Stage,
};
use crate::element::{self, GAUSS4, SurfacePoint};
use crate::error::FeaError;
use crate::face_part::{self, Liquid, LoadArea, PartLoad};
use crate::help::Help;
use crate::kept_steps::{KeptStep, OwnSteps, SolvedSoFar, StepKeeper};
use crate::loads;
use crate::log_strain::LogStrain;
use crate::material::Elastic;
use crate::mesh::{BoundaryFace, Mesh};
use crate::moving_gap::dot4;
use crate::parallel;
use crate::plasticity::{self, Hardening, PointState, YieldCurve};
use crate::point_mass;
use crate::pressure_stiffness::{self, Turning};
use crate::rigid;
use crate::rounds::{Place, Rounds};
use crate::rubber::{self, Rubber, Swelling};
use crate::setup::{LoadKind, StaticProblem, SupportKind};
use crate::sliding::{Known, Pairing, Touching};
use crate::solver::{
    self, Method, Plan, Prepared, SolverChoice, SolverSettings, SparseLdlt, SymbolicLdlt,
};
use crate::sparse::CsrMatrix;
use crate::tensor::SymTensor;

mod yielding;

/// The most load steps an analysis is set to.
pub const MAX_STEPS: usize = 100;
/// The most Newton iterations a step may be given.
pub const MAX_ITERATIONS: usize = 200;
/// The most times a step may be halved.
pub const MAX_BISECTIONS: usize = 20;

/// The most rounds of pairing the contacts of a step anew.
const MAX_ROUNDS: usize = 40;
/// A step's contacts have settled when a fresh pairing with the last
/// round's multipliers leaves the forces out of balance by no more than this
/// share of them.
const SETTLED: f64 = 1e-4;
/// A round is solved to this share of the residual it started from: its
/// pairing is not the last one yet.
const ROUND_SHARE: f64 = 0.05;
/// The most places looked at along a correction.
const SEARCHES: usize = 10;
/// A correction is as long as it should be when the forces out of balance do
/// no more than this share of the work along it that they did at its start.
const LEFT: f64 = 0.5;
/// A Newton step goes too far when the out-of-balance forces at its end work
/// against it by more than this share of the work they did for it at its
/// start; the line search takes a place where they work less than that either
/// way (Bathe, "Finite Element Procedures", section 8.4.2; Crisfield,
/// "Non-linear Finite Element Analysis of Solids and Structures", volume 1,
/// section 9.2).
const LINE_SEARCH_WORK: f64 = 0.5;

/// The places a line search tries at most.
const LINE_SEARCH_TRIALS: usize = 8;

/// A smaller load step grows back after this many easy increments.
const EASY: usize = 2;
/// Each time a plastic body's step fails as soon as it has grown back, twice
/// as many easy increments come before the next try, up to this many.
const MOST_EASY: usize = 16;

/// The elements that make a thread worth starting: some milliseconds of
/// forces and stiffnesses.
const ELEMENTS_PER_THREAD: usize = 128;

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
    /// Each kept step's contacts that open and slide (mitcad#6434), a case
    /// per step; none without such contacts.
    pub contact: Option<ContactResults>,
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
    /// (between the averages at the element's nodes, as the colors show it);
    /// none when no body is plastic.
    pub fn plastic_strain_at(
        &self,
        mesh: &Mesh,
        step: usize,
        location: crate::probe::Location,
    ) -> Option<f64> {
        let values = self.plastic_strain.get(step)?;
        if values.len() != mesh.elements.len() {
            return None;
        }
        let [strain] =
            crate::probe::averaged_at(mesh, location, |element, local| [values[element][local]]);
        Some(strain.max(0.0))
    }
}

/// The bodies' material laws besides their elastic constants: each list
/// empty (no body has one) or one entry per body.
#[derive(Clone, Copy, Debug, Default)]
pub struct BodyLaws<'a> {
    /// How the plastic bodies harden.
    pub hardening: &'a [Option<Hardening>],
    /// The bodies of rubber (mitcad#6434).
    pub rubber: &'a [Option<Rubber>],
}

/// Checks a nonlinear analysis' set-up without solving: the linear
/// analysis' pre-check, the settings and every plastic body's hardening.
/// `hardening` is empty (no body plastic) or one entry per body.
pub fn precheck_nonlinear(
    problem: &StaticProblem,
    hardening: &[Option<Hardening>],
    settings: &NonlinearSettings,
) -> Result<(), FeaError> {
    let laws = BodyLaws {
        hardening,
        ..BodyLaws::default()
    };
    Model::check(problem, &laws, settings).map(|_| ())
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
    let laws = BodyLaws {
        hardening,
        ..BodyLaws::default()
    };
    solve_nonlinear_laws(problem, &laws, settings, solver, control)
}

/// [`solve_nonlinear`] with every kind of material law, and with the
/// problem's contacts that open and slide ([`crate::sliding`]) when the
/// displacements are large (mitcad#6434).
pub fn solve_nonlinear_laws(
    problem: &StaticProblem,
    laws: &BodyLaws,
    settings: &NonlinearSettings,
    solver: &SolverSettings,
    control: &Control,
) -> Result<NonlinearSolution, FeaError> {
    control.report(Stage::Check, 0.0);
    let model = Model::check(problem, laws, settings)?;
    if model.careful && solver.choice == SolverChoice::Iterative {
        return Err(FeaError::Setup(
            "a nonlinear analysis with rubber or with contacts that open and slide needs the direct solver: choose Automatic or Direct"
                .to_string(),
        ));
    }
    control.report(Stage::Check, 1.0);
    let system = System::of(problem, &model.checked, settings.large_displacements)?;
    let loading = Loading::of(problem, &model, settings)?;
    let touching = if model.touching {
        Some(Touching::of(problem, &model.checked.elastic)?)
    } else {
        None
    };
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
        touching: touching.as_ref(),
        settings,
        solver,
        near: &near,
        control,
        plan: OnceCell::new(),
    };
    run.steps()
}

/// What the check gives.
struct Model {
    checked: Checked,
    curves: Vec<Option<YieldCurve>>,
    rubber: Vec<Option<Rubber>>,
    plastic: bool,
    /// Whether the problem has contacts that open and slide.
    touching: bool,
    /// Rubber or such contacts: the steps start from where the last one was
    /// heading, a correction that goes too far is shortened, and the direct
    /// solver takes a tangent that is not positive definite.
    careful: bool,
    case: usize,
}

impl Model {
    fn check(
        problem: &StaticProblem,
        laws: &BodyLaws,
        settings: &NonlinearSettings,
    ) -> Result<Self, FeaError> {
        let hardening = laws.hardening;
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
        let rubber = Self::rubber(problem, laws, settings)?;
        let touching = problem.contacts.iter().any(|c| !c.kind.is_bonded());
        if touching && !settings.large_displacements {
            return Err(FeaError::Setup(
                "contacts that open and slide need large displacements in a nonlinear analysis"
                    .to_string(),
            ));
        }
        if settings.load_case >= checked.cases.len() {
            return Err(FeaError::Setup(
                "the load case asked for is not one of the study's load cases".to_string(),
            ));
        }
        let plastic = curves.iter().any(Option::is_some);
        Ok(Self {
            careful: touching || rubber.iter().any(Option::is_some),
            checked,
            curves,
            rubber,
            plastic,
            touching,
            case: settings.load_case,
        })
    }

    /// Each body's rubber, checked: usable constants, large displacements,
    /// no plasticity beside it.
    fn rubber(
        problem: &StaticProblem,
        laws: &BodyLaws,
        settings: &NonlinearSettings,
    ) -> Result<Vec<Option<Rubber>>, FeaError> {
        if laws.rubber.is_empty() {
            return Ok(vec![None; problem.bodies.len()]);
        }
        if laws.rubber.len() != problem.bodies.len() {
            return Err(FeaError::Setup(format!(
                "the rubber materials are of {} bodies, the analysis has {}",
                laws.rubber.len(),
                problem.bodies.len()
            )));
        }
        for (index, (body, rubber)) in problem.bodies.iter().zip(laws.rubber).enumerate() {
            let Some(rubber) = rubber else {
                continue;
            };
            rubber.check(&problem.materials[body.material].name)?;
            if !settings.large_displacements {
                return Err(FeaError::Setup(format!(
                    "body {} is of rubber, which needs large displacements",
                    body.name
                )));
            }
            if laws.hardening.get(index).is_some_and(Option::is_some) {
                return Err(FeaError::Setup(format!(
                    "body {} is of rubber and cannot be plastic too",
                    body.name
                )));
            }
        }
        Ok(laws.rubber.to_vec())
    }

    /// The response of an element of `body` by its material's law; a rubber
    /// one's tangent with the pressure `held` when there is one.
    #[allow(clippy::too_many_arguments)]
    fn response(
        &self,
        large: bool,
        body: usize,
        points: &[Vec3; 10],
        u: &[Vec3; 10],
        committed: &[PointState; 4],
        held: Option<f64>,
        tangent: bool,
    ) -> Result<Response, Trouble> {
        if let Some(rubber) = &self.rubber[body] {
            return rubber::respond(points, u, rubber, committed, held, tangent);
        }
        respond(
            points,
            u,
            large,
            self.checked.elastic[body],
            self.curves[body].as_ref(),
            committed,
            tangent,
        )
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

    /// The pressures on a part of the faces and those of liquids at load factor
    /// `factor`, on the nodes' places `moved`, into `out`.
    fn press_parts(&self, mesh: &Mesh, moved: &[Vec3], factor: f64, out: &mut loads::Out<'_>) {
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
                Some(moved),
                out,
            );
        }
    }

    /// The stiffness of the pressures at load factor `factor` as they turn with
    /// the faces of the mesh displaced by `u`, per element with a pressed face
    /// (mitcad#7034).
    fn pressing(
        &self,
        mesh: &Mesh,
        u: &[Vec3],
        factor: f64,
    ) -> BTreeMap<usize, pressure_stiffness::Matrix> {
        if self.follower.is_empty() && self.parts.is_empty() {
            return BTreeMap::new();
        }
        let moved: Vec<Vec3> = mesh
            .nodes
            .iter()
            .zip(u)
            .map(|(x, u)| v3::add(*x, *u))
            .collect();
        let mut turning = Turning::new(mesh, &moved);
        for (faces, pressure) in &self.follower {
            for face in mesh.faces_tagged(faces) {
                let x = mesh.face_nodes(face).map(|node| moved[node]);
                for point in element::surface_points(&x) {
                    turning.add(face, &point, v3::scale(point.normal, -pressure * factor));
                }
            }
        }
        let mut each = |face: &BoundaryFace, point: &SurfacePoint, traction: Vec3| {
            turning.add(face, point, traction);
        };
        self.press_parts(mesh, &moved, factor, &mut loads::Out::Each(&mut each));
        turning.matrices()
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
            self.press_parts(mesh, &moved, factor, &mut loads::Out::Nodes(&mut forces));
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
pub(crate) struct Response {
    pub(crate) force: [f64; 30],
    pub(crate) stiffness: [[f64; 30]; 30],
    pub(crate) states: [PointState; 4],
    pub(crate) stress: [[f64; 6]; 4],
    pub(crate) strain: [[f64; 6]; 4],
    /// Rubber's change of volume.
    pub(crate) swelling: Option<Swelling>,
}

impl Response {
    /// Adds an integration point's stiffness with large displacements: the
    /// material part `Bᵀ D B` and the initial stress part
    /// `∇Naᵀ S ∇Nb` on each component.
    pub(crate) fn add_stiffness(
        &mut self,
        dv: f64,
        b: &[[f64; 6]; 30],
        d: &[[f64; 6]; 6],
        g: &[Vec3; 10],
        s: &[f64; 6],
    ) {
        self.add_material(dv, b, d);
        let sm = [[s[0], s[3], s[5]], [s[3], s[1], s[4]], [s[5], s[4], s[2]]];
        for a in 0..10 {
            let sga = sm.map(|row| v3::dot(row, g[a]));
            for bn in 0..10 {
                let value = dv * v3::dot(g[bn], sga);
                for i in 0..3 {
                    self.stiffness[3 * a + i][3 * bn + i] += value;
                }
            }
        }
    }

    /// The material part alone.
    fn add_material(&mut self, dv: f64, b: &[[f64; 6]; 30], d: &[[f64; 6]; 6]) {
        let mut db = [[0.0; 6]; 30];
        for (column, bc) in db.iter_mut().zip(b) {
            for i in 0..6 {
                column[i] = dot6(&d[i], bc);
            }
        }
        for (row, br) in self.stiffness.iter_mut().zip(b) {
            for (value, column) in row.iter_mut().zip(&db) {
                *value += dv * dot6(br, column);
            }
        }
    }
}

/// `h[i][j] = ∂u_i/∂X_j` of the nodes' displacements `u`, `g` the shape
/// functions' gradients.
pub(crate) fn displacement_gradient(u: &[Vec3; 10], g: &[Vec3; 10]) -> [[f64; 3]; 3] {
    let mut h = [[0.0; 3]; 3];
    for (ua, ga) in u.iter().zip(g) {
        for i in 0..3 {
            for j in 0..3 {
                h[i][j] += ua[i] * ga[j];
            }
        }
    }
    h
}

/// The strain's variation by node a's component i, on the engineering
/// components: `B = sym(Fᵀ ∇N)` (`f` the identity with small
/// displacements).
pub(crate) fn strain_rows(f: &[[f64; 3]; 3], g: &[Vec3; 10]) -> [[f64; 6]; 30] {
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
    b
}

/// Why an element cannot give its response.
pub(crate) enum Trouble {
    /// Flat in the undeformed mesh.
    Flat,
    /// Turned inside out by the displacement.
    Inverted,
}

pub(crate) fn dot6(a: &[f64; 6], b: &[f64; 6]) -> f64 {
    a.iter().zip(b).map(|(x, y)| x * y).sum()
}

pub(crate) fn det3(m: &[[f64; 3]; 3]) -> f64 {
    m[0][0] * (m[1][1] * m[2][2] - m[1][2] * m[2][1])
        - m[0][1] * (m[1][0] * m[2][2] - m[1][2] * m[2][0])
        + m[0][2] * (m[1][0] * m[2][1] - m[1][1] * m[2][0])
}

/// The Cauchy stress `F S Fᵀ / J` of the second Piola–Kirchhoff stress
/// `s` (tensor components).
pub(crate) fn cauchy(f: &[[f64; 3]; 3], s: &[f64; 6], det: f64) -> [f64; 6] {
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
        swelling: None,
    };
    for (point, (xi, weight)) in GAUSS4.iter().enumerate() {
        let geometry = element::geometry_at(points, *xi).ok_or(Trouble::Flat)?;
        let dv = weight * geometry.det;
        let g = &geometry.gradients;
        let h = displacement_gradient(u, g);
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
        let b = strain_rows(&f, g);
        for (force, row) in out.force.iter_mut().zip(&b) {
            *force += dv * dot6(row, &s);
        }
        if tangent {
            if large {
                out.add_stiffness(dv, &b, &pulled, g, &s);
            } else {
                out.add_material(dv, &b, &pulled);
            }
        }
        out.stress[point] = if large { cauchy(&f, &s, det_f) } else { s };
        out.strain[point] = strain;
    }
    Ok(out)
}

fn tensors_to_nodes(values: &[[f64; 6]; 4]) -> [SymTensor; 10] {
    element::components_to_nodes(values).map(SymTensor)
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
    /// The rubber elements' changes of volume, by the element.
    swelling: Vec<(usize, Swelling)>,
}

/// A correction on trial: its free components and the nodes' displacements
/// it gives, the work the forces out of balance do along it at its start,
/// the rubber elements' changes of volume there and every element's pressure
/// after the whole of it.
struct Along<'a> {
    dx: &'a [f64],
    du: Vec<Vec3>,
    slope: f64,
    swelling: &'a [(usize, Swelling)],
    pressures: &'a [f64],
}

/// The forces at a place: the elements' responses there, the loads, and what
/// is out of balance, per node and on the equations.
struct Balance {
    u: Vec<Vec3>,
    bases: Vec<NodeBasis>,
    evaluation: Evaluation,
    external: Vec<Vec3>,
    /// The round's contacts' forces; empty without contacts.
    touching: Vec<Vec3>,
    residual: Vec<Vec3>,
    r: Vec<f64>,
}

/// A Newton step taken: from which free components, by how much, and the
/// work the out-of-balance forces do along it at its start (negative: they
/// push along it).
struct NewtonStep {
    from: Vec<f64>,
    dx: Vec<f64>,
    work: f64,
}

impl NewtonStep {
    /// The free components at `share` of the step.
    fn at(&self, share: f64) -> Vec<f64> {
        self.from
            .iter()
            .zip(&self.dx)
            .map(|(x, d)| x + share * d)
            .collect()
    }

    /// The work the out-of-balance forces `r` do along the step; none when
    /// they have no finite value.
    fn work_of(&self, r: &[f64]) -> Option<f64> {
        Some(dot(r, &self.dx)).filter(|work| work.is_finite())
    }
}

/// A tangent ready to solve.
struct Tangent {
    prepared: Prepared,
    /// What it is helped with while bodies are held by contacts.
    help: Option<Help>,
    /// The negative pivots of its factor: the directions in which the bodies
    /// give way by themselves.
    negative: usize,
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
    pressures: Vec<f64>,
    u: Vec<Vec3>,
    states: Vec<[PointState; 4]>,
    residual: Vec<Vec3>,
    iterations: usize,
    /// The iterations that took a stiffness of their own.
    tangents: usize,
    /// The contacts there (the case not named yet) and their multipliers.
    contact: Option<ContactCase>,
    known: Known,
}

/// Where an iteration starts: the free components, the elements' pressures,
/// and at which load factor the prescribed components are.
#[derive(Clone)]
struct Start {
    x: Vec<f64>,
    pressures: Vec<f64>,
    scale: f64,
}

/// A contact round of a step.
struct Round<'a> {
    pairing: &'a Pairing,
    /// Whether the step ends when the round starts in balance: its pairing is
    /// a fresh one of the bodies as the last round left them.
    may_end: bool,
    /// Only whether it starts in balance is asked, without a correction.
    only_look: bool,
}

enum Outcome {
    Converged(Box<Converged>),
    Failed(String),
}

/// What the solve keeps between increments.
struct State {
    x: Vec<f64>,
    /// Every element's pressure with rubber (0 in the others), an unknown
    /// of its own in the iterations; empty without any.
    pressures: Vec<f64>,
    states: Vec<[PointState; 4]>,
    /// The displacements at `x`, for the contacts' sliding.
    u: Vec<Vec3>,
    /// The contacts' multipliers there.
    known: Known,
    /// The displacements the last iterations came to, also when they failed.
    reached: Vec<Vec3>,
    /// The last increment's change of `x`, of the pressures and of the load
    /// factor, by which the next one starts where it was heading.
    heading: Option<(Vec<f64>, Vec<f64>, f64)>,
    /// The largest forces met so far, of an analysis with contacts: hard
    /// bodies that move freely until they touch have none of their own.
    most: f64,
    method: Method,
    memory: u64,
    /// The device the last linear solve ran on (mitcad#3882), and the GPU
    /// that was too small for it (mitcad#7295).
    device: String,
    gpu_full: Option<String>,
    /// The iterative solver's iterations in the increment.
    linear_iterations: usize,
    /// The iterations of the last contact round, when someone listens
    /// ([`Control::with_rounds`]).
    tried: Vec<RoundIteration>,
    /// How long the increment's elements and its linear solves have taken.
    elements_time: Duration,
    solver_time: Duration,
    /// The stiffnesses made ready to solve in the increment, and how long of
    /// the linear solver's time that took.
    stiffnesses: usize,
    preparing: Duration,
}

struct Run<'a> {
    problem: &'a StaticProblem,
    model: &'a Model,
    system: &'a System<'a>,
    loading: &'a Loading,
    touching: Option<&'a Touching<'a>>,
    settings: &'a NonlinearSettings,
    solver: &'a SolverSettings,
    near: &'a NearNullSpace,
    control: &'a Control<'a>,
    /// How the tangents are solved: their pattern stays from the first
    /// iteration to the last, unless contacts add to it (mitcad#7009).
    plan: OnceCell<Plan>,
}

/// The equations of `rows`, one thread's share of a tangent: their stored
/// entries and their part of the prescribed components' right-hand side.
struct TangentRows<'a> {
    rows: Range<usize>,
    values: &'a mut [f64],
    prescribed: &'a mut [f64],
}

impl TangentRows<'_> {
    /// Adds the stiffnesses of the elements from number `first` on, element
    /// after element: each entry's sum is the same to the bit however the
    /// rows are shared among the threads.
    fn add(
        &mut self,
        system: &System,
        mesh: &Mesh,
        bases: &[NodeBasis],
        first: usize,
        responses: &[Box<Response>],
        prescribed_step: f64,
    ) {
        let pattern = &system.pattern;
        let offset = pattern.row_start[self.rows.start];
        let mut slots: [Vec<(Slot, f64)>; 30] = std::array::from_fn(|_| Vec::new());
        for (tet, response) in mesh.elements[first..].iter().zip(responses) {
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
                    if !self.rows.contains(&row) {
                        continue;
                    }
                    let start = pattern.row_start[row];
                    let cols = pattern.row_cols(row);
                    let mut place = 0;
                    for b in 0..30 {
                        let kab = ca * k[a][b];
                        if kab == 0.0 {
                            continue;
                        }
                        for &(slot_b, cb) in &slots[b] {
                            match slot_b {
                                Slot::Equation(col) => {
                                    // A node's equations come one after
                                    // another: most are beside the last one.
                                    place = if cols.get(place + 1) == Some(&col) {
                                        place + 1
                                    } else {
                                        pattern.place(row, col)
                                    };
                                    self.values[start + place - offset] += kab * cb;
                                }
                                Slot::Prescribed(value) => {
                                    self.prescribed[row - self.rows.start] -=
                                        kab * cb * value * prescribed_step;
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}

impl Run<'_> {
    fn mesh(&self) -> &Mesh {
        &self.problem.mesh
    }

    /// Whether the study has plastic bodies and neither rubber nor contacts
    /// that open or slide: its iterations are those of `yielding.rs`.
    fn yielding(&self) -> bool {
        self.model.plastic && !self.model.careful
    }

    /// The elements' responses at `u`, the nodes in `bases`, from the
    /// converged `committed` states; the tangent (rubber's with the
    /// `pressures`) when `tangent`, the
    /// prescribed components' increment `prescribed_step` (a load factor's
    /// difference) moved to the right-hand side.
    fn evaluate(
        &self,
        u: &[Vec3],
        bases: &[NodeBasis],
        committed: &[[PointState; 4]],
        pressures: &[f64],
        tangent: bool,
        prescribed_step: f64,
    ) -> Result<Evaluation, Failure> {
        let workers = parallel::workers(self.mesh().elements.len(), ELEMENTS_PER_THREAD);
        self.evaluate_on(
            workers,
            u,
            bases,
            committed,
            pressures,
            tangent,
            prescribed_step,
        )
    }

    /// [`Self::evaluate`] on so many threads (mitcad#7009): a batch of
    /// elements at a time, their responses side by side and then their
    /// stiffnesses into the tangent, each thread with rows of its own. The
    /// result is the same to the bit on any number of threads.
    #[allow(clippy::too_many_arguments)]
    fn evaluate_on(
        &self,
        workers: usize,
        u: &[Vec3],
        bases: &[NodeBasis],
        committed: &[[PointState; 4]],
        pressures: &[f64],
        tangent: bool,
        prescribed_step: f64,
    ) -> Result<Evaluation, Failure> {
        let mesh = self.mesh();
        let system = self.system;
        let model = self.model;
        let large = self.settings.large_displacements;
        // The elastic supports' springs on the elements' faces (mitcad#6151),
        // along the faces' normals as they were.
        let springs = &model.checked.constraints.springs;
        // Boxed: it is some 8 kB, and goes from its thread through two lists.
        let response_of = |index: usize| -> Result<Box<Response>, Trouble> {
            let tet = &mesh.elements[index];
            let points = mesh.element_points(index);
            let ue = tet.nodes.map(|node| u[node]);
            let held = pressures.get(index).copied();
            let mut response = model.response(
                large,
                tet.body,
                &points,
                &ue,
                &committed[index],
                held,
                tangent,
            )?;
            if tangent {
                springs.add_to(index, &mut response.stiffness);
            }
            Ok(Box::new(response))
        };
        let row_start = &system.pattern.row_start;
        let parts = parallel::split(system.count, workers, |row| row_start[row]);
        let mut internal = vec![[0.0; 3]; mesh.nodes.len()];
        let mut matrix = tangent.then(|| system.pattern.clone());
        let mut prescribed = vec![0.0; system.count];
        let mut states = Vec::with_capacity(mesh.elements.len());
        let mut swelling = Vec::new();
        let count = mesh.elements.len();
        let batch = ELEMENTS_PER_THREAD * workers;
        for first in (0..count).step_by(batch) {
            self.control.check()?;
            let last = (first + batch).min(count);
            let mut responses = Vec::with_capacity(last - first);
            for (index, response) in
                (first..last).zip(parallel::map(first..last, workers, response_of))
            {
                responses.push(response.map_err(|trouble| match trouble {
                    Trouble::Flat => {
                        Failure::Fatal(FeaError::InvalidMesh(format!("element {index} is flat")))
                    }
                    Trouble::Inverted => {
                        Failure::Diverged("an element turned inside out".to_string())
                    }
                })?);
            }
            for (index, response) in (first..last).zip(&responses) {
                let nodes = &mesh.elements[index].nodes;
                let sprung = springs.element_force(index, &nodes.map(|node| u[node]));
                for (a, node) in nodes.iter().enumerate() {
                    let force = [
                        response.force[3 * a],
                        response.force[3 * a + 1],
                        response.force[3 * a + 2],
                    ];
                    internal[*node] = v3::add(internal[*node], v3::add(force, sprung[a]));
                }
                states.push(response.states);
                swelling.extend(response.swelling.map(|s| (index, s)));
            }
            let Some(matrix) = matrix.as_mut() else {
                continue;
            };
            let responses = &responses;
            let mut values = matrix.vals.as_mut_slice();
            let mut right = prescribed.as_mut_slice();
            std::thread::scope(|scope| {
                for (part, rows) in parts.iter().enumerate() {
                    let entries = row_start[rows.end] - row_start[rows.start];
                    let (own, rest) = std::mem::take(&mut values).split_at_mut(entries);
                    values = rest;
                    let (own_right, rest) = std::mem::take(&mut right).split_at_mut(rows.len());
                    right = rest;
                    let mut share = TangentRows {
                        rows: rows.clone(),
                        values: own,
                        prescribed: own_right,
                    };
                    let mut add =
                        move || share.add(system, mesh, bases, first, responses, prescribed_step);
                    // The last part on this thread.
                    if part + 1 == parts.len() {
                        add();
                    } else {
                        scope.spawn(add);
                    }
                }
            });
        }
        Ok(Evaluation {
            internal,
            matrix,
            prescribed,
            states,
            swelling,
        })
    }

    /// The forces at the free components `x` with the prescribed ones at
    /// `scale` times their full values, under the loads at `factor`, from the
    /// converged `committed` states; `pressures`, `tangent` and
    /// `prescribed_step` as [`Self::evaluate`]'s, the contacts paired as in
    /// `round`.
    #[allow(clippy::too_many_arguments)]
    fn balance(
        &self,
        x: &[f64],
        scale: f64,
        factor: f64,
        committed: &[[PointState; 4]],
        pressures: &[f64],
        round: Option<&Round>,
        tangent: bool,
        prescribed_step: f64,
    ) -> Result<Balance, Failure> {
        let mesh = self.mesh();
        let u = self.system.displacements(x, scale);
        let bases = self.system.bases_at(x);
        let evaluation =
            self.evaluate(&u, &bases, committed, pressures, tangent, prescribed_step)?;
        // The deformed faces may carry no moment; they could as they were
        // (`Loading::of`).
        let external = self
            .loading
            .external(mesh, &u, factor)
            .map_err(|why| Failure::Diverged(why.to_string()))?;
        let touching = self.contact_forces(&u, round);
        let residual = self.residual(&evaluation.internal, &external, &touching);
        let r = self.system.to_equations(&bases, &residual);
        Ok(Balance {
            u,
            bases,
            evaluation,
            external,
            touching,
            residual,
            r,
        })
    }

    /// The share of a Newton step that went too far to take (mitcad#6794),
    /// of an analysis without contacts or rubber (with them
    /// [`Self::share_to_take`] searches) and without plastic bodies, whose own
    /// iterations search the same way (`yielding.rs`).
    ///
    /// Past yield the stiffness a step is calculated with is a small part of
    /// the elastic one, and points that are still elastic, or go back to it,
    /// stop the body long before the step's end: whole steps then go back and
    /// forth without getting nearer to balance, until the stiffness of a state
    /// that far off is no longer positive. The plastic law's update has a
    /// potential, whose slope along the step is the work the out-of-balance
    /// forces do on it, so the search looks for where that work is as good as
    /// gone (at most [`LINE_SEARCH_WORK`] of the start's), between the
    /// start, where the forces push along the step, and its end, where they
    /// push back (`end`; none: the end is no state of the body).
    fn share(
        &self,
        committed: &[[PointState; 4]],
        step: &NewtonStep,
        to: f64,
        end: Option<f64>,
    ) -> Result<f64, FeaError> {
        let (mut low, mut low_work) = (0.0, step.work);
        let (mut high, mut high_work) = (1.0, end);
        for _ in 0..LINE_SEARCH_TRIALS {
            let width = high - low;
            // Where a straight line between the two has no work left, a
            // tenth of the way from either; halfway to an end without one.
            let share = match high_work {
                Some(high_work) => (low + width * low_work / (low_work - high_work))
                    .clamp(low + 0.1 * width, high - 0.1 * width),
                None => low + 0.5 * width,
            };
            let there = self.balance(&step.at(share), to, to, committed, &[], None, false, 0.0);
            let work = match there {
                Ok(there) => step.work_of(&there.r),
                Err(Failure::Diverged(_)) => None,
                Err(Failure::Fatal(e)) => return Err(e),
            };
            match work {
                Some(work) if work.abs() <= LINE_SEARCH_WORK * step.work.abs() => {
                    return Ok(share);
                }
                Some(work) if work < 0.0 => (low, low_work) = (share, work),
                _ => (high, high_work) = (share, work),
            }
        }
        // The forces pushed along the step all the way to `low`.
        Ok(if low > 0.0 { low } else { high })
    }

    /// One load increment of `live`, from the converged state `state`:
    /// Newton's iterations, with contacts in rounds of pairing
    /// ([`crate::sliding`]); `live` tells each iteration.
    fn increment(
        &self,
        state: &mut State,
        live: &mut LoadStep,
    ) -> Result<(Outcome, Vec<f64>), FeaError> {
        let (from, to) = (live.from, live.to);
        let mut start = self.start(state, from, to)?;
        let Some(touching) = self.touching else {
            if self.yielding() {
                return self.iterate_yielding(state, start, live);
            }
            return self.iterate(state, &start, live, None);
        };
        let mut known = state.known.clone();
        if known.is_empty()
            && let Some(ended) = self.untouched(state, touching, &start, live)?
        {
            return Ok(ended);
        }
        let mut residuals = Vec::new();
        let mut iterations = 0;
        let mut rounds = Rounds::new();
        for round in 0..MAX_ROUNDS {
            self.control.check()?;
            let mut paired = Place {
                u: self.system.displacements(&start.x, start.scale),
                known,
            };
            let mut pairing =
                touching.pair(&paired.u, &state.u, &paired.known, 1.0 - to, self.control)?;
            // Rounds that swing are paired part of the way (mitcad#7034), but
            // whether they have settled is asked of the bodies as they are.
            let part_way = rounds.part_way(&paired);
            let this = Round {
                pairing: &pairing,
                may_end: round > 0,
                only_look: part_way.is_some(),
            };
            let (mut outcome, mut more) = self.iterate(state, &start, live, Some(&this))?;
            let imbalance = more.first().copied().unwrap_or(f64::INFINITY);
            let mut share = 1.0;
            if let Some(there) = part_way
                && matches!(outcome, Outcome::Failed(_))
            {
                paired = there;
                share = rounds.share();
                pairing =
                    touching.pair(&paired.u, &state.u, &paired.known, 1.0 - to, self.control)?;
                let this = Round {
                    pairing: &pairing,
                    may_end: false,
                    only_look: false,
                };
                (outcome, more) = self.iterate(state, &start, live, Some(&this))?;
            }
            residuals.extend(more);
            let tried = std::mem::take(&mut state.tried);
            let (end, failed) = match &outcome {
                Outcome::Converged(done) => (&done.u, None),
                Outcome::Failed(why) => (&paired.u, Some(why.clone())),
            };
            self.control.report_round(|| ContactRound {
                from,
                to,
                round: round + 1,
                share,
                imbalance,
                moved: end
                    .iter()
                    .zip(&paired.u)
                    .map(|(there, here)| v3::distance(*there, *here))
                    .fold(0.0, f64::max),
                corners: pairing.corners(&self.problem.contacts, end),
                iterations: tried,
                failed,
            });
            let mut done = match outcome {
                Outcome::Converged(done) => done,
                failed @ Outcome::Failed(_) => return Ok((failed, residuals)),
            };
            iterations += done.iterations;
            known = pairing.settled(&self.problem.contacts, &done.u);
            if round > 0 && done.iterations == 0 {
                done.contact = Some(touching.case(&pairing, &done.u, 0, iterations));
                done.known = known;
                done.iterations = iterations;
                done.tangents = iterations;
                return Ok((Outcome::Converged(done), residuals));
            }
            rounds.ended(paired, &done.u);
            start = Start {
                x: done.x,
                pressures: done.pressures,
                scale: to,
            };
        }
        Ok((
            Outcome::Failed(format!(
                "the contacts did not settle in {MAX_ROUNDS} rounds"
            )),
            residuals,
        ))
    }

    /// The increment of a body that can only touch itself, solved as if it
    /// could not: with the iterations of its material (`yielding.rs` for a
    /// plastic one) and a stiffness whose pattern stays, none of which the
    /// contacts' rounds have (mitcad#8099). None when that does not hold: a
    /// point presses, by the pairing it started with (whose gaps follow the
    /// surfaces) or by a fresh one where it ended. One that does not converge
    /// and touched nothing on the way is halved like any other; the rounds try
    /// it only when it cannot be halved again.
    fn untouched(
        &self,
        state: &mut State,
        touching: &Touching,
        start: &Start,
        live: &mut LoadStep,
    ) -> Result<Option<(Outcome, Vec<f64>)>, FeaError> {
        if !touching.only_itself() || self.model.rubber.iter().any(Option::is_some) {
            return Ok(None);
        }
        let contacts = &self.problem.contacts;
        let drawn = 1.0 - live.to;
        let none = Known::new();
        let u = self.system.displacements(&start.x, start.scale);
        let ahead = touching.pair(&u, &state.u, &none, drawn, self.control)?;
        if ahead.presses(contacts, &u) {
            return Ok(None);
        }
        state.reached.clone_from(&u);
        let (outcome, residuals) = if self.model.plastic {
            self.iterate_yielding(state, start.clone(), live)?
        } else {
            self.iterate(state, start, live, None)?
        };
        let mut done = match outcome {
            Outcome::Converged(done) => done,
            failed @ Outcome::Failed(_) => {
                let last = live.halvings >= self.settings.max_bisections;
                let rounds = last || ahead.presses(contacts, &state.reached);
                return Ok((!rounds).then_some((failed, residuals)));
            }
        };
        if ahead.presses(contacts, &done.u) {
            return Ok(None);
        }
        let there = touching.pair(&done.u, &state.u, &none, drawn, self.control)?;
        if there.presses(contacts, &done.u) {
            return Ok(None);
        }
        done.contact = Some(touching.case(&there, &done.u, 0, done.iterations));
        Ok(Some((Outcome::Converged(done), residuals)))
    }

    /// Where an increment starts: with plastic bodies, rubber or contacts
    /// where the last one was heading, unless an element would turn inside out
    /// there; else from the converged state, the prescribed components moved
    /// by the first correction.
    fn start(&self, state: &State, from: f64, to: f64) -> Result<Start, FeaError> {
        if (self.model.careful || self.model.plastic)
            && let Some((change, pressure_change, step)) = &state.heading
        {
            let share = (to - from) / step;
            let further = |from: &[f64], change: &[f64]| -> Vec<f64> {
                from.iter()
                    .zip(change)
                    .map(|(x, d)| x + share * d)
                    .collect()
            };
            let ahead = Start {
                x: further(&state.x, change),
                pressures: further(&state.pressures, pressure_change),
                scale: to,
            };
            let u = self.system.displacements(&ahead.x, ahead.scale);
            let bases = self.system.bases_at(&ahead.x);
            match self.evaluate(&u, &bases, &state.states, &[], false, 0.0) {
                Ok(_) => return Ok(ahead),
                Err(Failure::Fatal(e)) => return Err(e),
                Err(Failure::Diverged(_)) => {}
            }
        }
        Ok(Start {
            x: state.x.clone(),
            pressures: state.pressures.clone(),
            scale: from,
        })
    }

    /// The work the forces out of balance do per share of the correction,
    /// `share` of it taken from `x`; none where an element turns inside out
    /// or a load cannot act. A rubber element's pressure is the one the
    /// whole correction brings, its change of volume linear as the
    /// correction took it ([`rubber::Swelling`]).
    fn work_along(
        &self,
        state: &State,
        x: &[f64],
        share: f64,
        to: f64,
        round: Option<&Round>,
        along: &Along,
    ) -> Result<Option<f64>, FeaError> {
        let system = self.system;
        let trial: Vec<f64> = x.iter().zip(along.dx).map(|(x, d)| x + share * d).collect();
        let u = system.displacements(&trial, to);
        let bases = system.bases_at(&trial);
        let evaluation = match self.evaluate(&u, &bases, &state.states, &[], false, 0.0) {
            Ok(evaluation) => evaluation,
            Err(Failure::Fatal(e)) => return Err(e),
            Err(Failure::Diverged(_)) => return Ok(None),
        };
        let Ok(external) = self.loading.external(self.mesh(), &u, to) else {
            return Ok(None);
        };
        let touching = self.contact_forces(&u, round);
        let residual = self.residual(&evaluation.internal, &external, &touching);
        let r = system.to_equations(&bases, &residual);
        let mut work = -r.iter().zip(along.dx).map(|(r, d)| r * d).sum::<f64>();
        for ((index, now), (_, before)) in evaluation.swelling.iter().zip(along.swelling) {
            let du = self.mesh().elements[*index]
                .nodes
                .map(|node| along.du[node]);
            let pressure = along.pressures[*index];
            let linear = before.pressure + share * before.pressure_change(&du);
            work +=
                (now.pressure - pressure) * now.work(&du) - (linear - pressure) * before.work(&du);
        }
        Ok(work.is_finite().then_some(work))
    }

    /// The forces of the round's contacts on the nodes at `u`; empty without
    /// contacts.
    fn contact_forces(&self, u: &[Vec3], round: Option<&Round>) -> Vec<Vec3> {
        round.map_or_else(Vec::new, |round| {
            round.pairing.forces(&self.problem.contacts, u)
        })
    }

    /// The nodes' forces out of balance: the elements' less the loads' and
    /// the contacts' (`touching`, empty without any).
    fn residual(&self, internal: &[Vec3], external: &[Vec3], touching: &[Vec3]) -> Vec<Vec3> {
        let mut residual: Vec<Vec3> = internal
            .iter()
            .zip(external)
            .map(|(f, p)| v3::sub(*f, *p))
            .collect();
        for (sum, force) in residual.iter_mut().zip(touching) {
            *sum = v3::sub(*sum, *force);
        }
        residual
    }

    /// A node's displacement component `c` as shares of equations and of
    /// prescribed values.
    fn node_slots(&self, bases: &[NodeBasis], node: usize, c: usize) -> Vec<(Slot, f64)> {
        let system = self.system;
        let mut slots = Vec::new();
        let mut add = |m: usize, c: usize, weight: f64| {
            for (k, axis) in bases[m].axes.iter().enumerate() {
                let share = weight * axis[c];
                if share != 0.0 {
                    slots.push((
                        match system.equations[m][k] {
                            Some(number) => Slot::Equation(number),
                            None => Slot::Prescribed(bases[m].values[k]),
                        },
                        share,
                    ));
                }
            }
        };
        if !system.ties.is_tied(node) {
            add(node, c, 1.0);
            return slots;
        }
        let projector = analysis::free_projector(&bases[node]);
        for (m, weight) in system.ties.expand(node) {
            for (d, p) in projector[c].iter().enumerate() {
                if *p != 0.0 {
                    add(m, d, weight * p);
                }
            }
        }
        slots
    }

    /// How the tangents of this analysis are solved, chosen with the first
    /// one, `matrix`: their pattern stays (mitcad#7009).
    fn plan_of(&self, matrix: &CsrMatrix, inner: &Control) -> Result<&Plan, FeaError> {
        if let Some(plan) = self.plan.get() {
            return Ok(plan);
        }
        let plan = Plan::of(matrix, self.solver, inner)?;
        Ok(self.plan.get_or_init(|| plan))
    }

    /// The elements' tangent `matrix` with the contacts' stiffness at `u`,
    /// ready to solve; `prescribed` takes the share of the prescribed
    /// components' step.
    fn tangent(
        &self,
        matrix: CsrMatrix,
        bases: &[NodeBasis],
        u: &[Vec3],
        round: Option<&Round>,
        prescribed_step: f64,
        prescribed: &mut [f64],
    ) -> Result<Tangent, FeaError> {
        let name = |number: usize| self.system.owner[number];
        // The linear solver's stages would hide the load step's
        // (mitcad#6789).
        let inner = self.control.quiet();
        if !self.model.careful {
            let plan = self.plan_of(&matrix, &inner)?;
            let prepared =
                solver::prepare_planned(matrix, plan, self.solver, &inner, &name, Some(self.near))?;
            return Ok(Tangent {
                prepared,
                help: None,
                negative: 0,
            });
        }
        // A body its contacts leave free to turn has a tangent that cannot be
        // solved as it is.
        let help = match round {
            Some(round) => Some(Help::given(self.with_contacts(
                &matrix,
                bases,
                u,
                round.pairing,
                prescribed_step,
                prescribed,
            )?)),
            None => None,
        };
        let matrix = help.as_ref().map_or(&matrix, Help::matrix);
        // Pressed rubber may have a tangent that is not positive definite
        // where it is in balance all the same: the factorisation takes it.
        let symbolic = match (round, self.plan.get()) {
            (None, Some(Plan::Direct(symbolic))) => Arc::clone(symbolic),
            _ => {
                self.control.check()?;
                let symbolic = Arc::new(SymbolicLdlt::analyse(matrix)?);
                let (needed, limit) = (symbolic.factor_memory(), self.solver.memory_limit);
                if needed > limit {
                    return Err(FeaError::TooLarge {
                        dofs: matrix.n,
                        needed,
                        limit,
                    });
                }
                // Contacts that close or open change the pattern.
                if round.is_none() {
                    let _ = self.plan.set(Plan::Direct(Arc::clone(&symbolic)));
                }
                symbolic
            }
        };
        let (ldlt, negative) = SparseLdlt::factor_indefinite(matrix, symbolic, &inner, &name)?;
        Ok(Tangent {
            prepared: Prepared::Direct(ldlt),
            help,
            negative,
        })
    }

    /// Adds the stiffness of the pressures that turn with the faces of the mesh
    /// displaced by `u`, at load factor `factor`, to the elements' tangent
    /// `matrix`; `prescribed` takes the share of the prescribed components'
    /// step.
    fn add_pressing(
        &self,
        matrix: &mut CsrMatrix,
        prescribed: &mut [f64],
        bases: &[NodeBasis],
        u: &[Vec3],
        factor: f64,
        prescribed_step: f64,
    ) {
        let (mesh, system) = (self.mesh(), self.system);
        let mut slots: [Vec<(Slot, f64)>; 30] = std::array::from_fn(|_| Vec::new());
        for (element, stiffness) in self.loading.pressing(mesh, u, factor) {
            analysis::element_slots(
                &mesh.elements[element].nodes,
                bases,
                &system.equations,
                system.ties,
                &mut slots,
            );
            for (rows, values) in slots.iter().zip(stiffness.iter()) {
                for (columns, value) in slots.iter().zip(values) {
                    if *value == 0.0 {
                        continue;
                    }
                    for &(row, ca) in rows {
                        let Slot::Equation(row) = row else {
                            continue;
                        };
                        for &(column, cb) in columns {
                            let share = ca * cb * value;
                            match column {
                                Slot::Equation(column) => matrix.add(row, column, share),
                                Slot::Prescribed(held) => {
                                    prescribed[row] -= share * held * prescribed_step;
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// `matrix` with the contact points' stiffness, symmetric with friction
    /// too: a round holds the friction's limits ([`crate::sliding`]).
    fn with_contacts(
        &self,
        matrix: &CsrMatrix,
        bases: &[NodeBasis],
        u: &[Vec3],
        pairing: &Pairing,
        prescribed_step: f64,
        prescribed: &mut [f64],
    ) -> Result<CsrMatrix, FeaError> {
        /// A part of the stiffness on the equations: each equation's shares of
        /// its four functions, and what the prescribed components give them.
        struct Part {
            equations: BTreeMap<usize, [f64; 4]>,
            held: [f64; 4],
            form: [[f64; 4]; 4],
        }
        let mut parts = Vec::new();
        let mut rows: Vec<Vec<usize>> = (0..matrix.n)
            .map(|row| matrix.row_cols(row).to_vec())
            .collect();
        let stiffness = pairing.stiffness(&self.problem.contacts, u);
        for (index, own) in stiffness.into_iter().enumerate() {
            if index % 256 == 0 {
                self.control.check()?;
            }
            let mut part = Part {
                equations: BTreeMap::new(),
                held: [0.0; 4],
                form: own.form,
            };
            for (function, nodes) in own.by.iter().enumerate() {
                for (node, by) in nodes {
                    for (c, by) in by.iter().enumerate() {
                        if *by == 0.0 {
                            continue;
                        }
                        for (slot, weight) in self.node_slots(bases, *node, c) {
                            match slot {
                                Slot::Equation(number) => {
                                    part.equations.entry(number).or_insert([0.0; 4])[function] +=
                                        weight * by;
                                }
                                Slot::Prescribed(value) => {
                                    part.held[function] += weight * by * value;
                                }
                            }
                        }
                    }
                }
            }
            for &row in part.equations.keys() {
                rows[row].extend(part.equations.keys());
            }
            parts.push(part);
        }
        for row in &mut rows {
            row.sort_unstable();
            row.dedup();
        }
        let mut joined = CsrMatrix::from_pattern(rows);
        for row in 0..matrix.n {
            for &column in matrix.row_cols(row) {
                joined.add(row, column, matrix.get(row, column));
            }
        }
        for part in &parts {
            for (&row, shares) in &part.equations {
                let pull = part.form.map(|form| dot4(&form, shares));
                for (&column, shares) in &part.equations {
                    joined.add(row, column, dot4(&pull, shares));
                }
                prescribed[row] -= dot4(&pull, &part.held) * prescribed_step;
            }
        }
        Ok(joined)
    }

    /// Newton's iterations from `start` to the load factor `live.to`, the
    /// elements from the converged states of `state`; with contacts paired
    /// as in `round`. `live` tells each iteration, counted anew in each
    /// round.
    fn iterate(
        &self,
        state: &mut State,
        start: &Start,
        live: &mut LoadStep,
        round: Option<&Round>,
    ) -> Result<(Outcome, Vec<f64>), FeaError> {
        let to = live.to;
        // The linear solver's stages would hide the load step's
        // (mitcad#6789).
        let inner = self.control.quiet();
        let mesh = self.mesh();
        let system = self.system;
        let careful = self.model.careful;
        let mut x = start.x.clone();
        let mut pressures = start.pressures.clone();
        // The first correction moves the prescribed components.
        let moves = start.scale != to;
        let mut residuals = Vec::new();
        let limit = match round {
            Some(round) if round.only_look => 0,
            _ => self.settings.max_iterations,
        };
        // The largest forces met on the way. A part that only turns on its
        // pin ends without any, and rounding is all that is left of them.
        let mut most = state.most;
        let mut goal = self.settings.tolerance;
        // The Newton step that led to `x`; none after the predictor, which
        // moves the prescribed components, nor with contacts or rubber.
        let mut newton: Option<NewtonStep> = None;
        // The contact points' statuses, for who listens to the rounds.
        let mut statuses: Option<Vec<ContactStatus>> = None;
        state.tried.clear();
        for iteration in 0..=limit {
            let first = iteration == 0;
            // The predictor starts from the converged displacement; the
            // prescribed components' increment is its right-hand side.
            let scale = if first { start.scale } else { to };
            let at = |x: &[f64]| {
                self.balance(
                    x,
                    scale,
                    to,
                    &state.states,
                    &pressures,
                    round,
                    iteration < limit,
                    if first { to - start.scale } else { 0.0 },
                )
            };
            let began = Instant::now();
            let mut here = at(&x);
            // A step that went too far is shortened (mitcad#6794).
            if let Some(step) = newton.take() {
                let end = match &here {
                    Ok(here) => step.work_of(&here.r),
                    Err(_) => None,
                };
                let stopped = matches!(here, Err(Failure::Fatal(_)));
                if !stopped && end.is_none_or(|end| end > LINE_SEARCH_WORK * step.work.abs()) {
                    x = step.at(self.share(&state.states, &step, to, end)?);
                    here = at(&x);
                }
            }
            state.elements_time += began.elapsed();
            let Balance {
                u,
                bases,
                mut evaluation,
                external,
                touching,
                residual,
                r,
            } = match here {
                Ok(here) => here,
                Err(Failure::Fatal(e)) => return Err(e),
                Err(Failure::Diverged(why)) => return Ok((Outcome::Failed(why), residuals)),
            };
            state.reached.clone_from(&u);
            let size = norm(&r);
            let acting =
                norm(&system.to_equations(&bases, &external)).max(total_size(&evaluation.internal));
            most = most.max(acting).max(norm(&evaluation.prescribed));
            if round.is_some() {
                state.most = most;
            }
            // Bodies drawn into each other start with nothing but their
            // contacts' forces acting (mitcad#6897).
            let acting = acting.max(total_size(&touching)).max(1e-6 * most);
            let relative = if acting > 0.0 {
                size / acting
            } else if size == 0.0 {
                0.0
            } else {
                f64::INFINITY
            };
            residuals.push(relative);
            if let Some(round) = round
                && self.control.tells_rounds()
            {
                let now = round.pairing.statuses(&self.problem.contacts, &u);
                let switched = statuses.iter().flat_map(|before| {
                    let points = round.pairing.points.iter().zip(before.iter().zip(&now));
                    points
                        .filter(|(_, (before, now))| before != now)
                        .map(|(point, _)| point.corner)
                });
                state.tried.push(RoundIteration {
                    residual: relative,
                    share: 0.0,
                    work: 0.0,
                    own: 1.0,
                    negative: 0,
                    switched: switched.collect(),
                });
                statuses = Some(now);
            }
            if !relative.is_finite() || relative > 1e10 {
                return Ok((
                    Outcome::Failed("the out-of-balance forces grew without bound".to_string()),
                    residuals,
                ));
            }
            // A round starts from the last one's end: in balance there with
            // its fresh pairing, the contacts have settled.
            let mut settled = false;
            if first
                && !moves
                && let Some(round) = round
            {
                goal = goal.max(ROUND_SHARE * relative.min(1.0));
                settled = round.may_end && relative <= SETTLED;
            }
            if settled || (!first && relative <= goal) {
                return Ok((
                    Outcome::Converged(Box::new(Converged {
                        x,
                        pressures,
                        u,
                        states: evaluation.states,
                        residual,
                        iterations: iteration,
                        tangents: iteration,
                        contact: None,
                        known: Known::new(),
                    })),
                    residuals,
                ));
            }
            let Some(mut matrix) = evaluation.matrix.take() else {
                break;
            };
            if !first {
                live.iteration = iteration + 1;
                self.control.report_loop(LoopProgress::Load(*live));
            }
            // The circle's own part of the tangent: where the pin pushes a
            // node, its direction turns with the arc.
            for pin in &system.on_pins {
                let push = v3::dot(residual[pin.node], bases[pin.node].axes[0]);
                matrix.add(pin.equation, pin.equation, -push / pin.radius);
            }
            let step = if first { to - start.scale } else { 0.0 };
            // Without it the iterations of a soft body that a pressure bends
            // far go back and forth, slower the larger the load (mitcad#7034).
            if careful {
                self.add_pressing(
                    &mut matrix,
                    &mut evaluation.prescribed,
                    &bases,
                    &u,
                    to,
                    step,
                );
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
            let mut moved = vec![0.0; system.count];
            // The least share of the tangent that is the bodies' own.
            let mut own = 1.0f64;
            let mut negative = 0;
            let began = Instant::now();
            let solved = self
                .tangent(matrix, &bases, &u, round, step, &mut moved)
                .and_then(|tangent| {
                    state.stiffnesses += 1;
                    state.preparing += began.elapsed();
                    let prepared = &tangent.prepared;
                    negative = tangent.negative;
                    state.method = prepared.method();
                    state.memory = state.memory.max(prepared.memory());
                    prepared.device().clone_into(&mut state.device);
                    state.gpu_full = prepared.gpu_full();
                    let mut iterations = 0;
                    let mut solve = |b: &[f64]| -> Result<Vec<f64>, FeaError> {
                        let mut helped = |b: &[f64]| -> Result<Vec<f64>, FeaError> {
                            let (z, more) = prepared.solve(b, &inner)?;
                            iterations += more;
                            Ok(z)
                        };
                        let Some(help) = &tangent.help else {
                            return helped(b);
                        };
                        let (z, share) = help.solve(b, &mut helped)?;
                        own = own.min(share);
                        Ok(z)
                    };
                    let right: Vec<f64> = right.iter().zip(&moved).map(|(r, m)| r + m).collect();
                    let dx = solve(&right)?;
                    let dx = if columns.is_empty() {
                        Some(dx)
                    } else {
                        carried::corrected(dx, &columns, &blocks, &mut solve)?
                    };
                    Ok((dx, iterations))
                });
            state.solver_time += began.elapsed();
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
            if careful {
                let mut share = 1.0;
                let slope: f64 = right.iter().zip(&dx).map(|(r, d)| r * d).sum();
                // The pressures the whole correction brings.
                let whole: Vec<f64> = x.iter().zip(&dx).map(|(x, d)| x + d).collect();
                let du: Vec<Vec3> = system
                    .displacements(&whole, to)
                    .iter()
                    .zip(&u)
                    .map(|(there, here)| v3::sub(*there, *here))
                    .collect();
                let mut brought = pressures.clone();
                for (index, swelling) in &evaluation.swelling {
                    let du = mesh.elements[*index].nodes.map(|node| du[node]);
                    brought[*index] = swelling.pressure + swelling.pressure_change(&du);
                }
                if !(first && moves) {
                    let along = Along {
                        dx: &dx,
                        du,
                        slope,
                        swelling: &evaluation.swelling,
                        pressures: &brought,
                    };
                    let began = Instant::now();
                    let found = self.share_to_take(state, &x, to, round, &along);
                    state.elements_time += began.elapsed();
                    match found? {
                        Some(found) => share = found,
                        None => {
                            return Ok((
                                Outcome::Failed("an element turned inside out".to_string()),
                                residuals,
                            ));
                        }
                    }
                }
                if let Some(tried) = state.tried.last_mut() {
                    (tried.share, tried.work) = (share, slope);
                    (tried.own, tried.negative) = (own, negative);
                }
                for (pressure, there) in pressures.iter_mut().zip(brought) {
                    *pressure += share * (there - *pressure);
                }
                for (value, delta) in x.iter_mut().zip(dx) {
                    *value += share * delta;
                }
            } else {
                // The line search needs forces that push along the step, as a
                // positive stiffness gives. A load that turns with its faces
                // may outweigh it: that step is taken whole.
                let work = dot(&r, &dx);
                let next = x.iter().zip(&dx).map(|(x, d)| x + d).collect();
                let from = std::mem::replace(&mut x, next);
                if !first && work < 0.0 {
                    newton = Some(NewtonStep { from, dx, work });
                }
            }
        }
        Ok((
            Outcome::Failed(format!(
                "the out-of-balance forces did not fall below the tolerance in {limit} iterations"
            )),
            residuals,
        ))
    }

    /// The share of a correction from `x` to take: all of it, or when that
    /// goes well past it the place where the forces out of balance do no
    /// more work along it; none when an element turns inside out however
    /// short it is.
    ///
    /// Without friction that place is the energy's lowest on the way,
    /// contacts that close or open included (Crisfield, "Non-linear Finite
    /// Element Analysis of Solids and Structures", section 9.4). The forces'
    /// size would not do: rubber's grows with a good correction too.
    fn share_to_take(
        &self,
        state: &State,
        x: &[f64],
        to: f64,
        round: Option<&Round>,
        along: &Along,
    ) -> Result<Option<f64>, FeaError> {
        let limit = LEFT * along.slope;
        let mut found = None;
        let mut low = (0.0, along.slope);
        let mut high: Option<(f64, Option<f64>)> = None;
        let mut share = 1.0;
        for _ in 0..SEARCHES {
            self.control.check()?;
            match self.work_along(state, x, share, to, round, along)? {
                None => high = Some((share, None)),
                Some(work) => {
                    found = Some(share);
                    let whole = share == 1.0;
                    if along.slope <= 0.0 || (work >= -limit && (whole || work <= limit)) {
                        break;
                    }
                    if work > 0.0 {
                        low = (share, work);
                    } else {
                        high = Some((share, Some(work)));
                    }
                }
            }
            let Some((end, there)) = high else {
                break;
            };
            let part = there.map_or(0.5, |work| low.1 / (low.1 - work));
            share = low.0 + part.clamp(0.1, 0.9) * (end - low.0);
        }
        Ok(found)
    }

    /// The fields of a converged state: `u` from the states before the
    /// increment, `committed`.
    fn fields(&self, u: &[Vec3], committed: &[[PointState; 4]]) -> Result<Fields, FeaError> {
        let workers = parallel::workers(self.mesh().elements.len(), ELEMENTS_PER_THREAD);
        self.fields_on(workers, u, committed)
    }

    /// [`Self::fields`] on so many threads (mitcad#7082), the same on any
    /// number of them.
    fn fields_on(
        &self,
        workers: usize,
        u: &[Vec3],
        committed: &[[PointState; 4]],
    ) -> Result<Fields, FeaError> {
        let mesh = self.mesh();
        let count = mesh.elements.len();
        let mut fields = Fields {
            strain: Vec::with_capacity(count),
            stress: Vec::with_capacity(count),
            plastic: Vec::new(),
        };
        // An element's strain, stress and equivalent plastic strain; none
        // when it is flat or inverted.
        let model = self.model;
        let large = self.settings.large_displacements;
        let of_element = |index: usize| {
            let tet = &mesh.elements[index];
            let points = mesh.element_points(index);
            let ue = tet.nodes.map(|node| u[node]);
            let response = model
                .response(
                    large,
                    tet.body,
                    &points,
                    &ue,
                    &committed[index],
                    None,
                    false,
                )
                .ok()?;
            let plastic = element::to_nodes(&response.states.map(|s| s.alpha)).map(|v| v.max(0.0));
            Some((
                tensors_to_nodes(&response.strain),
                tensors_to_nodes(&response.stress),
                plastic,
            ))
        };
        let batch = ELEMENTS_PER_THREAD * workers;
        for first in (0..count).step_by(batch) {
            self.control.check()?;
            let last = (first + batch).min(count);
            let found = parallel::map(first..last, workers, of_element);
            for (index, found) in (first..last).zip(found) {
                let (strain, stress, plastic) = found.ok_or_else(|| {
                    FeaError::InvalidMesh(format!("element {index} is flat or inverted"))
                })?;
                fields.strain.push(strain);
                fields.stress.push(stress);
                if self.model.plastic {
                    fields.plastic.push(plastic);
                }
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
        let rubber = self.model.rubber.iter().any(Option::is_some);
        let mut state = State {
            x: vec![0.0; self.system.count],
            pressures: vec![0.0; if rubber { mesh.elements.len() } else { 0 }],
            states: vec![[PointState::default(); 4]; mesh.elements.len()],
            u: vec![[0.0; 3]; mesh.nodes.len()],
            known: Known::new(),
            reached: Vec::new(),
            heading: None,
            most: 0.0,
            method: Method::Direct,
            memory: 0,
            device: "CPU".to_owned(),
            gpu_full: None,
            linear_iterations: 0,
            tried: Vec::new(),
            elements_time: Duration::ZERO,
            solver_time: Duration::ZERO,
            stiffnesses: 0,
            preparing: Duration::ZERO,
        };
        let planned = 1.0 / settings.steps as f64;
        let mut lambda = 0.0f64;
        let mut size = planned;
        let mut halvings = 0usize;
        let mut easy = 0usize;
        // The easy increments before the size grows back, and whether it has
        // and no increment of that size has converged yet.
        let mut wanted = EASY;
        let mut grown = false;
        let mut boundary = 1usize;
        let mut iterations_since = 0usize;
        let mut increments = Vec::new();
        // The kept steps, where somebody may look at them meanwhile
        // (mitcad#6969).
        let own = OwnSteps::default();
        let keeper: &dyn StepKeeper = self.control.steps().unwrap_or(&own);
        let mut kept = 0usize;
        let mut stopped = None;
        let mut live = LoadStep {
            steps: settings.steps,
            max_iterations: settings.max_iterations,
            max_halvings: settings.max_bisections,
            ..LoadStep::default()
        };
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
            live = LoadStep {
                step: boundary,
                reached: lambda,
                from: lambda,
                to,
                iteration: 1,
                halvings,
                ..live
            };
            self.control.report_loop(LoopProgress::Load(live));
            self.control.report(Stage::Solve, lambda);
            state.elements_time = Duration::ZERO;
            state.solver_time = Duration::ZERO;
            state.stiffnesses = 0;
            state.preparing = Duration::ZERO;
            state.linear_iterations = 0;
            let (outcome, residuals) = self.increment(&mut state, &mut live)?;
            let converged = matches!(outcome, Outcome::Converged(_));
            // The first residual is the one before any correction; a converged
            // increment with contacts counts the iterations of its rounds
            // itself (mitcad#6434).
            self.control
                .report_loop(LoopProgress::Increment(IncrementEnd {
                    step: boundary,
                    from: lambda,
                    to,
                    iterations: match &outcome {
                        Outcome::Converged(done) => done.iterations,
                        Outcome::Failed(_) => residuals.len().saturating_sub(1),
                    },
                    residuals: residuals.clone(),
                    failed: match &outcome {
                        Outcome::Converged(_) => None,
                        Outcome::Failed(why) => Some(why.clone()),
                    },
                    halved: !converged && halvings < settings.max_bisections,
                    elements: state.elements_time,
                    solver: state.solver_time,
                    stiffnesses: state.stiffnesses,
                    preparing: state.preparing,
                    linear_iterations: state.linear_iterations,
                }));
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
                    let change = |to: &[f64], from: &[f64]| -> Vec<f64> {
                        to.iter().zip(from).map(|(a, b)| a - b).collect()
                    };
                    state.heading = Some((
                        change(&done.x, &state.x),
                        change(&done.pressures, &state.pressures),
                        to - lambda,
                    ));
                    state.x = done.x.clone();
                    state.pressures = done.pressures.clone();
                    state.u = done.u.clone();
                    state.known = done.known.clone();
                    // One cut at the load step's end says nothing of the size.
                    if grown && to - lambda >= (1.0 - 1e-6) * size {
                        grown = false;
                        wanted = EASY;
                    }
                    lambda = to;
                    live.reached = lambda;
                    self.control.report_loop(LoopProgress::Load(live));
                    if to == target {
                        let step =
                            self.kept_step(&done, &before, lambda, iterations_since, kept)?;
                        keeper.keep(step, &self.so_far(&state, &increments));
                        kept += 1;
                        iterations_since = 0;
                        boundary += 1;
                        pending = None;
                    } else {
                        pending = Some((done.clone(), before));
                    }
                    // Grow back after two easy increments; a plastic body's
                    // step that failed at once when it had, after more.
                    if done.tangents * 3 <= settings.max_iterations {
                        easy += 1;
                    } else {
                        easy = 0;
                    }
                    if easy >= wanted && halvings > 0 {
                        size *= 2.0;
                        halvings -= 1;
                        easy = 0;
                        grown = self.yielding();
                    }
                }
                Outcome::Failed(why) => {
                    if halvings >= settings.max_bisections {
                        let mut text = format!(
                            "the load was carried only to {} % of its full value: the step from {} % to {} % did not converge, even halved {halvings} times ({why})",
                            percent(lambda),
                            percent(lambda),
                            percent(to),
                        );
                        if may_roll(self.problem, &self.model.checked) {
                            text = format!(
                                "{text}; a round part between frictionless contacts is free to roll: give the contacts a friction"
                            );
                        }
                        stopped = Some(text);
                        break;
                    }
                    if std::mem::take(&mut grown) {
                        wanted = (2 * wanted).min(MOST_EASY);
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
            let step = self.kept_step(&done, &before, lambda, iterations_since, kept)?;
            keeper.keep(step, &self.so_far(&state, &increments));
        }
        let steps = keeper.take();
        if steps.is_empty() {
            return Err(FeaError::Setup(stopped.unwrap_or_else(|| {
                "the nonlinear analysis kept no load step".to_string()
            })));
        }
        let mut factors = Vec::with_capacity(steps.len());
        let mut cases = Vec::with_capacity(steps.len());
        let mut plastic = Vec::new();
        let mut contacts = Vec::new();
        for step in steps {
            factors.push(step.factor);
            cases.push(step.result);
            plastic.extend(step.plastic_strain);
            contacts.extend(step.contact);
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
                gpu_full: state.gpu_full.clone(),
            },
            plastic_strain: plastic,
            contact: self
                .touching
                .is_some()
                .then_some(ContactResults { cases: contacts }),
        })
    }

    /// What is known besides the steps when one is kept.
    fn so_far<'b>(&'b self, state: &'b State, increments: &'b [Increment]) -> SolvedSoFar<'b> {
        SolvedSoFar {
            mesh: self.mesh(),
            large_displacements: self.settings.large_displacements,
            load_case: &self.model.checked.cases[self.model.case].name,
            increments,
            method: state.method,
            dofs: self.system.count,
            memory: state.memory,
            device: &state.device,
            gpu_full: state.gpu_full.as_deref(),
        }
    }

    /// A converged state as the results of the step kept after `kept` others.
    fn kept_step(
        &self,
        done: &Converged,
        before: &[[PointState; 4]],
        factor: f64,
        iterations: usize,
        kept: usize,
    ) -> Result<KeptStep, FeaError> {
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
        Ok(KeptStep {
            factor,
            contact: done.contact.as_ref().map(|contact| ContactCase {
                load_case: step_name(kept),
                steps: kept + 1,
                ..contact.clone()
            }),
            result: StaticResult {
                load_case: step_name(kept),
                displacement: done.u.clone(),
                strain: fields.strain,
                stress: fields.stress,
                reactions,
                iterations,
                applied,
            },
            plastic_strain: self.model.plastic.then_some(fields.plastic),
        })
    }
}

/// Whether a round part could roll: a body in a contact that opens and lets it
/// slide without friction, whose supports, its own and those of the bodies
/// bonded to it, leave it free to turn (mitcad#7034).
fn may_roll(problem: &StaticProblem, checked: &Checked) -> bool {
    let mesh = &problem.mesh;
    let whole = rigid::first_joined(problem.bodies.len(), &checked.ties.joined);
    let mut touching: Vec<usize> = problem
        .contacts
        .iter()
        .filter(|contact| match contact.kind {
            ContactKind::Frictionless => true,
            ContactKind::Friction { coefficient } => coefficient <= 0.0,
            _ => false,
        })
        .flat_map(|contact| contact.sides.iter())
        .flat_map(|side| mesh.faces_tagged(side))
        .map(|face| whole[mesh.elements[face.element].body])
        .collect();
    touching.sort_unstable();
    touching.dedup();
    let node_bodies = mesh.node_bodies();
    touching.into_iter().any(|body| {
        let nodes: Vec<usize> = (0..mesh.nodes.len())
            .filter(|&node| whole[node_bodies[node]] == body)
            .collect();
        rigid::can_turn(mesh, &checked.constraints, &nodes)
    })
}

/// A load factor as a percentage with at most two decimals ("80",
/// "83.33").
fn percent(factor: f64) -> String {
    let value = (factor * 10_000.0).round() / 100.0;
    format!("{value}")
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

fn norm(values: &[f64]) -> f64 {
    values.iter().map(|v| v * v).sum::<f64>().sqrt()
}

/// The size of the nodes' forces together.
fn total_size(forces: &[Vec3]) -> f64 {
    forces.iter().map(|f| v3::dot(*f, *f)).sum::<f64>().sqrt()
}

#[cfg(test)]
#[path = "nonlinear_tests.rs"]
mod evaluation_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cauchy_of_a_rotation_is_the_rotated_stress() {
        // F a rotation by 90° about Z: S11 becomes σ22.
        let f = [[0.0, -1.0, 0.0], [1.0, 0.0, 0.0], [0.0, 0.0, 1.0]];
        let sigma = cauchy(&f, &[100.0, 0.0, 0.0, 0.0, 0.0, 0.0], 1.0);
        assert!((sigma[1] - 100.0).abs() < 1e-12 && sigma[0].abs() < 1e-12);
    }
}
