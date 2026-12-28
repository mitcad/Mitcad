// SPDX-License-Identifier: MIT
//! Steady-state heat conduction (mitcad#1335, section 9: phase 3) on the
//! same tet10 mesh as the static analysis: `∇·(k ∇T) + q = 0` in the
//! bodies, with fixed temperatures, heat fluxes, heat generation per body,
//! convection (`h (T − T∞)` leaving a face) and radiation
//! (`ε σ (T⁴ − T∞⁴)` in absolute temperatures, solved by Newton's method).
//! Written from the textbooks the crate names (Zienkiewicz, Taylor and Zhu,
//! the heat conduction chapter; the radiation's linearisation is Newton's
//! method on the boundary term, any numerical-methods text).
//!
//! The temperature is one unknown per node; fixed temperatures are
//! eliminated as the static analysis' supports are, and the system goes to
//! the same linear solvers ([`crate::solver`]). Results: the temperature
//! of every node, the heat flux `−k ∇T` at each element's ten nodes, and
//! the heat that flows into the bodies through each condition (their sum
//! is zero up to rounding: the balance).
//!
//! Bonded contacts between bodies conduct (mitcad#3332, section 9): a
//! perfect contact ties the slave side's temperatures to the master side's
//! as the static analysis ties displacements ([`crate::contacts`]), so
//! that bodies bonded on matching meshes conduct as one body; a contact
//! with a conductance `h` passes `h (T_s − T_m)` per area between its
//! sides, a boundary integral over the mortar segments of its interface
//! (the resistance `1/h` in series with the bodies').
//!
//! Where a bonded contact covers a face, a convection or a radiation of the
//! face does not act, on neither side ([`crate::outside`]).
//!
//! How the bodies warm up and cool down over time is [`crate::transient`],
//! on this module's matrices (mitcad#6152).
//!
//! Units are the caller's, consistent with the static analysis': for
//! millimetres, newtons and seconds the power is in mW (N·mm/s), the
//! conductivity in mW/(mm·K) (numerically W/(m·K)), fluxes in mW/mm², the
//! convection coefficient in mW/(mm²·K), heat generation in mW/mm³ and the
//! Stefan–Boltzmann constant [`STEFAN_BOLTZMANN`]. Temperatures are in
//! degrees above [`ThermalProblem::absolute_zero`] (°C by default).

use mitcad_vec3::{self as v3, Vec3};

use crate::contacts::{self, Contact, Ties};
use crate::control::{Control, LoopProgress, Stage};
use crate::element::{self, GAUSS4};
use crate::error::FeaError;
use crate::mesh::Mesh;
use crate::outside::{FacePoints, Outside};
use crate::probe::Location;
use crate::setup::{BodySetup, Selection};
use crate::solver::{self, Method, SolverSettings};
use crate::sparse::CsrMatrix;
use crate::surface::{SurfaceField, node_field};
use crate::transient::TransientResults;

/// The Stefan–Boltzmann constant for millimetres and milliwatts,
/// mW/(mm²·K⁴) (5.670374419e-8 W/(m²·K⁴)).
pub const STEFAN_BOLTZMANN: f64 = 5.670_374_419e-11;
/// Absolute zero in degrees Celsius.
pub const ABSOLUTE_ZERO_CELSIUS: f64 = -273.15;
/// The most Newton iterations a problem with radiation takes.
pub const MAX_RADIATION_ITERATIONS: usize = 50;
/// Radiation has settled when no node's temperature changes by more than
/// this fraction of the largest absolute temperature.
pub const RADIATION_TOLERANCE: f64 = 1e-10;

/// A body's material as the heat conduction reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThermalMaterial {
    /// The material's name, for messages.
    pub name: String,
    /// The thermal conductivity; `None` when not given, never 0.
    pub conductivity: Option<f64>,
}

impl ThermalMaterial {
    /// The conductivity, or a plain refusal naming what is missing.
    pub fn required_conductivity(&self) -> Result<f64, FeaError> {
        let name = &self.name;
        match self.conductivity {
            Some(k) if k.is_finite() && k > 0.0 => Ok(k),
            Some(k) => Err(FeaError::Material(format!(
                "thermal conductivity of {name} must be positive (it is {k})"
            ))),
            None => Err(FeaError::Material(format!(
                "thermal conductivity not given for {name}"
            ))),
        }
    }
}

/// What a thermal condition does.
#[derive(Clone, Debug, PartialEq)]
pub enum ThermalKind {
    /// The selection's nodes held at a temperature.
    Temperature {
        /// Faces, edges and vertices.
        selection: Selection,
        /// The temperature.
        temperature: f64,
    },
    /// A heat flux into the bodies through faces (power per area;
    /// negative takes heat out).
    HeatFlux {
        /// Face tags.
        faces: Vec<u32>,
        /// The flux.
        flux: f64,
    },
    /// Heat generated in whole bodies (power per volume).
    HeatGeneration {
        /// The bodies (indices into [`ThermalProblem::bodies`]).
        bodies: Vec<usize>,
        /// The power per volume.
        power: f64,
    },
    /// Convection to a surrounding fluid: `h (T − T∞)` leaves each face.
    Convection {
        /// Face tags.
        faces: Vec<u32>,
        /// The coefficient `h`.
        coefficient: f64,
        /// The fluid's temperature `T∞`.
        ambient: f64,
    },
    /// Radiation to surroundings: `ε σ (T⁴ − T∞⁴)` leaves each face, in
    /// absolute temperatures.
    Radiation {
        /// Face tags.
        faces: Vec<u32>,
        /// The emissivity `ε` (0 to 1).
        emissivity: f64,
        /// The surroundings' temperature `T∞`.
        ambient: f64,
    },
}

/// A thermal condition.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalCondition {
    /// Its name, for messages and the heat it carries.
    pub name: String,
    /// What it does.
    pub kind: ThermalKind,
}

/// A steady-state heat conduction's input.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalProblem {
    /// The mesh of every body.
    pub mesh: Mesh,
    /// The bodies (the elements' `body` indices).
    pub bodies: Vec<BodySetup>,
    /// The materials ([`BodySetup::material`] indexes them).
    pub materials: Vec<ThermalMaterial>,
    /// The conditions.
    pub conditions: Vec<ThermalCondition>,
    /// Absolute zero on the problem's temperature scale (−273.15 for °C).
    pub absolute_zero: f64,
    /// The Stefan–Boltzmann constant in the problem's units.
    pub stefan_boltzmann: f64,
    /// Bonded contacts between bodies (mitcad#3332): perfect ones hold
    /// their sides at one temperature, one with a
    /// [`Contact::conductance`] passes that much heat per area and degree.
    pub contacts: Vec<Contact>,
}

impl Default for ThermalProblem {
    fn default() -> Self {
        Self {
            mesh: Mesh::default(),
            bodies: Vec::new(),
            materials: Vec::new(),
            conditions: Vec::new(),
            absolute_zero: ABSOLUTE_ZERO_CELSIUS,
            stefan_boltzmann: STEFAN_BOLTZMANN,
            contacts: Vec::new(),
        }
    }
}

/// The heat a condition carries into the bodies (negative: out of them).
#[derive(Clone, Debug, PartialEq)]
pub struct ConditionHeat {
    /// The condition's name.
    pub condition: String,
    /// The power into the bodies.
    pub heat: f64,
}

/// A solved heat conduction.
#[derive(Clone, Debug, PartialEq)]
pub struct ThermalSolution {
    /// The temperature of every node.
    pub temperature: Vec<f64>,
    /// The heat flux `−k ∇T` at each element's ten nodes, unaveraged.
    pub flux: Vec<[Vec3; 10]>,
    /// The heat through each condition, in the problem's order.
    pub heat: Vec<ConditionHeat>,
    /// Newton iterations (1 without radiation).
    pub iterations: usize,
    /// The iterative linear solver's iterations over all of them (0 for
    /// the direct solver).
    pub solver_iterations: usize,
    /// The linear solver used.
    pub method: Method,
    /// The equations solved.
    pub dofs: usize,
    /// The bytes the linear solver held.
    pub memory: u64,
    /// The device the linear solves ran on (mitcad#3882): `CPU`, or the
    /// GPU's adapter with its graphics interface.
    pub device: String,
    /// The GPU whose memory did not hold the system, so that the CPU solved
    /// it in its place (mitcad#7295); `None` otherwise.
    pub gpu_full: Option<String>,
    /// The temperatures over time of a study over time (mitcad#6152); the
    /// solution's own are then those of the last time solved. `None` for a
    /// steady one.
    pub transient: Option<TransientResults>,
}

impl ThermalSolution {
    /// The heat flux at each node averaged over the node's elements (a
    /// body has one material and bodies share no nodes, so no average
    /// crosses a material boundary).
    pub fn nodal_flux(&self, mesh: &Mesh) -> Vec<Vec3> {
        let mut sums = vec![[0.0; 3]; mesh.nodes.len()];
        let mut counts = vec![0usize; mesh.nodes.len()];
        for (element, values) in mesh.elements.iter().zip(&self.flux) {
            for (node, value) in element.nodes.iter().zip(values) {
                sums[*node] = v3::add(sums[*node], *value);
                counts[*node] += 1;
            }
        }
        for (sum, count) in sums.iter_mut().zip(counts) {
            if count > 0 {
                *sum = v3::scale(*sum, 1.0 / count as f64);
            }
        }
        sums
    }

    /// The coldest and the hottest node with their temperatures:
    /// `((node, min), (node, max))`.
    pub fn temperature_range(&self) -> ((usize, f64), (usize, f64)) {
        let mut low = (0, f64::INFINITY);
        let mut high = (0, f64::NEG_INFINITY);
        for (node, &t) in self.temperature.iter().enumerate() {
            if t < low.1 {
                low = (node, t);
            }
            if t > high.1 {
                high = (node, t);
            }
        }
        if self.temperature.is_empty() {
            low.1 = 0.0;
            high.1 = 0.0;
        }
        (low, high)
    }

    /// The node with the largest averaged heat flux and its size.
    pub fn max_flux(&self, mesh: &Mesh) -> (usize, f64) {
        self.nodal_flux(mesh)
            .iter()
            .map(|q| v3::norm(*q))
            .enumerate()
            .fold(
                (0, 0.0),
                |best, (node, size)| if size > best.1 { (node, size) } else { best },
            )
    }
}

/// Checks the set-up without solving: the mesh, every body's
/// conductivity, every condition's values and selection, and every body's
/// temperature determined (a fixed temperature, convection or radiation
/// on it).
pub fn precheck_thermal(problem: &ThermalProblem) -> Result<(), FeaError> {
    checked(problem).map(|_| ())
}

pub(crate) struct Checked {
    /// Each body's conductivity.
    pub(crate) conductivity: Vec<f64>,
    /// Each node's fixed temperature and the condition fixing it.
    pub(crate) fixed: Vec<Option<(f64, usize)>>,
    /// The perfect contacts' ties: a tied node's temperature is its
    /// masters' (a node of a fixed temperature stays its own).
    pub(crate) ties: Ties,
    /// The conductance contacts' integration points.
    pub(crate) gaps: Vec<Gap>,
    /// What the contacts leave of each face to a convection or a radiation.
    pub(crate) outside: Outside,
}

/// An integration point of a conductance contact: the slave face's six
/// nodes and the master triangle's six, the shape functions of the
/// difference `T_s − T_m` (the master's negative) and `h · area`, so that
/// it adds `weight · shape shapeᵀ` to the system.
#[derive(Clone)]
pub(crate) struct Gap {
    pub(crate) nodes: [usize; 12],
    shape: [f64; 12],
    weight: f64,
}

impl Gap {
    /// The heat the point passes from each of its nodes, `weight · shape_a
    /// · Σ shape_b T_b`.
    fn heat(&self, temperature: &[f64]) -> [f64; 12] {
        let jump: f64 = self
            .shape
            .iter()
            .zip(self.nodes)
            .map(|(n, node)| n * temperature[node])
            .sum();
        self.shape.map(|n| self.weight * n * jump)
    }

    /// Its block, row-major 12 × 12.
    pub(crate) fn matrix(&self) -> Vec<f64> {
        let mut k = vec![0.0; 144];
        for a in 0..12 {
            for b in 0..12 {
                k[12 * a + b] = self.weight * self.shape[a] * self.shape[b];
            }
        }
        k
    }
}

/// The bodies of the elements whose faces carry `tags`.
fn face_bodies(mesh: &Mesh, tags: &[u32]) -> Vec<usize> {
    let mut bodies: Vec<usize> = mesh
        .faces_tagged(tags)
        .map(|face| mesh.elements[face.element].body)
        .collect();
    bodies.sort_unstable();
    bodies.dedup();
    bodies
}

fn checked(problem: &ThermalProblem) -> Result<Checked, FeaError> {
    checked_when(problem, &|_| true, true)
}

/// [`checked`] with only the fixed temperatures `holds` says yes to holding
/// their places (a study over time lets some go for a while, mitcad#6152)
/// and, unless `determined_needed`, bodies nothing determines let through
/// (over time every body has the temperature it started from).
pub(crate) fn checked_when(
    problem: &ThermalProblem,
    holds: &dyn Fn(usize) -> bool,
    determined_needed: bool,
) -> Result<Checked, FeaError> {
    let mesh = &problem.mesh;
    mesh.validate(problem.bodies.len())?;
    let mut conductivity = Vec::with_capacity(problem.bodies.len());
    for body in &problem.bodies {
        let material = problem
            .materials
            .get(body.material)
            .ok_or_else(|| FeaError::Material(format!("body {} has no material", body.name)))?;
        conductivity.push(material.required_conductivity()?);
    }
    let zero = problem.absolute_zero;
    if !zero.is_finite()
        || !(problem.stefan_boltzmann.is_finite() && problem.stefan_boltzmann > 0.0)
    {
        return Err(FeaError::Setup(
            "the temperature scale and the radiation constant must be finite".to_string(),
        ));
    }
    let node_bodies = mesh.node_bodies();
    let mut determined = vec![false; problem.bodies.len()];
    // The faces of the convections and the radiations.
    let mut cooled: Vec<&[u32]> = Vec::new();
    let mut fixed: Vec<Option<(f64, usize)>> = vec![None; mesh.nodes.len()];
    for (index, condition) in problem.conditions.iter().enumerate() {
        let name = &condition.name;
        let nothing = || FeaError::Setup(format!("{name} selects nothing in the mesh"));
        let above_zero = |t: f64, what: &str| {
            if t.is_finite() && t > zero {
                Ok(())
            } else {
                Err(FeaError::Setup(format!(
                    "the {what} of {name} must be above absolute zero"
                )))
            }
        };
        let faces_present = |faces: &[u32]| {
            if mesh.faces_tagged(faces).next().is_none() {
                Err(nothing())
            } else {
                Ok(())
            }
        };
        match &condition.kind {
            ThermalKind::Temperature {
                selection,
                temperature,
            } => {
                above_zero(*temperature, "temperature")?;
                let nodes = selection.nodes(mesh);
                if nodes.is_empty() {
                    return Err(nothing());
                }
                if !holds(index) {
                    continue;
                }
                for node in nodes {
                    match fixed[node] {
                        Some((value, other))
                            if (value - temperature).abs() > 1e-9 * (1.0 + value.abs()) =>
                        {
                            return Err(FeaError::Setup(format!(
                                "{} and {name} hold the same place at different temperatures",
                                problem.conditions[other].name
                            )));
                        }
                        Some(_) => {}
                        None => fixed[node] = Some((*temperature, index)),
                    }
                    determined[node_bodies[node]] = true;
                }
            }
            ThermalKind::HeatFlux { faces, flux } => {
                if !flux.is_finite() {
                    return Err(FeaError::Setup(format!(
                        "the heat flux of {name} is not finite"
                    )));
                }
                faces_present(faces)?;
            }
            ThermalKind::HeatGeneration { bodies, power } => {
                if !power.is_finite() {
                    return Err(FeaError::Setup(format!(
                        "the heat generation of {name} is not finite"
                    )));
                }
                if bodies.is_empty() {
                    return Err(nothing());
                }
                if bodies.iter().any(|&body| body >= problem.bodies.len()) {
                    return Err(FeaError::Setup(format!(
                        "{name} names a body the analysis does not have"
                    )));
                }
            }
            ThermalKind::Convection {
                faces,
                coefficient,
                ambient,
            } => {
                if !(coefficient.is_finite() && *coefficient > 0.0) {
                    return Err(FeaError::Setup(format!(
                        "the convection coefficient of {name} must be positive"
                    )));
                }
                above_zero(*ambient, "ambient temperature")?;
                faces_present(faces)?;
                cooled.push(faces);
            }
            ThermalKind::Radiation {
                faces,
                emissivity,
                ambient,
            } => {
                if !(emissivity.is_finite() && *emissivity > 0.0 && *emissivity <= 1.0) {
                    return Err(FeaError::Setup(format!(
                        "the emissivity of {name} must be above 0 and at most 1"
                    )));
                }
                // Surroundings at absolute zero (space) radiate nothing
                // back; below it there is nothing.
                if !(ambient.is_finite() && *ambient >= zero) {
                    return Err(FeaError::Setup(format!(
                        "the ambient temperature of {name} must not be below absolute zero"
                    )));
                }
                faces_present(faces)?;
                cooled.push(faces);
            }
        }
    }
    // Bonded contacts conduct (mitcad#3332): a body bonded to one whose
    // temperature is determined has its own determined too.
    let mut joined: Vec<[usize; 2]> = Vec::new();
    // Only bonded contacts carry heat; the ones that open and slide
    // (mitcad#3278) are a static analysis's.
    for contact in problem.contacts.iter().filter(|c| c.kind.is_bonded()) {
        if let Some(h) = contact.conductance
            && !(h.is_finite() && h > 0.0)
        {
            return Err(FeaError::Setup(format!(
                "the contact conductance of {} must be positive",
                contact.name
            )));
        }
        let first = face_bodies(mesh, &contact.sides[0]);
        for b in face_bodies(mesh, &contact.sides[1]) {
            joined.extend(first.iter().filter(|&&a| a != b).map(|&a| [a, b]));
        }
    }
    // Where a contact covers a face no air passes it: a body cooled only
    // there is not determined by it.
    let outside = if cooled.is_empty() {
        Outside::default()
    } else {
        Outside::of(mesh, &problem.contacts)?
    };
    for face in cooled.iter().flat_map(|faces| mesh.faces_tagged(faces)) {
        let body = mesh.elements[face.element].body;
        if !determined[body] && outside.area(mesh, &mesh.face_nodes(face)) > 0.0 {
            determined[body] = true;
        }
    }
    let mut spreading = true;
    while spreading {
        spreading = false;
        for &[a, b] in &joined {
            if determined[a] != determined[b] {
                determined[a] = true;
                determined[b] = true;
                spreading = true;
            }
        }
    }
    let mut meshed = vec![false; problem.bodies.len()];
    for element in &mesh.elements {
        meshed[element.body] = true;
    }
    for (body, setup) in problem.bodies.iter().enumerate() {
        if determined_needed && meshed[body] && !determined[body] {
            return Err(FeaError::Setup(format!(
                "body {} has no fixed temperature, convection or radiation, so its temperature is not determined",
                setup.name
            )));
        }
    }
    let perfect: Vec<Contact> = problem
        .contacts
        .iter()
        .filter(|contact| contact.conductance.is_none())
        .cloned()
        .collect();
    let ties = if perfect.is_empty() {
        Ties::none(mesh.nodes.len())
    } else {
        contacts::tie_held(mesh, &perfect, |node| fixed[node].is_some())?
    };
    let mut gaps = Vec::new();
    for contact in problem.contacts.iter().filter(|c| c.kind.is_bonded()) {
        let Some(h) = contact.conductance else {
            continue;
        };
        let pairs = contacts::surface_pairs(mesh, contact)?;
        if pairs.is_empty() {
            return Err(FeaError::Setup(format!(
                "the faces of contact {} do not touch within its tolerance",
                contact.name
            )));
        }
        for pair in pairs {
            let mut nodes = [0; 12];
            let mut shape = [0.0; 12];
            for i in 0..6 {
                nodes[i] = pair.slave[i];
                nodes[6 + i] = pair.master[i];
                shape[i] = pair.slave_weights[i];
                shape[6 + i] = -pair.master_weights[i];
            }
            gaps.push(Gap {
                nodes,
                shape,
                weight: h * pair.area,
            });
        }
    }
    Ok(Checked {
        conductivity,
        fixed,
        ties,
        gaps,
        outside,
    })
}

/// A face's integration points for `kind`: a convection and a radiation act
/// outside the contacts only, a heat flux on the whole face.
fn condition_points(
    mesh: &Mesh,
    checked: &Checked,
    kind: &ThermalKind,
    nodes: &[usize; 6],
) -> FacePoints {
    if matches!(kind, ThermalKind::HeatFlux { .. }) {
        let x = nodes.map(|node| mesh.nodes[node]);
        element::surface_points(&x)
            .map(|point| (point.shape, point.area))
            .collect()
    } else {
        checked.outside.points(mesh, nodes)
    }
}

/// Fills the tied nodes' values from their masters' (which are their own).
pub(crate) fn fill_tied(ties: &Ties, values: &mut [f64]) {
    for node in 0..values.len() {
        if ties.is_tied(node) {
            let value: f64 = ties.expand(node).map(|(m, w)| w * values[m]).sum();
            values[node] = value;
        }
    }
}

/// The conduction matrix of a tet10, `∫ k ∇Na · ∇Nb dV` (10×10).
pub fn conduction(points: &[Vec3; 10], conductivity: f64) -> Option<[[f64; 10]; 10]> {
    let mut k = [[0.0; 10]; 10];
    for (xi, weight) in GAUSS4 {
        let geometry = element::geometry_at(points, xi)?;
        let factor = weight * geometry.det * conductivity;
        let g = &geometry.gradients;
        for a in 0..10 {
            for b in 0..10 {
                k[a][b] += factor * v3::dot(g[a], g[b]);
            }
        }
    }
    Some(k)
}

/// The nodal heat of a uniform heat generation, `∫ q Na dV`.
pub fn generation(points: &[Vec3; 10], power: f64) -> Option<[f64; 10]> {
    let mut f = [0.0; 10];
    for (xi, weight) in GAUSS4 {
        let geometry = element::geometry_at(points, xi)?;
        let n = element::shape(xi);
        for (value, shape) in f.iter_mut().zip(n) {
            *value += weight * geometry.det * power * shape;
        }
    }
    Some(f)
}

/// Adds a block (`nodes`, the row-major matrix `k` and the loads `f`) into
/// the system: a tied node's row and column go to its masters by their
/// weights (`Cᵀ k C`), the fixed nodes' share moves to the right-hand side.
pub(crate) fn scatter(
    matrix: &mut CsrMatrix,
    right: &mut [f64],
    equations: &[Option<usize>],
    checked: &Checked,
    nodes: &[usize],
    k: &[f64],
    f: &[f64],
) {
    let n = nodes.len();
    let ties = &checked.ties;
    for a in 0..n {
        for (row_node, wa) in ties.expand(nodes[a]) {
            let Some(row) = equations[row_node] else {
                continue;
            };
            right[row] += wa * f[a];
            for b in 0..n {
                let value = k[a * n + b];
                if value == 0.0 {
                    continue;
                }
                for (column_node, wb) in ties.expand(nodes[b]) {
                    let value = wa * value * wb;
                    match equations[column_node] {
                        Some(col) => matrix.add(row, col, value),
                        None => {
                            right[row] -=
                                value * checked.fixed[column_node].map_or(0.0, |(t, _)| t);
                        }
                    }
                }
            }
        }
    }
}

/// The temperature at a surface point from its face's six nodes.
pub(crate) fn at_point(shape: &[f64; 6], nodes: &[usize; 6], temperature: &[f64]) -> f64 {
    shape
        .iter()
        .zip(nodes)
        .map(|(n, node)| n * temperature[*node])
        .sum()
}

/// One step's system: conduction, convection and radiation (linearised at
/// `current`, Newton's tangent) with the fixed temperatures eliminated.
fn system(
    problem: &ThermalProblem,
    checked: &Checked,
    equations: &[Option<usize>],
    pattern: &CsrMatrix,
    current: &[f64],
    control: &Control,
) -> Result<(CsrMatrix, Vec<f64>), FeaError> {
    let mesh = &problem.mesh;
    let mut matrix = pattern.clone();
    let mut right = vec![0.0; matrix.n];
    let mut generated = vec![0.0; problem.bodies.len()];
    for condition in &problem.conditions {
        if let ThermalKind::HeatGeneration { bodies, power } = &condition.kind {
            for &body in bodies {
                generated[body] += power;
            }
        }
    }
    let report_every = (mesh.elements.len() / 100).max(1);
    for (index, tet) in mesh.elements.iter().enumerate() {
        if index % report_every == 0 {
            control.check()?;
            control.report(Stage::Assembly, index as f64 / mesh.elements.len() as f64);
        }
        let points = mesh.element_points(index);
        let flat = || FeaError::InvalidMesh(format!("element {index} is flat"));
        let k = conduction(&points, checked.conductivity[tet.body]).ok_or_else(flat)?;
        let f = if generated[tet.body] != 0.0 {
            generation(&points, generated[tet.body]).ok_or_else(flat)?
        } else {
            [0.0; 10]
        };
        let k: Vec<f64> = k.iter().flatten().copied().collect();
        scatter(
            &mut matrix,
            &mut right,
            equations,
            checked,
            &tet.nodes,
            &k,
            &f,
        );
    }
    let zero = problem.absolute_zero;
    for condition in &problem.conditions {
        let faces = match &condition.kind {
            ThermalKind::HeatFlux { faces, .. }
            | ThermalKind::Convection { faces, .. }
            | ThermalKind::Radiation { faces, .. } => faces,
            _ => continue,
        };
        for face in mesh.faces_tagged(faces) {
            let nodes = mesh.face_nodes(face);
            let mut k = [0.0; 36];
            let mut f = [0.0; 6];
            for (n, area) in condition_points(mesh, checked, &condition.kind, &nodes) {
                // The heat leaving the face, linearised: `a T − b`.
                let (a, b) = match &condition.kind {
                    ThermalKind::HeatFlux { flux, .. } => (0.0, *flux),
                    ThermalKind::Convection {
                        coefficient,
                        ambient,
                        ..
                    } => (*coefficient, coefficient * ambient),
                    ThermalKind::Radiation {
                        emissivity,
                        ambient,
                        ..
                    } => {
                        let c = emissivity * problem.stefan_boltzmann;
                        let theta = (at_point(&n, &nodes, current) - zero).max(0.0);
                        let outside = ambient - zero;
                        let slope = 4.0 * c * theta.powi(3);
                        (
                            slope,
                            slope * zero + c * (3.0 * theta.powi(4) + outside.powi(4)),
                        )
                    }
                    _ => (0.0, 0.0),
                };
                for i in 0..6 {
                    f[i] += b * n[i] * area;
                    if a != 0.0 {
                        for j in 0..6 {
                            k[6 * i + j] += a * n[i] * n[j] * area;
                        }
                    }
                }
            }
            scatter(&mut matrix, &mut right, equations, checked, &nodes, &k, &f);
        }
    }
    // The conductance contacts (mitcad#3332), linear in the temperatures.
    for gap in &checked.gaps {
        scatter(
            &mut matrix,
            &mut right,
            equations,
            checked,
            &gap.nodes,
            &gap.matrix(),
            &[0.0; 12],
        );
    }
    control.report(Stage::Assembly, 1.0);
    Ok((matrix, right))
}

/// A first temperature for Newton's method: the mean of the temperatures
/// the conditions give (fixed, ambient). With radiation it is at least the
/// temperature at which the radiating faces give off the heat the fluxes
/// and the heat generation bring in, as one lumped body: surroundings at
/// absolute zero would otherwise start Newton's method where radiation's
/// tangent vanishes (mitcad#3332), and from above it comes down to the
/// solution without overshooting below absolute zero.
pub(crate) fn first_guess(problem: &ThermalProblem, checked: &Checked) -> f64 {
    let given: Vec<f64> = problem
        .conditions
        .iter()
        .filter_map(|condition| match &condition.kind {
            ThermalKind::Temperature { temperature, .. } => Some(*temperature),
            ThermalKind::Convection { ambient, .. } | ThermalKind::Radiation { ambient, .. } => {
                Some(*ambient)
            }
            _ => None,
        })
        .collect();
    let mean = if given.is_empty() {
        0.0
    } else {
        given.iter().sum::<f64>() / given.len() as f64
    };
    let mesh = &problem.mesh;
    let zero = problem.absolute_zero;
    let area = |faces: &[u32]| -> f64 {
        mesh.faces_tagged(faces)
            .map(|face| {
                let x = mesh.face_nodes(face).map(|node| mesh.nodes[node]);
                element::surface_points(&x)
                    .map(|point| point.area)
                    .sum::<f64>()
            })
            .sum()
    };
    let (mut heat_in, mut radiating, mut returned) = (0.0, 0.0, 0.0);
    for condition in &problem.conditions {
        match &condition.kind {
            ThermalKind::HeatFlux { faces, flux } => heat_in += flux * area(faces),
            ThermalKind::HeatGeneration { bodies, power } => {
                for (index, tet) in mesh.elements.iter().enumerate() {
                    if bodies.contains(&tet.body) {
                        heat_in += power * element::volume(&mesh.element_points(index));
                    }
                }
            }
            ThermalKind::Radiation {
                faces,
                emissivity,
                ambient,
            } => {
                let outside: f64 = mesh
                    .faces_tagged(faces)
                    .map(|face| checked.outside.area(mesh, &mesh.face_nodes(face)))
                    .sum();
                let c = emissivity * problem.stefan_boltzmann * outside;
                radiating += c;
                returned += c * (ambient - zero).max(0.0).powi(4);
            }
            _ => {}
        }
    }
    if radiating > 0.0 && heat_in > 0.0 {
        let lumped = zero + ((heat_in + returned) / radiating).powf(0.25);
        if lumped.is_finite() {
            return mean.max(lumped);
        }
    }
    mean
}

/// The unknowns of a heat conduction and the system's pattern.
pub(crate) struct Numbering {
    /// Each node's equation; `None` for a fixed or a tied node.
    pub(crate) equations: Vec<Option<usize>>,
    /// Each equation's node.
    pub(crate) owner: Vec<usize>,
    /// The system's pattern, its values zero.
    pub(crate) pattern: CsrMatrix,
}

/// Numbers the nodes that are neither fixed nor tied to others and finds
/// which of them share an element or a contact's point.
pub(crate) fn numbering(mesh: &Mesh, checked: &Checked) -> Numbering {
    // An unknown per node that is neither fixed nor tied to others.
    let mut equations = vec![None; mesh.nodes.len()];
    let mut owner = Vec::new();
    for (node, number) in equations.iter_mut().enumerate() {
        if checked.fixed[node].is_none() && !checked.ties.is_tied(node) {
            *number = Some(owner.len());
            owner.push(node);
        }
    }
    let count = owner.len();
    // The pattern: each free node against the free nodes it shares an
    // element or a conductance contact's point with, a tied node standing
    // for its masters.
    let mut neighbours: Vec<Vec<usize>> = vec![Vec::new(); mesh.nodes.len()];
    let mut couple = |nodes: &[usize]| {
        let mut own: Vec<usize> = nodes
            .iter()
            .flat_map(|&node| checked.ties.expand(node).map(|(m, _)| m))
            .collect();
        own.sort_unstable();
        own.dedup();
        for &a in &own {
            neighbours[a].extend_from_slice(&own);
        }
    };
    for element in &mesh.elements {
        couple(&element.nodes);
    }
    for gap in &checked.gaps {
        couple(&gap.nodes);
    }
    let mut rows: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (node, list) in neighbours.iter_mut().enumerate() {
        let Some(row) = equations[node] else {
            continue;
        };
        list.sort_unstable();
        list.dedup();
        rows[row] = list.iter().filter_map(|&other| equations[other]).collect();
    }
    drop(neighbours);
    Numbering {
        equations,
        owner,
        pattern: CsrMatrix::from_pattern(rows),
    }
}

/// Solves the steady-state heat conduction of `problem`.
pub fn solve_thermal(
    problem: &ThermalProblem,
    settings: &SolverSettings,
    control: &Control,
) -> Result<ThermalSolution, FeaError> {
    let mesh = &problem.mesh;
    control.report(Stage::Check, 0.0);
    let checked = checked(problem)?;
    control.report(Stage::Check, 1.0);
    let Numbering {
        equations,
        owner,
        pattern,
    } = numbering(mesh, &checked);
    let count = owner.len();

    let radiation = problem
        .conditions
        .iter()
        .any(|condition| matches!(condition.kind, ThermalKind::Radiation { .. }));
    let guess = first_guess(problem, &checked);
    let mut current: Vec<f64> = checked
        .fixed
        .iter()
        .map(|fixed| fixed.map_or(guess, |(t, _)| t))
        .collect();
    fill_tied(&checked.ties, &mut current);
    let zero = problem.absolute_zero;
    let name = |number: usize| (owner[number], 0);
    let mut iterations = 0;
    let mut solver_iterations = 0;
    let mut memory = 0;
    let mut device = String::new();
    let mut gpu_full: Option<String>;
    // With radiation the linear solver runs once per iteration: the
    // iteration is told, not the stages of each run (mitcad#6789).
    let inner = if radiation { control.quiet() } else { *control };
    if radiation {
        control.report(Stage::Solve, 0.0);
    }
    let method: Method = loop {
        iterations += 1;
        if radiation {
            control.report_loop(LoopProgress::Radiation {
                iteration: iterations,
                max_iterations: MAX_RADIATION_ITERATIONS,
            });
        }
        let (matrix, right) = system(problem, &checked, &equations, &pattern, &current, &inner)?;
        let prepared = solver::prepare(matrix, settings, &inner, &name)?;
        inner.report(Stage::Solve, 0.0);
        let (x, linear) = prepared.solve(&right, &inner)?;
        inner.report(Stage::Solve, 1.0);
        solver_iterations += linear;
        memory = memory.max(prepared.memory());
        prepared.device().clone_into(&mut device);
        gpu_full = prepared.gpu_full();
        let mut next: Vec<f64> = (0..mesh.nodes.len())
            .map(|node| match equations[node] {
                Some(number) => x[number],
                None => current[node],
            })
            .collect();
        fill_tied(&checked.ties, &mut next);
        if !radiation {
            current = next;
            break prepared.method();
        }
        let change = next
            .iter()
            .zip(&current)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        let scale = next.iter().map(|t| (t - zero).abs()).fold(1.0, f64::max);
        current = next;
        if change <= RADIATION_TOLERANCE * scale {
            break prepared.method();
        }
        if iterations >= MAX_RADIATION_ITERATIONS {
            return Err(FeaError::NotConverged {
                iterations,
                residual: change / scale,
            });
        }
    };
    if radiation {
        control.report(Stage::Solve, 1.0);
        control.report_loop(LoopProgress::Done);
    }
    control.report(Stage::Recovery, 0.0);
    let flux = recover_flux(mesh, &checked.conductivity, &current, control)?;
    let heat = condition_heat(problem, &checked, &current, control)?;
    control.report(Stage::Recovery, 1.0);
    Ok(ThermalSolution {
        temperature: current,
        flux,
        heat,
        iterations,
        solver_iterations,
        method,
        dofs: count,
        memory,
        device,
        gpu_full,
        transient: None,
    })
}

/// The heat flux `−k ∇T` at each element's ten nodes, `conductivity` by
/// body, taken as the strain is ([`element::nodal_values`], mitcad#6764).
pub(crate) fn recover_flux(
    mesh: &Mesh,
    conductivity: &[f64],
    temperature: &[f64],
    control: &Control,
) -> Result<Vec<[Vec3; 10]>, FeaError> {
    let mut flux = Vec::with_capacity(mesh.elements.len());
    for (index, tet) in mesh.elements.iter().enumerate() {
        if index % 1024 == 0 {
            control.check()?;
        }
        let points = mesh.element_points(index);
        let k = conductivity[tet.body];
        let values = element::nodal_values(&points, |xi| {
            let geometry = element::geometry_at(&points, xi)?;
            let mut gradient = [0.0; 3];
            for (g, node) in geometry.gradients.iter().zip(&tet.nodes) {
                gradient = v3::add_scaled(gradient, *g, temperature[*node]);
            }
            Some(v3::scale(gradient, -k))
        })
        .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
        flux.push(values);
    }
    Ok(flux)
}

/// The heat each condition carries into the bodies. A fixed temperature's
/// is the balance at its nodes: what conduction carries away from them
/// plus what leaves through the faces there, less what the other
/// conditions bring in. A node tied to held nodes passes its share on to
/// them by its weights, as the system does.
fn condition_heat(
    problem: &ThermalProblem,
    checked: &Checked,
    temperature: &[f64],
    control: &Control,
) -> Result<Vec<ConditionHeat>, FeaError> {
    let mesh = &problem.mesh;
    let zero = problem.absolute_zero;
    let held: Vec<bool> = checked.fixed.iter().map(Option::is_some).collect();
    let ties = &checked.ties;
    let touches_held = |node: usize| ties.expand(node).any(|(m, _)| held[m]);
    let mut balance = vec![0.0; mesh.nodes.len()];
    // Adds a node's heat to the held nodes it stands for.
    let add = |balance: &mut Vec<f64>, node: usize, value: f64| {
        for (m, w) in ties.expand(node) {
            if held[m] {
                balance[m] += w * value;
            }
        }
    };
    let mut heat = vec![0.0; problem.conditions.len()];
    // Conduction out of the held nodes.
    for (index, tet) in mesh.elements.iter().enumerate() {
        if index % 1024 == 0 {
            control.check()?;
        }
        if !tet.nodes.iter().any(|&node| touches_held(node)) {
            continue;
        }
        let points = mesh.element_points(index);
        let k = conduction(&points, checked.conductivity[tet.body])
            .ok_or_else(|| FeaError::InvalidMesh(format!("element {index} is flat")))?;
        for (a, &node) in tet.nodes.iter().enumerate() {
            let out = (0..10)
                .map(|b| k[a][b] * temperature[tet.nodes[b]])
                .sum::<f64>();
            add(&mut balance, node, out);
        }
    }
    // Across the conductance contacts (mitcad#3332).
    for gap in &checked.gaps {
        if gap.nodes.iter().any(|&node| touches_held(node)) {
            for (node, out) in gap.nodes.iter().zip(gap.heat(temperature)) {
                add(&mut balance, *node, out);
            }
        }
    }
    for (index, condition) in problem.conditions.iter().enumerate() {
        match &condition.kind {
            ThermalKind::Temperature { .. } => {}
            ThermalKind::HeatGeneration { bodies, power } => {
                for (element, tet) in mesh.elements.iter().enumerate() {
                    if !bodies.contains(&tet.body) {
                        continue;
                    }
                    let points = mesh.element_points(element);
                    heat[index] += power * element::volume(&points);
                    if tet.nodes.iter().any(|&node| touches_held(node)) {
                        let f = generation(&points, *power).ok_or_else(|| {
                            FeaError::InvalidMesh(format!("element {element} is flat"))
                        })?;
                        for (node, value) in tet.nodes.iter().zip(f) {
                            add(&mut balance, *node, -value);
                        }
                    }
                }
            }
            ThermalKind::HeatFlux { faces, .. }
            | ThermalKind::Convection { faces, .. }
            | ThermalKind::Radiation { faces, .. } => {
                for face in mesh.faces_tagged(faces) {
                    let nodes = mesh.face_nodes(face);
                    for (shape, area) in condition_points(mesh, checked, &condition.kind, &nodes) {
                        let t = at_point(&shape, &nodes, temperature);
                        // The heat entering through the point, per area.
                        let entering = match &condition.kind {
                            ThermalKind::HeatFlux { flux, .. } => *flux,
                            ThermalKind::Convection {
                                coefficient,
                                ambient,
                                ..
                            } => coefficient * (ambient - t),
                            ThermalKind::Radiation {
                                emissivity,
                                ambient,
                                ..
                            } => {
                                let theta = (t - zero).max(0.0);
                                emissivity
                                    * problem.stefan_boltzmann
                                    * ((ambient - zero).powi(4) - theta.powi(4))
                            }
                            _ => 0.0,
                        };
                        heat[index] += entering * area;
                        for (node, n) in nodes.iter().zip(shape) {
                            add(&mut balance, *node, -entering * n * area);
                        }
                    }
                }
            }
        }
    }
    for (node, fixed) in checked.fixed.iter().enumerate() {
        if let Some((_, condition)) = fixed {
            heat[*condition] += balance[node];
        }
    }
    Ok(problem
        .conditions
        .iter()
        .zip(heat)
        .map(|(condition, heat)| ConditionHeat {
            condition: condition.name.clone(),
            heat,
        })
        .collect())
}

/// A result of a heat conduction shown in colour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ThermalQuantity {
    /// The temperature.
    Temperature,
    /// The heat flux's size, averaged at the nodes.
    HeatFlux,
    /// One heat flux component (0: x, 1: y, 2: z).
    HeatFluxComponent(usize),
}

impl ThermalQuantity {
    /// The quantity of a name: `temperature`, `heat_flux`, `heat_flux_x`
    /// (`_y`, `_z`).
    pub fn named(name: &str) -> Option<Self> {
        Some(match name {
            "temperature" => Self::Temperature,
            "heat_flux" => Self::HeatFlux,
            "heat_flux_x" => Self::HeatFluxComponent(0),
            "heat_flux_y" => Self::HeatFluxComponent(1),
            "heat_flux_z" => Self::HeatFluxComponent(2),
            _ => return None,
        })
    }
}

/// The outside of `mesh` coloured by `quantity` of `solution` (the bodies
/// undeformed).
pub fn thermal_surface_field(
    mesh: &Mesh,
    solution: &ThermalSolution,
    quantity: ThermalQuantity,
) -> SurfaceField {
    node_field(
        mesh,
        &thermal_node_values(mesh, solution, quantity),
        None,
        0.0,
    )
}

/// `quantity` at each node of `mesh` (the heat flux averaged at the
/// nodes): what [`thermal_surface_field`] colours by, and a section's cut
/// face (mitcad#3881).
pub fn thermal_node_values(
    mesh: &Mesh,
    solution: &ThermalSolution,
    quantity: ThermalQuantity,
) -> Vec<f64> {
    match quantity {
        ThermalQuantity::Temperature => solution.temperature.clone(),
        ThermalQuantity::HeatFlux => solution
            .nodal_flux(mesh)
            .iter()
            .map(|q| v3::norm(*q))
            .collect(),
        ThermalQuantity::HeatFluxComponent(k) => solution
            .nodal_flux(mesh)
            .iter()
            .map(|q| q[k.min(2)])
            .collect(),
    }
}

/// The temperature and the heat flux at a located point, the flux between the
/// averages at the element's nodes as the shown colors are; no flux for a solution kept without it.
pub fn thermal_values_at(
    mesh: &Mesh,
    solution: &ThermalSolution,
    location: Location,
) -> (f64, Vec3) {
    let n = element::shape(location.natural);
    let element = &mesh.elements[location.element];
    let temperature: f64 = element
        .nodes
        .iter()
        .zip(n)
        .map(|(node, weight)| weight * solution.temperature[*node])
        .sum();
    let flux = if solution.flux.len() == mesh.elements.len() {
        crate::probe::averaged_at(mesh, location, |element, local| {
            solution.flux[element][local]
        })
    } else {
        [0.0; 3]
    };
    (temperature, flux)
}
