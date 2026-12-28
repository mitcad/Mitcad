// SPDX-License-Identifier: MIT
//! Modal analysis and linear buckling (mitcad#1335, section 8).
//!
//! - **Modal:** the generalised eigenproblem `K φ = ω² M φ` with the
//!   consistent mass matrix ([`crate::dynamics::mass`]); the N lowest
//!   modes or every mode in a frequency range, by shift-invert block
//!   Lanczos ([`crate::eigen`]). Free bodies are allowed: their rigid
//!   motions come out as modes of about 0 Hz and are marked. An optional
//!   prestress adds the geometric stiffness of a static load case
//!   (`K + K_G`), its pressures turning with the walls they press, and
//!   takes away what a rotation among its loads does to a mass that moves
//!   off its circle (`− ω² M` across the axis; the Coriolis force is left
//!   out).
//!   Results: the frequencies, the mode shapes, and per mode
//!   its participation factors and effective masses along and about the
//!   axes.
//! - **Linear buckling:** `(K + λ K_G) φ = 0` with the geometric stiffness
//!   of a static load case, the stiffness of its pressures that turn with
//!   the walls among it; the N load multipliers smallest in size and
//!   their buckling shapes. A negative multiplier means the structure
//!   buckles under the load reversed; it is marked.
//!
//! The mode count is verified by the Sturm sequence check (the negative
//! pivots of `K − λ M`, or of `K ± Λ K_G`), so a mode the Lanczos method
//! missed (a multiple eigenvalue beyond its block) is found by asking for
//! more, never silently left out. Both analyses need the direct solver.
//!
//! Bonded contacts tie their bodies as in the static analysis (the tied
//! nodes' degrees of freedom are their masters', `Cᵀ K C`, `Cᵀ M C` and
//! `Cᵀ K_G C`), and bodies bonded together are one rigid whole. Contacts
//! that open and slide have no linear modes and are refused.
//!
//! The supports are those of the static problem, held at zero (an
//! eigenvector is a free vibration or a buckling shape about the
//! supported state); prescribed displacements count only in the static
//! state of the prestress or the buckling load case.

use std::cell::{Cell, OnceCell};
use std::f64::consts::PI;
use std::sync::Arc;

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::{
    Slot, StaticResult, StaticSolution, element_slots, free_projector, numbered, project,
    to_node_bases,
};
use crate::applied::Applied;
use crate::constraints::{Constraints, NodeBasis};
use crate::contacts::{self, Ties};
use crate::control::{Control, Stage};
use crate::dynamics;
use crate::eigen::{self, LanczosSettings, RitzPair};
use crate::element;
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::loads;
use crate::material::Elastic;
use crate::mesh::Mesh;
use crate::point_mass::{Pencil, PointMasses, Turning};
use crate::pressure_stiffness;
use crate::rigid;
use crate::setup::{LoadCase, LoadKind, StaticProblem};
use crate::solver::{Method, SolverChoice, SolverSettings, SparseLdlt, SymbolicLdlt};
use crate::sparse::CsrMatrix;
use crate::tensor::SymTensor;

// The vibration response by the modes (mitcad#6433).
pub mod vibration;

/// Eigenvalues of the pencil with their vectors (free components).
type Pairs = Vec<(f64, Vec<f64>)>;

/// The most modes one analysis computes.
pub const MAX_MODES: usize = 200;

/// How far a buckling analysis looks for a multiplier in the direction of
/// the loads when every one it was asked for is of the loads reversed.
pub const BUCKLING_SEARCH: f64 = 100.0;

/// Which modes a modal analysis computes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ModeRequest {
    /// The N lowest (rigid-body modes of free bodies included).
    Lowest(usize),
    /// Every mode whose frequency (Hz) lies in the range.
    Range {
        /// The lowest frequency.
        min: f64,
        /// The highest frequency.
        max: f64,
    },
}

/// A modal analysis' settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ModalSettings {
    /// The modes wanted.
    pub modes: ModeRequest,
    /// The load case (an index into the problem's load cases, or the one
    /// case of every load when it has none) whose static stresses
    /// prestress the model; none: no prestress.
    pub prestress: Option<usize>,
}

/// A linear buckling analysis' settings.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BucklingSettings {
    /// How many load multipliers (smallest in size). When all of them are
    /// negative, the lowest positive one up to [`BUCKLING_SEARCH`] is added.
    pub modes: usize,
    /// The load case that buckles the model (an index as for
    /// [`ModalSettings::prestress`]).
    pub load_case: usize,
}

/// The bytes of a mode's strain and stress at an element's ten nodes.
pub(crate) const MODE_BYTES_PER_ELEMENT: usize = 2 * 10 * size_of::<SymTensor>();

/// The analysis an eigen solution comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EigenKind {
    /// Natural frequencies and mode shapes.
    Modal,
    /// Load multipliers and buckling shapes.
    Buckling,
}

/// One mode's values.
#[derive(Clone, Debug, PartialEq)]
pub struct ModeInfo {
    /// Modal: ω² (1/s² with millimetres, newtons and tonnes); buckling:
    /// the load multiplier λ.
    pub eigenvalue: f64,
    /// Modal: a rigid-body motion nothing holds (about 0 Hz). A held body
    /// that bounces on an elastic support without bending is not one.
    pub rigid: bool,
    /// Modal: the participation factors `Γ = φᵀ M r` of the
    /// mass-normalised mode for the unit translations along X, Y, Z and
    /// the unit rotations about X, Y, Z through the centre of mass.
    pub participation: [f64; 6],
    /// Modal: the effective masses `Γ²` (tonnes for translations,
    /// t·mm² for rotations).
    pub effective_mass: [f64; 6],
}

impl ModeInfo {
    /// The natural frequency in Hz (modal; 0 for a rigid or negative ω²).
    pub fn frequency(&self) -> f64 {
        self.eigenvalue.max(0.0).sqrt() / (2.0 * PI)
    }

    /// Buckling: the multiplier is negative, the model buckles under the
    /// load reversed.
    pub fn reversed(&self) -> bool {
        self.eigenvalue < 0.0
    }
}

/// What an eigen analysis found besides the shapes.
#[derive(Clone, Debug, PartialEq)]
pub struct EigenSummary {
    /// Modal or buckling.
    pub kind: EigenKind,
    /// The modes, modal by ascending frequency, buckling by ascending
    /// size of the multiplier.
    pub modes: Vec<ModeInfo>,
    /// The model's mass along X, Y, Z and its moments of inertia about X,
    /// Y, Z through the centre of mass: what the effective masses are
    /// measured against.
    pub total_mass: [f64; 6],
    /// The centre of mass.
    pub centre: Vec3,
    /// The prestress (modal) or the buckling load case, by name.
    pub load_case: Option<String>,
    /// Buckling: each body's largest von Mises stress under the load case
    /// (averaged at the nodes); empty for a modal analysis. The loads times
    /// `yield strength / stress` make the body yield there.
    pub stress: Vec<f64>,
}

impl EigenSummary {
    /// Buckling: every multiplier found is of the loads reversed, so that
    /// none lies in their direction up to [`BUCKLING_SEARCH`].
    pub fn only_reversed(&self) -> bool {
        self.kind == EigenKind::Buckling && self.modes.iter().all(ModeInfo::reversed)
    }
}

/// A solved modal or buckling analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct EigenSolution {
    /// The values.
    pub summary: EigenSummary,
    /// One case per mode, named "Mode 1", "Mode 2", ...: its shape scaled
    /// so that its largest displacement is 1 (its largest component
    /// positive), and the strains and stresses of that shape. No
    /// reactions.
    pub shapes: StaticSolution,
}

/// The name of mode `index` (from 0) as its case is named.
pub fn mode_name(index: usize) -> String {
    format!("Mode {}", index + 1)
}

/// Solves a modal analysis of `problem` (its supports; its loads only
/// through the prestress case).
pub fn solve_modal(
    problem: &StaticProblem,
    settings: &ModalSettings,
    solver: &SolverSettings,
    control: &Control,
) -> Result<EigenSolution, FeaError> {
    let Modes {
        model,
        system,
        masses,
        pairs,
        case_name,
        ..
    } = modes_of(problem, settings, false, solver, control)?;
    control.report(Stage::Recovery, 0.0);
    let measure = Participation::of(problem, &model, &masses, control)?;
    let mut modes = Vec::with_capacity(pairs.len());
    let mut shapes = Vec::with_capacity(pairs.len());
    // The free motions are the lowest modes, below a range that starts over
    // 0 Hz.
    let free_below = match settings.modes {
        ModeRequest::Range { min, .. } if min > 0.0 => (2.0 * PI * min).powi(2),
        _ => f64::INFINITY,
    };
    for (index, (lambda, vector)) in pairs.into_iter().enumerate() {
        // Mass-normalised: vᵀ M v = 1 in the free components, the held ones
        // zero.
        let phi = system.global(&vector);
        let (participation, rigid_fraction) = measure.of_mode(problem, &model, &phi);
        let rigid = index < model.free && lambda < free_below && rigid_fraction > 1.0 - 1e-3;
        modes.push(ModeInfo {
            eigenvalue: if rigid { lambda.max(0.0) } else { lambda },
            rigid,
            participation,
            effective_mass: participation.map(|g| g * g),
        });
        shapes.push(phi);
    }
    let shapes = shape_results(problem, &model, shapes, control)?;
    control.report(Stage::Recovery, 1.0);
    Ok(EigenSolution {
        summary: EigenSummary {
            kind: EigenKind::Modal,
            modes,
            total_mass: measure.total,
            centre: measure.centre,
            load_case: case_name,
            stress: Vec::new(),
        },
        shapes: StaticSolution {
            cases: shapes,
            method: Method::Direct,
            dofs: system.count,
            memory: system.memory.get(),
            // The eigen solver factorises directly, on the CPU.
            device: "CPU".to_owned(),
            gpu_full: None,
        },
    })
}

/// A modal analysis' modes on its equations, with what they were found in.
struct Modes {
    model: Model,
    system: System,
    /// The stiffness, with the prestress' part.
    stiffness: CsrMatrix,
    /// The mass without the point masses.
    mass: CsrMatrix,
    masses: PointMasses,
    /// By ascending eigenvalue, each vector of a mass-norm of 1.
    pairs: Pairs,
    /// The prestress by name.
    case_name: Option<String>,
}

/// The modes `settings` ask for; with `held` (a vibration study, which
/// keeps no mode's strains and stresses) a body that can still move freely
/// is refused by the motions it can make.
fn modes_of(
    problem: &StaticProblem,
    settings: &ModalSettings,
    held: bool,
    solver: &SolverSettings,
    control: &Control,
) -> Result<Modes, FeaError> {
    control.report(Stage::Check, 0.0);
    let model = Model::check(problem, true, settings.prestress)?;
    if held && !model.held() {
        let names: Vec<String> = problem.bodies.iter().map(|b| b.name.clone()).collect();
        rigid::check_joined(
            &problem.mesh,
            &model.constraints,
            &names,
            &model.ties.joined,
        )?;
    }
    if let ModeRequest::Lowest(count) = settings.modes
        && !(1..=MAX_MODES).contains(&count)
    {
        return Err(FeaError::Setup(format!(
            "a modal analysis computes 1 to {MAX_MODES} modes, not {count}"
        )));
    }
    if let ModeRequest::Range { min, max } = settings.modes
        && !(min.is_finite() && max.is_finite() && min >= 0.0 && max > min)
    {
        return Err(FeaError::Setup(
            "the frequency range needs a lowest frequency of 0 or more below its highest"
                .to_string(),
        ));
    }
    control.report(Stage::Check, 1.0);
    let system = System::of(problem, &model)?;
    let stiffness = system.assemble(&problem.mesh, control, &mut |index| {
        let points = problem.mesh.element_points(index);
        let mut k = element::stiffness(&points, model.elastic[problem.mesh.elements[index].body])
            .ok_or_else(|| flat(index))?;
        model.constraints.springs.add_to(index, &mut k);
        Ok(k)
    })?;
    let mass = system.assemble(&problem.mesh, control, &mut |index| {
        let points = problem.mesh.element_points(index);
        let density = model.density[problem.mesh.elements[index].body];
        dynamics::mass(&points, density)
            .map(|m| dynamics::expand(&m))
            .ok_or_else(|| flat(index))
    })?;
    // The point masses' part of it (mitcad#6151).
    let mut masses = PointMasses::of(&problem.mesh, &problem.loads, &|field| {
        system.on_equations(field)
    })?;
    let turning = settings
        .prestress
        .and_then(|case| Turning::of(&problem.loads, &model.cases[case].loads));
    if let Some(turning) = &turning {
        masses.soften(&problem.mesh, &problem.loads, turning, &|field| {
            system.on_equations(field)
        })?;
    }
    control.report(Stage::Assembly, 1.0);
    let block = model.block();
    let kept = if held { None } else { Some(&problem.mesh) };
    // A range's modes are counted first, with one factor at a time, and
    // checked again below.
    let (count, factors) = match settings.modes {
        ModeRequest::Lowest(count) => (count, 2),
        ModeRequest::Range { .. } => (1, 1),
    };
    system.check_memory(&stiffness.0, solver, block, (count, factors), kept)?;
    // K + K_G of the prestress, or K.
    let (stiffness, case_name) = match settings.prestress {
        Some(case) => {
            let state = system.static_state(problem, &model, &stiffness, case, control)?;
            let geometric = system.geometric(problem, &model, &state, case, control)?;
            let mut sum = stiffness.0.clone();
            add_scaled(&mut sum, &geometric, 1.0);
            if let Some(turning) = &turning {
                let (softening, _) = system.assemble(&problem.mesh, control, &mut |index| {
                    let points = problem.mesh.element_points(index);
                    let density = model.density[problem.mesh.elements[index].body];
                    dynamics::mass(&points, density)
                        .map(|m| turning.element(&m))
                        .ok_or_else(|| flat(index))
                })?;
                add_scaled(&mut sum, &softening, 1.0);
            }
            (sum, Some(model.cases[case].name.clone()))
        }
        None => (stiffness.0, None),
    };
    let mass = mass.0;
    // The size of the pencil's eigenvalues, for the shifts.
    let scale = {
        let k: f64 = stiffness.diagonal().iter().map(|x| x.abs()).sum();
        let m: f64 = mass.diagonal().iter().sum();
        if m > 0.0 { k / m } else { 1.0 }
    };
    let unstable = |e: FeaError| match (&e, &case_name) {
        (FeaError::Singular { .. }, Some(name)) if turning.is_some() => FeaError::Setup(format!(
            "the prestress of load case {name} reaches the model's buckling load or its critical speed: it has no stable state to vibrate about"
        )),
        (FeaError::Singular { .. }, Some(name)) => FeaError::Setup(format!(
            "the prestress of load case {name} reaches the model's buckling load: it has no stable state to vibrate about"
        )),
        _ => e,
    };
    let shifted = |shift: f64| {
        let mut a = stiffness.clone();
        add_scaled(&mut a, &mass, -shift);
        a
    };
    let times_mass = |x: &[f64]| {
        let mut y = mass_times(&mass, x);
        masses.add_product(x, &mut y);
        y
    };
    // The pencil at a shift with the point masses, and its negative
    // eigenvalues.
    let indefinite = |shift: f64| -> Result<(Pencil, usize), FeaError> {
        let (factor, negative) = system.factor_indefinite(&shifted(shift), control)?;
        let pencil = Pencil::new(factor, shift, &masses, control)?;
        let negative = pencil.negative(negative);
        Ok((pencil, negative))
    };
    // The pencil at a shift that no eigenvalue may lie below.
    let definite = |shift: f64| -> Result<Pencil, FeaError> {
        let factor = system.factor(&shifted(shift), control)?;
        let pencil = Pencil::new(factor, shift, &masses, control)?;
        if pencil.negative(0) > 0 {
            return Err(FeaError::Singular {
                node: 0,
                component: 0,
            });
        }
        Ok(pencil)
    };
    // How many eigenvalues lie below λ: the negative pivots of K − λ M
    // (a shift on an eigenvalue moved a little).
    let count_below = |lambda: f64| -> Result<usize, FeaError> {
        if lambda <= 0.0 && model.held() {
            return Ok(0);
        }
        let mut shift = lambda;
        for _ in 0..4 {
            match indefinite(shift) {
                Ok((_, negative)) => return Ok(negative),
                Err(FeaError::Singular { .. }) => shift += 1e-7 * shift.abs().max(1e-9 * scale),
                Err(e) => return Err(e),
            }
        }
        Err(FeaError::Setup(
            "the check that no mode was missed met an exact natural frequency: ask for another number of modes".to_string(),
        ))
    };
    let n = system.count;
    let mut eigenpairs: Pairs = match settings.modes {
        ModeRequest::Lowest(wanted) => {
            // Shift-invert about σ ≤ 0: the lowest modes are the largest θ.
            let shift = if model.held() { 0.0 } else { -1e-9 * scale };
            let factor = definite(shift).map_err(unstable)?;
            let mut run = |count: usize| -> Result<Pairs, FeaError> {
                let lanczos = LanczosSettings::new(count, block);
                let pairs = eigen::largest(
                    n,
                    &lanczos,
                    &mut |x: &[f64]| factor.solve(&times_mass(x), control),
                    &times_mass,
                    control,
                )?;
                Ok(pairs
                    .into_iter()
                    .map(|RitzPair { value, vector }| (shift + 1.0 / value, vector))
                    .collect())
            };
            lowest_checked(
                wanted.min(n),
                &mut run,
                &|value: f64| value,
                &count_below,
                scale,
            )?
        }
        ModeRequest::Range { min, max } => {
            // A prestress past the buckling load leaves modes that grow
            // instead of vibrating: refused, since the count below would
            // take them for modes under the range.
            if case_name.is_some() {
                definite(0.0).map_err(unstable)?;
            }
            let low = (2.0 * PI * min).powi(2);
            let high = (2.0 * PI * max).powi(2);
            let below_high = count_below(high)?;
            let below_low = if min > 0.0 { count_below(low)? } else { 0 };
            let count = below_high.saturating_sub(below_low);
            if count > MAX_MODES {
                return Err(FeaError::Setup(format!(
                    "the frequency range holds {count} modes, more than the {MAX_MODES} computed: narrow the range"
                )));
            }
            if count == 0 {
                Vec::new()
            } else {
                system.check_memory(&stiffness, solver, block, (count, 1), kept)?;
                let mut centre = 0.5 * (low + high);
                let mut factored = None;
                for _ in 0..4 {
                    match indefinite(centre) {
                        Ok((factor, _)) => {
                            factored = Some(factor);
                            break;
                        }
                        Err(FeaError::Singular { .. }) => centre += 1e-7 * (high - low),
                        Err(e) => return Err(unstable(e)),
                    }
                }
                let factor = factored.ok_or_else(|| {
                    FeaError::Setup("the middle of the frequency range is a natural frequency: change the range a little".to_string())
                })?;
                let lanczos = LanczosSettings::new(count, block);
                let pairs = eigen::largest(
                    n,
                    &lanczos,
                    &mut |x: &[f64]| factor.solve(&times_mass(x), control),
                    &times_mass,
                    control,
                )?;
                let tolerance = 1e-8 * high;
                let mut found: Pairs = pairs
                    .into_iter()
                    .map(|RitzPair { value, vector }| (centre + 1.0 / value, vector))
                    .filter(|(lambda, _)| *lambda >= low - tolerance && *lambda <= high + tolerance)
                    .collect();
                if found.len() < count {
                    return Err(FeaError::EigenNotConverged {
                        found: found.len(),
                        wanted: count,
                    });
                }
                found.sort_by(|a, b| a.0.total_cmp(&b.0));
                found
            }
        }
    };
    eigenpairs.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(Modes {
        model,
        system,
        stiffness,
        mass,
        masses,
        pairs: eigenpairs,
        case_name,
    })
}

/// Solves a linear buckling analysis of `problem` under load case
/// `settings.load_case`.
pub fn solve_buckling(
    problem: &StaticProblem,
    settings: &BucklingSettings,
    solver: &SolverSettings,
    control: &Control,
) -> Result<EigenSolution, FeaError> {
    control.report(Stage::Check, 0.0);
    let model = Model::check(problem, false, Some(settings.load_case))?;
    if !(1..=MAX_MODES).contains(&settings.modes) {
        return Err(FeaError::Setup(format!(
            "a buckling analysis computes 1 to {MAX_MODES} load multipliers, not {}",
            settings.modes
        )));
    }
    control.report(Stage::Check, 1.0);
    let system = System::of(problem, &model)?;
    let stiffness = system.assemble(&problem.mesh, control, &mut |index| {
        let points = problem.mesh.element_points(index);
        let mut k = element::stiffness(&points, model.elastic[problem.mesh.elements[index].body])
            .ok_or_else(|| flat(index))?;
        model.constraints.springs.add_to(index, &mut k);
        Ok(k)
    })?;
    control.report(Stage::Assembly, 1.0);
    let block = model.block();
    system.check_memory(
        &stiffness.0,
        solver,
        block,
        (settings.modes, 2),
        Some(&problem.mesh),
    )?;
    let case = settings.load_case;
    let case_name = model.cases[case].name.clone();
    let factor = system.factor(&stiffness.0, control)?;
    let state = system.static_state_with(problem, &model, &stiffness, &factor, case, control)?;
    if state.iter().all(|u| v3::norm(*u) == 0.0) {
        return Err(FeaError::Setup(format!(
            "load case {case_name} loads nothing: there is nothing to buckle"
        )));
    }
    let geometric = system.geometric(problem, &model, &state, case, control)?;
    let stress = largest_stress(problem, &model, state)?;
    let k = &stiffness.0;
    let n = system.count;
    // K φ = −λ K_G φ ⇔ K⁻¹ K_G φ = μ φ with μ = −1/λ, self-adjoint in K's
    // inner product; the largest |μ| are the smallest |λ|.
    let mut run = |count: usize| -> Result<Pairs, FeaError> {
        let lanczos = LanczosSettings::new(count, block);
        let pairs = eigen::largest(
            n,
            &lanczos,
            &mut |x: &[f64]| factor.solve(&mass_times(&geometric, x), control),
            &|x: &[f64]| mass_times(k, x),
            control,
        )?;
        let largest = pairs.iter().map(|p| p.value.abs()).fold(0.0, f64::max);
        Ok(pairs
            .into_iter()
            .filter(|p| p.value.abs() > 1e-12 * largest)
            .map(|RitzPair { value, vector }| (-1.0 / value, vector))
            .collect())
    };
    // How many multipliers lie between 0 and Λ (of either sign): the
    // negative pivots of K + Λ K_G.
    let count_to = |limit: f64| -> Result<usize, FeaError> {
        let mut t = limit;
        for _ in 0..4 {
            let mut a = k.clone();
            add_scaled(&mut a, &geometric, t);
            match system.factor_indefinite(&a, control) {
                Ok((_, negative)) => return Ok(negative),
                Err(FeaError::Singular { .. }) => t *= 1.0 + 1e-7,
                Err(e) => return Err(e),
            }
        }
        Err(FeaError::Setup("the check that no buckling load was missed met an exact buckling load: ask for another number of modes".to_string()))
    };
    // How many are smaller in size than Λ.
    let count_below =
        |limit: f64| -> Result<usize, FeaError> { Ok(count_to(limit)? + count_to(-limit)?) };
    let mut found = lowest_checked(
        settings.modes.min(n),
        &mut run,
        &|value: f64| value.abs(),
        &count_below,
        0.0,
    )?;
    if found.is_empty() {
        return Err(FeaError::Setup(format!(
            "load case {case_name} stresses nothing that can buckle"
        )));
    }
    // Members in tension can fill the list with reversed multipliers; the
    // one the loads themselves reach first is then looked for on its own.
    let last = found.iter().map(|pair| pair.0.abs()).fold(0.0, f64::max);
    if found.iter().all(|pair| pair.0 < 0.0)
        && last < BUCKLING_SEARCH
        && count_to(BUCKLING_SEARCH)? > 0
    {
        let (mut low, mut high) = (last, BUCKLING_SEARCH);
        while high > 1.2 * low {
            let middle = (low * high).sqrt();
            if count_to(middle)? > 0 {
                high = middle;
            } else {
                low = middle;
            }
        }
        // (K + σ K_G)⁻¹ K φ = θ φ with θ = λ / (λ − σ): none lies between 0
        // and σ, so the largest θ is of the lowest λ above it.
        let pair = {
            let mut a = k.clone();
            add_scaled(&mut a, &geometric, low);
            let near = system.factor(&a, control)?;
            eigen::largest(
                n,
                &LanczosSettings::new(1, block),
                &mut |x: &[f64]| near.solve(&mass_times(k, x), control),
                &|x: &[f64]| mass_times(k, x),
                control,
            )?
            .into_iter()
            .next()
            .filter(|pair| pair.value > 1.0)
            .map(|RitzPair { value, vector }| (low * value / (value - 1.0), vector))
        };
        match pair {
            Some(pair) if count_to(pair.0 * (1.0 - 1e-6))? == 0 => found.push(pair),
            _ => {
                return Err(FeaError::EigenNotConverged {
                    found: found.len(),
                    wanted: found.len() + 1,
                });
            }
        }
    }
    control.report(Stage::Recovery, 0.0);
    let mut modes = Vec::with_capacity(found.len());
    let mut shapes = Vec::with_capacity(found.len());
    for (lambda, vector) in found {
        modes.push(ModeInfo {
            eigenvalue: lambda,
            rigid: false,
            participation: [0.0; 6],
            effective_mass: [0.0; 6],
        });
        shapes.push(system.global(&vector));
    }
    let shapes = shape_results(problem, &model, shapes, control)?;
    control.report(Stage::Recovery, 1.0);
    Ok(EigenSolution {
        summary: EigenSummary {
            kind: EigenKind::Buckling,
            modes,
            total_mass: [0.0; 6],
            centre: [0.0; 3],
            load_case: Some(case_name),
            stress,
        },
        shapes: StaticSolution {
            cases: shapes,
            method: Method::Direct,
            dofs: n,
            memory: system.memory.get(),
            device: "CPU".to_owned(),
            gpu_full: None,
        },
    })
}

fn flat(index: usize) -> FeaError {
    FeaError::InvalidMesh(format!("element {index} is flat"))
}

/// The `wanted` eigenpairs smallest by `size`, the count verified by the
/// Sturm check `count_below`: when it finds more below the last one than
/// were found, more are asked for. `floor` keeps the check's limit above
/// zero when every mode found is a rigid one.
fn lowest_checked(
    wanted: usize,
    run: &mut dyn FnMut(usize) -> Result<Pairs, FeaError>,
    size: &dyn Fn(f64) -> f64,
    count_below: &dyn Fn(f64) -> Result<usize, FeaError>,
    floor: f64,
) -> Result<Pairs, FeaError> {
    if wanted == 0 {
        return Ok(Vec::new());
    }
    let mut asked = wanted;
    for _attempt in 0..6 {
        let mut pairs = run(asked)?;
        pairs.sort_by(|a, b| size(a.0).total_cmp(&size(b.0)));
        if pairs.len() < wanted {
            // Fewer unknowns than modes asked for: every one found.
            return Ok(pairs);
        }
        let last = size(pairs[wanted - 1].0);
        let limit = last + 1e-6 * last.abs() + 1e-10 * floor;
        let below = count_below(limit)?;
        let found_below = pairs.iter().filter(|p| size(p.0) < limit).count();
        if below <= found_below {
            pairs.truncate(wanted);
            return Ok(pairs);
        }
        asked = below.max(asked + 1);
        if asked > 2 * MAX_MODES {
            break;
        }
    }
    Err(FeaError::EigenNotConverged { found: 0, wanted })
}

/// `y = A x`.
fn mass_times(a: &CsrMatrix, x: &[f64]) -> Vec<f64> {
    let mut y = vec![0.0; a.n];
    a.mul(x, &mut y);
    y
}

/// `a += factor · b` (the same pattern).
fn add_scaled(a: &mut CsrMatrix, b: &CsrMatrix, factor: f64) {
    for (x, y) in a.vals.iter_mut().zip(&b.vals) {
        *x += factor * y;
    }
}

/// What the check gives: the elastic constants and densities per body,
/// the supports' constraints, the bonded contacts' ties, the load cases,
/// how many rigid motions nothing holds.
struct Model {
    elastic: Vec<Elastic>,
    density: Vec<f64>,
    constraints: Constraints,
    ties: Ties,
    /// Each body's rigid whole (the bodies bonded together are one).
    whole: Vec<usize>,
    /// How many wholes there are.
    wholes: usize,
    cases: Vec<LoadCase>,
    /// The rigid motions the supports leave free (0: every body is held).
    free: usize,
}

impl Model {
    /// The pre-check of an eigen analysis: the mesh, every body's elastic
    /// values (and density when `mass` is needed), the supports, the load
    /// case `case` if one is named. Free bodies are allowed for a modal
    /// analysis without prestress; anything with a static state needs
    /// every body held.
    fn check(problem: &StaticProblem, mass: bool, case: Option<usize>) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        mesh.validate(problem.bodies.len())?;
        let mut elastic = Vec::with_capacity(problem.bodies.len());
        let mut density = Vec::with_capacity(problem.bodies.len());
        for body in &problem.bodies {
            let material = problem
                .materials
                .get(body.material)
                .ok_or_else(|| FeaError::Material(format!("body {} has no material", body.name)))?;
            elastic.push(material.elastic()?);
            density.push(if mass {
                let rho = material.required_density()?;
                if rho <= 0.0 {
                    return Err(FeaError::Material(format!(
                        "density of {} must be positive for a modal analysis",
                        material.name
                    )));
                }
                rho
            } else {
                material.density.unwrap_or(0.0)
            });
        }
        let cases = if problem.load_cases.is_empty() {
            vec![LoadCase {
                name: "Load case 1".to_string(),
                loads: (0..problem.loads.len()).map(|load| (load, 1.0)).collect(),
            }]
        } else {
            problem.load_cases.clone()
        };
        if let Some(case) = case {
            let Some(chosen) = cases.get(case) else {
                return Err(FeaError::Setup(
                    "the load case asked for is not one of the study's load cases".to_string(),
                ));
            };
            if let Some((load, _)) = chosen
                .loads
                .iter()
                .find(|(load, _)| *load >= problem.loads.len())
            {
                return Err(FeaError::Setup(format!(
                    "load case {} names load {load} of {}",
                    chosen.name,
                    problem.loads.len()
                )));
            }
            let on_mass = chosen
                .loads
                .iter()
                .any(|(load, _)| problem.loads[*load].kind.on_mass());
            if on_mass {
                for body in &problem.bodies {
                    problem.materials[body.material].required_density()?;
                }
            }
        }
        crate::point_mass::check(&problem.loads)?;
        if let Some(contact) = problem.contacts.iter().find(|c| !c.kind.is_bonded()) {
            return Err(FeaError::Setup(format!(
                "contact {} opens and slides: a modal or buckling analysis takes bonded contacts only",
                contact.name
            )));
        }
        let constraints = Constraints::build(mesh, &problem.supports)?;
        let ties = contacts::tie(mesh, &problem.contacts, &constraints)?;
        let names: Vec<String> = problem
            .bodies
            .iter()
            .map(|body| body.name.clone())
            .collect();
        let first = rigid::first_joined(names.len(), &ties.joined);
        let mut whole = vec![0; first.len()];
        let mut wholes = 0;
        for (body, &first) in first.iter().enumerate() {
            whole[body] = if first == body {
                wholes += 1;
                wholes - 1
            } else {
                whole[first]
            };
        }
        let free = match rigid::check_joined(mesh, &constraints, &names, &ties.joined) {
            Ok(()) => 0,
            // A modal analysis without a static state allows free bodies.
            Err(FeaError::Unconstrained { .. }) if mass && case.is_none() => {
                rigid::free_count(mesh, &constraints, names.len(), &ties.joined)
            }
            Err(e) => return Err(e),
        };
        Ok(Self {
            elastic,
            density,
            constraints,
            ties,
            whole,
            wholes,
            cases,
            free,
        })
    }

    /// Whether every body is held.
    fn held(&self) -> bool {
        self.free == 0
    }

    /// The Lanczos block: room for every free body's six rigid motions
    /// (bodies bonded together have them as one), else for a triple
    /// eigenvalue.
    fn block(&self) -> usize {
        if self.held() {
            3
        } else {
            (6 * self.wholes + 2).min(26)
        }
    }
}

/// The equations of the free components in the nodes' bases (a node a
/// bonded contact ties has none of its own) and the matrices' pattern.
struct System {
    bases: Vec<NodeBasis>,
    ties: Ties,
    equations: Vec<[Option<usize>; 3]>,
    count: usize,
    owner: Vec<(usize, usize)>,
    pattern: CsrMatrix,
    memory: Cell<u64>,
    /// The direct factorisation's symbolic analysis of `pattern`, shared
    /// by every matrix factorised (they all have that pattern).
    analysed: OnceCell<Arc<SymbolicLdlt>>,
}

impl System {
    fn of(problem: &StaticProblem, model: &Model) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        let (constraints, ties) = (&model.constraints, &model.ties);
        let (equations, count) = numbered(constraints, ties);
        if count == 0 {
            return Err(FeaError::Setup(
                "the supports hold every node: nothing is left to move".to_string(),
            ));
        }
        let mut owner = vec![(0, 0); count];
        for (node, numbers) in equations.iter().enumerate() {
            for (component, number) in numbers.iter().enumerate() {
                if let Some(number) = number {
                    owner[*number] = (node, component);
                }
            }
        }
        let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); mesh.nodes.len()];
        let mut independent: Vec<usize> = Vec::with_capacity(64);
        for element in &mesh.elements {
            if element.nodes.iter().any(|&node| ties.is_tied(node)) {
                // A tied node stands for the nodes it is tied to.
                independent.clear();
                for &node in &element.nodes {
                    independent.extend(ties.expand(node).map(|(m, _)| m));
                }
                independent.sort_unstable();
                independent.dedup();
                for &a in &independent {
                    neighbours[a].extend_from_slice(&independent);
                }
            } else {
                for &a in &element.nodes {
                    neighbours[a].extend_from_slice(&element.nodes);
                }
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
            bases: constraints.bases.clone(),
            ties: ties.clone(),
            equations,
            count,
            owner,
            pattern: CsrMatrix::from_pattern(rows),
            memory: Cell::new(0),
            analysed: OnceCell::new(),
        })
    }

    /// The element matrices assembled in the nodes' bases: the matrix of
    /// the free components and the right-hand side the prescribed
    /// components' values give (`−K_fp u_p`).
    fn assemble(
        &self,
        mesh: &Mesh,
        control: &Control,
        element: &mut dyn FnMut(usize) -> Result<[[f64; 30]; 30], FeaError>,
    ) -> Result<(CsrMatrix, Vec<f64>), FeaError> {
        let mut matrix = self.pattern.clone();
        let mut prescribed = vec![0.0; self.count];
        let report_every = (mesh.elements.len() / 100).max(1);
        let mut slots: [Vec<(Slot, f64)>; 30] = std::array::from_fn(|_| Vec::new());
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % report_every == 0 {
                control.check()?;
                control.report(Stage::Assembly, index as f64 / mesh.elements.len() as f64);
            }
            let mut k = element(index)?;
            if tet.nodes.iter().any(|&node| self.ties.is_tied(node)) {
                // Through the tied nodes' masters: Cᵀ K C.
                element_slots(
                    &tet.nodes,
                    &self.bases,
                    &self.equations,
                    &self.ties,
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
                                        prescribed[row] -= kab * cb * value;
                                    }
                                }
                            }
                        }
                    }
                }
                continue;
            }
            to_node_bases(&mut k, &tet.nodes.map(|node| &self.bases[node]));
            for a in 0..30 {
                let Some(row) = self.equations[tet.nodes[a / 3]][a % 3] else {
                    continue;
                };
                for b in 0..30 {
                    let node_b = tet.nodes[b / 3];
                    match self.equations[node_b][b % 3] {
                        Some(col) => matrix.add(row, col, k[a][b]),
                        None => prescribed[row] -= k[a][b] * self.bases[node_b].values[b % 3],
                    }
                }
            }
        }
        Ok((matrix, prescribed))
    }

    /// Refuses a model whose factors (`modes`: how many modes and how many
    /// factors at a time) and Lanczos basis, or the modes' results on the
    /// mesh `kept`, do not fit in the memory allowed, and the iterative
    /// solver (eigen analyses need the direct one).
    fn check_memory(
        &self,
        stiffness: &CsrMatrix,
        solver: &SolverSettings,
        block: usize,
        (count, factors): (usize, u64),
        kept: Option<&Mesh>,
    ) -> Result<(), FeaError> {
        if solver.choice == SolverChoice::Iterative {
            return Err(FeaError::Setup(
                "modal and buckling analyses need the direct solver; the iterative one cannot be chosen for them"
                    .to_string(),
            ));
        }
        let symbolic = self.symbolic()?;
        let lanczos = LanczosSettings::new(count.min(MAX_MODES), block);
        let vectors = (lanczos.basis_size(self.count) + block) as u64;
        // Two factors (the shift-invert one stays while the Sturm sequence
        // check factorises another), the basis and its B-products, the
        // matrices.
        let matrices = 3 * stiffness.nnz() as u64 * 16;
        let iteration =
            factors * symbolic.factor_memory() + 2 * vectors * self.count as u64 * 8 + matrices;
        // Afterwards every mode's vector, displacements, strains and
        // stresses.
        let results = kept.map_or(0, |mesh| {
            let mode = self.count * 8
                + mesh.nodes.len() * size_of::<Vec3>()
                + mesh.elements.len() * MODE_BYTES_PER_ELEMENT;
            matrices + count as u64 * mode as u64
        });
        let needed = iteration.max(results);
        self.memory.set(needed);
        if needed > solver.memory_limit {
            return Err(FeaError::TooLarge {
                dofs: self.count,
                needed,
                limit: solver.memory_limit,
            });
        }
        Ok(())
    }

    /// A nodal field's part on each equation: a tied node's goes to the
    /// nodes it is tied to (its part along held directions to its support).
    fn on_equations(&self, field: &[Vec3]) -> Vec<f64> {
        let mut out = vec![0.0; self.count];
        for (node, value) in field.iter().enumerate() {
            let value = if self.ties.is_tied(node) {
                project(&free_projector(&self.bases[node]), *value)
            } else {
                *value
            };
            for (m, weight) in self.ties.expand(node) {
                let local = self.bases[m].to_local(v3::scale(value, weight));
                for (component, number) in self.equations[m].iter().enumerate() {
                    if let Some(number) = number {
                        out[*number] += local[component];
                    }
                }
            }
        }
        out
    }

    fn name(&self) -> impl Fn(usize) -> (usize, usize) + '_ {
        |number| self.owner[number]
    }

    /// The symbolic analysis of the matrices' pattern, made once.
    fn symbolic(&self) -> Result<Arc<SymbolicLdlt>, FeaError> {
        if let Some(symbolic) = self.analysed.get() {
            return Ok(symbolic.clone());
        }
        let symbolic = Arc::new(SymbolicLdlt::analyse(&self.pattern)?);
        Ok(self.analysed.get_or_init(|| symbolic).clone())
    }

    /// The direct factor of a positive definite matrix.
    fn factor(&self, a: &CsrMatrix, control: &Control) -> Result<SparseLdlt, FeaError> {
        control.report(Stage::Factorisation, 0.0);
        let factor = SparseLdlt::factor(a, self.symbolic()?, control, &self.name())?;
        control.report(Stage::Factorisation, 1.0);
        Ok(factor)
    }

    /// The direct factor of a symmetric matrix and its negative pivots.
    fn factor_indefinite(
        &self,
        a: &CsrMatrix,
        control: &Control,
    ) -> Result<(SparseLdlt, usize), FeaError> {
        SparseLdlt::factor_indefinite(a, self.symbolic()?, control, &self.name())
    }

    /// The global displacement of every node from the free components
    /// (prescribed ones zero).
    fn global(&self, x: &[f64]) -> Vec<Vec3> {
        self.global_with(x, false)
    }

    fn global_with(&self, x: &[f64], prescribed: bool) -> Vec<Vec3> {
        let mut displacement: Vec<Vec3> = self
            .bases
            .iter()
            .zip(&self.equations)
            .map(|(basis, numbers)| {
                let mut local = [0.0; 3];
                for component in 0..3 {
                    local[component] = match numbers[component] {
                        Some(number) => x[number],
                        None if prescribed => basis.values[component],
                        None => 0.0,
                    };
                }
                basis.to_global(local)
            })
            .collect();
        // The tied nodes follow the nodes they are tied to.
        for (node, parts) in self.ties.parts.iter().enumerate() {
            let Some(parts) = parts else {
                continue;
            };
            let basis = &self.bases[node];
            let mut follows = [0.0; 3];
            for &(m, weight) in parts {
                follows = v3::add_scaled(follows, displacement[m], weight);
            }
            let mut u = project(&free_projector(basis), follows);
            if prescribed {
                for k in 0..basis.fixed {
                    u = v3::add_scaled(u, basis.axes[k], basis.values[k]);
                }
            }
            displacement[node] = u;
        }
        displacement
    }

    /// The static displacement of load case `case` (factorising K).
    fn static_state(
        &self,
        problem: &StaticProblem,
        model: &Model,
        stiffness: &(CsrMatrix, Vec<f64>),
        case: usize,
        control: &Control,
    ) -> Result<Vec<Vec3>, FeaError> {
        let factor = self.factor(&stiffness.0, control)?;
        self.static_state_with(problem, model, stiffness, &factor, case, control)
    }

    /// The static displacement of load case `case` with K's factor.
    fn static_state_with(
        &self,
        problem: &StaticProblem,
        model: &Model,
        stiffness: &(CsrMatrix, Vec<f64>),
        factor: &SparseLdlt,
        case: usize,
        control: &Control,
    ) -> Result<Vec<Vec3>, FeaError> {
        let mesh = &problem.mesh;
        let density =
            |body: usize| problem.materials[problem.bodies[body].material].required_density();
        let mut forces = vec![[0.0; 3]; mesh.nodes.len()];
        for (load, factor) in &model.cases[case].loads {
            let nodal = loads::forces_of(mesh, &problem.loads, *load, &density)?;
            for (sum, force) in forces.iter_mut().zip(nodal) {
                *sum = v3::add_scaled(*sum, force, *factor);
            }
        }
        let mut right = stiffness.1.clone();
        for (value, force) in right.iter_mut().zip(self.on_equations(&forces)) {
            *value += force;
        }
        control.report(Stage::Solve, 0.0);
        let x = factor.solve(&right, control)?;
        Ok(self.global_with(&x, true))
    }

    /// The geometric stiffness of the static state `state` of load case
    /// `case`, with that of its pressures, which turn with the walls.
    fn geometric(
        &self,
        problem: &StaticProblem,
        model: &Model,
        state: &[Vec3],
        case: usize,
        control: &Control,
    ) -> Result<CsrMatrix, FeaError> {
        let mesh = &problem.mesh;
        let pressed = pressure_stiffness::of_loads(mesh, &problem.loads, &model.cases[case].loads)?;
        let (matrix, _) = self.assemble(mesh, control, &mut |index| {
            let tet = &mesh.elements[index];
            let points = mesh.element_points(index);
            let u = tet.nodes.map(|node| state[node]);
            let mut k = dynamics::geometric_stiffness(&points, &u, model.elastic[tet.body])
                .map(|g| dynamics::expand(&g))
                .ok_or_else(|| flat(index))?;
            if let Some(own) = pressed.get(&index) {
                for (row, add) in k.iter_mut().zip(own.iter()) {
                    for (value, add) in row.iter_mut().zip(add) {
                        *value += add;
                    }
                }
            }
            Ok(k)
        })?;
        Ok(matrix)
    }
}

/// The rigid motions' masses: per body (bodies bonded together count as
/// one, `Model::whole`) the 6×6 matrix `Rᵀ M R` of the unit
/// translations and rotations about the centre of mass, and the model's.
struct Participation {
    centre: Vec3,
    total: [f64; 6],
    bodies: Vec<[f64; 36]>,
    /// The point masses' part (mitcad#6151), when there are any.
    points: Option<PointParticipation>,
}

/// The point masses' part of the rigid motions' masses (mitcad#6151). A
/// mass fastened to several bodies moves with all of them, so the rigid
/// motions of the bodies are then measured together.
struct PointParticipation {
    /// Each row of the masses over the mesh's nodes.
    fields: Vec<Vec<Vec3>>,
    /// Each row along every body's six rigid motions.
    along: Vec<Vec<f64>>,
    /// The eigenvalues and eigenvectors of `Rᵀ M R` over all the bodies'
    /// rigid motions.
    eigen: (Vec<f64>, Vec<Vec<f64>>),
}

/// The six unit rigid motions at `x` about `centre`.
fn rigid_motions(x: Vec3, centre: Vec3) -> [Vec3; 6] {
    let r = v3::sub(x, centre);
    [
        [1.0, 0.0, 0.0],
        [0.0, 1.0, 0.0],
        [0.0, 0.0, 1.0],
        v3::cross([1.0, 0.0, 0.0], r),
        v3::cross([0.0, 1.0, 0.0], r),
        v3::cross([0.0, 0.0, 1.0], r),
    ]
}

impl PointParticipation {
    fn of(
        problem: &StaticProblem,
        model: &Model,
        masses: &PointMasses,
        centre: Vec3,
        bodies: &[[f64; 36]],
    ) -> Self {
        let mesh = &problem.mesh;
        let n = 6 * bodies.len();
        let node_bodies = mesh.node_bodies();
        let along: Vec<Vec<f64>> = masses
            .fields
            .iter()
            .map(|field| {
                let mut out = vec![0.0; n];
                for (node, value) in field.iter().enumerate() {
                    if *value == [0.0; 3] {
                        continue;
                    }
                    let motions = rigid_motions(mesh.nodes[node], centre);
                    for (d, motion) in motions.iter().enumerate() {
                        out[6 * model.whole[node_bodies[node]] + d] += v3::dot(*value, *motion);
                    }
                }
                out
            })
            .collect();
        let mut gram = vec![0.0; n * n];
        for (b, own) in bodies.iter().enumerate() {
            for d in 0..6 {
                for e in 0..6 {
                    gram[(6 * b + d) * n + 6 * b + e] = own[d * 6 + e];
                }
            }
        }
        for row in &along {
            for i in 0..n {
                for j in 0..n {
                    gram[i * n + j] += row[i] * row[j];
                }
            }
        }
        Self {
            fields: masses.fields.clone(),
            along,
            eigen: symmetric_eigen(&gram, n),
        }
    }

    /// A row along the whole model's rigid motion `d`.
    fn whole(row: &[f64], d: usize) -> f64 {
        row.iter().skip(d).step_by(6).sum()
    }
}

impl Participation {
    fn of(
        problem: &StaticProblem,
        model: &Model,
        masses: &PointMasses,
        control: &Control,
    ) -> Result<Self, FeaError> {
        let mesh = &problem.mesh;
        let mut mass = 0.0;
        let mut moment = [0.0; 3];
        for (index, tet) in mesh.elements.iter().enumerate() {
            let points = mesh.element_points(index);
            let m = dynamics::mass(&points, model.density[tet.body]).ok_or_else(|| flat(index))?;
            for b in 0..10 {
                let column: f64 = (0..10).map(|a| m[a][b]).sum();
                mass += column;
                moment = v3::add_scaled(moment, points[b], column);
            }
        }
        for load in &problem.loads {
            if let LoadKind::PointMass {
                point, mass: own, ..
            } = &load.kind
            {
                mass += own;
                moment = v3::add_scaled(moment, *point, *own);
            }
        }
        let centre = if mass > 0.0 {
            v3::scale(moment, 1.0 / mass)
        } else {
            [0.0; 3]
        };
        let mut bodies = vec![[0.0; 36]; model.wholes];
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 1024 == 0 {
                control.check()?;
            }
            let points = mesh.element_points(index);
            let m = dynamics::mass(&points, model.density[tet.body]).ok_or_else(|| flat(index))?;
            let motions = points.map(|x| rigid_motions(x, centre));
            let gram = &mut bodies[model.whole[tet.body]];
            for a in 0..10 {
                for b in 0..10 {
                    for d in 0..6 {
                        for e in 0..6 {
                            gram[d * 6 + e] += m[a][b] * v3::dot(motions[a][d], motions[b][e]);
                        }
                    }
                }
            }
        }
        let mut total = [0.0; 6];
        for gram in &bodies {
            for d in 0..6 {
                total[d] += gram[d * 6 + d];
            }
        }
        let points = masses
            .any()
            .then(|| PointParticipation::of(problem, model, masses, centre, &bodies));
        for row in points.iter().flat_map(|p| &p.along) {
            for (d, sum) in total.iter_mut().enumerate() {
                *sum += PointParticipation::whole(row, d).powi(2);
            }
        }
        Ok(Self {
            centre,
            total,
            bodies,
            points,
        })
    }

    /// A mass-normalised mode's participation factors and the share of its
    /// mass-norm that is rigid motion of its bodies (1: a rigid mode).
    fn of_mode(&self, problem: &StaticProblem, model: &Model, phi: &[Vec3]) -> ([f64; 6], f64) {
        let mesh = &problem.mesh;
        let mut per_body = vec![[0.0; 6]; model.wholes];
        for (index, tet) in mesh.elements.iter().enumerate() {
            let points = mesh.element_points(index);
            let Some(m) = dynamics::mass(&points, model.density[tet.body]) else {
                continue;
            };
            let motions = points.map(|x| rigid_motions(x, self.centre));
            let g = &mut per_body[model.whole[tet.body]];
            for a in 0..10 {
                let u = phi[tet.nodes[a]];
                for b in 0..10 {
                    let mab = m[a][b];
                    if mab == 0.0 {
                        continue;
                    }
                    for d in 0..6 {
                        g[d] += mab * v3::dot(u, motions[b][d]);
                    }
                }
            }
        }
        let mut participation = [0.0; 6];
        let mut rigid = 0.0;
        // With point masses (mitcad#6151): the same over all the bodies'
        // rigid motions together.
        if let Some(points) = &self.points {
            let mut g: Vec<f64> = per_body.iter().flatten().copied().collect();
            for (field, row) in points.fields.iter().zip(&points.along) {
                let moved: f64 = field.iter().zip(phi).map(|(f, u)| v3::dot(*f, *u)).sum();
                for (sum, r) in g.iter_mut().zip(row) {
                    *sum += moved * r;
                }
            }
            for (d, sum) in participation.iter_mut().enumerate() {
                *sum = PointParticipation::whole(&g, d);
            }
            let (values, vectors) = &points.eigen;
            let largest = values.last().copied().unwrap_or(0.0);
            for (value, vector) in values.iter().zip(vectors) {
                if *value > 1e-12 * largest {
                    let along: f64 = vector.iter().zip(&g).map(|(a, b)| a * b).sum();
                    rigid += along * along / value;
                }
            }
            return (participation, rigid);
        }
        for (g, gram) in per_body.iter().zip(&self.bodies) {
            for d in 0..6 {
                participation[d] += g[d];
            }
            // gᵀ A⁺ g: the M-norm² of the mode's projection on the body's
            // rigid motions.
            let (values, vectors) = symmetric_eigen(gram, 6);
            let largest = values.last().copied().unwrap_or(0.0);
            for (value, vector) in values.iter().zip(&vectors) {
                if *value > 1e-12 * largest {
                    let along: f64 = vector.iter().zip(g).map(|(a, b)| a * b).sum();
                    rigid += along * along / value;
                }
            }
        }
        (participation, rigid)
    }
}

/// Each mode as a case: its shape scaled to a largest displacement of 1
/// with its largest component positive, and the strain and stress of
/// that shape at the elements' nodes.
fn shape_results(
    problem: &StaticProblem,
    model: &Model,
    shapes: Vec<Vec<Vec3>>,
    control: &Control,
) -> Result<Vec<StaticResult>, FeaError> {
    let mut results = Vec::with_capacity(shapes.len());
    for (index, mut shape) in shapes.into_iter().enumerate() {
        control.check()?;
        let (mut largest, mut sign) = (0.0, 1.0);
        let mut biggest_component = 0.0;
        for u in &shape {
            largest = f64::max(largest, v3::norm(*u));
            for value in u {
                if value.abs() > biggest_component {
                    biggest_component = value.abs();
                    sign = value.signum();
                }
            }
        }
        if largest > 0.0 {
            let factor = sign / largest;
            for u in &mut shape {
                *u = v3::scale(*u, factor);
            }
        }
        results.push(displaced(problem, model, mode_name(index), shape)?);
    }
    Ok(results)
}

/// The displacement `shape` as a case, with its strain and stress at the
/// elements' nodes.
fn displaced(
    problem: &StaticProblem,
    model: &Model,
    name: String,
    shape: Vec<Vec3>,
) -> Result<StaticResult, FeaError> {
    let mesh = &problem.mesh;
    let mut strain = Vec::with_capacity(mesh.elements.len());
    let mut stress = Vec::with_capacity(mesh.elements.len());
    for (index, tet) in mesh.elements.iter().enumerate() {
        let points = mesh.element_points(index);
        let u = tet.nodes.map(|node| shape[node]);
        let nodal = element::nodal_strain(&points, &u).ok_or_else(|| flat(index))?;
        strain.push(nodal.map(SymTensor));
        stress.push(nodal.map(|e| SymTensor(element::stress_of(e, model.elastic[tet.body]))));
    }
    Ok(StaticResult {
        load_case: name,
        displacement: shape,
        strain,
        stress,
        reactions: Vec::new(),
        iterations: 0,
        applied: Applied::default(),
    })
}

/// Each body's largest von Mises stress in the static state `state`.
fn largest_stress(
    problem: &StaticProblem,
    model: &Model,
    state: Vec<Vec3>,
) -> Result<Vec<f64>, FeaError> {
    let result = displaced(problem, model, String::new(), state)?;
    let mut largest = vec![0.0_f64; problem.bodies.len()];
    let bodies = problem.mesh.node_bodies();
    for (stress, body) in result.nodal_stress(&problem.mesh).iter().zip(bodies) {
        if let Some(most) = largest.get_mut(body) {
            *most = most.max(stress.von_mises());
        }
    }
    Ok(largest)
}
