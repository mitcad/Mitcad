// SPDX-License-Identifier: MIT
//! Mixed models (mitcad#1335 section 12, phase 6): beams ([`crate::beam`]),
//! shells ([`crate::shell`]) and solid bodies (the tet10 mesh of phase 1)
//! in one linear static analysis, joined by couplings at their
//! connections.
//!
//! Beams and shells share **structural nodes** of six degrees of freedom
//! (three displacements and three rotations, global): a beam's end on a
//! shell's node joins them, and members that meet at a node are joined
//! rigidly unless an end is pinned. Solid nodes have three displacements.
//! A **coupling** joins a structural node to solid nodes (a face of a
//! solid) or to other structural nodes rigidly: every coupled node moves
//! with the reference node as a rigid body, `u = u_ref + θ_ref × (x −
//! x_ref)` (a kinematic coupling, exact and without penalty: the coupled
//! degrees of freedom are eliminated). A **distributing** coupling onto
//! solid nodes works the other way round: the reference node is
//! eliminated, following the nodes' weighted mean displacement and
//! least-squares rotation, and its force and moment spread over them; the
//! nodes keep their own motion, so a solid face under a beam's end is not
//! held flat (a rigid coupling there is stiffer than the solid really is).
//!
//! Supports hold structural nodes' chosen degrees of freedom (fixed,
//! pinned, or prescribed values) or combinations of them (a face held
//! without friction, a pin in a hole, mitcad#4809: the node's free
//! combinations are its unknowns), and the solid supports of phase 1 hold
//! solid nodes in any direction (their node bases, [`crate::constraints`]).
//! Bonded contacts between solid bodies tie their nodes by the mortar ties
//! of phase 1 ([`crate::contacts`]), through the same elimination.
//! Every condition is eliminated: each degree of freedom of the model is a
//! linear combination of the equations' unknowns plus a prescribed value,
//! and the element matrices are assembled through it.

use mitcad_vec3::{self as v3, Vec3};

use crate::analysis::Reaction;
use crate::applied::Applied;
use crate::beam::{self, BeamAxes, BeamForces, BeamStiffness, BeamStress};
use crate::constraints::Constraints;
use crate::control::{Control, Stage};
use crate::element;
use crate::error::{FeaError, join_words};
use crate::idle_turns::IdleTurns;
use crate::loads;
use crate::material::{Elastic, Material};
use crate::mesh::Mesh;
use crate::section::SectionProperties;
use crate::setup::{BodySetup, Load, LoadCase, LoadKind, Support};
use crate::shell::{self, ShellGeometry, ShellMaterial};
use crate::solver::{self, Method, SolverSettings};
use crate::sparse::CsrMatrix;
use crate::tensor::SymTensor;

/// A beam member: elements of one section and material.
#[derive(Clone, Debug, PartialEq)]
pub struct Member {
    /// Its name, for results and messages.
    pub name: String,
    /// Its material (an index into [`StructuralProblem::materials`]).
    pub material: usize,
    /// Its section (an index into [`StructuralProblem::sections`]).
    pub section: usize,
    /// The direction the section's y axis points to (made perpendicular to
    /// each element).
    pub section_y: Vec3,
}

/// A beam element between two structural nodes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BeamElement {
    /// First and second node.
    pub nodes: [usize; 2],
    /// Its member.
    pub member: usize,
    /// Whether each end is pinned (its bending moments released).
    pub pinned: [bool; 2],
}

/// A shell body: elements of one thickness and material.
#[derive(Clone, Debug, PartialEq)]
pub struct ShellBody {
    /// Its name.
    pub name: String,
    /// Its material.
    pub material: usize,
    /// Its thickness.
    pub thickness: f64,
}

/// A four-node shell element (corners counter-clockwise about the side
/// called its top).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShellElement {
    /// The corners' structural nodes.
    pub nodes: [usize; 4],
    /// Its body.
    pub body: usize,
}

/// What a coupling ties to its reference node.
#[derive(Clone, Debug, PartialEq)]
pub enum CouplingTarget {
    /// The solid mesh's nodes on these face tags.
    SolidFaces(Vec<u32>),
    /// These solid mesh nodes.
    SolidNodes(Vec<usize>),
    /// These structural nodes (their rotations follow too).
    Nodes(Vec<usize>),
}

/// A coupling of nodes to a structural node.
#[derive(Clone, Debug, PartialEq)]
pub struct Coupling {
    /// Its name, for messages.
    pub name: String,
    /// The reference node (structural).
    pub node: usize,
    /// What it joins to the reference node.
    pub target: CouplingTarget,
    /// Rigid (false): the target's nodes move with the reference node as a
    /// rigid body. Distributing (true; solid nodes only): the reference
    /// node moves with the target's mean displacement and least-squares
    /// rotation, weighted by area on faces, and its force and moment are
    /// spread over them; the target keeps its own shape (a beam's end on a
    /// solid face does not hold the face flat).
    pub distributing: bool,
}

/// A support.
#[derive(Clone, Debug, PartialEq)]
pub enum StructuralSupport {
    /// A support of the solid mesh (phase 1's kinds).
    Solid(Support),
    /// Structural nodes' degrees of freedom prescribed: the displacements
    /// along X, Y, Z and the rotations about them (`None`: free). Fixed is
    /// all six zero, pinned the first three.
    Nodes {
        /// Its name.
        name: String,
        /// The nodes.
        nodes: Vec<usize>,
        /// The prescribed values.
        values: [Option<f64>; 6],
    },
    /// Structural nodes held in combinations of their degrees of freedom
    /// (mitcad#4809): each row `(node, [t, q])` holds `t · u + q · θ = 0`
    /// at its node, `t` a direction and `q` (mm) a point's offset from the
    /// node crossed with it, so that the row holds that point along `t` as
    /// the node carries it. A face of a beam or a shell held without
    /// friction, a pin in a shell's hole, a displacement along other axes
    /// than the global ones; the rows of a node may depend on each other.
    Held {
        /// Its name.
        name: String,
        /// The held rows.
        rows: Vec<(usize, [f64; 6])>,
    },
}

impl StructuralSupport {
    /// Its name.
    pub fn name(&self) -> &str {
        match self {
            StructuralSupport::Solid(support) => &support.name,
            StructuralSupport::Nodes { name, .. } | StructuralSupport::Held { name, .. } => name,
        }
    }
}

/// A load.
#[derive(Clone, Debug, PartialEq)]
pub enum StructuralLoad {
    /// A load on the solid mesh (phase 1's kinds).
    Solid(Load),
    /// A total force and moment shared equally by structural nodes.
    Nodes {
        /// Its name.
        name: String,
        /// The nodes.
        nodes: Vec<usize>,
        /// The total force.
        force: Vec3,
        /// The total moment.
        moment: Vec3,
    },
    /// A force per length along members (global).
    Members {
        /// Its name.
        name: String,
        /// The members.
        members: Vec<usize>,
        /// The force per length.
        per_length: Vec3,
    },
    /// A pressure on shell elements, positive pushing onto their top
    /// sides (against their normals).
    ShellPressure {
        /// Its name.
        name: String,
        /// The shell elements.
        elements: Vec<usize>,
        /// The pressure.
        pressure: f64,
    },
    /// Gravity on every member, shell and solid body.
    Gravity {
        /// Its name.
        name: String,
        /// The acceleration.
        acceleration: Vec3,
    },
    /// A total force spread over shell elements by area.
    ShellForce {
        /// Its name.
        name: String,
        /// The shell elements.
        elements: Vec<usize>,
        /// The total force.
        force: Vec3,
    },
    /// A force and a moment at each of these structural nodes (global;
    /// mitcad#4809): a moment, a remote or a bearing load spread over a
    /// beam's or a shell's nodes by the model.
    NodeForces {
        /// Its name.
        name: String,
        /// Each node's force (X, Y, Z) and moment (about X, Y, Z).
        forces: Vec<(usize, [f64; 6])>,
    },
}

impl StructuralLoad {
    /// Its name.
    pub fn name(&self) -> &str {
        match self {
            StructuralLoad::Solid(load) => &load.name,
            StructuralLoad::Nodes { name, .. }
            | StructuralLoad::Members { name, .. }
            | StructuralLoad::ShellPressure { name, .. }
            | StructuralLoad::ShellForce { name, .. }
            | StructuralLoad::Gravity { name, .. }
            | StructuralLoad::NodeForces { name, .. } => name,
        }
    }
}

/// A mixed model's static analysis.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct StructuralProblem {
    /// The materials of every member, shell and solid body.
    pub materials: Vec<Material>,
    /// The solid bodies' tet10 mesh (empty: none).
    pub mesh: Mesh,
    /// The solid bodies.
    pub bodies: Vec<BodySetup>,
    /// The structural nodes' positions.
    pub nodes: Vec<Vec3>,
    /// The beams' sections.
    pub sections: Vec<SectionProperties>,
    /// The beam members.
    pub members: Vec<Member>,
    /// The beam elements.
    pub beams: Vec<BeamElement>,
    /// The shell bodies.
    pub shell_bodies: Vec<ShellBody>,
    /// The shell elements.
    pub shells: Vec<ShellElement>,
    /// Rigid couplings.
    pub couplings: Vec<Coupling>,
    /// Supports, common to every load case.
    pub supports: Vec<StructuralSupport>,
    /// Loads.
    pub loads: Vec<StructuralLoad>,
    /// Load cases (indices into `loads`); none: one case of every load.
    pub load_cases: Vec<LoadCase>,
    /// Bonded contacts between the solid bodies (mitcad#4809): their
    /// mortar ties ([`crate::contacts::tie_held`]) as in a static
    /// analysis of solids alone. A solid node that a support holds in any
    /// direction or a coupling ties stays its own. Contacts that open and
    /// slide are refused.
    pub contacts: Vec<crate::contacts::Contact>,
}

/// One load case's results.
#[derive(Clone, Debug, PartialEq)]
pub struct StructuralCase {
    /// The load case's name.
    pub load_case: String,
    /// Each structural node's displacement and rotation (X, Y, Z, then
    /// about X, Y, Z).
    pub nodes: Vec<[f64; 6]>,
    /// Each solid node's displacement.
    pub solid_displacement: Vec<Vec3>,
    /// Each solid node's stress, averaged over its body's elements.
    pub solid_stress: Vec<SymTensor>,
    /// The strain at each solid element's ten nodes, unaveraged.
    pub solid_element_strain: Vec<[SymTensor; 10]>,
    /// The stress at each solid element's ten nodes, unaveraged.
    pub solid_element_stress: Vec<[SymTensor; 10]>,
    /// Each beam element's internal forces at its first and second node.
    pub beam_forces: Vec<[BeamForces; 2]>,
    /// Each beam element's stresses at its first and second node.
    pub beam_stress: Vec<[BeamStress; 2]>,
    /// Each shell element's stresses at its corners, bottom and top face.
    pub shell_stress: Vec<[[SymTensor; 2]; 4]>,
    /// Each support's reaction.
    pub reactions: Vec<Reaction>,
    /// The sum of the case's loads (mitcad#6149).
    pub applied: Applied,
}

impl StructuralCase {
    /// The largest displacement of any node, structural or solid: (is it
    /// structural, node, size).
    pub fn max_displacement(&self) -> (bool, usize, f64) {
        let mut best = (true, 0, 0.0);
        for (i, d) in self.nodes.iter().enumerate() {
            let size = v3::norm([d[0], d[1], d[2]]);
            if size > best.2 {
                best = (true, i, size);
            }
        }
        for (i, d) in self.solid_displacement.iter().enumerate() {
            let size = v3::norm(*d);
            if size > best.2 {
                best = (false, i, size);
            }
        }
        best
    }

    /// Each structural node's shell stresses (bottom, top), averaged over
    /// the shell elements that share it; `None` where no shell has the
    /// node.
    pub fn shell_node_stress(&self, problem: &StructuralProblem) -> Vec<Option<[SymTensor; 2]>> {
        let n = problem.nodes.len();
        let mut sums = vec![[SymTensor::default(); 2]; n];
        let mut counts = vec![0usize; n];
        for (element, stresses) in problem.shells.iter().zip(&self.shell_stress) {
            for (node, stress) in element.nodes.iter().zip(stresses) {
                for side in 0..2 {
                    sums[*node][side].add_scaled(&stress[side], 1.0);
                }
                counts[*node] += 1;
            }
        }
        sums.into_iter()
            .zip(counts)
            .map(|(sum, count)| {
                (count > 0).then(|| sum.map(|s| SymTensor(s.0.map(|x| x / count as f64))))
            })
            .collect()
    }
}

/// A solved mixed model.
#[derive(Clone, Debug, PartialEq)]
pub struct StructuralSolution {
    /// The results per load case.
    pub cases: Vec<StructuralCase>,
    /// The solver used.
    pub method: Method,
    /// The equations solved.
    pub dofs: usize,
    /// The device the solves ran on (mitcad#3882).
    pub device: String,
    /// The GPU whose memory did not hold the system, so that the CPU solved
    /// it in its place (mitcad#7295); `None` otherwise.
    pub gpu_full: Option<String>,
}

/// A degree of freedom of the model as the equations' unknowns: `Σ c x_eq
/// + constant`.
#[derive(Clone, Debug, Default, PartialEq)]
struct Dof {
    terms: Vec<(usize, f64)>,
    constant: f64,
}

impl Dof {
    fn add_scaled(&mut self, other: &Dof, factor: f64) {
        if factor == 0.0 {
            return;
        }
        for &(eq, c) in &other.terms {
            match self.terms.iter_mut().find(|(e, _)| *e == eq) {
                Some(term) => term.1 += c * factor,
                None => self.terms.push((eq, c * factor)),
            }
        }
        self.constant += other.constant * factor;
    }

    fn value(&self, x: &[f64]) -> f64 {
        self.terms.iter().map(|(eq, c)| c * x[*eq]).sum::<f64>() + self.constant
    }
}

/// What owns a node, for messages.
fn node_owner(problem: &StructuralProblem, node: usize) -> String {
    let n = problem.nodes.len();
    if node >= n {
        let solid = node - n;
        for element in &problem.mesh.elements {
            if element.nodes.contains(&solid) {
                return format!("body {}", problem.bodies[element.body].name);
            }
        }
        return "a solid body".to_owned();
    }
    for beam in &problem.beams {
        if beam.nodes.contains(&node) {
            return format!("member {}", problem.members[beam.member].name);
        }
    }
    for shell in &problem.shells {
        if shell.nodes.contains(&node) {
            return format!("shell {}", problem.shell_bodies[shell.body].name);
        }
    }
    "a node joined to nothing".to_owned()
}

/// The checked model: elastic constants and every degree of freedom's
/// expression.
struct Model {
    elastic: Vec<(f64, f64)>,
    dofs: Vec<Dof>,
    equations: usize,
    /// The original degree of freedom each equation was numbered for.
    owners: Vec<usize>,
    constraints: Option<Constraints>,
    /// Each node support's prescribed structural degrees of freedom.
    node_support: Vec<[Option<(f64, usize)>; 6]>,
    /// Each structural node's held rows (mitcad#4809): the support's index
    /// and the row in the node's scaled coordinates `[u, L θ]`, at most
    /// six per support, independent; `held_scale` is each node's `L`.
    node_held: Vec<Vec<(usize, [f64; 6])>>,
    held_scale: Vec<f64>,
    /// The turns of a truss's joints that nothing resists, held.
    idle: IdleTurns,
}

/// The rows of a held node in its scaled coordinates `[u, L θ]` (`L` the
/// largest `|q|` of the rows, at least 1 mm): the independent
/// combinations they hold, at most six (the eigenvectors of the rows'
/// Gram matrix whose eigenvalues are not nearly zero).
fn held_basis(rows: &[[f64; 6]], scale: f64) -> Vec<[f64; 6]> {
    let mut gram = [0.0; 36];
    for row in rows {
        let mut s = *row;
        for value in &mut s[3..] {
            *value /= scale;
        }
        let norm = s.iter().map(|v| v * v).sum::<f64>().sqrt();
        if norm.is_nan() || norm <= 1e-12 {
            continue;
        }
        for a in 0..6 {
            for b in 0..6 {
                gram[6 * a + b] += s[a] * s[b] / (norm * norm);
            }
        }
    }
    let (values, vectors) = crate::linalg::symmetric_eigen(&gram, 6);
    let largest = values.iter().copied().fold(0.0f64, f64::max);
    values
        .iter()
        .zip(vectors)
        .filter(|(value, _)| largest > 0.0 && **value > 1e-8 * largest)
        .map(|(_, v)| std::array::from_fn(|k| v[k]))
        .collect()
}

/// A held node's residual `r` (scaled coordinates) split among its
/// supports: `r ≈ Σ λ_i s_i` over its rows by least squares (the rows'
/// Gram matrix inverted on its range), each support's share the sum of its
/// rows' `λ_i s_i`.
fn split_held(rows: &[(usize, [f64; 6])], r: [f64; 6]) -> Vec<(usize, [f64; 6])> {
    let k = rows.len();
    let mut gram = vec![0.0; k * k];
    let mut b = vec![0.0; k];
    for (i, (_, si)) in rows.iter().enumerate() {
        for (j, (_, sj)) in rows.iter().enumerate() {
            gram[i * k + j] = (0..6).map(|c| si[c] * sj[c]).sum();
        }
        b[i] = (0..6).map(|c| si[c] * r[c]).sum();
    }
    let (values, vectors) = crate::linalg::symmetric_eigen(&gram, k);
    let largest = values.iter().copied().fold(0.0f64, f64::max);
    let mut lambda = vec![0.0; k];
    for (value, vector) in values.iter().zip(&vectors) {
        if !(largest > 0.0 && *value > 1e-10 * largest) {
            continue;
        }
        let along: f64 = vector.iter().zip(&b).map(|(v, b)| v * b).sum::<f64>() / value;
        for (l, v) in lambda.iter_mut().zip(vector) {
            *l += along * v;
        }
    }
    let mut out: Vec<(usize, [f64; 6])> = Vec::new();
    for ((support, row), l) in rows.iter().zip(lambda) {
        let index = match out.iter().position(|(s, _)| s == support) {
            Some(index) => index,
            None => {
                out.push((*support, [0.0; 6]));
                out.len() - 1
            }
        };
        for c in 0..6 {
            out[index].1[c] += l * row[c];
        }
    }
    out
}

/// The free combinations of a node whose held combinations are `held`
/// (unit vectors in scaled coordinates): the rest of an orthonormal basis.
fn free_basis(held: &[[f64; 6]]) -> Vec<[f64; 6]> {
    let mut gram = [0.0; 36];
    for row in held {
        for a in 0..6 {
            for b in 0..6 {
                gram[6 * a + b] += row[a] * row[b];
            }
        }
    }
    let (values, vectors) = crate::linalg::symmetric_eigen(&gram, 6);
    values
        .iter()
        .zip(vectors)
        .filter(|(value, _)| **value < 0.5)
        .map(|(_, v)| std::array::from_fn(|k| v[k]))
        .collect()
}

fn young_poisson(elastic: Elastic) -> (f64, f64) {
    let Elastic { lambda, mu } = elastic;
    let e = mu * (3.0 * lambda + 2.0 * mu) / (lambda + mu);
    let nu = lambda / (2.0 * (lambda + mu));
    (e, nu)
}

/// A distributing coupling as checked: its reference node, its name and
/// its solid nodes with their weights.
type Spread<'a> = (usize, &'a str, Vec<(usize, f64)>);

/// A distributing coupling's solid nodes with their weights: on faces, the
/// area each node stands for (`∫ N_k dA` of the boundary triangles; a
/// straight quadratic triangle's corners get none), else one each.
fn spread_weights(
    problem: &StructuralProblem,
    target: &CouplingTarget,
    nodes: &[usize],
) -> Vec<(usize, f64)> {
    let mesh = &problem.mesh;
    match target {
        CouplingTarget::SolidFaces(tags) => {
            let mut weights: std::collections::BTreeMap<usize, f64> =
                nodes.iter().map(|&node| (node, 0.0)).collect();
            for face in mesh.faces_tagged(tags) {
                let ids = mesh.face_nodes(face);
                let x = ids.map(|node| mesh.nodes[node]);
                for point in element::surface_points(&x) {
                    for (k, &node) in ids.iter().enumerate() {
                        *weights.entry(node).or_insert(0.0) += point.shape[k] * point.area;
                    }
                }
            }
            weights.into_iter().collect()
        }
        _ => nodes.iter().map(|&node| (node, 1.0)).collect(),
    }
}

/// A distributing coupling's reference node (at `at`) as its solid
/// nodes' motion: the weighted mean displacement `ū = Σ w u / W` about the
/// nodes' weighted centre `c`, the least-squares rotation
/// `θ = S⁻¹ Σ w r × u` (`r = x − c`, `S = Σ w (|r|² I − r rᵀ)`), and the
/// reference point carried with them, `u_ref = ū + θ × (at − c)`. `None`
/// when the nodes lie on a line (S singular).
fn spread_dofs(
    dofs: &[Dof],
    structural: usize,
    points: &[Vec3],
    weights: &[(usize, f64)],
    at: Vec3,
) -> Option<[Dof; 6]> {
    let total: f64 = weights.iter().map(|(_, w)| w).sum();
    if total.is_nan() || total <= 0.0 {
        return None;
    }
    let mut centre = [0.0; 3];
    for &(node, w) in weights {
        centre = v3::add_scaled(centre, points[node], w / total);
    }
    let mut s = [[0.0; 3]; 3];
    for &(node, w) in weights {
        let r = v3::sub(points[node], centre);
        let rr = v3::dot(r, r);
        for a in 0..3 {
            for b in 0..3 {
                s[a][b] += w * (if a == b { rr } else { 0.0 } - r[a] * r[b]);
            }
        }
    }
    let scale = (s[0][0] + s[1][1] + s[2][2]) / 3.0;
    let (inverse, det) = element::inverse3(s)?;
    if scale.is_nan() || scale <= 0.0 || det.abs() < 1e-9 * scale.powi(3) {
        return None;
    }
    let u = |node: usize, c: usize| &dofs[6 * structural + 3 * node + c];
    let mut mean: [Dof; 3] = Default::default();
    let mut moment: [Dof; 3] = Default::default();
    for &(node, w) in weights {
        let r = v3::sub(points[node], centre);
        for c in 0..3 {
            mean[c].add_scaled(u(node, c), w / total);
        }
        // w r × u
        moment[0].add_scaled(u(node, 2), w * r[1]);
        moment[0].add_scaled(u(node, 1), -w * r[2]);
        moment[1].add_scaled(u(node, 0), w * r[2]);
        moment[1].add_scaled(u(node, 2), -w * r[0]);
        moment[2].add_scaled(u(node, 1), w * r[0]);
        moment[2].add_scaled(u(node, 0), -w * r[1]);
    }
    let mut theta: [Dof; 3] = Default::default();
    for a in 0..3 {
        for b in 0..3 {
            theta[a].add_scaled(&moment[b], inverse[a][b]);
        }
    }
    let d = v3::sub(at, centre);
    let mut out: [Dof; 6] = Default::default();
    out[..3].clone_from_slice(&mean);
    out[3..].clone_from_slice(&theta);
    // + θ × d
    out[0].add_scaled(&theta[1], d[2]);
    out[0].add_scaled(&theta[2], -d[1]);
    out[1].add_scaled(&theta[2], d[0]);
    out[1].add_scaled(&theta[0], -d[2]);
    out[2].add_scaled(&theta[0], d[1]);
    out[2].add_scaled(&theta[1], -d[0]);
    Some(out)
}

fn check(problem: &StructuralProblem) -> Result<Model, FeaError> {
    let n = problem.nodes.len();
    let m = problem.mesh.nodes.len();
    let setup = |text: String| Err(FeaError::Setup(text));
    if problem.beams.is_empty() && problem.shells.is_empty() && problem.mesh.elements.is_empty() {
        return setup("the model has no members, shells or solid bodies".to_owned());
    }
    if !problem.mesh.elements.is_empty() {
        problem.mesh.validate(problem.bodies.len())?;
    }
    let mut elastic = Vec::with_capacity(problem.materials.len());
    for material in &problem.materials {
        elastic.push(material.elastic());
    }
    let material_of = |index: usize, owner: &str| -> Result<(f64, f64), FeaError> {
        match elastic.get(index) {
            Some(Ok(value)) => Ok(young_poisson(*value)),
            Some(Err(e)) => Err(e.clone()),
            None => Err(FeaError::Setup(format!("{owner} names no material"))),
        }
    };
    for member in &problem.members {
        let owner = format!("member {}", member.name);
        material_of(member.material, &owner)?;
        let Some(section) = problem.sections.get(member.section) else {
            return setup(format!("{owner} names no section"));
        };
        let positive = |v: f64| v.is_finite() && v > 0.0;
        if !(positive(section.area)
            && positive(section.principal[0])
            && positive(section.principal[1])
            && positive(section.torsion_constant)
            && positive(section.shear_areas[0])
            && positive(section.shear_areas[1]))
        {
            return setup(format!("the section of {owner} has no area or stiffness"));
        }
    }
    for body in &problem.shell_bodies {
        let owner = format!("shell {}", body.name);
        material_of(body.material, &owner)?;
        if !(body.thickness.is_finite() && body.thickness > 0.0) {
            return setup(format!("the thickness of {owner} must be positive"));
        }
    }
    for body in &problem.bodies {
        material_of(body.material, &format!("body {}", body.name))?;
    }
    for beam in &problem.beams {
        if beam.member >= problem.members.len() || beam.nodes.iter().any(|&i| i >= n) {
            return setup("a beam element names a member or node out of range".to_owned());
        }
        let member = &problem.members[beam.member];
        let [a, b] = beam.nodes.map(|i| problem.nodes[i]);
        if BeamAxes::new(a, b, member.section_y, &problem.sections[member.section]).is_none() {
            return setup(format!(
                "member {} has an element of no length or its section's direction runs along it",
                member.name
            ));
        }
    }
    for shell in &problem.shells {
        if shell.body >= problem.shell_bodies.len() || shell.nodes.iter().any(|&i| i >= n) {
            return setup("a shell element names a body or node out of range".to_owned());
        }
    }
    // Supports.
    let solid_supports: Vec<Support> = problem
        .supports
        .iter()
        .filter_map(|s| match s {
            StructuralSupport::Solid(support) => Some(support.clone()),
            StructuralSupport::Nodes { .. } | StructuralSupport::Held { .. } => None,
        })
        .collect();
    let constraints = if m > 0 {
        Some(Constraints::build(&problem.mesh, &solid_supports)?)
    } else if !solid_supports.is_empty() {
        return setup(format!(
            "support {} holds a solid, but the model has no solid bodies",
            solid_supports[0].name
        ));
    } else {
        None
    };
    let mut node_support: Vec<[Option<(f64, usize)>; 6]> = vec![[None; 6]; n];
    // Held rows (mitcad#4809): each node's rows per support, then each
    // support's independent combinations at the node.
    let mut raw_held: Vec<Vec<(usize, [f64; 6])>> = vec![Vec::new(); n];
    for (index, support) in problem.supports.iter().enumerate() {
        let StructuralSupport::Held { name, rows } = support else {
            continue;
        };
        if rows.is_empty() || rows.iter().any(|(node, _)| *node >= n) {
            return setup(format!("support {name} selects nothing in the model"));
        }
        if rows
            .iter()
            .any(|(_, row)| row.iter().any(|v| !v.is_finite()))
        {
            return setup(format!(
                "support {name} holds a direction that is not a number"
            ));
        }
        for (node, row) in rows {
            raw_held[*node].push((index, *row));
        }
    }
    let mut node_held: Vec<Vec<(usize, [f64; 6])>> = vec![Vec::new(); n];
    let mut held_scale = vec![1.0; n];
    for node in 0..n {
        if raw_held[node].is_empty() {
            continue;
        }
        let scale = raw_held[node]
            .iter()
            .map(|(_, row)| v3::norm([row[3], row[4], row[5]]))
            .fold(1.0f64, f64::max);
        held_scale[node] = scale;
        let mut supports: Vec<usize> = raw_held[node].iter().map(|(s, _)| *s).collect();
        supports.sort_unstable();
        supports.dedup();
        for support in supports {
            let rows: Vec<[f64; 6]> = raw_held[node]
                .iter()
                .filter(|(s, _)| *s == support)
                .map(|(_, row)| *row)
                .collect();
            for row in held_basis(&rows, scale) {
                node_held[node].push((support, row));
            }
        }
    }
    for (index, support) in problem.supports.iter().enumerate() {
        let StructuralSupport::Nodes {
            name,
            nodes,
            values,
        } = support
        else {
            continue;
        };
        if nodes.is_empty() || nodes.iter().any(|&i| i >= n) {
            return setup(format!("support {name} selects nothing in the model"));
        }
        for &node in nodes {
            if let Some((other, _)) = node_held[node].first() {
                return setup(format!(
                    "supports {} and {name} hold one node in different ways",
                    problem.supports[*other].name()
                ));
            }
            for (c, value) in values.iter().enumerate() {
                let Some(value) = value else { continue };
                match node_support[node][c] {
                    Some((other, by)) if (other - value).abs() > 1e-12 * other.abs().max(1.0) => {
                        return setup(format!(
                            "supports {} and {name} prescribe different values at one node",
                            problem.supports[by].name()
                        ));
                    }
                    _ => node_support[node][c] = Some((*value, index)),
                }
            }
        }
    }
    // Couplings: which nodes are tied to which reference node.
    let mut structural_master: Vec<Option<usize>> = vec![None; n];
    let mut solid_master: Vec<Option<usize>> = vec![None; m];
    // Distributing couplings: each one's reference node and its solid
    // nodes with their weights; the solid nodes they spread onto.
    let mut distributing: Vec<Spread<'_>> = Vec::new();
    let mut spread_onto = vec![false; m];
    for coupling in &problem.couplings {
        let name = &coupling.name;
        if coupling.node >= n {
            return setup(format!("coupling {name} names no reference node"));
        }
        let solid_nodes: Vec<usize> = match &coupling.target {
            CouplingTarget::SolidFaces(tags) => {
                crate::setup::Selection::faces(tags).nodes(&problem.mesh)
            }
            CouplingTarget::SolidNodes(nodes) => nodes.clone(),
            CouplingTarget::Nodes(_) => Vec::new(),
        };
        let structural: &[usize] = match &coupling.target {
            CouplingTarget::Nodes(nodes) => nodes,
            _ => &[],
        };
        if solid_nodes.is_empty() && structural.is_empty() {
            return setup(format!("coupling {name} ties nothing"));
        }
        if coupling.distributing {
            if !structural.is_empty() {
                return setup(format!("coupling {name} spreads onto a solid's nodes only"));
            }
            if node_support[coupling.node].iter().any(Option::is_some)
                || !node_held[coupling.node].is_empty()
            {
                return setup(format!(
                    "coupling {name} spreads its node onto a solid: support the solid, not the node"
                ));
            }
            if distributing.iter().any(|(r, _, _)| *r == coupling.node) {
                return setup(format!(
                    "coupling {name}'s reference node is spread by another coupling"
                ));
            }
            for &node in &solid_nodes {
                if node >= m {
                    return setup(format!("coupling {name} names a solid node out of range"));
                }
                if solid_master[node].is_some() {
                    return setup(format!("coupling {name} ties nodes another coupling ties"));
                }
                spread_onto[node] = true;
            }
            distributing.push((
                coupling.node,
                name.as_str(),
                spread_weights(problem, &coupling.target, &solid_nodes),
            ));
            continue;
        }
        for &node in &solid_nodes {
            if node >= m {
                return setup(format!("coupling {name} names a solid node out of range"));
            }
            if solid_master[node].is_some() || spread_onto[node] {
                return setup(format!("coupling {name} ties nodes another coupling ties"));
            }
            if constraints
                .as_ref()
                .is_some_and(|c| c.bases[node].fixed > 0)
            {
                return setup(format!(
                    "coupling {name} ties nodes a support holds: support the reference node instead"
                ));
            }
            solid_master[node] = Some(coupling.node);
        }
        for &node in structural {
            if node >= n || node == coupling.node {
                return setup(format!("coupling {name} names a node out of range"));
            }
            if structural_master[node].is_some() {
                return setup(format!("coupling {name} ties nodes another coupling ties"));
            }
            if node_support[node].iter().any(Option::is_some) || !node_held[node].is_empty() {
                return setup(format!(
                    "coupling {name} ties nodes a support holds: support the reference node instead"
                ));
            }
            structural_master[node] = Some(coupling.node);
        }
    }
    for coupling in &problem.couplings {
        if structural_master[coupling.node].is_some() {
            return setup(format!(
                "coupling {}'s reference node is tied by another coupling",
                coupling.name
            ));
        }
    }
    // Bonded contacts between the solid bodies (mitcad#4809): a node a
    // support holds in any direction or a coupling ties stays its own.
    let ties = if problem.contacts.is_empty() {
        crate::contacts::Ties::none(m)
    } else {
        if let Some(contact) = problem.contacts.iter().find(|c| !c.kind.is_bonded()) {
            return setup(format!(
                "contact {} opens and slides: a model with beams or shells takes bonded contacts only",
                contact.name
            ));
        }
        if m == 0 {
            return setup(format!(
                "contact {} joins solids, but the model has no solid bodies",
                problem.contacts[0].name
            ));
        }
        crate::contacts::tie_held(&problem.mesh, &problem.contacts, |node| {
            solid_master[node].is_some()
                || spread_onto[node]
                || constraints
                    .as_ref()
                    .is_some_and(|c| c.bases[node].fixed > 0)
        })?
    };
    // The joints' turns that no member, shell, coupling or support resists
    // are held: a plane truss's about the plane's normal (mitcad#6634).
    let mut attached: Vec<bool> = node_held
        .iter()
        .map(|rows| {
            rows.iter()
                .any(|(_, row)| row[3..].iter().any(|v| v.abs() > 1e-9))
        })
        .collect();
    // Members' ends tied in one point are one joint; a rigid arm between
    // them gives its turn a stiffness of its own.
    let mut joint: Vec<usize> = (0..n).collect();
    for coupling in &problem.couplings {
        let at = problem.nodes[coupling.node];
        let ends: &[usize] = match &coupling.target {
            CouplingTarget::Nodes(nodes) => nodes,
            _ => &[],
        };
        let near = |node: &usize| v3::distance(problem.nodes[*node], at) < 1e-6;
        if !ends.is_empty() && ends.iter().all(near) {
            for &node in ends {
                joint[node] = coupling.node;
            }
        } else {
            attached[coupling.node] = true;
            for &node in ends {
                attached[node] = true;
            }
        }
    }
    for node in problem.shells.iter().flat_map(|s| s.nodes) {
        attached[joint[node]] = true;
    }
    let idle = IdleTurns::find(&problem.nodes, &problem.beams, &joint, &attached, &|dof| {
        node_support[dof / 6][dof % 6].is_some()
    });
    // Number the unknowns.
    let total = 6 * n + 3 * m;
    let mut dofs = vec![Dof::default(); total];
    let mut owners = Vec::new();
    for node in 0..n {
        if structural_master[node].is_some() || distributing.iter().any(|(r, _, _)| *r == node) {
            continue;
        }
        // A node held in combinations of its degrees of freedom
        // (mitcad#4809): its free combinations are the unknowns.
        if !node_held[node].is_empty() {
            let scale = held_scale[node];
            let mut held: Vec<[f64; 6]> = node_held[node].iter().map(|(_, row)| *row).collect();
            for dof in idle.held.iter().filter(|dof| **dof / 6 == node) {
                held.push(std::array::from_fn(|c| f64::from(c == dof % 6)));
            }
            for free in free_basis(&held) {
                let largest = (0..6)
                    .max_by(|&a, &b| free[a].abs().total_cmp(&free[b].abs()))
                    .unwrap_or(0);
                for c in 0..6 {
                    let factor = if c < 3 { free[c] } else { free[c] / scale };
                    if factor != 0.0 {
                        dofs[6 * node + c].terms.push((owners.len(), factor));
                    }
                }
                owners.push(6 * node + largest);
            }
            continue;
        }
        for c in 0..6 {
            let dof = &mut dofs[6 * node + c];
            match node_support[node][c] {
                Some((value, _)) => dof.constant = value,
                None if idle.held.contains(&(6 * node + c)) => {}
                None => {
                    dof.terms.push((owners.len(), 1.0));
                    owners.push(6 * node + c);
                }
            }
        }
    }
    for node in 0..m {
        if solid_master[node].is_some() || ties.is_tied(node) {
            continue;
        }
        let basis =
            constraints
                .as_ref()
                .map(|c| c.bases[node])
                .unwrap_or(crate::constraints::NodeBasis {
                    axes: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
                    global: true,
                    fixed: 0,
                    values: [0.0; 3],
                });
        let mut local = Vec::with_capacity(3);
        for k in 0..3 {
            if k < basis.fixed {
                local.push(Dof {
                    terms: Vec::new(),
                    constant: basis.values[k],
                });
            } else {
                local.push(Dof {
                    terms: vec![(owners.len(), 1.0)],
                    constant: 0.0,
                });
                owners.push(6 * n + 3 * node + k);
            }
        }
        for c in 0..3 {
            let mut dof = Dof::default();
            for k in 0..3 {
                dof.add_scaled(&local[k], basis.axes[k][c]);
            }
            dofs[6 * n + 3 * node + c] = dof;
        }
    }
    // The distributing couplings' reference nodes through their solid
    // nodes (before the rigid couplings, whose reference node may be one).
    for (reference, name, weights) in &distributing {
        let spread = spread_dofs(
            &dofs,
            n,
            &problem.mesh.nodes,
            weights,
            problem.nodes[*reference],
        )
        .ok_or_else(|| {
            FeaError::Setup(format!(
                "coupling {name}'s nodes lie on a line, so it cannot carry a turn"
            ))
        })?;
        for (c, dof) in spread.into_iter().enumerate() {
            dofs[6 * reference + c] = dof;
        }
    }
    // The tied nodes through their reference nodes.
    let rigid = |dofs: &[Dof], master: usize, at: Vec3| -> [Dof; 3] {
        let r = v3::sub(at, problem.nodes[master]);
        let u = |c: usize| &dofs[6 * master + c];
        let t = |c: usize| &dofs[6 * master + 3 + c];
        let mut out: [Dof; 3] = Default::default();
        // u + θ × r
        for c in 0..3 {
            out[c].add_scaled(u(c), 1.0);
        }
        out[0].add_scaled(t(1), r[2]);
        out[0].add_scaled(t(2), -r[1]);
        out[1].add_scaled(t(2), r[0]);
        out[1].add_scaled(t(0), -r[2]);
        out[2].add_scaled(t(0), r[1]);
        out[2].add_scaled(t(1), -r[0]);
        out
    };
    for node in 0..m {
        if let Some(master) = solid_master[node] {
            let tied = rigid(&dofs, master, problem.mesh.nodes[node]);
            for (c, dof) in tied.into_iter().enumerate() {
                dofs[6 * n + 3 * node + c] = dof;
            }
        }
    }
    for node in 0..n {
        if let Some(master) = structural_master[node] {
            let tied = rigid(&dofs, master, problem.nodes[node]);
            for (c, dof) in tied.into_iter().enumerate() {
                dofs[6 * node + c] = dof;
            }
            for c in 0..3 {
                dofs[6 * node + 3 + c] = dofs[6 * master + 3 + c].clone();
            }
        }
    }
    // The bonded contacts' tied nodes through their masters (mitcad#4809),
    // whose expressions are complete now.
    for node in 0..m {
        let Some(parts) = ties.parts[node].as_deref() else {
            continue;
        };
        for c in 0..3 {
            let mut dof = Dof::default();
            for &(master, weight) in parts {
                let from = dofs[6 * n + 3 * master + c].clone();
                dof.add_scaled(&from, weight);
            }
            dofs[6 * n + 3 * node + c] = dof;
        }
    }
    let equations = owners.len();
    let model = Model {
        elastic: (0..problem.materials.len())
            .map(|i| match &elastic[i] {
                Ok(value) => young_poisson(*value),
                Err(_) => (0.0, 0.0),
            })
            .collect(),
        dofs,
        equations,
        owners,
        constraints,
        node_support,
        node_held,
        held_scale,
        idle,
    };
    held(problem, &model)?;
    Ok(model)
}

/// Every connected part of the model holds a support (else it would move
/// freely): its first member, shell or body is named.
fn held(problem: &StructuralProblem, model: &Model) -> Result<(), FeaError> {
    let n = problem.nodes.len();
    let m = problem.mesh.nodes.len();
    let mut parent: Vec<usize> = (0..n + m).collect();
    fn find(parent: &mut [usize], mut i: usize) -> usize {
        while parent[i] != i {
            parent[i] = parent[parent[i]];
            i = parent[i];
        }
        i
    }
    fn union(parent: &mut [usize], a: usize, b: usize) {
        let (ra, rb) = (find(parent, a), find(parent, b));
        if ra != rb {
            parent[ra] = rb;
        }
    }
    for beam in &problem.beams {
        union(&mut parent, beam.nodes[0], beam.nodes[1]);
    }
    for shell in &problem.shells {
        for k in 1..4 {
            union(&mut parent, shell.nodes[0], shell.nodes[k]);
        }
    }
    for element in &problem.mesh.elements {
        for k in 1..10 {
            union(&mut parent, n + element.nodes[0], n + element.nodes[k]);
        }
    }
    // A degree of freedom tied to another node's joins them; a node a
    // support holds holds its part.
    let mut eq_node = vec![usize::MAX; model.equations];
    for (eq, &owner) in model.owners.iter().enumerate() {
        eq_node[eq] = if owner < 6 * n {
            owner / 6
        } else {
            n + (owner - 6 * n) / 3
        };
    }
    let mut supported = vec![false; n + m];
    for (node, held) in model.node_support.iter().enumerate() {
        supported[node] = held.iter().any(Option::is_some) || !model.node_held[node].is_empty();
    }
    if let Some(constraints) = &model.constraints {
        for (node, basis) in constraints.bases.iter().enumerate() {
            supported[n + node] =
                basis.fixed > 0 || !constraints.springs.directions(node).is_empty();
        }
    }
    for (index, dof) in model.dofs.iter().enumerate() {
        let node = if index < 6 * n {
            index / 6
        } else {
            n + (index - 6 * n) / 3
        };
        for &(eq, _) in &dof.terms {
            union(&mut parent, node, eq_node[eq]);
        }
    }
    for coupling in &problem.couplings {
        let tied: Vec<usize> = match &coupling.target {
            CouplingTarget::SolidFaces(tags) => crate::setup::Selection::faces(tags)
                .nodes(&problem.mesh)
                .into_iter()
                .map(|node| n + node)
                .collect(),
            CouplingTarget::SolidNodes(nodes) => nodes.iter().map(|node| n + node).collect(),
            CouplingTarget::Nodes(nodes) => nodes.clone(),
        };
        for node in tied {
            union(&mut parent, coupling.node, node);
        }
    }
    let mut held_root = vec![false; n + m];
    for node in 0..n + m {
        if supported[node] {
            let root = find(&mut parent, node);
            held_root[root] = true;
        }
    }
    let used: Vec<usize> = problem
        .beams
        .iter()
        .flat_map(|b| b.nodes)
        .chain(problem.shells.iter().flat_map(|s| s.nodes))
        .chain(problem.mesh.elements.iter().map(|e| n + e.nodes[0]))
        .collect();
    for &node in &used {
        let root = find(&mut parent, node);
        if !held_root[root] {
            return Err(FeaError::Setup(format!(
                "{} is held by no support: it would move freely",
                node_owner(problem, node)
            )));
        }
    }
    let roots: Vec<usize> = (0..n + m).map(|node| find(&mut parent, node)).collect();
    let mut checked = vec![false; n + m];
    for node in used {
        let root = roots[node];
        if std::mem::replace(&mut checked[root], true) {
            continue;
        }
        let motions = free_motions(problem, model, |node| roots[node] == root);
        if !motions.is_empty() {
            return Err(FeaError::Setup(format!(
                "{} is not held enough: it can {}",
                node_owner(problem, node),
                join_words(&motions)
            )));
        }
    }
    Ok(())
}

/// The rigid motions, in words, that the supports of one connected part
/// (`in_part`, by node: the structural ones, then the solids') leave it: the
/// motions `t + θ × (x − c)` that meet every held direction. The solve
/// cannot be trusted to find them: rounding leaves the last pivot of a model
/// of thousands of unknowns far above zero (Higham, Cholesky factorization,
/// WIREs Computational Statistics 1, 2009: the backward error grows with the
/// size), and the part then gets an ordinary stress. A hinge inside the part
/// is not seen here ([`moved_away`] sees it).
fn free_motions(
    problem: &StructuralProblem,
    model: &Model,
    in_part: impl Fn(usize) -> bool,
) -> Vec<String> {
    let n = problem.nodes.len();
    // Each held row: where, along what, and about what.
    let mut rows: Vec<(Vec3, Vec3, Vec3)> = Vec::new();
    for (node, at) in problem.nodes.iter().enumerate() {
        if !in_part(node) {
            continue;
        }
        for (c, value) in model.node_support[node].iter().enumerate() {
            if value.is_some() {
                let mut row = [0.0; 6];
                row[c] = 1.0;
                rows.push((*at, [row[0], row[1], row[2]], [row[3], row[4], row[5]]));
            }
        }
        let scale = model.held_scale[node];
        for (_, row) in &model.node_held[node] {
            rows.push((
                *at,
                [row[0], row[1], row[2]],
                v3::scale([row[3], row[4], row[5]], scale),
            ));
        }
    }
    if let Some(constraints) = &model.constraints {
        for (node, basis) in constraints.bases.iter().enumerate() {
            if !in_part(n + node) {
                continue;
            }
            let held = basis.axes.iter().take(basis.fixed);
            for d in held.chain(constraints.springs.directions(node)) {
                rows.push((problem.mesh.nodes[node], *d, [0.0; 3]));
            }
        }
    }
    // About the supports' own middle and over their own reach, so that a
    // small support of a long part holds it as well as a large one.
    let mut centre = [0.0; 3];
    for (at, _, _) in &rows {
        centre = v3::add_scaled(centre, *at, 1.0 / rows.len() as f64);
    }
    let reach = rows
        .iter()
        .map(|(at, _, _)| v3::distance(*at, centre))
        .fold(0.0, f64::max);
    let size = if reach > 0.0 { reach } else { 1.0 };
    let mut g = [0.0; 36];
    for (at, along, about) in &rows {
        let turn = v3::scale(
            v3::add(v3::cross(v3::sub(*at, centre), *along), *about),
            1.0 / size,
        );
        let row = [along[0], along[1], along[2], turn[0], turn[1], turn[2]];
        let square: f64 = row.iter().map(|v| v * v).sum();
        if square.is_nan() || square <= 0.0 {
            continue;
        }
        for i in 0..6 {
            for j in 0..6 {
                g[i * 6 + j] += row[i] * row[j] / square;
            }
        }
    }
    crate::rigid::motions_left(&g, 1e-12)
}

/// Refuses a solution in which the model moves over ten times its own size:
/// a hinge inside it lets a part turn or slide, whose last pivot rounding
/// kept from zero, and its stresses are worth nothing.
fn moved_away(problem: &StructuralProblem, dofs: &[Dof], u: &[f64]) -> Result<(), FeaError> {
    let n = problem.nodes.len();
    // The nodes of its members, shells and solids: a node joined to nothing
    // is not the model's.
    let mut used = vec![false; n + problem.mesh.nodes.len()];
    let structural = problem.beams.iter().flat_map(|b| b.nodes);
    for node in structural.chain(problem.shells.iter().flat_map(|s| s.nodes)) {
        used[node] = true;
    }
    for element in &problem.mesh.elements {
        for node in element.nodes {
            used[n + node] = true;
        }
    }
    let mut low = [f64::INFINITY; 3];
    let mut high = [f64::NEG_INFINITY; 3];
    // The largest movement, and the largest a support itself prescribes.
    let mut largest = (0.0f64, 0usize);
    let mut prescribed = 0.0f64;
    let points = problem.nodes.iter().chain(&problem.mesh.nodes);
    for (node, at) in points.enumerate().filter(|(node, _)| used[*node]) {
        for c in 0..3 {
            low[c] = low[c].min(at[c]);
            high[c] = high[c].max(at[c]);
        }
        let first = if node < n {
            6 * node
        } else {
            6 * n + 3 * (node - n)
        };
        let moved = v3::norm([u[first], u[first + 1], u[first + 2]]);
        if moved.is_nan() || moved > largest.0 {
            largest = (moved, node);
        }
        for dof in &dofs[first..first + 3] {
            prescribed = prescribed.max(dof.constant.abs());
        }
    }
    let size = v3::distance(low, high) + prescribed;
    if largest.0 <= 10.0 * size {
        return Ok(());
    }
    Err(FeaError::Setup(format!(
        "{} moves more than ten times the model's size: a joint lets it turn or slide freely, or its load is far too large",
        node_owner(problem, largest.1)
    )))
}

/// The beam element's matrices: local stiffness (condensed at pinned
/// ends), transformation and axes.
struct BeamData {
    k_local: [[f64; 12]; 12],
    t: [[f64; 12]; 12],
    axes: BeamAxes,
    length: f64,
    released: Vec<usize>,
}

fn beam_data(problem: &StructuralProblem, model: &Model, beam: &BeamElement) -> BeamData {
    let member = &problem.members[beam.member];
    let section = &problem.sections[member.section];
    let [a, b] = beam.nodes.map(|i| problem.nodes[i]);
    let axes = BeamAxes::new(a, b, member.section_y, section).expect("checked");
    let length = v3::distance(a, b);
    let (e, nu) = model.elastic[member.material];
    let stiffness = BeamStiffness::of(section, e, nu);
    let mut k_local = beam::local_stiffness(length, &stiffness);
    let released: Vec<usize> = (0..2)
        .filter(|&end| beam.pinned[end])
        .flat_map(beam::released_dofs)
        .collect();
    let mut nothing = [0.0; 12];
    beam::condense(&mut k_local, &mut nothing, &released);
    let t = beam::transformation(&axes, section.centroid, section.shear_centre);
    BeamData {
        k_local,
        t,
        axes,
        length,
        released,
    }
}

fn shell_geometry(
    problem: &StructuralProblem,
    shell: &ShellElement,
    normals: &[Vec3],
) -> ShellGeometry {
    let points = shell.nodes.map(|i| problem.nodes[i]);
    // The element's own normal at each corner; the node's averaged one
    // where it is within 10° of it (a smooth surface), reversed when the
    // element faces the other way.
    let mut directors = [[0.0; 3]; 4];
    for k in 0..4 {
        let next = points[(k + 1) % 4];
        let prev = points[(k + 3) % 4];
        let own = v3::unit(v3::cross(
            v3::sub(next, points[k]),
            v3::sub(prev, points[k]),
        ))
        .unwrap_or([0.0, 0.0, 1.0]);
        let node = normals[shell.nodes[k]];
        let dot = v3::dot(node, own);
        directors[k] = if dot > 0.985 {
            node
        } else if dot < -0.985 {
            v3::scale(node, -1.0)
        } else {
            own
        };
    }
    ShellGeometry {
        points,
        directors,
        thickness: problem.shell_bodies[shell.body].thickness,
    }
}

/// Each structural node's mean shell normal (oriented by its first
/// element; zero where no shell has it).
fn shell_normals(problem: &StructuralProblem) -> Vec<Vec3> {
    let mut normals = vec![[0.0; 3]; problem.nodes.len()];
    for shell in &problem.shells {
        let p = shell.nodes.map(|i| problem.nodes[i]);
        let normal = v3::cross(v3::sub(p[2], p[0]), v3::sub(p[3], p[1]));
        for &node in &shell.nodes {
            let sign = if v3::dot(normals[node], normal) < 0.0 {
                -1.0
            } else {
                1.0
            };
            normals[node] = v3::add_scaled(normals[node], normal, sign);
        }
    }
    normals
        .into_iter()
        .map(|n| v3::unit(n).unwrap_or([0.0; 3]))
        .collect()
}

/// An element's matrix and the model's degrees of freedom it acts on.
struct ElementMatrix {
    dofs: Vec<usize>,
    k: Vec<f64>,
}

fn element_matrices(
    problem: &StructuralProblem,
    model: &Model,
    normals: &[Vec3],
    control: &Control,
) -> Result<Vec<ElementMatrix>, FeaError> {
    let n = problem.nodes.len();
    let mut out = Vec::with_capacity(
        problem.beams.len() + problem.shells.len() + problem.mesh.elements.len(),
    );
    for beam in &problem.beams {
        let data = beam_data(problem, model, beam);
        let k = beam::to_global(&data.k_local, &data.t);
        let dofs = beam
            .nodes
            .iter()
            .flat_map(|&node| (0..6).map(move |c| 6 * node + c))
            .collect();
        out.push(ElementMatrix {
            dofs,
            k: k.iter().flatten().copied().collect(),
        });
    }
    for (index, shell) in problem.shells.iter().enumerate() {
        if index % 256 == 0 {
            control.check()?;
        }
        let body = &problem.shell_bodies[shell.body];
        let (e, nu) = model.elastic[body.material];
        let geo = shell_geometry(problem, shell, normals);
        let k = shell::stiffness(&geo, ShellMaterial { e, nu }).ok_or_else(|| {
            FeaError::InvalidMesh(format!(
                "a shell element of {} is flat or folded",
                body.name
            ))
        })?;
        let dofs = shell
            .nodes
            .iter()
            .flat_map(|&node| (0..6).map(move |c| 6 * node + c))
            .collect();
        out.push(ElementMatrix {
            dofs,
            k: k.iter().flatten().copied().collect(),
        });
    }
    for (index, element) in problem.mesh.elements.iter().enumerate() {
        if index % 256 == 0 {
            control.check()?;
        }
        let material = problem.bodies[element.body].material;
        let elastic = problem.materials[material].elastic()?;
        let mut k = element::stiffness(&problem.mesh.element_points(index), elastic)
            .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is inverted or flat")))?;
        // The elastic supports on the solids' faces (mitcad#6151).
        if let Some(constraints) = &model.constraints {
            constraints.springs.add_to(index, &mut k);
        }
        let dofs = element
            .nodes
            .iter()
            .flat_map(|&node| (0..3).map(move |c| 6 * n + 3 * node + c))
            .collect();
        out.push(ElementMatrix {
            dofs,
            k: k.iter().flatten().copied().collect(),
        });
    }
    Ok(out)
}

/// The loads of `load` on the model's degrees of freedom, and each beam
/// element's local load per length (for its internal forces).
fn load_vector(
    problem: &StructuralProblem,
    model: &Model,
    normals: &[Vec3],
    load: &StructuralLoad,
    f: &mut [f64],
    beam_q: &mut [[f64; 3]],
    factor: f64,
) -> Result<(), FeaError> {
    let n = problem.nodes.len();
    let name = load.name();
    let nothing = || FeaError::Setup(format!("load {name} selects nothing in the model"));
    let density = |material: usize| problem.materials[material].required_density();
    let member_load = |members: &[usize],
                       per_length: &dyn Fn(usize) -> Result<Vec3, FeaError>,
                       f: &mut [f64],
                       beam_q: &mut [[f64; 3]]|
     -> Result<bool, FeaError> {
        let mut any = false;
        for (index, beam) in problem.beams.iter().enumerate() {
            if !members.contains(&beam.member) {
                continue;
            }
            any = true;
            let q = v3::scale(per_length(beam.member)?, factor);
            let data = beam_data(problem, model, beam);
            let local = [
                v3::dot(q, data.axes.x),
                v3::dot(q, data.axes.e1),
                v3::dot(q, data.axes.e2),
            ];
            for c in 0..3 {
                beam_q[index][c] += local[c];
            }
            let mut fl = beam::uniform_load(data.length, local);
            // The pinned ends' load moments go to the other degrees of
            // freedom as the condensed stiffness carries them.
            if !data.released.is_empty() {
                let mut k = full_local(problem, model, beam, data.length);
                beam::condense(&mut k, &mut fl, &data.released);
            }
            let fg = beam::force_to_global(&fl, &data.t);
            for (k, &node) in beam.nodes.iter().enumerate() {
                for c in 0..6 {
                    f[6 * node + c] += fg[6 * k + c];
                }
            }
        }
        Ok(any)
    };
    match load {
        StructuralLoad::Solid(load) => {
            if problem.mesh.elements.is_empty() {
                return Err(nothing());
            }
            let forces = loads::nodal_forces(&problem.mesh, load, &|body| {
                density(problem.bodies[body].material)
            })?;
            for (node, force) in forces.iter().enumerate() {
                for c in 0..3 {
                    f[6 * n + 3 * node + c] += factor * force[c];
                }
            }
        }
        StructuralLoad::Nodes {
            nodes,
            force,
            moment,
            ..
        } => {
            if nodes.is_empty() || nodes.iter().any(|&i| i >= n) {
                return Err(nothing());
            }
            let share = factor / nodes.len() as f64;
            for &node in nodes {
                for c in 0..3 {
                    f[6 * node + c] += share * force[c];
                    f[6 * node + 3 + c] += share * moment[c];
                }
            }
        }
        StructuralLoad::NodeForces { forces, .. } => {
            if forces.is_empty() || forces.iter().any(|(node, _)| *node >= n) {
                return Err(nothing());
            }
            for (node, values) in forces {
                for c in 0..6 {
                    f[6 * node + c] += factor * values[c];
                }
            }
        }
        StructuralLoad::Members {
            members,
            per_length,
            ..
        } => {
            if !member_load(members, &|_| Ok(*per_length), f, beam_q)? {
                return Err(nothing());
            }
        }
        StructuralLoad::ShellPressure {
            elements, pressure, ..
        } => {
            if elements.is_empty() || elements.iter().any(|&e| e >= problem.shells.len()) {
                return Err(nothing());
            }
            for &element in elements {
                let shell = &problem.shells[element];
                let geo = shell_geometry(problem, shell, normals);
                let forces = shell::pressure_forces(&geo, *pressure * factor);
                for (k, &node) in shell.nodes.iter().enumerate() {
                    for c in 0..3 {
                        f[6 * node + c] += forces[k][c];
                    }
                }
            }
        }
        StructuralLoad::ShellForce {
            elements, force, ..
        } => {
            if elements.is_empty() || elements.iter().any(|&e| e >= problem.shells.len()) {
                return Err(nothing());
            }
            let geometries: Vec<ShellGeometry> = elements
                .iter()
                .map(|&e| shell_geometry(problem, &problem.shells[e], normals))
                .collect();
            let area: f64 = geometries.iter().map(shell::area).sum();
            if area.is_nan() || area <= 0.0 {
                return Err(nothing());
            }
            let traction = v3::scale(*force, factor / area);
            for (&element, geo) in elements.iter().zip(&geometries) {
                let forces = shell::area_forces(geo, traction);
                for (k, &node) in problem.shells[element].nodes.iter().enumerate() {
                    for c in 0..3 {
                        f[6 * node + c] += forces[k][c];
                    }
                }
            }
        }
        StructuralLoad::Gravity { acceleration, .. } => {
            let all: Vec<usize> = (0..problem.members.len()).collect();
            member_load(
                &all,
                &|member| {
                    let m = &problem.members[member];
                    let rho = density(m.material)?;
                    Ok(v3::scale(
                        *acceleration,
                        rho * problem.sections[m.section].area,
                    ))
                },
                f,
                beam_q,
            )?;
            for shell in &problem.shells {
                let body = &problem.shell_bodies[shell.body];
                let rho = density(body.material)?;
                let geo = shell_geometry(problem, shell, normals);
                let q = v3::scale(*acceleration, rho * body.thickness * factor);
                let forces = shell::area_forces(&geo, q);
                for (k, &node) in shell.nodes.iter().enumerate() {
                    for c in 0..3 {
                        f[6 * node + c] += forces[k][c];
                    }
                }
            }
            if !problem.mesh.elements.is_empty() {
                // The point masses on solid faces weigh with it
                // (mitcad#6151).
                let mut solid = vec![Load {
                    name: name.to_owned(),
                    kind: LoadKind::Gravity {
                        acceleration: *acceleration,
                    },
                }];
                solid.extend(problem.loads.iter().filter_map(|load| match load {
                    StructuralLoad::Solid(load)
                        if matches!(load.kind, LoadKind::PointMass { .. }) =>
                    {
                        Some(load.clone())
                    }
                    _ => None,
                }));
                let forces = loads::forces_of(&problem.mesh, &solid, 0, &|body| {
                    density(problem.bodies[body].material)
                })?;
                for (node, force) in forces.iter().enumerate() {
                    for c in 0..3 {
                        f[6 * n + 3 * node + c] += factor * force[c];
                    }
                }
            }
        }
    }
    Ok(())
}

/// A beam element's local stiffness before condensation.
fn full_local(
    problem: &StructuralProblem,
    model: &Model,
    beam: &BeamElement,
    length: f64,
) -> [[f64; 12]; 12] {
    let member = &problem.members[beam.member];
    let (e, nu) = model.elastic[member.material];
    beam::local_stiffness(
        length,
        &BeamStiffness::of(&problem.sections[member.section], e, nu),
    )
}

/// Checks the model without solving: materials, sections, thicknesses,
/// supports, couplings, and every part held by a support.
pub fn precheck_structure(problem: &StructuralProblem) -> Result<(), FeaError> {
    check(problem).map(|_| ())
}

/// Solves the mixed model's linear static analysis for every load case.
pub fn solve_structure(
    problem: &StructuralProblem,
    settings: &SolverSettings,
    control: &Control,
) -> Result<StructuralSolution, FeaError> {
    control.report(Stage::Check, 0.0);
    let model = check(problem)?;
    control.report(Stage::Check, 1.0);
    let n = problem.nodes.len();
    let m = problem.mesh.nodes.len();
    let total = 6 * n + 3 * m;
    let normals = shell_normals(problem);
    control.report(Stage::Assembly, 0.0);
    let elements = element_matrices(problem, &model, &normals, control)?;
    // The pattern.
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); model.equations];
    for element in &elements {
        let mut eqs: Vec<usize> = element
            .dofs
            .iter()
            .flat_map(|&d| model.dofs[d].terms.iter().map(|(eq, _)| *eq))
            .collect();
        eqs.sort_unstable();
        eqs.dedup();
        for &a in &eqs {
            rows[a].extend_from_slice(&eqs);
        }
    }
    for row in &mut rows {
        row.sort_unstable();
        row.dedup();
    }
    let mut k = CsrMatrix::from_pattern(rows);
    // The prescribed values' forces, the same in every case.
    let mut prescribed = vec![0.0; model.equations];
    for (index, element) in elements.iter().enumerate() {
        if index % 256 == 0 {
            control.check()?;
        }
        let size = element.dofs.len();
        for (i, &di) in element.dofs.iter().enumerate() {
            let dof_i = &model.dofs[di];
            for (j, &dj) in element.dofs.iter().enumerate() {
                let value = element.k[i * size + j];
                if value == 0.0 {
                    continue;
                }
                let dof_j = &model.dofs[dj];
                for &(a, ca) in &dof_i.terms {
                    for &(b, cb) in &dof_j.terms {
                        k.add(a, b, ca * value * cb);
                    }
                    prescribed[a] -= ca * value * dof_j.constant;
                }
            }
        }
    }
    control.report(Stage::Assembly, 1.0);
    if model.equations == 0 {
        return Err(FeaError::Setup(
            "every degree of freedom of the model is held: there is nothing to solve".to_owned(),
        ));
    }
    let name = |eq: usize| {
        let owner = model.owners[eq];
        if owner < 6 * n {
            (owner / 6, owner % 6)
        } else {
            (n + (owner - 6 * n) / 3, (owner - 6 * n) % 3)
        }
    };
    let prepared = solver::prepare(k, settings, control, &name).map_err(|e| match e {
        FeaError::Singular { node, .. } => FeaError::Setup(format!(
            "{} is not held enough: it can still move or turn freely (add a support, join it, or make one of its pinned ends stiff)",
            node_owner(problem, node)
        )),
        other => other,
    })?;
    let cases: Vec<LoadCase> = if problem.load_cases.is_empty() {
        vec![LoadCase {
            name: "Load case 1".to_owned(),
            loads: (0..problem.loads.len()).map(|i| (i, 1.0)).collect(),
        }]
    } else {
        problem.load_cases.clone()
    };
    let mut results = Vec::with_capacity(cases.len());
    for (case_index, case) in cases.iter().enumerate() {
        control.report(Stage::Solve, case_index as f64 / cases.len() as f64);
        let mut f = vec![0.0; total];
        let mut beam_q = vec![[0.0; 3]; problem.beams.len()];
        for &(load, factor) in &case.loads {
            let Some(load) = problem.loads.get(load) else {
                return Err(FeaError::Setup(format!(
                    "load case {} names a load that does not exist",
                    case.name
                )));
            };
            load_vector(problem, &model, &normals, load, &mut f, &mut beam_q, factor)?;
        }
        if let Some(node) = model.idle.turned_by(&f[..6 * n]) {
            return Err(FeaError::Setup(format!(
                "a moment turns {} at a joint where every member has a pinned end, so nothing takes it: put it elsewhere, or let one of the ends there be stiff",
                node_owner(problem, node)
            )));
        }
        let mut b = prescribed.clone();
        for (dof, value) in model.dofs.iter().zip(&f) {
            if *value != 0.0 {
                for &(eq, c) in &dof.terms {
                    b[eq] += c * value;
                }
            }
        }
        let (x, _) = prepared.solve(&b, control)?;
        let u: Vec<f64> = model.dofs.iter().map(|dof| dof.value(&x)).collect();
        moved_away(problem, &model.dofs, &u)?;
        control.report(Stage::Recovery, 0.0);
        results.push(recover(
            problem, &model, &normals, &elements, case, &u, &f, &beam_q,
        )?);
    }
    control.report(Stage::Recovery, 1.0);
    Ok(StructuralSolution {
        cases: results,
        method: prepared.method(),
        dofs: model.equations,
        device: prepared.device().to_owned(),
        gpu_full: prepared.gpu_full(),
    })
}

#[allow(clippy::too_many_arguments)]
fn recover(
    problem: &StructuralProblem,
    model: &Model,
    normals: &[Vec3],
    elements: &[ElementMatrix],
    case: &LoadCase,
    u: &[f64],
    f: &[f64],
    beam_q: &[[f64; 3]],
) -> Result<StructuralCase, FeaError> {
    let n = problem.nodes.len();
    let m = problem.mesh.nodes.len();
    let nodes: Vec<[f64; 6]> = (0..n)
        .map(|i| std::array::from_fn(|c| u[6 * i + c]))
        .collect();
    let solid_displacement: Vec<Vec3> = (0..m)
        .map(|i| std::array::from_fn(|c| u[6 * n + 3 * i + c]))
        .collect();
    // Beams.
    let mut beam_forces = Vec::with_capacity(problem.beams.len());
    let mut beam_stress = Vec::with_capacity(problem.beams.len());
    for (index, beam) in problem.beams.iter().enumerate() {
        let data = beam_data(problem, model, beam);
        let d: [f64; 12] = std::array::from_fn(|i| u[6 * beam.nodes[i / 6] + i % 6]);
        let local = beam::to_local(&d, &data.t);
        let q = beam_q[index];
        let mut fl = beam::uniform_load(data.length, q);
        if !data.released.is_empty() {
            let mut k = full_local(problem, model, beam, data.length);
            beam::condense(&mut k, &mut fl, &data.released);
        }
        let mut end = [0.0; 12];
        for i in 0..12 {
            end[i] = (0..12).map(|j| data.k_local[i][j] * local[j]).sum::<f64>() - fl[i];
        }
        let forces = [
            beam::forces_at(&end, q, 0.0),
            beam::forces_at(&end, q, data.length),
        ];
        let section = &problem.sections[problem.members[beam.member].section];
        beam_stress.push(forces.map(|f| beam::stress(section, &f)));
        beam_forces.push(forces);
    }
    // Shells.
    let mut shell_stress = Vec::with_capacity(problem.shells.len());
    for shell in &problem.shells {
        let body = &problem.shell_bodies[shell.body];
        let (e, nu) = model.elastic[body.material];
        let geo = shell_geometry(problem, shell, normals);
        let d: [f64; 24] = std::array::from_fn(|i| u[6 * shell.nodes[i / 6] + i % 6]);
        let stresses =
            shell::face_stresses(&geo, ShellMaterial { e, nu }, &d).ok_or_else(|| {
                FeaError::InvalidMesh(format!(
                    "a shell element of {} is flat or folded",
                    body.name
                ))
            })?;
        shell_stress.push(stresses);
    }
    // Solids: the stress at each element's nodes, averaged per node (a
    // node belongs to one body).
    let mut sums = vec![SymTensor::default(); m];
    let mut counts = vec![0usize; m];
    let elements_count = problem.mesh.elements.len();
    let mut solid_element_strain = Vec::with_capacity(elements_count);
    let mut solid_element_stress = Vec::with_capacity(elements_count);
    for (index, element) in problem.mesh.elements.iter().enumerate() {
        let points = problem.mesh.element_points(index);
        let displacements = element.nodes.map(|node| solid_displacement[node]);
        let elastic = problem.materials[problem.bodies[element.body].material].elastic()?;
        let strains = element::nodal_strain(&points, &displacements)
            .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is inverted or flat")))?
            .map(SymTensor);
        let stresses = strains.map(|strain| SymTensor(element::stress_of(strain.0, elastic)));
        for (node, stress) in element.nodes.iter().zip(&stresses) {
            sums[*node].add_scaled(stress, 1.0);
            counts[*node] += 1;
        }
        solid_element_strain.push(strains);
        solid_element_stress.push(stresses);
    }
    let solid_stress = sums
        .into_iter()
        .zip(counts)
        .map(|(sum, count)| {
            if count > 0 {
                SymTensor(sum.0.map(|x| x / count as f64))
            } else {
                sum
            }
        })
        .collect();
    // Reactions: the elements' forces less the loads at each held degree
    // of freedom.
    let mut residual = vec![0.0; 6 * n + 3 * m];
    for element in elements {
        let size = element.dofs.len();
        for (i, &di) in element.dofs.iter().enumerate() {
            residual[di] += (0..size)
                .map(|j| element.k[i * size + j] * u[element.dofs[j]])
                .sum::<f64>();
        }
    }
    for (r, load) in residual.iter_mut().zip(f) {
        *r -= load;
    }
    let mut reactions: Vec<Reaction> = problem
        .supports
        .iter()
        .map(|s| Reaction {
            support: s.name().to_owned(),
            force: [0.0; 3],
            moment: [0.0; 3],
        })
        .collect();
    for node in 0..n {
        for c in 0..6 {
            if let Some((_, support)) = model.node_support[node][c] {
                let reaction = &mut reactions[support];
                let r = residual[6 * node + c];
                if c < 3 {
                    let mut force = [0.0; 3];
                    force[c] = r;
                    reaction.force = v3::add(reaction.force, force);
                    reaction.moment =
                        v3::add(reaction.moment, v3::cross(problem.nodes[node], force));
                } else {
                    reaction.moment[c - 3] += r;
                }
            }
        }
        // A node held in combinations (mitcad#4809): its residual is its
        // supports' reaction, split among them by their rows.
        if !model.node_held[node].is_empty() {
            let scale = model.held_scale[node];
            let r: [f64; 6] = std::array::from_fn(|c| {
                let value = residual[6 * node + c];
                if c < 3 { value } else { value / scale }
            });
            for (support, share) in split_held(&model.node_held[node], r) {
                let force = [share[0], share[1], share[2]];
                let moment = [share[3] * scale, share[4] * scale, share[5] * scale];
                let reaction = &mut reactions[support];
                reaction.force = v3::add(reaction.force, force);
                reaction.moment = v3::add(
                    reaction.moment,
                    v3::add(moment, v3::cross(problem.nodes[node], force)),
                );
            }
        }
    }
    if let Some(constraints) = &model.constraints {
        // The solid supports' indices among all the supports.
        let solid_index: Vec<usize> = problem
            .supports
            .iter()
            .enumerate()
            .filter(|(_, s)| matches!(s, StructuralSupport::Solid(_)))
            .map(|(i, _)| i)
            .collect();
        for node in 0..m {
            if constraints.directions[node].is_empty() {
                continue;
            }
            let r = [0, 1, 2].map(|c| residual[6 * n + 3 * node + c]);
            for (support, force) in crate::analysis::split(r, &constraints.directions[node]) {
                let reaction = &mut reactions[solid_index[support]];
                reaction.force = v3::add(reaction.force, force);
                reaction.moment =
                    v3::add(reaction.moment, v3::cross(problem.mesh.nodes[node], force));
            }
        }
        // The elastic supports' (mitcad#6151), by their numbers among the
        // solid supports.
        let mut sprung: Vec<Reaction> = solid_index
            .iter()
            .map(|&support| Reaction {
                support: reactions[support].support.clone(),
                force: [0.0; 3],
                moment: [0.0; 3],
            })
            .collect();
        constraints.springs.add_reactions(
            &problem.mesh,
            &solid_displacement,
            |node| problem.mesh.nodes[node],
            &mut sprung,
        );
        for (&support, own) in solid_index.iter().zip(&sprung) {
            let reaction = &mut reactions[support];
            reaction.force = v3::add(reaction.force, own.force);
            reaction.moment = v3::add(reaction.moment, own.moment);
        }
    }
    let mut applied = Applied::default();
    for (node, at) in problem.nodes.iter().enumerate() {
        applied.add(*at, [0, 1, 2].map(|c| f[6 * node + c]));
        applied.add_moment([3, 4, 5].map(|c| f[6 * node + c]));
    }
    for (node, at) in problem.mesh.nodes.iter().enumerate() {
        applied.add(*at, [0, 1, 2].map(|c| f[6 * n + 3 * node + c]));
    }
    Ok(StructuralCase {
        load_case: case.name.clone(),
        nodes,
        solid_displacement,
        solid_stress,
        solid_element_strain,
        solid_element_stress,
        beam_forces,
        beam_stress,
        shell_stress,
        reactions,
        applied,
    })
}
