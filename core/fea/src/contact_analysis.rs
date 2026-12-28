// SPDX-License-Identifier: MIT
//! Contacts that open, close and slide, and bolt preload (mitcad#1335
//! section 10, phase 4, mitcad#3278). Written from Wriggers,
//! "Computational Contact Mechanics" (the penalty and augmented Lagrange
//! methods, the return map of Coulomb friction), Laursen, "Computational
//! Contact and Impact Mechanics" (Uzawa's augmentations), Simo and Laursen,
//! "An augmented Lagrangian treatment of contact problems involving
//! friction" (1992), and Johnson, "Contact Mechanics" (the Hertz cases of
//! the tests).
//!
//! **Surface to surface** (mortar-type, Puso and Laursen's weighted gaps
//! with linear multipliers). Every contact that is not bonded
//! ([`ContactKind::Separating`], [`ContactKind::Frictionless`],
//! [`ContactKind::Friction`]) integrates over its slave side (the finer
//! one, as the bonded tie chooses it): each integration point of each
//! slave six-node triangle is projected onto the master side's six-node
//! triangles ([`contacts`]'s projection); a point whose projection lies
//! inside the master surface, within the contact's tolerance, with the
//! normals facing each other, takes part. The gap (along the master's
//! outward normal) and the relative displacement are weighed by each
//! slave corner's linear function and summed into that corner's weighted
//! gap and sliding: one contact point per slave corner, the contact
//! pressure linear between the corners. One constraint per integration
//! point would be more constraints than the six-node faces have nodes (the
//! contact would lock and the multipliers would not settle); one per
//! corner is fewer, and a uniform pressure is carried exactly. The pairing
//! and the normals are kept through the analysis (small sliding: the
//! sides slide much less than an element along each other), which keeps
//! the contact's equations symmetric.
//!
//! **Augmented Lagrange** (recorded choice, rather than a pure penalty):
//! the normal pressure is `p = max(0, λ̄ − ε g)` with ε ten times the
//! softer side's plane-strain modulus over the slave triangle's size;
//! after the Newton iterations converge, the multipliers λ̄ take the
//! pressures and the step is solved again, until the penetration is below
//! a ten-millionth of the model's size (or the multipliers change by less
//! than a millionth). So the result does not depend on ε, which a pure
//! penalty would leave in it, and ε stays moderate, which keeps the
//! iterative solver's conditioning, which Lagrange multipliers (an
//! indefinite system) would break. The tangential traction is treated the
//! same way: `τ = λ̄_t − ε (s − s₀)` while sticking (s the tangential
//! relative displacement, s₀ its anchor), Coulomb's limit `|τ| ≤ μ p`
//! enforced by the return map (sliding: `τ = μ p τ_trial / |τ_trial|`); a
//! sliding point's traction does not depend on ε, so only a sticking
//! point's tangential multiplier is augmented. A separating contact sticks
//! whenever closed; a frictionless one never carries a tangential
//! traction.
//!
//! **Newton iterations within load steps.** Each load case's loads (and
//! the supports' prescribed displacements) are applied in load steps;
//! each step is solved by Newton's method on the contact forces
//! (status open, sticking or sliding per point; a sliding point's tangent
//! is the consistent one, its friction `μ p` following the pressure, which
//! makes the system unsymmetric: it is solved by GMRES preconditioned by
//! the factor of the symmetric part, mitcad#3722. Without that part the
//! friction of one iteration's pressures loads the next, and a block
//! pushed along by its top tips, its pressures swing and the iterations
//! diverge. A study that asks for the iterative solver keeps the
//! symmetric part), until the residual is below a hundred-millionth of the
//! forces or no longer falls at the solve's rounding. A direct factor is
//! kept from iteration to iteration as GMRES's preconditioner while GMRES
//! converges with it in one restart cycle, and made anew otherwise; each
//! solve with and without the weak springs factorises its first matrix. A
//! step that changed no point's status and does not lower the residual
//! enough is shortened by a line search (Armijo's condition, mitcad#3722).
//!
//! **One factorisation** (mitcad#6543): the bodies' stiffness is the same
//! in every iteration, step and case; only the contact points' and the bolt
//! connectors' rows change. So, where the direct solver is used and the
//! rows are few enough to pay, the bodies with every point sticking are
//! factorised once and each iteration is solved exactly from that factor
//! through its rows (`contact_reduction`); the factorisations and
//! GMRES above are for the systems that does not suit. A connector couples
//! every node of its two end faces, a dense block that is in the matrix
//! only when such a system needs it. At
//! the start of a step every body held only by contacts is kept from
//! floating by weak springs (a millionth of the contact stiffness) until
//! the contacts close; they are taken away before the step converges, so
//! that they carry nothing in the result: a body its contacts do not hold
//! then is refused in words.
//!
//! **Initial gaps and interferences** are resolved by the same equations:
//! a gap closes when the loads bring the sides together, a small
//! interference (a negative gap within the tolerance) is pushed apart.
//!
//! **Bolt preload** ([`crate::bolts`]): with bolts, the first results case
//! is the preload ("Preload": the bolts' preloads, no external load), and
//! every load case starts from it with the bolts locked.

use std::cell::{Cell, OnceCell, RefCell};
use std::collections::{BTreeMap, HashSet};
use std::rc::Rc;
use std::sync::Arc;

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::{self, StaticResult, StaticSolution, ThermalStrain};
use crate::applied::Applied;
use crate::bolts::{self, Bolt, BoltKind, Connector, Cut, Preload};
use crate::contact_reduction::{self, Law, Reduction, Row};
use crate::contacts::{self, Contact, ContactKind, Grid};
use crate::control::{ContactStep, Control, LoopProgress, Stage};
use crate::element;
use crate::error::FeaError;
use crate::loads;
use crate::material::Elastic;
use crate::mesh::Mesh;
use crate::setup::{LoadCase, StaticProblem};
use crate::solver::{self, Method, Prepared, SolverChoice, SolverSettings, SparseLdlt};
use crate::sparse::CsrMatrix;
use crate::surface::{SurfaceField, node_field};

/// The name of the preload's results case.
pub const PRELOAD_CASE: &str = "Preload";

/// A gap below this share of the coordinates it was computed from is their
/// rounding: the faces touch.
const TOUCHING: f64 = 1e-12;

/// The weak springs' stiffness, a share of the contact's penalty.
const WEAK_SPRING: f64 = 1e-6;

/// A step's Newton iterations stop when the residual is below this share
/// of the forces.
const RESIDUAL: f64 = 1e-8;

/// Below this share of the forces a residual that no longer halves from
/// one iteration to the next is the solve's rounding: the step has
/// converged.
const ROUNDING: f64 = 1e-6;

/// With the weak springs, the iterations stop below this share of the
/// forces once an iteration changed no point's status: they only find the
/// points that touch before the springs are taken away, and the solve
/// without them converges to [`RESIDUAL`] (mitcad#3722).
const WEAK_RESIDUAL: f64 = 1e-4;

/// Armijo's condition of the line search: a step of `alpha` times
/// Newton's is taken when it makes the residual smaller by at least this
/// share times `alpha`.
const ARMIJO: f64 = 1e-4;

/// The line search halves Newton's step at most this often (to 1/64).
const LINE_SEARCH_HALVINGS: usize = 6;

/// GMRES iterations a kept factor may take as the preconditioner before
/// the matrix is factorised anew (a GMRES iteration costs a solve with the
/// factor, many times cheaper than a factorisation; one restart cycle).
const KEPT_ITERATIONS: usize = solver::GMRES_RESTART;

/// GMRES iterations with the factor of the matrix' own symmetric part.
pub(crate) const GMRES_ITERATIONS: usize = 20 * solver::GMRES_RESTART;

/// How the nonlinear analysis steps and iterates.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactSettings {
    /// The load steps each load case (and the preload) is applied in;
    /// none: 1 without friction (frictionless contacts do not depend on
    /// the path), 4 with a separating or friction contact.
    pub steps: Option<usize>,
    /// Newton iterations per solve of a step.
    pub max_iterations: usize,
    /// Augmentations per step.
    pub max_augmentations: usize,
    /// The normal penalty's factor on the softer side's modulus over the
    /// slave triangle's size.
    pub penalty: f64,
}

impl Default for ContactSettings {
    fn default() -> Self {
        Self {
            steps: None,
            max_iterations: 60,
            max_augmentations: 30,
            penalty: 10.0,
        }
    }
}

/// A contact point's state.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ContactStatus {
    /// The sides are apart.
    #[default]
    Open,
    /// The sides touch and do not slide.
    Sticking,
    /// The sides touch and slide (a frictionless contact's touching
    /// points always).
    Sliding,
}

impl ContactStatus {
    /// 0 open, 1 sticking, 2 sliding.
    pub fn code(self) -> u8 {
        match self {
            Self::Open => 0,
            Self::Sticking => 1,
            Self::Sliding => 2,
        }
    }

    /// The status of a [`ContactStatus::code`].
    pub fn from_code(code: u8) -> Option<Self> {
        Some(match code {
            0 => Self::Open,
            1 => Self::Sticking,
            2 => Self::Sliding,
            _ => return None,
        })
    }

    /// `open`, `sticking` or `sliding`.
    pub fn name(self) -> &'static str {
        match self {
            Self::Open => "open",
            Self::Sticking => "sticking",
            Self::Sliding => "sliding",
        }
    }
}

/// The contact's values at a node of a contact side (averaged over the
/// integration points around it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ContactNode {
    /// The node.
    pub node: usize,
    /// The contact pressure (not negative).
    pub pressure: f64,
    /// The gap (negative: the sides overlap by that much).
    pub gap: f64,
    /// How far the sides moved along each other (the tangential relative
    /// displacement's size).
    pub sliding: f64,
    /// The status of the nearest integration point.
    pub status: ContactStatus,
}

/// A contact's results in brief.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactSummary {
    /// The contact's name.
    pub contact: String,
    /// The total normal force between its sides.
    pub normal_force: f64,
    /// The size of the total tangential (friction) force.
    pub friction_force: f64,
    /// The largest contact pressure.
    pub max_pressure: f64,
    /// The largest overlap of the sides that touch (the augmented
    /// Lagrange's remainder).
    pub max_penetration: f64,
    /// The area that touches.
    pub touching_area: f64,
    /// The area that slides.
    pub sliding_area: f64,
}

/// A bolt's results.
#[derive(Clone, Debug, PartialEq)]
pub struct BoltForce {
    /// The bolt's name.
    pub bolt: String,
    /// Its tension.
    pub force: f64,
    /// The shortening across its section (a connector: of its free
    /// length, less its growth by its temperature) that gives the force.
    pub shortening: f64,
    /// A connector's free length, from under its head to its nut: what its
    /// stiffness `E A / L` was calculated with (mitcad#6634).
    pub length: Option<f64>,
}

/// The contacts' and bolts' results of one case.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContactCase {
    /// The case's name (the load case's, or [`PRELOAD_CASE`]).
    pub load_case: String,
    /// The values at the contact sides' nodes, ascending by node.
    pub nodes: Vec<ContactNode>,
    /// Per contact that is not bonded, in the problem's order.
    pub contacts: Vec<ContactSummary>,
    /// Per bolt, in their order.
    pub bolts: Vec<BoltForce>,
    /// The load steps.
    pub steps: usize,
    /// The Newton iterations of every step and augmentation.
    pub iterations: usize,
}

/// The contacts' and bolts' results of every case, in the order of the
/// static solution's cases.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ContactResults {
    /// Per case.
    pub cases: Vec<ContactCase>,
}

/// A solved analysis with contacts and bolts.
#[derive(Clone, Debug, PartialEq)]
pub struct ContactSolution {
    /// The mesh solved: the problem's with the bolts' pretension sections
    /// cut (a section's nodes doubled; the results are of this mesh).
    pub mesh: Mesh,
    /// The displacements, strains, stresses and reactions of every case.
    pub solution: StaticSolution,
    /// The contacts' and bolts' results.
    pub contact: ContactResults,
    /// The nodes the bolts' sections doubled: (the problem's node, its
    /// copy in `mesh`), so that values per node of the problem's mesh can
    /// be carried over.
    pub copies: Vec<(usize, usize)>,
    /// The matrices factorised (or prepared for the iterative solver), the
    /// analysis' costliest step: which, and why each was needed.
    pub factorisations: Vec<Factorisation>,
}

/// A matrix the analysis factorised (or prepared for the iterative solver).
#[derive(Clone, Debug, PartialEq)]
pub enum Factorisation {
    /// The bodies with every contact point sticking, which the iterations
    /// are solved from through the contacts' and connectors' rows.
    Reference,
    /// An iteration's own matrix.
    Iteration {
        /// The load step.
        step: String,
        /// Whether the weak springs were in it.
        weak: bool,
        /// Why the rows gave no solution; none when the analysis is not
        /// solved through them.
        refused: Option<RowsRefused>,
    },
}

/// Why an iteration has no solution through the contacts' and connectors'
/// rows.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum RowsRefused {
    /// The rows' system is singular within the rounding it carries: its
    /// smallest and largest pivots, and that rounding (relative).
    Singular {
        smallest: f64,
        largest: f64,
        rounding: f64,
    },
    /// The solution does not fulfil the whole system: its residual and the
    /// size of the forces.
    Residual { residual: f64, forces: f64 },
}

/// A contact quantity shown in colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ContactQuantity {
    /// The contact pressure.
    Pressure,
    /// The gap.
    Gap,
    /// The sliding distance.
    Sliding,
    /// The status: 0 open, 1 sticking, 2 sliding.
    Status,
}

impl ContactQuantity {
    /// `contact_pressure`, `contact_gap`, `contact_sliding`,
    /// `contact_status`.
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "contact_pressure" => Self::Pressure,
            "contact_gap" => Self::Gap,
            "contact_sliding" => Self::Sliding,
            "contact_status" => Self::Status,
            _ => return None,
        })
    }

    /// Whether it is a length (else a stress, or the status).
    pub fn is_length(self) -> bool {
        matches!(self, Self::Gap | Self::Sliding)
    }
}

impl ContactCase {
    /// One value per node of a mesh of `nodes` nodes: the quantity at the
    /// contact sides' nodes, 0 elsewhere.
    pub fn node_values(&self, nodes: usize, quantity: ContactQuantity) -> Vec<f64> {
        let mut values = vec![0.0; nodes];
        for value in &self.nodes {
            if let Some(slot) = values.get_mut(value.node) {
                *slot = match quantity {
                    ContactQuantity::Pressure => value.pressure,
                    ContactQuantity::Gap => value.gap,
                    ContactQuantity::Sliding => value.sliding,
                    ContactQuantity::Status => f64::from(value.status.code()),
                };
            }
        }
        values
    }
}

/// The outside of `mesh` coloured by a contact quantity of `case`, the
/// points moved by `result`'s displacement times `scale`.
pub fn contact_surface_field(
    mesh: &Mesh,
    result: &StaticResult,
    case: &ContactCase,
    quantity: ContactQuantity,
    scale: f64,
) -> SurfaceField {
    let values = case.node_values(mesh.nodes.len(), quantity);
    node_field(mesh, &values, Some(&result.displacement), scale)
}

/// Whether the problem needs the nonlinear analysis: a contact that is not
/// bonded, or a bolt.
pub fn is_nonlinear(problem: &StaticProblem, bolts: &[Bolt]) -> bool {
    !bolts.is_empty() || problem.contacts.iter().any(|c| !c.kind.is_bonded())
}

/// The pairs of bodies the contacts that are not bonded join (for the
/// rigid-motion check: they hold their bodies once closed).
pub(crate) fn contact_joins(mesh: &Mesh, contacts: &[Contact]) -> Vec<[usize; 2]> {
    contacts
        .iter()
        .filter(|c| !c.kind.is_bonded())
        .flat_map(|c| bolts::connector_bodies(mesh, &c.sides))
        .collect()
}

/// Solves every load case of `problem` with its contacts that open, close
/// and slide, and `bolts` preloaded first (the thermal strain added to
/// every load case when given).
pub fn solve_contact_static(
    problem: &StaticProblem,
    bolts: &[Bolt],
    thermal: Option<&ThermalStrain>,
    settings: &ContactSettings,
    solver_settings: &SolverSettings,
    control: &Control,
) -> Result<ContactSolution, FeaError> {
    control.report(Stage::Check, 0.0);
    problem.mesh.validate(problem.bodies.len())?;
    for bolt in bolts {
        bolt.check(problem.bodies.len())?;
    }
    for (i, bolt) in bolts.iter().enumerate() {
        if bolts[..i].iter().any(|b| b.name == bolt.name) {
            return Err(FeaError::Setup(format!(
                "bolt {} is listed more than once",
                bolt.name
            )));
        }
    }
    if !bolts.is_empty() && problem.load_cases.iter().any(|c| c.name == PRELOAD_CASE) {
        return Err(FeaError::Setup(format!(
            "load case {PRELOAD_CASE} has the name of the bolts' own case: rename it"
        )));
    }
    for contact in &problem.contacts {
        if let ContactKind::Friction { coefficient } = contact.kind
            && !(coefficient.is_finite() && coefficient >= 0.0)
        {
            return Err(FeaError::Setup(format!(
                "contact {}: its coefficient of friction must not be negative",
                contact.name
            )));
        }
    }
    // The bolts' sections cut into a copy of the mesh.
    let mut cut_problem = problem.clone();
    let cuts = bolts::cut_sections(&mut cut_problem.mesh, bolts)?;
    let mesh = &cut_problem.mesh;
    let mut connectors: Vec<Option<Connector>> = Vec::with_capacity(bolts.len());
    let mut extra_joined = Vec::new();
    for bolt in bolts {
        match &bolt.kind {
            BoltKind::Connector {
                ends,
                area,
                youngs_modulus,
                expansion,
            } => {
                if thermal.is_some() && expansion.is_none() {
                    return Err(FeaError::Material(format!(
                        "bolt {}: coefficient of thermal expansion not given for its material",
                        bolt.name
                    )));
                }
                connectors.push(Some(bolts::connector(
                    mesh,
                    &bolt.name,
                    ends,
                    *area,
                    *youngs_modulus,
                )?));
                extra_joined.extend(bolts::connector_bodies(mesh, ends));
            }
            BoltKind::Body { .. } => connectors.push(None),
        }
    }
    let checked = analysis::checked_joined(&cut_problem, &extra_joined)?;
    let mut upper_of: Vec<Option<(usize, usize)>> = vec![None; mesh.nodes.len()];
    for (index, cut) in cuts.iter().enumerate() {
        let Some(cut) = cut else { continue };
        for &(upper, copy) in &cut.pairs {
            // A support across the shank's axis (a symmetry plane through
            // the bolt) holds both sides of the section alike, which the
            // section's shortening along the axis keeps; one along the
            // axis, or a bonded contact, would hold the section shut.
            let held = |node: usize| {
                checked.ties.is_tied(node)
                    || checked.constraints.directions[node]
                        .iter()
                        .any(|(direction, _)| v3::dot(*direction, cut.axis).abs() > 1e-9)
            };
            let bases = &checked.constraints.bases;
            if held(upper) || held(copy) || bases[upper].fixed != bases[copy].fixed {
                return Err(FeaError::Setup(format!(
                    "bolt {}: its pretension section crosses a support or a bonded contact; place it on the free shank",
                    bolts[index].name
                )));
            }
            upper_of[upper] = Some((index, copy));
        }
    }
    // The thermal strain of the cut mesh: each copy at its node's
    // temperature.
    let thermal = match thermal {
        Some(thermal) => {
            let mut extended = thermal.clone();
            extended
                .temperature
                .resize(mesh.nodes.len(), thermal.reference);
            for cut in cuts.iter().flatten() {
                for &(upper, copy) in &cut.pairs {
                    extended.temperature[copy] = thermal.temperature[upper];
                }
            }
            Some(extended)
        }
        None => None,
    };
    // How much each connector grows by its temperature: it holds that much
    // less in every load case, as its parts push it by their own growth.
    let growth: Vec<f64> = bolts
        .iter()
        .zip(&connectors)
        .map(
            |(bolt, connector)| match (&bolt.kind, connector, &thermal) {
                (
                    BoltKind::Connector {
                        expansion: Some(expansion),
                        ..
                    },
                    Some(connector),
                    Some(thermal),
                ) => connector.growth(*expansion, &thermal.temperature, thermal.reference),
                _ => 0.0,
            },
        )
        .collect();
    let kinds: Vec<ContactKind> = problem.contacts.iter().map(|c| c.kind).collect();
    let (points, samples) = contact_points(mesh, &problem.contacts, &checked.elastic, settings)?;
    let path_dependent = kinds
        .iter()
        .any(|k| matches!(k, ContactKind::Separating | ContactKind::Friction { .. }));
    let steps = settings
        .steps
        .unwrap_or(if path_dependent { 4 } else { 1 })
        .max(1);
    let stage_count = checked.cases.len() + usize::from(!bolts.is_empty());
    // The systems solved with one stiffness of the bodies, at least: each
    // step's with and without the weak springs. A bolt body's shortening is
    // an unknown in the preload only, so its cases have a stiffness of
    // their own.
    let same = if cuts.iter().any(Option::is_some) {
        1
    } else {
        stage_count
    };
    let size = bolts::mesh_size(mesh);
    let context = Context {
        mesh,
        elastic: &checked.elastic,
        checked: &checked,
        cuts: &cuts,
        upper_of: &upper_of,
        connectors: &connectors,
        points: &points,
        kinds: &kinds,
        settings,
        solver: solver_settings,
        gap_tolerance: 1e-7 * size.max(f64::MIN_POSITIVE),
        size: size.max(f64::MIN_POSITIVE),
        method: Cell::new(Method::Direct),
        memory: Cell::new(0),
        device: RefCell::new("CPU".to_owned()),
        gpu_full: RefCell::new(None),
        systems: steps * same * if points.is_empty() { 1 } else { 2 },
        factorisations: RefCell::new(Vec::new()),
        system: RefCell::new(None),
    };
    control.report(Stage::Check, 1.0);

    // Every load's nodal forces once; the cases combine them.
    let density =
        |body: usize| cut_problem.materials[cut_problem.bodies[body].material].required_density();
    let mut load_forces: Vec<Option<Vec<Vec3>>> = vec![None; cut_problem.loads.len()];
    for case in &checked.cases {
        for (load, _) in &case.loads {
            if load_forces[*load].is_none() {
                load_forces[*load] =
                    Some(loads::forces_of(mesh, &cut_problem.loads, *load, &density)?);
            }
        }
    }
    let mut expansion = vec![[0.0; 3]; mesh.nodes.len()];
    if let Some(thermal) = &thermal {
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 1024 == 0 {
                control.check()?;
            }
            let forces = analysis::thermal_forces(
                &mesh.element_points(index),
                checked.elastic[tet.body],
                &thermal.element_strain(tet),
            )
            .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
            for (node, force) in tet.nodes.iter().zip(forces) {
                expansion[*node] = v3::add(expansion[*node], force);
            }
        }
    }
    let case_forces = |case: &LoadCase| {
        let mut total = expansion.clone();
        for (load, factor) in &case.loads {
            if let Some(forces) = &load_forces[*load] {
                for (sum, force) in total.iter_mut().zip(forces) {
                    *sum = v3::add_scaled(*sum, *force, *factor);
                }
            }
        }
        total
    };

    let zero = State {
        u: vec![[0.0; 3]; mesh.nodes.len()],
        points: vec![PointState::default(); points.len()],
        delta: vec![0.0; bolts.len()],
    };
    let mut finished: Vec<Finished> = Vec::new();
    let mut start = zero.clone();
    let no_forces = vec![[0.0; 3]; mesh.nodes.len()];
    if !bolts.is_empty() {
        // The preload: the bolts' preloads in steps, no external load.
        let mut state = zero.clone();
        let mut iterations = 0;
        let mut modes = Vec::new();
        for step in 1..=steps {
            let factor = step as f64 / steps as f64;
            modes = bolts
                .iter()
                .zip(&connectors)
                .map(|(bolt, connector)| match (bolt.preload, connector) {
                    (Preload::Force(force), None) => BoltMode::BodyForce(force * factor),
                    (Preload::Shortening(value), None) => BoltMode::BodyFixed(value * factor),
                    (Preload::Force(force), Some(_)) => BoltMode::ConnectorForce(force * factor),
                    (Preload::Shortening(value), Some(_)) => {
                        BoltMode::ConnectorSpring(value * factor)
                    }
                })
                .collect();
            let input = StepInput {
                forces: &no_forces,
                support_factor: 0.0,
                modes: &modes,
                load_case: None,
                step,
                steps,
            };
            control.report(
                Stage::Solve,
                (step - 1) as f64 / (steps * stage_count) as f64,
            );
            iterations += context.solve_step(&input, &mut state, control)?;
        }
        let forces = context.bolt_forces(bolts, &modes, &state, &no_forces, control)?;
        // Locked: a body's shortening stays; a connector keeps the length
        // it reached (its free length's shortening that gives the preload's
        // force there).
        for (index, bolt) in bolts.iter().enumerate() {
            if let Some(connector) = &connectors[index] {
                state.delta[index] = match bolt.preload {
                    Preload::Force(force) => {
                        force / connector.stiffness - connector_elongation(connector, &state.u)
                    }
                    Preload::Shortening(value) => value,
                };
            }
        }
        finished.push((
            PRELOAD_CASE.to_string(),
            state.clone(),
            no_forces.clone(),
            forces,
            iterations,
        ));
        start = state;
    }
    for case in &checked.cases {
        let total = case_forces(case);
        let mut state = start.clone();
        let mut iterations = 0;
        let mut locked = Vec::new();
        for step in 1..=steps {
            let factor = step as f64 / steps as f64;
            locked = locked_modes(&connectors, &start, &growth, factor);
            let forces: Vec<Vec3> = total.iter().map(|f| v3::scale(*f, factor)).collect();
            let input = StepInput {
                forces: &forces,
                support_factor: factor,
                modes: &locked,
                load_case: Some(&case.name),
                step,
                steps,
            };
            let done = finished.len() * steps + step - 1;
            control.report(Stage::Solve, done as f64 / (steps * stage_count) as f64);
            iterations += context.solve_step(&input, &mut state, control)?;
        }
        let forces = context.bolt_forces(bolts, &locked, &state, &total, control)?;
        finished.push((case.name.clone(), state, total, forces, iterations));
    }
    control.report(Stage::Solve, 1.0);
    control.report_loop(LoopProgress::Done);

    // Strains, stresses and reactions; the contact forces count as forces
    // on the nodes for the reactions.
    let mut results = Vec::with_capacity(finished.len());
    let mut contact_cases = Vec::with_capacity(finished.len());
    for (index, (name, state, forces, bolt_forces, iterations)) in finished.into_iter().enumerate()
    {
        // The preload comes before the loads and the temperatures.
        let preload = index == 0 && !bolts.is_empty();
        let modes = locked_modes(
            &connectors,
            &state,
            &growth,
            if preload { 0.0 } else { 1.0 },
        );
        let mut on_nodes = forces.clone();
        let contact_forces = context.contact_forces(&state, 0.0);
        let connector_forces = context.connector_forces(&modes, &state);
        for (node, sum) in on_nodes.iter_mut().enumerate() {
            *sum = v3::add(*sum, v3::add(contact_forces[node], connector_forces[node]));
        }
        let pseudo = LoadCase {
            name: name.clone(),
            loads: Vec::new(),
        };
        let mut recovered = analysis::recover(
            &cut_problem,
            &checked.elastic,
            &checked.constraints,
            &checked.ties,
            std::slice::from_ref(&pseudo),
            std::slice::from_ref(&on_nodes),
            vec![(state.u.clone(), 0)],
            if preload { None } else { thermal.as_ref() },
            control,
        )?;
        let mut result = recovered.remove(0);
        result.iterations = 0;
        // The loads alone: the contacts' and the bolts' forces are inside
        // the assembly (mitcad#6149).
        result.applied = Applied::of(&cut_problem.mesh.nodes, &forces);
        results.push(result);
        let (nodes, summaries) = contact_values(
            &points,
            &samples,
            &state.points,
            &state.u,
            &problem.contacts,
        );
        contact_cases.push(ContactCase {
            load_case: name,
            nodes,
            contacts: summaries,
            bolts: bolt_forces,
            steps,
            iterations,
        });
    }
    let dofs = count_dofs(mesh, &checked, &upper_of);
    Ok(ContactSolution {
        mesh: cut_problem.mesh.clone(),
        solution: StaticSolution {
            cases: results,
            method: context.method.get(),
            dofs,
            memory: context.memory.get(),
            device: context.device.take(),
            gpu_full: context.gpu_full.take(),
        },
        contact: ContactResults {
            cases: contact_cases,
        },
        copies: cuts
            .iter()
            .flatten()
            .flat_map(|cut| cut.pairs.iter().copied())
            .collect(),
        factorisations: context.factorisations.take(),
    })
}

/// The bolts locked at `state`: a body's shortening, a connector's spring
/// with its locked shortening less `factor` times its thermal growth.
fn locked_modes(
    connectors: &[Option<Connector>],
    state: &State,
    growth: &[f64],
    factor: f64,
) -> Vec<BoltMode> {
    connectors
        .iter()
        .enumerate()
        .map(|(index, connector)| match connector {
            None => BoltMode::BodyFixed(state.delta[index]),
            Some(_) => BoltMode::ConnectorSpring(state.delta[index] - factor * growth[index]),
        })
        .collect()
}

/// The equations of the analysis without bolts' unknowns.
fn count_dofs(
    mesh: &Mesh,
    checked: &analysis::Checked,
    upper_of: &[Option<(usize, usize)>],
) -> usize {
    (0..mesh.nodes.len())
        .filter(|&node| !checked.ties.is_tied(node) && upper_of[node].is_none())
        .map(|node| 3 - checked.constraints.bases[node].fixed)
        .sum()
}

/// A finished case: its name, its state, the external forces on the nodes,
/// the bolts' forces and the Newton iterations.
type Finished = (String, State, Vec<Vec3>, Vec<BoltForce>, usize);

/// A slave point's projection onto a master triangle: the distance across,
/// the triangle's nodes, their shape functions there, the master's normal,
/// the projected point and the master's body.
type Projection = (f64, [usize; 6], [f64; 6], Vec3, Vec3, usize);

/// A contact point: a corner node of the slave side with its weighted gap
/// (mortar-type: the gap and the sliding weighed by the corner's linear
/// function over the slave triangles around it, integrated at their
/// integration points, each projected onto the master side). One
/// constraint per slave corner, the pressure linear between the corners:
/// with six-node faces this keeps the constraints fewer than the nodes
/// (one per integration point would lock), and a uniform pressure is
/// carried exactly.
#[derive(Clone, Debug)]
pub(crate) struct Point {
    /// The contact (an index into the problem's contacts).
    pub(crate) contact: usize,
    /// The slave corner node.
    pub(crate) corner: usize,
    /// The nodes its weighted relative displacement is made of (slave
    /// and master).
    pub(crate) nodes: Vec<usize>,
    /// Their shares (the slave's shape functions, the master's negated,
    /// weighed by the corner's linear function and the area).
    pub(crate) coeffs: Vec<f64>,
    /// The master's outward unit normal (weighed likewise).
    pub(crate) normal: Vec3,
    /// The weighted gap at the start; zero when it is only the coordinates'
    /// rounding ([`TOUCHING`]).
    pub(crate) gap0: f64,
    /// The area the corner stands for (its linear function's integral).
    pub(crate) area: f64,
    /// The penalty (pressure per length of overlap).
    pub(crate) penalty: f64,
}

impl Point {
    pub(crate) fn relative(&self, u: &[Vec3]) -> Vec3 {
        let mut du = [0.0; 3];
        for (node, c) in self.nodes.iter().zip(&self.coeffs) {
            du = v3::add_scaled(du, u[*node], *c);
        }
        du
    }
}

/// A slave integration point paired with the master side, kept for the
/// values at the nodes: its slave triangle's corner points (indices into
/// the points, none for a corner with no point), its linear weights there,
/// the area it stands for, and the slave and master triangles' nodes with
/// their linear weights (the corners' functions, then the mid nodes'
/// `4 λa λb`).
#[derive(Clone, Debug)]
pub(crate) struct Sample {
    pub(crate) corners: [Option<usize>; 3],
    pub(crate) phi: [f64; 3],
    pub(crate) area: f64,
    pub(crate) nodes: [usize; 12],
    pub(crate) spread: [f64; 12],
}

/// A contact point's multipliers and anchor, kept from step to step.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PointState {
    pub(crate) lambda_n: f64,
    pub(crate) lambda_t: Vec3,
    pub(crate) anchor: Vec3,
    /// The pressure the friction's limit is of, when it does not follow the
    /// point's own ([`crate::sliding`]): the tangent is then symmetric.
    pub(crate) limit_of: Option<f64>,
}

/// A contact point's forces at a displacement.
pub(crate) struct Evaluated {
    pub(crate) pressure: f64,
    /// The tangential traction on the slave side.
    pub(crate) traction: Vec3,
    /// The total traction on the slave side (with the weak springs).
    pub(crate) total: Vec3,
    /// The tangent `−∂traction/∂(relative displacement)`, symmetric: a
    /// sliding point's part through its pressure left out (`coupling`).
    pub(crate) tangent: [[f64; 3]; 3],
    /// A sliding point's friction through its pressure: the tangent's
    /// unsymmetric part is `coupling nᵀ` (`μ ε t̂ nᵀ`); zero otherwise.
    pub(crate) coupling: Vec3,
    pub(crate) gap: f64,
    /// The tangential relative displacement.
    pub(crate) slip: Vec3,
    pub(crate) status: ContactStatus,
}

pub(crate) fn evaluate(
    point: &Point,
    kind: ContactKind,
    state: &PointState,
    u: &[Vec3],
    weak: f64,
) -> Evaluated {
    let du = point.relative(u);
    let n = point.normal;
    let along = v3::dot(n, du);
    let gap = point.gap0 + along;
    let slip = v3::add_scaled(du, n, -along);
    let eps = point.penalty;
    let mut tangent = [[0.0; 3]; 3];
    let mut coupling = [0.0; 3];
    let trial = state.lambda_n - eps * gap;
    // Faces that touch (a zero trial pressure, as at the start of an
    // analysis whose faces lie on each other) are closed: the first
    // iteration then has the contact's stiffness instead of letting the
    // bodies float on the weak springs.
    let (pressure, traction, status) = if trial < 0.0 {
        (0.0, [0.0; 3], ContactStatus::Open)
    } else {
        add_outer(&mut tangent, n, n, eps);
        let tangential_trial = v3::sub(state.lambda_t, v3::scale(v3::sub(slip, state.anchor), eps));
        // Keep it in the tangent plane (the multiplier is).
        let tangential_trial = v3::add_scaled(tangential_trial, n, -v3::dot(tangential_trial, n));
        let stick = |tangent: &mut [[f64; 3]; 3]| {
            add_tangential(tangent, n, eps);
            (trial, tangential_trial, ContactStatus::Sticking)
        };
        match kind {
            ContactKind::Bonded | ContactKind::Frictionless => {
                (trial, [0.0; 3], ContactStatus::Sliding)
            }
            ContactKind::Friction { coefficient } if coefficient <= 0.0 => {
                (trial, [0.0; 3], ContactStatus::Sliding)
            }
            ContactKind::Separating => stick(&mut tangent),
            ContactKind::Friction { coefficient } => {
                let limit = coefficient * state.limit_of.unwrap_or(trial);
                let size = v3::norm(tangential_trial);
                // At the limit itself (a point that slid in the step
                // before starts the next one there) it goes on sliding: it
                // sticks only below the limit.
                if size <= 0.0 || size < limit * (1.0 - 1e-9) {
                    stick(&mut tangent)
                } else {
                    let direction = v3::scale(tangential_trial, 1.0 / size);
                    let share = limit / size;
                    add_tangential(&mut tangent, n, eps * share);
                    add_outer(&mut tangent, direction, direction, -eps * share);
                    // τ = μ p t̂ with p = λ̄ − ε g: −∂τ/∂Δu ∋ μ ε t̂ nᵀ.
                    if state.limit_of.is_none() {
                        coupling = v3::scale(direction, coefficient * eps);
                    }
                    (trial, v3::scale(direction, limit), ContactStatus::Sliding)
                }
            }
        }
    };
    let mut total = v3::add(v3::scale(n, pressure), traction);
    if weak > 0.0 {
        let spring = weak * eps;
        total = v3::add_scaled(total, du, -spring);
        for (k, row) in tangent.iter_mut().enumerate() {
            row[k] += spring;
        }
    }
    Evaluated {
        pressure,
        traction,
        total,
        tangent,
        coupling,
        gap,
        slip,
        status,
    }
}

fn add_outer(m: &mut [[f64; 3]; 3], a: Vec3, b: Vec3, scale: f64) {
    for i in 0..3 {
        for j in 0..3 {
            m[i][j] += scale * a[i] * b[j];
        }
    }
}

/// `scale (I − n nᵀ)`.
fn add_tangential(m: &mut [[f64; 3]; 3], n: Vec3, scale: f64) {
    for i in 0..3 {
        m[i][i] += scale;
    }
    add_outer(m, n, n, -scale);
}

/// The plane-strain modulus `E / (1 − ν²)` of an element's material.
pub(crate) fn plane_modulus(elastic: Elastic) -> f64 {
    let (lambda, mu) = (elastic.lambda, elastic.mu);
    let e = mu * (3.0 * lambda + 2.0 * mu) / (lambda + mu);
    let nu = lambda / (2.0 * (lambda + mu));
    e / (1.0 - nu * nu)
}

/// The contact points (the slave corners with their weighted gaps) of every
/// contact that is not bonded, and the slave integration points behind them
/// (for the values at the nodes). A contact
/// with none (its sides never come within its tolerance) is refused in
/// words.
fn contact_points(
    mesh: &Mesh,
    contacts: &[Contact],
    elastic: &[Elastic],
    settings: &ContactSettings,
) -> Result<(Vec<Point>, Vec<Sample>), FeaError> {
    let mut points = Vec::new();
    let mut samples = Vec::new();
    for (index, contact) in contacts.iter().enumerate() {
        if contact.kind.is_bonded() {
            continue;
        }
        let name = &contact.name;
        let sides = contact
            .sides
            .clone()
            .map(|tags| mesh.faces_tagged(&tags).copied().collect::<Vec<_>>());
        if sides.iter().any(Vec::is_empty) {
            return Err(FeaError::Setup(format!(
                "contact {name}: a side selects nothing in the mesh"
            )));
        }
        let corners = |face: &crate::mesh::BoundaryFace| {
            let n = mesh.face_nodes(face);
            [n[0], n[1], n[2]].map(|i| mesh.nodes[i])
        };
        let mean_area = |faces: &[crate::mesh::BoundaryFace]| {
            faces
                .iter()
                .map(|f| contacts::triangle_area(&corners(f)))
                .sum::<f64>()
                / faces.len() as f64
        };
        let slave = usize::from(mean_area(&sides[1]) < mean_area(&sides[0]));
        let master: Vec<([usize; 6], usize)> = sides[1 - slave]
            .iter()
            .map(|face| (mesh.face_nodes(face), mesh.elements[face.element].body))
            .collect();
        let size = contacts::mean_size(
            master
                .iter()
                .map(|(n, _)| [n[0], n[1], n[2]].map(|i| mesh.nodes[i])),
        );
        let tolerance = contact.tolerance.max(0.0);
        let reach = tolerance + 0.02 * size;
        let grid = Grid::new(
            master.iter().map(|(nodes, _)| {
                let points = nodes.map(|i| mesh.nodes[i]);
                contacts::bounds_of(&points, reach)
            }),
            size.max(reach),
        );
        // Per slave corner: Σ φ A over its paired integration points, the
        // nodes' shares, Σ φ A n, Σ φ A g₀, the largest triangle around it
        // and the softer modulus.
        let mut sums: BTreeMap<usize, Accumulated> = BTreeMap::new();
        let first_sample = samples.len();
        for face in &sides[slave] {
            let slave_nodes = mesh.face_nodes(face);
            let slave_body = mesh.elements[face.element].body;
            let x = slave_nodes.map(|n| mesh.nodes[n]);
            let slave_corners = [x[0], x[1], x[2]];
            let slave_size = v3::distance(x[0], x[1])
                .max(v3::distance(x[1], x[2]))
                .max(v3::distance(x[2], x[0]));
            for sample in element::surface_points(&x) {
                let p = sample.point;
                let mut best: Option<Projection> = None;
                for &triangle in grid.near(p) {
                    let (nodes, body) = master[triangle];
                    if body == slave_body {
                        continue;
                    }
                    let xm = nodes.map(|i| mesh.nodes[i]);
                    let Some((weights, q, normal)) = contacts::project_tri6(p, &xm) else {
                        continue;
                    };
                    if v3::dot(normal, sample.normal) > -0.7 {
                        continue;
                    }
                    let offset = v3::sub(p, q);
                    let across = v3::dot(offset, normal);
                    let beside = v3::norm(v3::add_scaled(offset, normal, -across));
                    if across.abs() > reach || beside > 1e-6 * size.max(1e-12) + 1e-3 * across.abs()
                    {
                        continue;
                    }
                    if best.as_ref().is_none_or(|b| across.abs() < b.0) {
                        best = Some((across.abs(), nodes, weights, normal, q, body));
                    }
                }
                let Some((_, master_nodes, weights, normal, q, master_body)) = best else {
                    continue;
                };
                let modulus =
                    plane_modulus(elastic[slave_body]).min(plane_modulus(elastic[master_body]));
                let mut nodes = [0; 12];
                let mut spread = [0.0; 12];
                nodes[..6].copy_from_slice(&slave_nodes);
                nodes[6..].copy_from_slice(&master_nodes);
                let lin = |corners: &[Vec3; 3], at: Vec3| {
                    let (s, t) =
                        contacts::parameters_on(corners, at).unwrap_or((1.0 / 3.0, 1.0 / 3.0));
                    let l = [1.0 - s - t, s, t];
                    [
                        l[0],
                        l[1],
                        l[2],
                        4.0 * l[0] * l[1],
                        4.0 * l[1] * l[2],
                        4.0 * l[2] * l[0],
                    ]
                };
                let slave_spread = lin(&slave_corners, p);
                let master_corners = [0, 1, 2].map(|k| mesh.nodes[master_nodes[k]]);
                let master_spread = lin(&master_corners, q);
                spread[..6].copy_from_slice(&slave_spread);
                spread[6..].copy_from_slice(&master_spread);
                let gap0 = v3::dot(v3::sub(p, q), normal);
                for a in 0..3 {
                    let w = slave_spread[a] * sample.area;
                    if w <= 0.0 {
                        continue;
                    }
                    let entry = sums.entry(slave_nodes[a]).or_default();
                    entry.area += w;
                    entry.normal = v3::add_scaled(entry.normal, normal, w);
                    entry.gap0 += w * gap0;
                    entry.size = entry.size.max(slave_size);
                    entry.modulus = if entry.modulus > 0.0 {
                        entry.modulus.min(modulus)
                    } else {
                        modulus
                    };
                    for k in 0..6 {
                        *entry.shares.entry(slave_nodes[k]).or_insert(0.0) += w * sample.shape[k];
                        *entry.shares.entry(master_nodes[k]).or_insert(0.0) -= w * weights[k];
                    }
                }
                samples.push(Sample {
                    // The corners' points are numbered below.
                    corners: [None; 3],
                    phi: [slave_spread[0], slave_spread[1], slave_spread[2]],
                    area: sample.area,
                    nodes,
                    spread,
                });
            }
        }
        let first_point = points.len();
        let mut number: BTreeMap<usize, usize> = BTreeMap::new();
        for (corner, sum) in sums {
            let Some(normal) = v3::unit(sum.normal) else {
                continue;
            };
            if sum.area <= 0.0 {
                continue;
            }
            let (nodes, coeffs): (Vec<usize>, Vec<f64>) = sum
                .shares
                .into_iter()
                .filter(|(_, c)| c.abs() > 1e-14 * sum.area)
                .map(|(node, c)| (node, c / sum.area))
                .unzip();
            // Faces that lie on each other have gaps of rounding, of either
            // sign: taken as they are, most of the corners would start open
            // and the first iteration let a body hinge on the few others
            // and the weak springs (mitcad#6543).
            let extent = nodes
                .iter()
                .flat_map(|node| mesh.nodes[*node])
                .fold(0.0f64, |most, x| most.max(x.abs()));
            let gap0 = sum.gap0 / sum.area;
            let gap0 = if gap0.abs() <= TOUCHING * extent {
                0.0
            } else {
                gap0
            };
            number.insert(corner, points.len());
            points.push(Point {
                contact: index,
                corner,
                nodes,
                coeffs,
                normal,
                gap0,
                area: sum.area,
                penalty: settings.penalty * sum.modulus / sum.size.max(1e-12),
            });
        }
        if points.len() == first_point {
            return Err(FeaError::Setup(format!(
                "the faces of contact {name} do not come within its tolerance of each other"
            )));
        }
        for sample in &mut samples[first_sample..] {
            for a in 0..3 {
                sample.corners[a] = number.get(&sample.nodes[a]).copied();
            }
        }
    }
    Ok((points, samples))
}

/// What a slave corner gathers from its integration points.
#[derive(Default)]
struct Accumulated {
    area: f64,
    shares: BTreeMap<usize, f64>,
    normal: Vec3,
    gap0: f64,
    size: f64,
    modulus: f64,
}

/// What a bolt does in a step.
#[derive(Clone, Copy, Debug, PartialEq)]
enum BoltMode {
    /// A bolt body pulled by this force (its shortening found).
    BodyForce(f64),
    /// A bolt body shortened by this much (its force found).
    BodyFixed(f64),
    /// A connector pulling with this force (no stiffness).
    ConnectorForce(f64),
    /// A connector of its stiffness, its free length shortened by this
    /// much.
    ConnectorSpring(f64),
}

/// The state of the analysis between steps.
#[derive(Clone, Debug)]
struct State {
    u: Vec<Vec3>,
    points: Vec<PointState>,
    /// Per bolt: a body's shortening; a connector's locked shortening.
    delta: Vec<f64>,
}

/// One step's input.
struct StepInput<'a> {
    /// The external forces on the nodes (loads and thermal strain, scaled).
    forces: &'a [Vec3],
    /// The share of the supports' prescribed values.
    support_factor: f64,
    modes: &'a [BoltMode],
    /// Which step: of the load case, or of the bolts' preload.
    load_case: Option<&'a str>,
    step: usize,
    steps: usize,
}

impl StepInput<'_> {
    /// For messages: which step.
    fn label(&self) -> String {
        let Self { step, steps, .. } = self;
        match self.load_case {
            Some(case) => format!("step {step} of {steps} of load case {case}"),
            None => format!("step {step} of {steps} of the preload"),
        }
    }
}

/// Where a share of a node's component goes: an equation, or a value
/// (a prescribed displacement, or a bolt's fixed shortening).
#[derive(Clone, Copy, Debug)]
enum Slot {
    Equation(usize),
    Value(f64),
}

/// The equations of a step: each node's global components as slots with
/// coefficients (through its basis, its bonded tie or its bolt section).
struct Layout {
    count: usize,
    /// Each node's own equations, in its basis.
    equations: Vec<[Option<usize>; 3]>,
    /// Per bolt: its shortening's equation (a force preload).
    delta: Vec<Option<usize>>,
    map: Vec<[Vec<(Slot, f64)>; 3]>,
    /// Each equation's carrier: its node, or `nodes + bolt`.
    carrier: Vec<usize>,
}

impl Layout {
    fn displacement(&self, x: &[f64]) -> Vec<Vec3> {
        self.map
            .iter()
            .map(|components| {
                [0, 1, 2].map(|c| {
                    components[c]
                        .iter()
                        .map(|(slot, coefficient)| match slot {
                            Slot::Equation(e) => coefficient * x[*e],
                            Slot::Value(v) => coefficient * v,
                        })
                        .sum()
                })
            })
            .collect()
    }

    /// Adds a force on a node to the right-hand side.
    fn scatter(&self, rhs: &mut [f64], node: usize, force: Vec3) {
        for (component, list) in self.map[node].iter().enumerate() {
            if force[component] == 0.0 {
                continue;
            }
            for (slot, c) in list {
                if let Slot::Equation(e) = slot {
                    rhs[*e] += c * force[component];
                }
            }
        }
    }

    /// Whether a displacement other than zero is prescribed at `node`.
    fn prescribed(&self, node: usize) -> bool {
        self.map[node]
            .iter()
            .flatten()
            .any(|(slot, _)| matches!(slot, Slot::Value(v) if *v != 0.0))
    }

    /// The share of [`Layout::assemble`] that the prescribed displacements
    /// have in the right-hand side.
    fn assemble_prescribed(
        &self,
        rhs: &mut [f64],
        nodes: &[usize],
        value: impl Fn(usize, usize) -> f64,
    ) {
        let n = 3 * nodes.len();
        let mut u = vec![0.0; n];
        for (s, u) in u.iter_mut().enumerate() {
            for (slot, c) in &self.map[nodes[s / 3]][s % 3] {
                if let Slot::Value(v) = slot {
                    *u += c * v;
                }
            }
        }
        for r in 0..n {
            let force: f64 = u.iter().enumerate().map(|(s, u)| value(r, s) * u).sum();
            for (slot, c) in &self.map[nodes[r / 3]][r % 3] {
                if let Slot::Equation(row) = slot {
                    rhs[*row] -= c * force;
                }
            }
        }
    }

    /// Adds a dense block over `nodes` (`value(r, s)`, r and s running over
    /// the nodes' components) to the matrix, the values' share to the
    /// right-hand side.
    fn assemble(
        &self,
        matrix: &mut CsrMatrix,
        rhs: &mut [f64],
        nodes: &[usize],
        value: impl Fn(usize, usize) -> f64,
    ) {
        let n = 3 * nodes.len();
        for r in 0..n {
            for &(slot_r, cr) in &self.map[nodes[r / 3]][r % 3] {
                let Slot::Equation(row) = slot_r else {
                    continue;
                };
                for s in 0..n {
                    let v = value(r, s);
                    if v == 0.0 {
                        continue;
                    }
                    let kv = cr * v;
                    for &(slot_s, cs) in &self.map[nodes[s / 3]][s % 3] {
                        match slot_s {
                            Slot::Equation(col) => matrix.add(row, col, kv * cs),
                            Slot::Value(x) => rhs[row] -= kv * cs * x,
                        }
                    }
                }
            }
        }
    }

    /// The matrix pattern of the groups of nodes that share entries.
    fn pattern<'a>(&self, nodes: usize, groups: impl Iterator<Item = &'a [usize]>) -> CsrMatrix {
        let carriers = nodes + self.delta.len();
        let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); carriers];
        let mut set: Vec<usize> = Vec::with_capacity(64);
        for group in groups {
            set.clear();
            for &node in group {
                for list in &self.map[node] {
                    for (slot, _) in list {
                        if let Slot::Equation(e) = slot {
                            set.push(self.carrier[*e]);
                        }
                    }
                }
            }
            set.sort_unstable();
            set.dedup();
            for &a in &set {
                neighbours[a].extend_from_slice(&set);
            }
        }
        let mut carrier_equations: Vec<Vec<usize>> = vec![Vec::new(); carriers];
        for (e, carrier) in self.carrier.iter().enumerate() {
            carrier_equations[*carrier].push(e);
        }
        let mut rows: Vec<Vec<usize>> = vec![Vec::new(); self.count];
        for (carrier, list) in neighbours.iter_mut().enumerate() {
            if carrier_equations[carrier].is_empty() {
                continue;
            }
            list.sort_unstable();
            list.dedup();
            let mut cols: Vec<usize> = list
                .iter()
                .flat_map(|other| carrier_equations[*other].iter().copied())
                .collect();
            cols.sort_unstable();
            for e in &carrier_equations[carrier] {
                rows[*e] = cols.clone();
            }
        }
        CsrMatrix::from_pattern(rows)
    }
}

/// The equations' matrices of one set of unknowns: every step with the
/// same bolts' shortenings among them has these (mitcad#6543).
struct System {
    /// Per bolt, its shortening's equation ([`Layout::delta`]).
    delta: Vec<Option<usize>>,
    /// The bodies' stiffness, its pattern with room for the contact
    /// points'.
    base: CsrMatrix,
    /// The same with room for the connectors' stiffness, a dense block over
    /// the nodes of their ends: made when a system is factorised with it.
    with_connectors: OnceCell<CsrMatrix>,
    /// The solves through the contacts' and connectors' rows, where they
    /// suit.
    reduction: Option<Reduction>,
}

/// What the steps share.
struct Context<'a> {
    mesh: &'a Mesh,
    elastic: &'a [Elastic],
    checked: &'a analysis::Checked,
    cuts: &'a [Option<Cut>],
    upper_of: &'a [Option<(usize, usize)>],
    connectors: &'a [Option<Connector>],
    points: &'a [Point],
    kinds: &'a [ContactKind],
    settings: &'a ContactSettings,
    solver: &'a SolverSettings,
    gap_tolerance: f64,
    /// The model's size (its bounding box diagonal).
    size: f64,
    /// The solver the last solve used and the most memory one held.
    method: Cell<Method>,
    memory: Cell<u64>,
    /// The device the last solve ran on (mitcad#3882), and the GPU that was
    /// too small for it (mitcad#7295).
    device: RefCell<String>,
    gpu_full: RefCell<Option<String>>,
    /// The systems the analysis solves with one stiffness of the bodies,
    /// at least.
    systems: usize,
    /// The matrices factorised (or prepared for the iterative solver), and
    /// why.
    factorisations: RefCell<Vec<Factorisation>>,
    /// The last step's matrices, for the next.
    system: RefCell<Option<Rc<System>>>,
}

impl Context<'_> {
    fn layout(&self, support_factor: f64, modes: &[BoltMode]) -> Layout {
        let bases = &self.checked.constraints.bases;
        let ties = &self.checked.ties;
        let n = self.mesh.nodes.len();
        let mut next = 0;
        let mut carrier = Vec::new();
        let mut equations = vec![[None; 3]; n];
        for (node, numbers) in equations.iter_mut().enumerate() {
            if ties.is_tied(node) || self.upper_of[node].is_some() {
                continue;
            }
            for number in numbers.iter_mut().skip(bases[node].fixed) {
                *number = Some(next);
                carrier.push(node);
                next += 1;
            }
        }
        let mut delta = vec![None; modes.len()];
        for (bolt, mode) in modes.iter().enumerate() {
            if matches!(mode, BoltMode::BodyForce(_))
                && self.cuts.get(bolt).is_some_and(Option::is_some)
            {
                delta[bolt] = Some(next);
                carrier.push(n + bolt);
                next += 1;
            }
        }
        let slot = |m: usize, k: usize| match equations[m][k] {
            Some(e) => Slot::Equation(e),
            None => Slot::Value(support_factor * bases[m].values[k]),
        };
        let plain = |list: &mut Vec<(Slot, f64)>, m: usize, c: usize, w: f64| {
            let basis = &bases[m];
            if basis.global {
                list.push((slot(m, c), w));
            } else {
                for (k, axis) in basis.axes.iter().enumerate() {
                    let coefficient = w * axis[c];
                    if coefficient != 0.0 {
                        list.push((slot(m, k), coefficient));
                    }
                }
            }
        };
        let mut map: Vec<[Vec<(Slot, f64)>; 3]> = Vec::with_capacity(n);
        for node in 0..n {
            let mut components: [Vec<(Slot, f64)>; 3] = std::array::from_fn(|_| Vec::new());
            if !ties.is_tied(node) {
                for (c, list) in components.iter_mut().enumerate() {
                    match self.upper_of[node] {
                        Some((bolt, copy)) => {
                            plain(list, copy, c, 1.0);
                            let axis = self.cuts[bolt].as_ref().map_or([0.0; 3], |cut| cut.axis);
                            if axis[c] != 0.0 {
                                let s = match (delta[bolt], modes[bolt]) {
                                    (Some(e), _) => Slot::Equation(e),
                                    (None, BoltMode::BodyFixed(value)) => Slot::Value(value),
                                    (None, _) => Slot::Value(0.0),
                                };
                                list.push((s, -axis[c]));
                            }
                        }
                        None => plain(list, node, c, 1.0),
                    }
                }
            }
            map.push(components);
        }
        // Tied nodes: their held components as their support prescribes,
        // the rest following their masters.
        for node in 0..n {
            if !ties.is_tied(node) {
                continue;
            }
            let basis = &bases[node];
            let projector = analysis::free_projector(basis);
            let mut components: [Vec<(Slot, f64)>; 3] = std::array::from_fn(|_| Vec::new());
            for (c, list) in components.iter_mut().enumerate() {
                for k in 0..basis.fixed {
                    let coefficient = basis.axes[k][c];
                    if coefficient != 0.0 {
                        list.push((Slot::Value(support_factor * basis.values[k]), coefficient));
                    }
                }
                for (m, w) in ties.expand(node) {
                    for (d, p) in projector[c].iter().enumerate() {
                        if *p == 0.0 {
                            continue;
                        }
                        for &(s, coefficient) in &map[m][d] {
                            list.push((s, w * p * coefficient));
                        }
                    }
                }
            }
            map[node] = components;
        }
        Layout {
            count: next,
            equations,
            delta,
            map,
            carrier,
        }
    }

    /// The stiffness of element `index`, the elastic supports' springs with
    /// it.
    fn element_stiffness(&self, index: usize) -> Result<[[f64; 30]; 30], FeaError> {
        let body = self.mesh.elements[index].body;
        let mut k = element::stiffness(&self.mesh.element_points(index), self.elastic[body])
            .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
        self.checked.constraints.springs.add_to(index, &mut k);
        Ok(k)
    }

    /// The matrix pattern of the elements and the contact points, and of
    /// the connectors with `connectors`.
    fn pattern(&self, layout: &Layout, connectors: bool) -> CsrMatrix {
        let element_groups = self.mesh.elements.iter().map(|e| &e.nodes[..]);
        let point_groups = self.points.iter().map(|p| &p.nodes[..]);
        let connector_nodes: Vec<Vec<usize>> = self
            .connectors
            .iter()
            .flatten()
            .filter(|_| connectors)
            .map(|c| c.coupling().into_iter().map(|(node, _)| node).collect())
            .collect();
        let connector_groups = connector_nodes.iter().map(Vec::as_slice);
        layout.pattern(
            self.mesh.nodes.len(),
            element_groups.chain(point_groups).chain(connector_groups),
        )
    }

    /// The matrices of `layout`'s unknowns: the last step's when it had the
    /// same, else made (`name` turns an equation into its node and
    /// component).
    fn system(
        &self,
        layout: &Layout,
        name: &dyn Fn(usize) -> (usize, usize),
        control: &Control,
    ) -> Result<Rc<System>, FeaError> {
        if let Some(system) = self.system.borrow().as_ref()
            && system.delta == layout.delta
        {
            return Ok(Rc::clone(system));
        }
        // The last one's factor goes before the new one is made.
        *self.system.borrow_mut() = None;
        let mut base = self.pattern(layout, false);
        // The prescribed displacements' forces are each step's own.
        let mut unused = vec![0.0; layout.count];
        control.report(Stage::Assembly, 0.0);
        for (index, tet) in self.mesh.elements.iter().enumerate() {
            if index % 256 == 0 {
                control.check()?;
            }
            let k = self.element_stiffness(index)?;
            layout.assemble(&mut base, &mut unused, &tet.nodes, |r, s| k[r][s]);
        }
        control.report(Stage::Assembly, 1.0);
        let reduction = self.reduction(layout, &base, name, control)?;
        let system = Rc::new(System {
            delta: layout.delta.clone(),
            base,
            with_connectors: OnceCell::new(),
            reduction,
        });
        *self.system.borrow_mut() = Some(Rc::clone(&system));
        Ok(system)
    }

    /// The contact points' relative displacements (three rows each) and the
    /// connectors' elongations (one each) in the unknowns.
    fn rows(&self, layout: &Layout) -> Vec<Row> {
        let mut rows = Vec::with_capacity(3 * self.points.len() + self.connectors.len());
        let add = |row: &mut Row, node: usize, component: usize, share: f64| {
            for (slot, c) in &layout.map[node][component] {
                if let Slot::Equation(e) = slot {
                    row.push((*e, share * c));
                }
            }
        };
        for point in self.points {
            for component in 0..3 {
                let mut row = Row::new();
                for (node, c) in point.nodes.iter().zip(&point.coeffs) {
                    add(&mut row, *node, component, *c);
                }
                rows.push(row);
            }
        }
        for connector in self.connectors.iter().flatten() {
            let mut row = Row::new();
            for (node, c) in connector.coupling() {
                for (component, share) in c.iter().enumerate() {
                    if *share != 0.0 {
                        add(&mut row, node, component, *share);
                    }
                }
            }
            rows.push(row);
        }
        rows
    }

    /// The solves through the contacts' and connectors' rows (mitcad#6543):
    /// the bodies with every contact point sticking factorised once. None
    /// where they do not suit: the iterative solver chosen (by the study,
    /// or as the factor is large), rows that need more memory than is
    /// allowed or more work than the factorisations they save, or bodies
    /// that sticking contacts do not hold (only a connector does, or
    /// nothing).
    fn reduction(
        &self,
        layout: &Layout,
        base: &CsrMatrix,
        name: &dyn Fn(usize) -> (usize, usize),
        control: &Control,
    ) -> Result<Option<Reduction>, FeaError> {
        let count = 3 * self.points.len() + self.connectors.iter().flatten().count();
        let rows_memory = contact_reduction::memory(layout.count, count);
        if layout.count == 0 || rows_memory > self.solver.memory_limit {
            return Ok(None);
        }
        let mut matrix = base.clone();
        let mut unused = vec![0.0; layout.count];
        let mut reference = Vec::with_capacity(count);
        for point in self.points {
            let (coeffs, stiffness) = (&point.coeffs, point.area * point.penalty);
            layout.assemble(&mut matrix, &mut unused, &point.nodes, |r, s| {
                if r % 3 == s % 3 {
                    stiffness * coeffs[r / 3] * coeffs[s / 3]
                } else {
                    0.0
                }
            });
            reference.extend([stiffness; 3]);
        }
        reference.resize(count, 0.0);
        let Some(symbolic) = solver::analyse_direct(&matrix, self.solver, control)? else {
            return Ok(None);
        };
        let rows_work = 4.0 * symbolic.factor_entries() as f64 * count as f64;
        let saved = (self.systems as f64 - 1.0) * symbolic.factor_work();
        if symbolic.factor_memory() + rows_memory > self.solver.memory_limit || rows_work > saved {
            return Ok(None);
        }
        control.report(Stage::Factorisation, 0.0);
        self.factorisations
            .borrow_mut()
            .push(Factorisation::Reference);
        let factor = match SparseLdlt::factor(&matrix, Arc::new(symbolic), control, name) {
            Ok(factor) => factor,
            Err(FeaError::Singular { .. }) => return Ok(None),
            Err(e) => return Err(e),
        };
        drop(matrix);
        let made = Reduction::new(
            base,
            factor,
            self.rows(layout),
            self.points.len(),
            reference,
            control,
        )?;
        control.report(Stage::Factorisation, 1.0);
        if let Some(reduction) = &made {
            self.memory.set(self.memory.get().max(reduction.memory()));
        }
        Ok(made)
    }

    /// The connectors' tangent and force in `mode`: their tension is
    /// `force + stiffness · elongation`.
    fn connector_law(connector: &Connector, mode: BoltMode) -> (f64, f64) {
        match mode {
            BoltMode::ConnectorForce(force) => (force, 0.0),
            BoltMode::ConnectorSpring(shortening) => {
                (connector.stiffness * shortening, connector.stiffness)
            }
            _ => (0.0, 0.0),
        }
    }

    /// Solves a step from `state`: the Newton iterations (first with weak
    /// springs keeping bodies held only by contacts in place, then without),
    /// then the augmentations. Returns the Newton iterations.
    fn solve_step(
        &self,
        input: &StepInput,
        state: &mut State,
        control: &Control,
    ) -> Result<usize, FeaError> {
        // Each iteration told as it starts; the assembly's and the linear
        // solver's stages would hide the step's (mitcad#6789).
        let tell = |iteration: usize| {
            control.report_loop(LoopProgress::Contact(ContactStep {
                load_case: input.load_case.map(str::to_owned),
                step: input.step,
                steps: input.steps,
                iteration,
            }));
        };
        tell(1);
        let control = &control.quiet();
        let mesh = self.mesh;
        let layout = self.layout(input.support_factor, input.modes);
        let mut external = vec![0.0; layout.count];
        for (node, force) in input.forces.iter().enumerate() {
            layout.scatter(&mut external, node, *force);
        }
        for (bolt, mode) in input.modes.iter().enumerate() {
            if let (Some(e), BoltMode::BodyForce(force)) = (layout.delta[bolt], mode) {
                external[e] += force;
            }
        }
        let near = analysis::rigid_modes(
            mesh,
            &self.checked.constraints.bases,
            &layout.equations,
            layout.count,
        );
        let owner: Vec<(usize, usize)> = (0..layout.count)
            .map(|e| {
                let carrier = layout.carrier[e];
                if carrier < mesh.nodes.len() {
                    let k = layout.equations[carrier]
                        .iter()
                        .position(|n| *n == Some(e))
                        .unwrap_or(0);
                    (carrier, k)
                } else {
                    (0, 0)
                }
            })
            .collect();
        let name = |e: usize| owner[e];
        let system = self.system(&layout, &name, control)?;
        let base = &system.base;
        // The elements at nodes with a prescribed displacement: their
        // forces are the step's.
        let prescribed: Vec<bool> = (0..mesh.nodes.len())
            .map(|node| layout.prescribed(node))
            .collect();
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 256 == 0 {
                control.check()?;
            }
            if tet.nodes.iter().any(|node| prescribed[*node]) {
                let k = self.element_stiffness(index)?;
                layout.assemble_prescribed(&mut external, &tet.nodes, |r, s| k[r][s]);
            }
        }
        // The external forces solved with the reference, and the rows'
        // values without any unknown (the prescribed displacements').
        let loaded = match &system.reduction {
            Some(reduction) => {
                self.method.set(Method::Direct);
                self.device.replace("CPU".to_owned());
                self.gpu_full.replace(None);
                let still = layout.displacement(&vec![0.0; layout.count]);
                let mut offset: Vec<f64> = self
                    .points
                    .iter()
                    .flat_map(|point| point.relative(&still))
                    .collect();
                offset.extend(
                    self.connectors
                        .iter()
                        .flatten()
                        .map(|connector| connector_elongation(connector, &still)),
                );
                Some((reduction, reduction.load(&external, control)?, offset))
            }
            None => None,
        };
        // The iterations' trace on stderr (MITCAD_TRACE_CONTACT set): the
        // points' statuses, the largest displacement, the residual, the
        // augmentations' penetration.
        let trace = std::env::var_os("MITCAD_TRACE_CONTACT").is_some();
        if trace {
            eprintln!(
                "contact trace: {}: {} equations, {} nodes, {} elements, {} contact points",
                input.label(),
                layout.count,
                mesh.nodes.len(),
                mesh.elements.len(),
                self.points.len()
            );
        }
        // Newton's iterations to a residual below `tolerance` of the forces,
        // with the weak springs (`weak` > 0: converged with them first, so
        // that the points that touch are found before they are taken away)
        // or without.
        // The consistent friction tangent needs a direct (LU) solve; a study
        // that asks for the iterative solver keeps the symmetric part.
        // mitcad#3722: the unsymmetric system is solved by GMRES
        // preconditioned by the factor of its symmetric part (faer's sparse
        // LU, ordered by the columns alone, stayed at factorizing for
        // minutes on a plate and a block of the UI test).
        let consistent = self.solver.choice != SolverChoice::Iterative;
        // An iteration's system solved with its own matrix, where the
        // contacts' rows (`loaded`) give no solution (`refused`). A direct
        // factor kept from an earlier iteration (`kept`) is the
        // preconditioner of the next iterations' GMRES while it converges
        // in `KEPT_ITERATIONS`;
        // otherwise the matrix is factorised anew. The first one of every
        // solve with or without the weak springs is factorised, so that a
        // body its contacts do not hold is refused by its zero pivot.
        let factorise = |laws: &[(Evaluated, [[f64; 3]; 3], Vec3)],
                         weak: f64,
                         refused: Option<RowsRefused>,
                         kept: &mut Option<Prepared>|
         -> Result<Vec<f64>, FeaError> {
            let springs = input
                .modes
                .iter()
                .any(|mode| matches!(mode, BoltMode::ConnectorSpring(_)));
            let mut matrix = if springs {
                system
                    .with_connectors
                    .get_or_init(|| {
                        let mut wide = self.pattern(&layout, true);
                        for row in 0..base.n {
                            for entry in base.row_start[row]..base.row_start[row + 1] {
                                wide.add(row, base.cols[entry], base.vals[entry]);
                            }
                        }
                        wide
                    })
                    .clone()
            } else {
                base.clone()
            };
            let mut rhs = external.clone();
            // The sliding points' unsymmetric parts.
            let mut couplings: Vec<(usize, [[f64; 3]; 3])> = Vec::new();
            for (index, (point, (e, _, lumped))) in self.points.iter().zip(laws).enumerate() {
                if consistent && e.coupling != [0.0; 3] {
                    let mut block = [[0.0; 3]; 3];
                    add_outer(&mut block, e.coupling, point.normal, 1.0);
                    couplings.push((index, block));
                }
                // K_c u_k = area c D Δu.
                for (node, c) in point.nodes.iter().zip(point.coeffs.iter().copied()) {
                    layout.scatter(&mut rhs, *node, v3::scale(*lumped, c * point.area));
                }
                let (area, coeffs, tangent) = (point.area, &point.coeffs, e.tangent);
                layout.assemble(&mut matrix, &mut rhs, &point.nodes, |r, s| {
                    area * coeffs[r / 3] * coeffs[s / 3] * tangent[r % 3][s % 3]
                });
            }
            for (connector, mode) in self.connectors.iter().zip(input.modes) {
                let Some(connector) = connector else { continue };
                let coupling = connector.coupling();
                let (force, k) = Self::connector_law(connector, *mode);
                for (node, c) in &coupling {
                    layout.scatter(&mut rhs, *node, v3::scale(*c, -force));
                }
                if k != 0.0 {
                    let nodes: Vec<usize> = coupling.iter().map(|(n, _)| *n).collect();
                    layout.assemble(&mut matrix, &mut rhs, &nodes, |r, s| {
                        k * coupling[r / 3].1[r % 3] * coupling[s / 3].1[s % 3]
                    });
                }
            }
            // The whole tangent: the symmetric part and the couplings.
            let coupled = if couplings.is_empty() {
                None
            } else {
                let mut full = matrix.clone();
                for (index, block) in &couplings {
                    let point = &self.points[*index];
                    let (area, coeffs) = (point.area, &point.coeffs);
                    layout.assemble(&mut full, &mut rhs, &point.nodes, |r, s| {
                        area * coeffs[r / 3] * coeffs[s / 3] * block[r % 3][s % 3]
                    });
                }
                Some(full)
            };
            let reused = match kept.as_ref() {
                Some(factor) => {
                    let operator = coupled.as_ref().unwrap_or(&matrix);
                    match solver::solve_gmres(operator, &rhs, factor, KEPT_ITERATIONS, control) {
                        Ok((x, count)) => {
                            if trace {
                                eprintln!("contact trace:   kept factor, {count} GMRES iterations");
                            }
                            Some(x)
                        }
                        Err(FeaError::NotConverged { .. }) => None,
                        Err(e) => return Err(self.floating(e, weak)),
                    }
                }
                None => None,
            };
            let x = match reused {
                Some(x) => x,
                None => {
                    // The kept factor goes before the new one is made.
                    *kept = None;
                    self.factorisations
                        .borrow_mut()
                        .push(Factorisation::Iteration {
                            step: input.label(),
                            weak: weak > 0.0,
                            refused,
                        });
                    let prepared =
                        solver::prepare_with(matrix, self.solver, control, &name, Some(&near))
                            .map_err(|e| self.floating(e, weak))?;
                    self.method.set(prepared.method());
                    self.device.replace(prepared.device().to_owned());
                    self.gpu_full.replace(prepared.gpu_full());
                    // GMRES's vectors beside the factor when it solves
                    // with it (now, or later as the kept one).
                    let keep = prepared.method() == Method::Direct;
                    let gmres = if keep || coupled.is_some() {
                        solver::gmres_memory(layout.count)
                    } else {
                        0
                    };
                    let reference = system.reduction.as_ref().map_or(0, Reduction::memory);
                    self.memory
                        .set(self.memory.get().max(prepared.memory() + gmres + reference));
                    let x = match &coupled {
                        Some(full) => {
                            let (x, count) = solver::solve_gmres(
                                full,
                                &rhs,
                                &prepared,
                                GMRES_ITERATIONS,
                                control,
                            )
                            .map_err(|e| self.floating(e, weak))?;
                            if trace {
                                eprintln!("contact trace:   factorised, {count} GMRES iterations");
                            }
                            x
                        }
                        None => {
                            prepared
                                .solve(&rhs, control)
                                .map_err(|e| self.floating(e, weak))?
                                .0
                        }
                    };
                    if keep {
                        *kept = Some(prepared);
                    }
                    x
                }
            };
            Ok(x)
        };
        let solve = |state: &mut State,
                     weak: f64,
                     tolerance: f64,
                     iterations: &mut usize,
                     kept: &mut Option<Prepared>|
         -> Result<(), FeaError> {
            // The state at the unknowns `x` (the displacements and the
            // bolts' shortenings), and the residual's size there with the
            // size of the forces it is measured against.
            let measure = |state: &mut State, x: &[f64]| -> (f64, f64) {
                state.u = layout.displacement(x);
                for (bolt, mode) in input.modes.iter().enumerate() {
                    if let Some(e) = layout.delta[bolt] {
                        state.delta[bolt] = x[e];
                    } else if let BoltMode::BodyFixed(value) = mode {
                        state.delta[bolt] = *value;
                    }
                }
                let mut residual = external.clone();
                let mut product = vec![0.0; layout.count];
                base.mul(x, &mut product);
                let mut contact = vec![0.0; layout.count];
                let forces = self.contact_forces_with(state, weak);
                for (node, force) in forces.iter().enumerate() {
                    layout.scatter(&mut contact, node, *force);
                }
                for (node, force) in self.connector_forces(input.modes, state).iter().enumerate() {
                    layout.scatter(&mut contact, node, *force);
                }
                for ((r, k), c) in residual.iter_mut().zip(&product).zip(&contact) {
                    *r += c - k;
                }
                let norm = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
                let reference = norm(&external).max(norm(&product)).max(norm(&contact));
                (norm(&residual), reference)
            };
            // The last iteration's unknowns and residual (the same layout:
            // within one call), where a line search starts from.
            let mut previous: Option<(Vec<f64>, f64)> = None;
            let mut last_ratio = f64::INFINITY;
            for _ in 0..self.settings.max_iterations {
                control.check()?;
                *iterations += 1;
                tell(*iterations);
                // Each point's traction there, its whole tangent (a
                // sliding point's friction through its pressure, the
                // consistent tangent's unsymmetric part `coupling nᵀ`, with
                // the direct solver; conjugate gradients take the symmetric
                // part) and `f(u_k) + D Δu_k`.
                let laws: Vec<(Evaluated, [[f64; 3]; 3], Vec3)> = self
                    .points
                    .iter()
                    .zip(&state.points)
                    .map(|(point, point_state)| {
                        let kind = self.kinds[point.contact];
                        let e = evaluate(point, kind, point_state, &state.u, weak);
                        let mut full = e.tangent;
                        if consistent {
                            add_outer(&mut full, e.coupling, point.normal, 1.0);
                        }
                        let lumped = v3::add(e.total, mat_vec(&full, point.relative(&state.u)));
                        (e, full, lumped)
                    })
                    .collect();
                // The system solved through the contacts' rows from the
                // reference's factor, else its own matrix factorised.
                let through_rows = if let Some((reduction, loaded, offset)) = &loaded {
                    let mut law = Law {
                        force: Vec::with_capacity(offset.len()),
                        tangent: Vec::with_capacity(offset.len()),
                    };
                    for (point, (_, full, lumped)) in self.points.iter().zip(&laws) {
                        for (row, force) in full.iter().zip(lumped) {
                            law.force.push(point.area * force);
                            law.tangent.push(row.map(|value| point.area * value));
                        }
                    }
                    for (connector, mode) in self.connectors.iter().zip(input.modes) {
                        let Some(connector) = connector else { continue };
                        let (force, stiffness) = Self::connector_law(connector, *mode);
                        law.force.push(-force);
                        law.tangent.push([stiffness, 0.0, 0.0]);
                    }
                    reduction
                        .solve(base, &external, loaded, offset, &law)
                        .map_err(Some)
                } else {
                    Err(None)
                };
                if trace {
                    match &through_rows {
                        Ok(_) => {
                            eprintln!("contact trace:   solved through the contacts' rows");
                        }
                        Err(Some(refused)) => {
                            eprintln!("contact trace:   the contacts' rows: {refused:?}");
                        }
                        Err(None) => {}
                    }
                }
                let mut x = match through_rows {
                    Ok(x) => x,
                    Err(refused) => factorise(&laws, weak, refused, kept)?,
                };
                let before = self.statuses(state);
                let (mut size, mut reference) = measure(state, &x);
                // mitcad#3722: a full step that changed no point's status is
                // Newton's step of a smooth system (the tangent is the
                // consistent one), so it makes the residual's norm smaller
                // when short enough. A sliding point's direction turns
                // sharply near the friction limit, and full steps of the
                // trace's plate and block went back and forth between two
                // states without getting nearer: the step is halved until
                // the residual falls (Armijo's condition), the smallest
                // residual found taken. A step that changed statuses is
                // taken whole (the contact's active set moves on).
                if let Some((from, from_size)) = &previous
                    && size > (1.0 - ARMIJO) * from_size
                    && self.statuses(state) == before
                {
                    let mut best = (size, reference, 1.0);
                    let mut alpha = 1.0;
                    for _ in 0..LINE_SEARCH_HALVINGS {
                        alpha *= 0.5;
                        let trial = blend(from, &x, alpha);
                        let (trial_size, trial_reference) = measure(state, &trial);
                        if trial_size < best.0 {
                            best = (trial_size, trial_reference, alpha);
                        }
                        if trial_size <= (1.0 - ARMIJO * alpha) * from_size {
                            break;
                        }
                    }
                    if trace {
                        eprintln!(
                            "contact trace:   line search: step {} of Newton's, residual {:.3e} (full step {size:.3e}, before {from_size:.3e})",
                            best.2, best.0
                        );
                    }
                    x = blend(from, &x, best.2);
                    (size, reference) = measure(state, &x);
                }
                if trace {
                    eprintln!(
                        "contact trace: {} {} iteration {}:",
                        input.label(),
                        if weak > 0.0 { "weak" } else { "plain" },
                        *iterations
                    );
                    self.trace_state(state);
                    self.trace_changes(&before, &self.statuses(state));
                    eprintln!("contact trace:   residual {size:.3e} of {reference:.3e}");
                }
                self.check_held(state, weak)?;
                previous = Some((x, size));
                let ratio = size / reference.max(f64::MIN_POSITIVE);
                if ratio <= tolerance {
                    return Ok(());
                }
                // With the weak springs: the points that touch found.
                if weak > 0.0 && ratio <= WEAK_RESIDUAL && self.statuses(state) == before {
                    return Ok(());
                }
                // At the solve's rounding: the residual small and no longer
                // falling (stiff bodies beside soft ones lift the rounding
                // above the tolerance).
                if ratio <= ROUNDING && ratio > 0.5 * last_ratio {
                    return Ok(());
                }
                last_ratio = ratio;
            }
            Err(FeaError::Setup(format!(
                "the contacts did not settle in {} iterations ({}): give the study more load steps",
                self.settings.max_iterations,
                input.label()
            )))
        };
        // The history the step starts from (the return map's): an open
        // point closes where it is now, a sliding one goes on from where
        // it slid to with its traction, a sticking one keeps its anchor.
        for (point, point_state) in self.points.iter().zip(state.points.iter_mut()) {
            let e = evaluate(point, self.kinds[point.contact], point_state, &state.u, 0.0);
            match e.status {
                ContactStatus::Open => {
                    *point_state = PointState {
                        anchor: e.slip,
                        ..PointState::default()
                    };
                }
                ContactStatus::Sliding => {
                    point_state.lambda_t = e.traction;
                    point_state.anchor = e.slip;
                }
                ContactStatus::Sticking => {}
            }
        }
        let mut iterations = 0;
        if !self.points.is_empty() {
            solve(state, WEAK_SPRING, RESIDUAL, &mut iterations, &mut None)?;
        }
        // The factor without the weak springs is kept through the
        // augmentations.
        let mut kept = None;
        solve(state, 0.0, RESIDUAL, &mut iterations, &mut kept)?;
        if self.points.is_empty() {
            return Ok(iterations);
        }
        for _ in 0..self.settings.max_augmentations {
            let mut violation: f64 = 0.0;
            let (mut changed, mut total) = (0.0, 0.0);
            let mut updated = state.points.clone();
            for ((point, point_state), next) in self
                .points
                .iter()
                .zip(&state.points)
                .zip(updated.iter_mut())
            {
                let e = evaluate(point, self.kinds[point.contact], point_state, &state.u, 0.0);
                match e.status {
                    ContactStatus::Open => {
                        *next = PointState {
                            anchor: e.slip,
                            ..PointState::default()
                        };
                    }
                    ContactStatus::Sticking => {
                        violation = violation
                            .max(e.gap.abs())
                            .max(v3::distance(e.slip, point_state.anchor));
                        *next = PointState {
                            lambda_n: e.pressure,
                            lambda_t: e.traction,
                            ..*point_state
                        };
                    }
                    ContactStatus::Sliding => {
                        // Its traction is μ p whatever the penalty: only
                        // the pressure is augmented. Its tangential history
                        // stays the step's (moving its anchor to where it
                        // slid would put its trial traction at the old
                        // limit, below the new one, and the point would
                        // stick, slide and stick again in turn).
                        violation = violation.max(e.gap.abs());
                        *next = PointState {
                            lambda_n: e.pressure,
                            ..*point_state
                        };
                    }
                }
                changed += (next.lambda_n - point_state.lambda_n).abs()
                    + v3::distance(next.lambda_t, point_state.lambda_t);
                total += next.lambda_n.abs() + v3::norm(next.lambda_t);
            }
            if trace {
                eprintln!(
                    "contact trace: {} augmentation: violation {violation:.3e} (tolerance {:.3e}), multipliers changed {changed:.3e} of {total:.3e}",
                    input.label(),
                    self.gap_tolerance
                );
            }
            if violation <= self.gap_tolerance || changed <= 1e-6 * total {
                return Ok(iterations);
            }
            state.points = updated;
            solve(state, 0.0, RESIDUAL, &mut iterations, &mut kept)?;
        }
        Err(FeaError::Setup(format!(
            "the contact pressures did not settle in {} augmentations ({})",
            self.settings.max_augmentations,
            input.label()
        )))
    }

    /// A solver's refusal in words when the weak springs are off: a zero
    /// pivot then means a body that only contacts hold and they do not.
    fn floating(&self, error: FeaError, weak: f64) -> FeaError {
        match error {
            FeaError::Singular { .. } if weak == 0.0 && !self.points.is_empty() => floating_body(),
            other => other,
        }
    }

    /// The trace's line of a state on stderr: the points open, sticking and
    /// sliding, the largest pressure, the deepest penetration and the
    /// largest displacement.
    fn trace_state(&self, state: &State) {
        let mut counts = [0usize; 3];
        let (mut pressure, mut penetration) = (0.0f64, 0.0f64);
        for (point, point_state) in self.points.iter().zip(&state.points) {
            let e = evaluate(point, self.kinds[point.contact], point_state, &state.u, 0.0);
            counts[e.status.code() as usize] += 1;
            pressure = pressure.max(e.pressure);
            if e.status != ContactStatus::Open {
                penetration = penetration.max(-e.gap);
            }
        }
        let largest = state.u.iter().map(|u| v3::norm(*u)).fold(0.0, f64::max);
        eprintln!(
            "contact trace:   open {} sticking {} sliding {}, largest pressure {pressure:.4e}, penetration {penetration:.3e}, largest displacement {largest:.3e} (model {:.3e})",
            counts[0], counts[1], counts[2], self.size
        );
    }

    /// Every point's status at the state (without the weak springs).
    fn statuses(&self, state: &State) -> Vec<ContactStatus> {
        self.points
            .iter()
            .zip(&state.points)
            .map(|(point, point_state)| {
                evaluate(point, self.kinds[point.contact], point_state, &state.u, 0.0).status
            })
            .collect()
    }

    /// The trace's line of the points whose status an iteration changed:
    /// how many closed, opened, began to slide and stuck again.
    fn trace_changes(&self, before: &[ContactStatus], after: &[ContactStatus]) {
        let (mut closed, mut opened, mut slid, mut stuck) = (0, 0, 0, 0);
        for (b, a) in before.iter().zip(after) {
            match (b, a) {
                (ContactStatus::Open, ContactStatus::Open) => {}
                (ContactStatus::Open, _) => closed += 1,
                (_, ContactStatus::Open) => opened += 1,
                (ContactStatus::Sticking, ContactStatus::Sliding) => slid += 1,
                (ContactStatus::Sliding, ContactStatus::Sticking) => stuck += 1,
                _ => {}
            }
        }
        eprintln!(
            "contact trace:   changed: closed {closed} opened {opened} began to slide {slid} stuck {stuck}"
        );
    }

    /// Without the weak springs, a body its contacts do not hold moves
    /// without bound: its rounding-sized pivot gives displacements far
    /// larger than the model (a small-displacement analysis means nothing
    /// there anyway).
    fn check_held(&self, state: &State, weak: f64) -> Result<(), FeaError> {
        if weak > 0.0 || self.points.is_empty() {
            return Ok(());
        }
        let largest = state.u.iter().map(|u| v3::norm(*u)).fold(0.0, f64::max);
        if largest <= 10.0 * self.size {
            Ok(())
        } else {
            Err(floating_body())
        }
    }

    /// The contact forces on every node (the slave side pushed along the
    /// normal, the master side back), with the weak springs when `weak`.
    fn contact_forces_with(&self, state: &State, weak: f64) -> Vec<Vec3> {
        let mut forces = vec![[0.0; 3]; self.mesh.nodes.len()];
        for (point, point_state) in self.points.iter().zip(&state.points) {
            let e = evaluate(
                point,
                self.kinds[point.contact],
                point_state,
                &state.u,
                weak,
            );
            for (node, c) in point.nodes.iter().zip(point.coeffs.iter().copied()) {
                forces[*node] = v3::add_scaled(forces[*node], e.total, c * point.area);
            }
        }
        forces
    }

    fn contact_forces(&self, state: &State, weak: f64) -> Vec<Vec3> {
        self.contact_forces_with(state, weak)
    }

    /// The bolt connectors' forces on every node.
    fn connector_forces(&self, modes: &[BoltMode], state: &State) -> Vec<Vec3> {
        let mut forces = vec![[0.0; 3]; self.mesh.nodes.len()];
        for (bolt, connector) in self.connectors.iter().enumerate() {
            let Some(connector) = connector else { continue };
            let tension = connector_tension(connector, modes[bolt], &state.u);
            for (node, c) in connector.coupling() {
                forces[node] = v3::add_scaled(forces[node], c, -tension);
            }
        }
        forces
    }

    /// Each bolt's tension and shortening at `state`: a connector's from
    /// its spring, a body's from the generalised force on its shortening
    /// (the forces its upper part's section nodes carry along the axis).
    fn bolt_forces(
        &self,
        bolts: &[Bolt],
        modes: &[BoltMode],
        state: &State,
        external: &[Vec3],
        control: &Control,
    ) -> Result<Vec<BoltForce>, FeaError> {
        let mesh = self.mesh;
        let mut out = Vec::with_capacity(bolts.len());
        let contact = self.contact_forces(state, 0.0);
        let connector = self.connector_forces(modes, state);
        for (index, bolt) in bolts.iter().enumerate() {
            if let Some(c) = &self.connectors[index] {
                let tension = connector_tension(c, modes[index], &state.u);
                out.push(BoltForce {
                    bolt: bolt.name.clone(),
                    force: tension,
                    shortening: tension / c.stiffness - connector_elongation(c, &state.u),
                    length: Some(c.length),
                });
                continue;
            }
            let Some(cut) = &self.cuts[index] else {
                continue;
            };
            let upper: HashSet<usize> = cut.pairs.iter().map(|(u, _)| *u).collect();
            let mut internal: BTreeMap<usize, Vec3> = BTreeMap::new();
            for (number, tet) in mesh.elements.iter().enumerate() {
                if !tet.nodes.iter().any(|n| upper.contains(n)) {
                    continue;
                }
                if number % 256 == 0 {
                    control.check()?;
                }
                let mut k =
                    element::stiffness(&mesh.element_points(number), self.elastic[tet.body])
                        .ok_or_else(|| {
                            FeaError::InvalidMesh(format!("element {number} is flat"))
                        })?;
                self.checked.constraints.springs.add_to(number, &mut k);
                for (a, node) in tet.nodes.iter().enumerate() {
                    if !upper.contains(node) {
                        continue;
                    }
                    let mut force = [0.0; 3];
                    for (i, value) in force.iter_mut().enumerate() {
                        let row = &k[3 * a + i];
                        for (b, other) in tet.nodes.iter().enumerate() {
                            let ub = state.u[*other];
                            *value += row[3 * b] * ub[0]
                                + row[3 * b + 1] * ub[1]
                                + row[3 * b + 2] * ub[2];
                        }
                    }
                    let entry = internal.entry(*node).or_insert([0.0; 3]);
                    *entry = v3::add(*entry, force);
                }
            }
            let mut tension = 0.0;
            for (node, force) in internal {
                let net = v3::sub(
                    force,
                    v3::add(external[node], v3::add(contact[node], connector[node])),
                );
                tension -= v3::dot(cut.axis, net);
            }
            if let BoltMode::BodyForce(force) = modes[index] {
                tension = force;
            }
            out.push(BoltForce {
                bolt: bolt.name.clone(),
                force: tension,
                shortening: state.delta[index],
                length: None,
            });
        }
        Ok(out)
    }
}

/// The values at the contact sides' nodes and each contact's summary.
pub(crate) fn contact_values(
    points: &[Point],
    samples: &[Sample],
    states: &[PointState],
    u: &[Vec3],
    contacts: &[Contact],
) -> (Vec<ContactNode>, Vec<ContactSummary>) {
    // Per node: Σ w, Σ w p, Σ w g, Σ w |s|, the heaviest point's status.
    let mut sums: BTreeMap<usize, ([f64; 4], f64, ContactStatus)> = BTreeMap::new();
    let mut summaries: Vec<Option<ContactSummary>> = contacts
        .iter()
        .map(|c| {
            (!c.kind.is_bonded()).then(|| ContactSummary {
                contact: c.name.clone(),
                normal_force: 0.0,
                friction_force: 0.0,
                max_pressure: 0.0,
                max_penetration: 0.0,
                touching_area: 0.0,
                sliding_area: 0.0,
            })
        })
        .collect();
    let mut friction: Vec<Vec3> = vec![[0.0; 3]; contacts.len()];
    // Each point's values: pressure, gap, sliding, status.
    let mut at_points: Vec<([f64; 3], ContactStatus)> = Vec::with_capacity(points.len());
    for (point, point_state) in points.iter().zip(states) {
        let e = evaluate(point, contacts[point.contact].kind, point_state, u, 0.0);
        let sliding = v3::norm(e.slip);
        at_points.push(([e.pressure, e.gap, sliding], e.status));
        if let Some(summary) = summaries[point.contact].as_mut() {
            summary.normal_force += point.area * e.pressure;
            summary.max_pressure = summary.max_pressure.max(e.pressure);
            if e.status != ContactStatus::Open {
                summary.touching_area += point.area;
                summary.max_penetration = summary.max_penetration.max(-e.gap);
            }
            if e.status == ContactStatus::Sliding {
                summary.sliding_area += point.area;
            }
            friction[point.contact] =
                v3::add_scaled(friction[point.contact], e.traction, point.area);
        }
    }
    // The slave corners take their own values; the other nodes of the
    // triangles (the slave's mid nodes, the master's nodes) the values
    // interpolated linearly at the integration points around them.
    let mut own: BTreeMap<usize, usize> = BTreeMap::new();
    for (index, point) in points.iter().enumerate() {
        // A corner in two contacts shows the one that presses it more.
        let shown = own.entry(point.corner).or_insert(index);
        if at_points[index].0[0] > at_points[*shown].0[0] {
            *shown = index;
        }
    }
    for sample in samples {
        let mut values = [0.0; 3];
        let mut status = (0.0, ContactStatus::Open);
        for (corner, phi) in sample.corners.iter().zip(sample.phi) {
            let Some(index) = corner else { continue };
            let (point_values, point_status) = at_points[*index];
            for (value, v) in values.iter_mut().zip(point_values) {
                *value += phi * v;
            }
            if phi > status.0 {
                status = (phi, point_status);
            }
        }
        for (node, weight) in sample.nodes.iter().zip(sample.spread) {
            if weight <= 0.0 || own.contains_key(node) {
                continue;
            }
            let w = weight * sample.area;
            let entry = sums
                .entry(*node)
                .or_insert(([0.0; 4], -1.0, ContactStatus::Open));
            entry.0[0] += w;
            entry.0[1] += w * values[0];
            entry.0[2] += w * values[1];
            entry.0[3] += w * values[2];
            if w > entry.1 {
                entry.1 = w;
                entry.2 = status.1;
            }
        }
    }
    for (corner, index) in own {
        let (values, status) = at_points[index];
        sums.insert(
            corner,
            ([1.0, values[0], values[1], values[2]], 1.0, status),
        );
    }
    let nodes = sums
        .into_iter()
        .filter(|(_, (s, _, _))| s[0] > 0.0)
        .map(|(node, (s, _, status))| ContactNode {
            node,
            pressure: s[1] / s[0],
            gap: s[2] / s[0],
            sliding: s[3] / s[0],
            status,
        })
        .collect();
    let summaries = summaries
        .into_iter()
        .zip(friction)
        .filter_map(|(summary, force)| {
            summary.map(|mut s| {
                s.friction_force = v3::norm(force);
                s
            })
        })
        .collect();
    (nodes, summaries)
}

fn floating_body() -> FeaError {
    FeaError::Setup(
        "a body held only by its contacts is free to move: its contacts stay open, or a frictionless contact lets it slide; add a support, or a separating or friction contact"
            .to_string(),
    )
}

/// `from + alpha (to − from)`: a share of Newton's step from `from` to `to`.
fn blend(from: &[f64], to: &[f64], alpha: f64) -> Vec<f64> {
    if alpha == 1.0 {
        return to.to_vec();
    }
    from.iter()
        .zip(to)
        .map(|(a, b)| a + alpha * (b - a))
        .collect()
}

fn mat_vec(m: &[[f64; 3]; 3], v: Vec3) -> Vec3 {
    m.map(|row| v3::dot(row, v))
}

/// A connector's elongation (the second end's mean displacement less the
/// first's, along its axis).
fn connector_elongation(connector: &Connector, u: &[Vec3]) -> f64 {
    connector
        .coupling()
        .iter()
        .map(|(node, c)| v3::dot(*c, u[*node]))
        .sum()
}

fn connector_tension(connector: &Connector, mode: BoltMode, u: &[Vec3]) -> f64 {
    match mode {
        BoltMode::ConnectorForce(force) => force,
        BoltMode::ConnectorSpring(shortening) => {
            connector.stiffness * (connector_elongation(connector, u) + shortening)
        }
        _ => 0.0,
    }
}
