// SPDX-License-Identifier: MIT
//! Linear static analysis (mitcad#1335, section 7): the pre-check, the
//! assembly in the nodes' bases, one factorisation for every load case,
//! and the results (displacements, strains and stresses at the elements'
//! nodes, reactions per support).

use mitcad_vec3::{self as v3, Vec3};

use crate::amg::NearNullSpace;
use crate::applied::Applied;
use crate::constraints::{Constraints, NodeBasis};
use crate::contacts::{self, Ties};
use crate::control::{Control, Stage};
use crate::element;
use crate::error::FeaError;
use crate::linalg::symmetric_eigen;
use crate::loads;
use crate::material::Elastic;
use crate::mesh::Mesh;
use crate::rigid;
use crate::setup::{LoadCase, StaticProblem};
use crate::solver::{self, Method, SolverSettings};
use crate::sparse::CsrMatrix;
use crate::system_note::SystemNote;
use crate::tensor::SymTensor;

/// The elements or nodes of the system's pattern between two looks at the
/// cancel (mitcad#6426).
const PATTERN_LOOK: usize = 16_384;

/// A support's reaction: the force the support exerts on the body and its
/// moment about the global origin.
#[derive(Clone, Debug, PartialEq)]
pub struct Reaction {
    /// The support's name.
    pub support: String,
    /// The total force.
    pub force: Vec3,
    /// Its moment about the origin.
    pub moment: Vec3,
}

/// The results of one load case.
#[derive(Clone, Debug, PartialEq)]
pub struct StaticResult {
    /// The load case's name.
    pub load_case: String,
    /// The displacement of every node (global).
    pub displacement: Vec<Vec3>,
    /// The strain at each element's ten nodes, unaveraged.
    pub strain: Vec<[SymTensor; 10]>,
    /// The stress at each element's ten nodes, unaveraged.
    pub stress: Vec<[SymTensor; 10]>,
    /// The reaction of each support, in the problem's order.
    pub reactions: Vec<Reaction>,
    /// The iterative solver's iterations (0 for the direct solver).
    pub iterations: usize,
    /// The sum of the case's loads (mitcad#6149); zero for a mode's shape.
    pub applied: Applied,
}

/// A solved static analysis.
#[derive(Clone, Debug, PartialEq)]
pub struct StaticSolution {
    /// The results per load case.
    pub cases: Vec<StaticResult>,
    /// The solver used.
    pub method: Method,
    /// The equations solved.
    pub dofs: usize,
    /// The bytes the solver held.
    pub memory: u64,
    /// The device the solves ran on (mitcad#3882): `CPU`, or the GPU's
    /// adapter with the graphics interface it ran through (see
    /// [`crate::compute`]).
    pub device: String,
    /// The GPU whose memory did not hold the system, so that the CPU solved
    /// it in its place (mitcad#7295); `None` otherwise.
    pub gpu_full: Option<String>,
}

impl StaticResult {
    /// The stress at each node averaged over the node's elements. Bodies
    /// share no nodes and a body has one material, so no average crosses a
    /// body or material boundary.
    pub fn nodal_stress(&self, mesh: &Mesh) -> Vec<SymTensor> {
        average(mesh, &self.stress)
    }

    /// The strain at each node, averaged as [`StaticResult::nodal_stress`].
    pub fn nodal_strain(&self, mesh: &Mesh) -> Vec<SymTensor> {
        average(mesh, &self.strain)
    }

    /// The node with the largest displacement and its size.
    pub fn max_displacement(&self) -> (usize, f64) {
        self.displacement
            .iter()
            .map(|u| v3::norm(*u))
            .enumerate()
            .fold(
                (0, 0.0),
                |best, (node, size)| if size > best.1 { (node, size) } else { best },
            )
    }

    /// The node with the largest averaged von Mises stress and its value.
    pub fn max_von_mises(&self, mesh: &Mesh) -> (usize, f64) {
        self.nodal_stress(mesh)
            .iter()
            .map(SymTensor::von_mises)
            .enumerate()
            .fold(
                (0, 0.0),
                |best, (node, value)| if value > best.1 { (node, value) } else { best },
            )
    }

    /// The lowest safety factor (yield strength over the averaged von Mises
    /// stress) over the bodies whose material gives a yield strength, with
    /// its node; `None` when no body has one or nothing is stressed.
    pub fn min_safety_factor(&self, problem: &StaticProblem) -> Option<(usize, f64)> {
        let mesh = &problem.mesh;
        let node_bodies = mesh.node_bodies();
        let stress = self.nodal_stress(mesh);
        let mut best: Option<(usize, f64)> = None;
        for (node, tensor) in stress.iter().enumerate() {
            let body = &problem.bodies[node_bodies[node]];
            let Some(yield_strength) = problem.materials[body.material].yield_strength else {
                continue;
            };
            let von_mises = tensor.von_mises();
            if von_mises <= 0.0 {
                continue;
            }
            let factor = yield_strength / von_mises;
            if best.is_none_or(|(_, lowest)| factor < lowest) {
                best = Some((node, factor));
            }
        }
        best
    }
}

fn average(mesh: &Mesh, values: &[[SymTensor; 10]]) -> Vec<SymTensor> {
    let mut sums = vec![SymTensor::default(); mesh.nodes.len()];
    let mut counts = vec![0usize; mesh.nodes.len()];
    for (element, element_values) in mesh.elements.iter().zip(values) {
        for (node, value) in element.nodes.iter().zip(element_values) {
            sums[*node].add_scaled(value, 1.0);
            counts[*node] += 1;
        }
    }
    for (sum, count) in sums.iter_mut().zip(counts) {
        if count > 0 {
            *sum = SymTensor(sum.0.map(|x| x / count as f64));
        }
    }
    sums
}

/// Checks the set-up without solving: the mesh, every body's material,
/// every support and load selecting something, the load cases, and every
/// body held against rigid-body motion.
pub fn precheck(problem: &StaticProblem) -> Result<(), FeaError> {
    checked(problem).map(|_| ())
}

pub(crate) struct Checked {
    pub(crate) elastic: Vec<Elastic>,
    pub(crate) constraints: Constraints,
    pub(crate) ties: Ties,
    pub(crate) cases: Vec<LoadCase>,
}

pub(crate) fn checked(problem: &StaticProblem) -> Result<Checked, FeaError> {
    checked_joined(problem, &[])
}

/// [`checked`] with more pairs of bodies held together than the bonded
/// contacts (phase 4, mitcad#3278: the contacts that open and close and
/// the bolt connectors join their bodies in the rigid-motion check, as
/// they hold them once they close).
pub(crate) fn checked_joined(
    problem: &StaticProblem,
    extra_joined: &[[usize; 2]],
) -> Result<Checked, FeaError> {
    checked_joined_until(problem, extra_joined, &Control::none())
}

/// [`checked_joined`] that looks at `control`'s cancel between its parts
/// (mitcad#6426): the supports, the bonded contacts' ties and the
/// rigid-motion check each take a while on a large mesh.
pub(crate) fn checked_joined_until(
    problem: &StaticProblem,
    extra_joined: &[[usize; 2]],
    control: &Control,
) -> Result<Checked, FeaError> {
    let mesh = &problem.mesh;
    mesh.validate(problem.bodies.len())?;
    control.check()?;
    let mut elastic = Vec::with_capacity(problem.bodies.len());
    for body in &problem.bodies {
        let material = problem
            .materials
            .get(body.material)
            .ok_or_else(|| FeaError::Material(format!("body {} has no material", body.name)))?;
        elastic.push(material.elastic()?);
    }
    if problem.loads.iter().any(|load| load.kind.on_mass()) {
        for body in &problem.bodies {
            problem.materials[body.material].required_density()?;
        }
    }
    let cases = if problem.load_cases.is_empty() {
        vec![LoadCase {
            name: "Load case 1".to_string(),
            loads: (0..problem.loads.len()).map(|load| (load, 1.0)).collect(),
        }]
    } else {
        problem.load_cases.clone()
    };
    for case in &cases {
        if let Some((load, _)) = case
            .loads
            .iter()
            .find(|(load, _)| *load >= problem.loads.len())
        {
            return Err(FeaError::Setup(format!(
                "load case {} names load {load} of {}",
                case.name,
                problem.loads.len()
            )));
        }
    }
    crate::point_mass::check(&problem.loads)?;
    let constraints = Constraints::build(mesh, &problem.supports)?;
    control.check()?;
    let names: Vec<String> = problem
        .bodies
        .iter()
        .map(|body| body.name.clone())
        .collect();
    let ties = contacts::tie(mesh, &problem.contacts, &constraints)?;
    control.check()?;
    let mut joined = ties.joined.clone();
    joined.extend(crate::contact_analysis::contact_joins(
        mesh,
        &problem.contacts,
    ));
    joined.extend_from_slice(extra_joined);
    rigid::check_joined(mesh, &constraints, &names, &joined)?;
    control.check()?;
    Ok(Checked {
        elastic,
        constraints,
        ties,
        cases,
    })
}

/// The equation number of each node's components (`None`: prescribed, or
/// the node is tied to others) and the number of equations.
pub(crate) fn numbered(constraints: &Constraints, ties: &Ties) -> (Vec<[Option<usize>; 3]>, usize) {
    if !ties.any() {
        return constraints.equations();
    }
    let mut next = 0;
    let numbers = constraints
        .bases
        .iter()
        .enumerate()
        .map(|(node, basis)| {
            let mut numbers = [None; 3];
            if !ties.is_tied(node) {
                for number in numbers.iter_mut().skip(basis.fixed) {
                    *number = Some(next);
                    next += 1;
                }
            }
            numbers
        })
        .collect();
    (numbers, next)
}

/// Where a share of an element's degree of freedom goes: an equation, or
/// a prescribed value (moved to the right-hand side).
#[derive(Clone, Copy)]
pub(crate) enum Slot {
    Equation(usize),
    Prescribed(f64),
}

/// Each of an element's 30 global components as (slot, coefficient)
/// pairs: through the independent nodes it is made of (itself, or the
/// nodes a bonded contact ties it to) and their bases.
pub(crate) fn element_slots(
    nodes: &[usize; 10],
    bases: &[NodeBasis],
    equations: &[[Option<usize>; 3]],
    ties: &Ties,
    slots: &mut [Vec<(Slot, f64)>; 30],
) {
    let slot = |m: usize, k: usize| match equations[m][k] {
        Some(number) => Slot::Equation(number),
        None => Slot::Prescribed(bases[m].values[k]),
    };
    // Global component `c` of independent node `m`, times `w`.
    let independent = |list: &mut Vec<(Slot, f64)>, m: usize, c: usize, w: f64| {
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
    for (local, &node) in nodes.iter().enumerate() {
        for c in 0..3 {
            let list = &mut slots[3 * local + c];
            list.clear();
            if !ties.is_tied(node) {
                independent(list, node, c, 1.0);
                continue;
            }
            // A tied node: its held components as its support prescribes,
            // the rest following its masters.
            let basis = &bases[node];
            for k in 0..basis.fixed {
                let coefficient = basis.axes[k][c];
                if coefficient != 0.0 {
                    list.push((Slot::Prescribed(basis.values[k]), coefficient));
                }
            }
            let projector = free_projector(basis);
            for (m, w) in ties.expand(node) {
                for (d, p) in projector[c].iter().enumerate() {
                    if *p != 0.0 {
                        independent(list, m, d, w * p);
                    }
                }
            }
        }
    }
}

/// The six rigid-body motions at every equation (in its node's basis), the
/// multigrid's near-null space: translations along X, Y, Z and rotations
/// about them through the mesh's centre, scaled by its size so that both
/// kinds weigh alike. Each node with equations is a block.
pub(crate) fn rigid_modes(
    mesh: &Mesh,
    bases: &[NodeBasis],
    equations: &[[Option<usize>; 3]],
    count: usize,
) -> NearNullSpace {
    let mut centre = [0.0; 3];
    for p in &mesh.nodes {
        centre = v3::add(centre, *p);
    }
    let centre = v3::scale(centre, 1.0 / mesh.nodes.len().max(1) as f64);
    let size = mesh
        .nodes
        .iter()
        .map(|p| v3::distance(*p, centre))
        .fold(0.0, f64::max)
        .max(f64::MIN_POSITIVE);
    let mut block_start = Vec::new();
    let mut modes = vec![0.0; count * 6];
    let unit = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for (node, numbers) in equations.iter().enumerate() {
        let Some(first) = numbers.iter().flatten().next() else {
            continue;
        };
        block_start.push(*first);
        let r = v3::scale(v3::sub(mesh.nodes[node], centre), 1.0 / size);
        for (k, number) in numbers.iter().enumerate() {
            let Some(number) = number else {
                continue;
            };
            let axis = bases[node].axes[k];
            for j in 0..6 {
                let motion = if j < 3 {
                    unit[j]
                } else {
                    v3::cross(unit[j - 3], r)
                };
                modes[number * 6 + j] = v3::dot(axis, motion);
            }
        }
    }
    block_start.push(count);
    NearNullSpace {
        block_start,
        modes,
        count: 6,
    }
}

/// The projector onto the directions a node's supports leave free: the
/// identity for a node nothing holds.
pub(crate) fn free_projector(basis: &NodeBasis) -> [[f64; 3]; 3] {
    let mut p = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
    for axis in basis.axes.iter().take(basis.fixed) {
        for (i, row) in p.iter_mut().enumerate() {
            for (j, value) in row.iter_mut().enumerate() {
                *value -= axis[i] * axis[j];
            }
        }
    }
    p
}

/// `p · v`.
pub(crate) fn project(p: &[[f64; 3]; 3], v: Vec3) -> Vec3 {
    p.map(|row| v3::dot(row, v))
}

/// Solves every load case of `problem`.
pub fn solve_static(
    problem: &StaticProblem,
    settings: &SolverSettings,
    control: &Control,
) -> Result<StaticSolution, FeaError> {
    if crate::contact_analysis::is_nonlinear(problem, &[]) {
        // Contacts that open, close and slide (phase 4, mitcad#3278).
        return crate::contact_analysis::solve_contact_static(
            problem,
            &[],
            None,
            &crate::contact_analysis::ContactSettings::default(),
            settings,
            control,
        )
        .map(|solved| solved.solution);
    }
    solve(problem, None, settings, control)
}

/// The temperatures a static analysis expands the bodies by (thermal
/// stress, mitcad#1335 section 9): the thermal strain `α (T − T_ref)` in
/// every direction, added to every load case.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalStrain {
    /// The temperature of every node.
    pub temperature: Vec<f64>,
    /// The temperature at which the bodies are free of thermal strain.
    pub reference: f64,
    /// Each body's coefficient of thermal expansion (strain per degree),
    /// by the elements' body index.
    pub expansion: Vec<f64>,
}

impl ThermalStrain {
    /// The same temperature at every node of `mesh`.
    pub fn uniform(mesh: &Mesh, temperature: f64, reference: f64, expansion: Vec<f64>) -> Self {
        Self {
            temperature: vec![temperature; mesh.nodes.len()],
            reference,
            expansion,
        }
    }

    pub(crate) fn check(&self, problem: &StaticProblem) -> Result<(), FeaError> {
        if self.temperature.len() != problem.mesh.nodes.len() {
            return Err(FeaError::Setup(format!(
                "the temperatures are of {} nodes, the mesh has {}",
                self.temperature.len(),
                problem.mesh.nodes.len()
            )));
        }
        if self.expansion.len() != problem.bodies.len() {
            return Err(FeaError::Setup(format!(
                "the expansion coefficients are of {} bodies, the analysis has {}",
                self.expansion.len(),
                problem.bodies.len()
            )));
        }
        let finite = self.reference.is_finite()
            && self.temperature.iter().all(|t| t.is_finite())
            && self.expansion.iter().all(|a| a.is_finite());
        if !finite {
            return Err(FeaError::Setup(
                "the temperatures and expansion coefficients must be finite".to_string(),
            ));
        }
        Ok(())
    }

    /// The thermal strain's size (`α ΔT`, the same in every direction) at
    /// an element's ten nodes.
    pub(crate) fn element_strain(&self, element: &crate::mesh::Tet10) -> [f64; 10] {
        let alpha = self.expansion[element.body];
        element
            .nodes
            .map(|node| alpha * (self.temperature[node] - self.reference))
    }
}

/// Solves every load case of `problem` with the bodies expanded by
/// `thermal`: thermal stress, the thermal strain combined with the
/// structural loads (mitcad#1335, section 9). The stresses are those of
/// the elastic strain (the total less the thermal); the strains reported
/// are the total ones.
pub fn solve_static_with_temperature(
    problem: &StaticProblem,
    thermal: &ThermalStrain,
    settings: &SolverSettings,
    control: &Control,
) -> Result<StaticSolution, FeaError> {
    thermal.check(problem)?;
    if crate::contact_analysis::is_nonlinear(problem, &[]) {
        // Contacts that open, close and slide (phase 4, mitcad#3278).
        return crate::contact_analysis::solve_contact_static(
            problem,
            &[],
            Some(thermal),
            &crate::contact_analysis::ContactSettings::default(),
            settings,
            control,
        )
        .map(|solved| solved.solution);
    }
    solve(problem, Some(thermal), settings, control)
}

/// The largest stress (`E / (1 − ν) · α ΔT`, a plate's) of the part of the
/// temperatures single elements cannot answer: how far a temperature lies
/// off a straight line along an element's edge, at its middle. An element's
/// strain is linear, so where the temperature curves through it that much
/// stands in the stress as a false one across the plate, which takes the
/// von Mises stress down: a plate making heat reads 24 to 35 % low with one
/// element through its thickness, 4 to 10 % with two and within 3 % with
/// four (mitcad#sim-mend-mesh). It falls with the square of the size.
pub fn curved_temperature_stress(
    problem: &StaticProblem,
    thermal: &ThermalStrain,
) -> Result<f64, FeaError> {
    thermal.check(problem)?;
    let mut largest: f64 = 0.0;
    for tet in &problem.mesh.elements {
        let material = problem
            .bodies
            .get(tet.body)
            .and_then(|body| problem.materials.get(body.material))
            .ok_or_else(|| FeaError::Material("a body has no material".to_string()))?;
        let Elastic { lambda, mu } = material.elastic()?;
        // E / (1 − ν) by Lamé's constants.
        let plate = 2.0 * mu * (3.0 * lambda + 2.0 * mu) / (lambda + 2.0 * mu);
        let strain = thermal.element_strain(tet);
        for (edge, [a, b]) in crate::mesh::TET10_EDGES.iter().enumerate() {
            let off = strain[4 + edge] - 0.5 * (strain[*a] + strain[*b]);
            largest = largest.max(plate * off.abs());
        }
    }
    Ok(largest)
}

/// The consistent nodal forces of an element's thermal strain:
/// `∫ Bᵀ D ε_th dV = ∫ (3λ + 2μ) α ΔT ∇Na dV`.
pub(crate) fn thermal_forces(
    points: &[Vec3; 10],
    elastic: Elastic,
    strain: &[f64; 10],
) -> Option<[Vec3; 10]> {
    let bulk3 = 3.0 * elastic.lambda + 2.0 * elastic.mu;
    let mut forces = [[0.0; 3]; 10];
    for (xi, weight) in element::GAUSS4 {
        let geometry = element::geometry_at(points, xi)?;
        let n = element::shape(xi);
        let at_point: f64 = n.iter().zip(strain).map(|(n, e)| n * e).sum();
        let factor = weight * geometry.det * bulk3 * at_point;
        for (force, gradient) in forces.iter_mut().zip(&geometry.gradients) {
            *force = v3::add_scaled(*force, *gradient, factor);
        }
    }
    Some(forces)
}

fn solve(
    problem: &StaticProblem,
    thermal: Option<&ThermalStrain>,
    settings: &SolverSettings,
    control: &Control,
) -> Result<StaticSolution, FeaError> {
    solve_with(problem, thermal, None, settings, control)
}

/// Solves every load case of `problem` with each element's own material
/// (`materials`, by element; a printed part's shell and infill,
/// mitcad#5986, [`crate::printed`]) in place of its body's isotropic one.
/// The bodies' materials are still checked (their density for gravity).
/// No thermal strain, and no contacts that open and slide.
pub fn solve_static_with_materials(
    problem: &StaticProblem,
    materials: &[element::Constitutive],
    settings: &SolverSettings,
    control: &Control,
) -> Result<StaticSolution, FeaError> {
    if materials.len() != problem.mesh.elements.len() {
        return Err(FeaError::Setup(format!(
            "the element materials are of {} elements, the mesh has {}",
            materials.len(),
            problem.mesh.elements.len()
        )));
    }
    if crate::contact_analysis::is_nonlinear(problem, &[]) {
        return Err(FeaError::Setup(
            "contacts that open and slide take the bodies' own materials only".to_string(),
        ));
    }
    if materials.iter().flatten().flatten().any(|v| !v.is_finite()) {
        return Err(FeaError::Material(
            "an element's material is not a number".to_string(),
        ));
    }
    solve_with(problem, None, Some(materials), settings, control)
}

fn solve_with(
    problem: &StaticProblem,
    thermal: Option<&ThermalStrain>,
    materials: Option<&[element::Constitutive]>,
    settings: &SolverSettings,
    control: &Control,
) -> Result<StaticSolution, FeaError> {
    let mesh = &problem.mesh;
    control.report(Stage::Check, 0.0);
    let Checked {
        elastic,
        constraints,
        ties,
        cases,
    } = checked_joined_until(problem, &[], control)?;
    control.report(Stage::Check, 1.0);
    let bases = &constraints.bases;
    let (equations, count) = numbered(&constraints, &ties);
    let mut owner = vec![(0, 0); count];
    for (node, numbers) in equations.iter().enumerate() {
        for (component, number) in numbers.iter().enumerate() {
            if let Some(number) = number {
                owner[*number] = (node, component);
            }
        }
    }

    // The pattern: every free component of a node against every free
    // component of the nodes it shares an element with (a node a bonded
    // contact ties stands for the nodes it is tied to).
    control.report(Stage::Assembly, 0.0);
    control.note(SystemNote::Mesh {
        nodes: mesh.nodes.len(),
        elements: mesh.elements.len(),
    });
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); mesh.nodes.len()];
    let mut independent: Vec<usize> = Vec::with_capacity(64);
    // The pattern's loops look at the cancel too (mitcad#6426).
    for (index, element) in mesh.elements.iter().enumerate() {
        if index % PATTERN_LOOK == 0 {
            control.check()?;
        }
        if element.nodes.iter().any(|&node| ties.is_tied(node)) {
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
    let free = |node: usize| equations[node].iter().flatten().count();
    let mut entries = 0;
    for (node, list) in neighbours.iter_mut().enumerate() {
        if node % PATTERN_LOOK == 0 {
            control.check()?;
        }
        list.sort_unstable();
        list.dedup();
        entries += free(node) * list.iter().map(|&other| free(other)).sum::<usize>();
    }
    solver::check_size(count, entries, settings)?;
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (node, list) in neighbours.iter().enumerate() {
        if node % PATTERN_LOOK == 0 {
            control.check()?;
        }
        let cols: Vec<usize> = list
            .iter()
            .flat_map(|&other| equations[other].iter().flatten().copied())
            .collect();
        for number in equations[node].iter().flatten() {
            rows[*number] = cols.clone();
        }
    }
    drop(neighbours);
    let mut matrix = CsrMatrix::try_from_pattern(rows)?;
    control.check()?;
    // The prescribed components' share moved to the right-hand side.
    let mut prescribed = vec![0.0; count];
    let report_every = (mesh.elements.len() / 100).max(1);
    let mut slots: [Vec<(Slot, f64)>; 30] = std::array::from_fn(|_| Vec::new());
    for (index, tet) in mesh.elements.iter().enumerate() {
        if index % report_every == 0 {
            control.check()?;
            control.report(Stage::Assembly, index as f64 / mesh.elements.len() as f64);
        }
        let points = mesh.element_points(index);
        let mut k = match materials {
            Some(materials) => element::stiffness_general(&points, &materials[index]),
            None => element::stiffness(&points, elastic[tet.body]),
        }
        .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
        constraints.springs.add_to(index, &mut k);
        if tet.nodes.iter().any(|&node| ties.is_tied(node)) {
            // Through the tied nodes' masters: Cᵀ K C.
            element_slots(&tet.nodes, bases, &equations, &ties, &mut slots);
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
                                Slot::Prescribed(value) => prescribed[row] -= kab * cb * value,
                            }
                        }
                    }
                }
            }
            continue;
        }
        to_node_bases(&mut k, &tet.nodes.map(|node| &bases[node]));
        let numbers = tet.nodes.map(|node| equations[node]);
        let first = numbers.map(|numbers| numbers.into_iter().flatten().next());
        for a in 0..10 {
            let Some(first_row) = first[a] else {
                continue;
            };
            // A node's equations are numbered one after another and have one
            // pattern: where another node's begin in the first one's row is
            // looked up once for all nine entries of the two (mitcad#6544).
            let places = first.map(|col| col.map(|col| (matrix.place(first_row, col), col)));
            for i in 0..3 {
                let Some(row) = numbers[a][i] else {
                    continue;
                };
                let start = matrix.row_start[row];
                for b in 0..10 {
                    for j in 0..3 {
                        let value = k[3 * a + i][3 * b + j];
                        match (numbers[b][j], places[b]) {
                            (Some(col), Some((place, first_col))) => {
                                matrix.vals[start + place + (col - first_col)] += value;
                            }
                            _ => prescribed[row] -= value * bases[tet.nodes[b]].values[j],
                        }
                    }
                }
            }
        }
    }
    control.report(Stage::Assembly, 1.0);

    // Every load's nodal forces once; the cases combine them.
    let density = |body: usize| problem.materials[problem.bodies[body].material].required_density();
    let mut load_forces: Vec<Option<Vec<Vec3>>> = vec![None; problem.loads.len()];
    for case in &cases {
        for (load, _) in &case.loads {
            if load_forces[*load].is_none() {
                load_forces[*load] = Some(loads::forces_of(mesh, &problem.loads, *load, &density)?);
            }
        }
    }
    // The thermal strain's forces, the same in every case.
    let mut expansion_forces = vec![[0.0; 3]; mesh.nodes.len()];
    if let Some(thermal) = thermal {
        for (index, tet) in mesh.elements.iter().enumerate() {
            if index % 1024 == 0 {
                control.check()?;
            }
            let points = mesh.element_points(index);
            let forces =
                thermal_forces(&points, elastic[tet.body], &thermal.element_strain(tet))
                    .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
            for (node, force) in tet.nodes.iter().zip(forces) {
                expansion_forces[*node] = v3::add(expansion_forces[*node], force);
            }
        }
    }
    let case_forces: Vec<Vec<Vec3>> = cases
        .iter()
        .map(|case| {
            let mut total = expansion_forces.clone();
            for (load, factor) in &case.loads {
                if let Some(forces) = &load_forces[*load] {
                    for (sum, force) in total.iter_mut().zip(forces) {
                        *sum = v3::add_scaled(*sum, *force, *factor);
                    }
                }
            }
            total
        })
        .collect();

    let name = |number: usize| owner[number];
    let near = rigid_modes(mesh, bases, &equations, count);
    let prepared = solver::prepare_with(matrix, settings, control, &name, Some(&near))?;
    let mut solutions = Vec::with_capacity(cases.len());
    for (index, forces) in case_forces.iter().enumerate() {
        control.report(Stage::Solve, index as f64 / cases.len() as f64);
        let mut right = prescribed.clone();
        for (node, force) in forces.iter().enumerate() {
            // A tied node's force goes to the nodes it is tied to (its part
            // along held directions to its support).
            let force = if ties.is_tied(node) {
                project(&free_projector(&bases[node]), *force)
            } else {
                *force
            };
            for (m, weight) in ties.expand(node) {
                let local = bases[m].to_local(v3::scale(force, weight));
                for (component, number) in equations[m].iter().enumerate() {
                    if let Some(number) = number {
                        right[*number] += local[component];
                    }
                }
            }
        }
        let (x, iterations) = prepared.solve(&right, control)?;
        let mut displacement: Vec<Vec3> = bases
            .iter()
            .zip(&equations)
            .map(|(basis, numbers)| {
                let mut local = [0.0; 3];
                for component in 0..3 {
                    local[component] = match numbers[component] {
                        Some(number) => x[number],
                        None => basis.values[component],
                    };
                }
                basis.to_global(local)
            })
            .collect();
        for (node, parts) in ties.parts.iter().enumerate() {
            if let Some(parts) = parts {
                let basis = &bases[node];
                let mut follows = [0.0; 3];
                for &(m, weight) in parts {
                    follows = v3::add_scaled(follows, displacement[m], weight);
                }
                let mut u = project(&free_projector(basis), follows);
                for k in 0..basis.fixed {
                    u = v3::add_scaled(u, basis.axes[k], basis.values[k]);
                }
                displacement[node] = u;
            }
        }
        solutions.push((displacement, iterations));
    }
    control.report(Stage::Solve, 1.0);

    let results = recover_with(
        problem,
        &elastic,
        materials,
        &constraints,
        &ties,
        &cases,
        &case_forces,
        solutions,
        thermal,
        control,
    )?;
    Ok(StaticSolution {
        cases: results,
        method: prepared.method(),
        dofs: count,
        memory: prepared.memory(),
        device: prepared.device().to_owned(),
        gpu_full: prepared.gpu_full(),
    })
}

/// `K ← Tᵀ K T` with `T` the nodes' bases (only nodes off the global axes
/// change).
pub(crate) fn to_node_bases(k: &mut [[f64; 30]; 30], bases: &[&NodeBasis; 10]) {
    for (node, basis) in bases.iter().enumerate() {
        if basis.global {
            continue;
        }
        let axes = basis.axes;
        // Rows: new row i = Σ_c axes[i][c] · old row c.
        let old = [k[3 * node], k[3 * node + 1], k[3 * node + 2]];
        for (i, axis) in axes.iter().enumerate() {
            for col in 0..30 {
                k[3 * node + i][col] =
                    axis[0] * old[0][col] + axis[1] * old[1][col] + axis[2] * old[2][col];
            }
        }
        // Columns likewise.
        for row in k.iter_mut() {
            let old = [row[3 * node], row[3 * node + 1], row[3 * node + 2]];
            for (i, axis) in axes.iter().enumerate() {
                row[3 * node + i] = axis[0] * old[0] + axis[1] * old[1] + axis[2] * old[2];
            }
        }
    }
}

pub(crate) type Solved = (Vec<Vec3>, usize);

/// Strains, stresses and reactions of every case (the stresses of the
/// strain less the thermal strain, when there is one).
// The analysis's parts, each one its own input (bundling them would only hide
// which ones the recovery reads).
#[allow(clippy::too_many_arguments)]
pub(crate) fn recover(
    problem: &StaticProblem,
    elastic: &[Elastic],
    constraints: &Constraints,
    ties: &Ties,
    cases: &[LoadCase],
    case_forces: &[Vec<Vec3>],
    solutions: Vec<Solved>,
    thermal: Option<&ThermalStrain>,
    control: &Control,
) -> Result<Vec<StaticResult>, FeaError> {
    recover_with(
        problem,
        elastic,
        None,
        constraints,
        ties,
        cases,
        case_forces,
        solutions,
        thermal,
        control,
    )
}

/// [`recover`] with each element's own material where `materials` gives
/// them (mitcad#5986).
#[allow(clippy::too_many_arguments)]
fn recover_with(
    problem: &StaticProblem,
    elastic: &[Elastic],
    materials: Option<&[element::Constitutive]>,
    constraints: &Constraints,
    ties: &Ties,
    cases: &[LoadCase],
    case_forces: &[Vec<Vec3>],
    solutions: Vec<Solved>,
    thermal: Option<&ThermalStrain>,
    control: &Control,
) -> Result<Vec<StaticResult>, FeaError> {
    let mesh = &problem.mesh;
    control.report(Stage::Recovery, 0.0);
    let held: Vec<bool> = constraints
        .bases
        .iter()
        .map(|basis| basis.fixed > 0)
        .collect();
    // A tied node passes its share of a reaction on to the held nodes it
    // is tied to.
    let needed: Vec<bool> = (0..mesh.nodes.len())
        .map(|node| {
            held[node]
                || ties.parts[node]
                    .as_ref()
                    .is_some_and(|parts| parts.iter().any(|(m, _)| held[*m]))
        })
        .collect();
    let held = &needed;
    // K u at the held nodes (and the tied nodes passing theirs on), per
    // case.
    let mut internal: Vec<Vec<Vec3>> = vec![vec![[0.0; 3]; mesh.nodes.len()]; cases.len()];
    let mut strains = vec![Vec::with_capacity(mesh.elements.len()); cases.len()];
    let mut stresses = vec![Vec::with_capacity(mesh.elements.len()); cases.len()];
    for (index, tet) in mesh.elements.iter().enumerate() {
        if index % 1024 == 0 {
            control.check()?;
        }
        let points = mesh.element_points(index);
        let material = elastic[tet.body];
        let own = materials.map(|materials| &materials[index]);
        let mut k = if tet.nodes.iter().any(|&node| held[node]) {
            match own {
                Some(d) => element::stiffness_general(&points, d),
                None => element::stiffness(&points, material),
            }
        } else {
            None
        };
        if let Some(k) = &mut k {
            constraints.springs.add_to(index, k);
        }
        let expanded = thermal.map_or([0.0; 10], |thermal| thermal.element_strain(tet));
        for (case, (displacement, _)) in solutions.iter().enumerate() {
            let u = tet.nodes.map(|node| displacement[node]);
            let element_strain = element::nodal_strain(&points, &u)
                .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?
                .map(SymTensor);
            let mut element_stress = [SymTensor::default(); 10];
            for (node, stress) in element_stress.iter_mut().enumerate() {
                let mut elastic_strain = element_strain[node].0;
                for value in &mut elastic_strain[..3] {
                    *value -= expanded[node];
                }
                *stress = SymTensor(match own {
                    Some(d) => element::stress_general(elastic_strain, d),
                    None => element::stress_of(elastic_strain, material),
                });
            }
            strains[case].push(element_strain);
            stresses[case].push(element_stress);
            if let Some(k) = &k {
                for (a, &node) in tet.nodes.iter().enumerate() {
                    if !held[node] {
                        continue;
                    }
                    let mut force = [0.0; 3];
                    for (i, value) in force.iter_mut().enumerate() {
                        let row = &k[3 * a + i];
                        for (b, ub) in u.iter().enumerate() {
                            *value += row[3 * b] * ub[0]
                                + row[3 * b + 1] * ub[1]
                                + row[3 * b + 2] * ub[2];
                        }
                    }
                    internal[case][node] = v3::add(internal[case][node], force);
                }
            }
        }
    }
    for (node, parts) in ties.parts.iter().enumerate() {
        let Some(parts) = parts.as_ref().filter(|_| needed[node]) else {
            continue;
        };
        let projector = free_projector(&constraints.bases[node]);
        for case in 0..cases.len() {
            // The part along held directions is the node's own support's.
            let residual = project(
                &projector,
                v3::sub(internal[case][node], case_forces[case][node]),
            );
            for &(m, weight) in parts {
                if constraints.bases[m].fixed > 0 {
                    internal[case][m] = v3::add_scaled(internal[case][m], residual, weight);
                }
            }
        }
    }
    let mut results = Vec::with_capacity(cases.len());
    for (case, (displacement, iterations)) in solutions.into_iter().enumerate() {
        let mut reactions: Vec<Reaction> = problem
            .supports
            .iter()
            .map(|support| Reaction {
                support: support.name.clone(),
                force: [0.0; 3],
                moment: [0.0; 3],
            })
            .collect();
        for (node, directions) in constraints.directions.iter().enumerate() {
            if directions.is_empty() {
                continue;
            }
            let reaction = v3::sub(internal[case][node], case_forces[case][node]);
            for (support, force) in split(reaction, directions) {
                let entry = &mut reactions[support];
                entry.force = v3::add(entry.force, force);
                entry.moment = v3::add(entry.moment, v3::cross(mesh.nodes[node], force));
            }
        }
        constraints.springs.add_reactions(
            mesh,
            &displacement,
            |node| mesh.nodes[node],
            &mut reactions,
        );
        results.push(StaticResult {
            load_case: cases[case].name.clone(),
            displacement,
            strain: std::mem::take(&mut strains[case]),
            stress: std::mem::take(&mut stresses[case]),
            reactions,
            iterations,
            applied: Applied::of(&mesh.nodes, &case_forces[case]),
        });
    }
    control.report(Stage::Recovery, 1.0);
    Ok(results)
}

/// A node's reaction shared among the supports holding it: all of it to a
/// sole support, else by the least-norm combination of the constraint
/// directions (`R = Σ λ_k d_k`).
pub(crate) fn split(reaction: Vec3, directions: &[(Vec3, usize)]) -> Vec<(usize, Vec3)> {
    let first = directions[0].1;
    if directions.iter().all(|(_, support)| *support == first) {
        return vec![(first, reaction)];
    }
    let m = directions.len();
    let mut gram = vec![0.0; m * m];
    for (i, (a, _)) in directions.iter().enumerate() {
        for (j, (b, _)) in directions.iter().enumerate() {
            gram[i * m + j] = v3::dot(*a, *b);
        }
    }
    let right: Vec<f64> = directions
        .iter()
        .map(|(d, _)| v3::dot(*d, reaction))
        .collect();
    let (values, vectors) = symmetric_eigen(&gram, m);
    let largest = values.last().copied().unwrap_or(0.0);
    let mut lambda = vec![0.0; m];
    for (value, vector) in values.iter().zip(&vectors) {
        if *value > 1e-10 * largest {
            let along: f64 = vector.iter().zip(&right).map(|(a, b)| a * b).sum();
            for (l, v) in lambda.iter_mut().zip(vector) {
                *l += along / value * v;
            }
        }
    }
    directions
        .iter()
        .zip(lambda)
        .map(|((d, support), l)| (*support, v3::scale(*d, l)))
        .collect()
}
