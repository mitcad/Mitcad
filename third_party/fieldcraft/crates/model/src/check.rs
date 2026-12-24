//! The model check and the resolved view.
//!
//! [`Model::check`] lists everything that keeps the model from being analysed (errors) or looks
//! wrong (warnings), each naming the item it is about. [`Model::resolve`] gives the view the deck
//! writers and the solver read: every set resolved against the current mesh, the section of every
//! element and the node label of every reference point; it fails when the check finds an error.

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use crate::connector::axis_zero;
use crate::loads::Distribution;
use crate::{BoundaryCondition, Elastic, ElementKind, Error, Extent, FluidDomain, Load, Model, Procedure, Result, SectionKind, Target};

/// Phrase starting the warning and refusal for contact in a linear static step, matched by UI
/// quick-fixes to offer switching the step to nonlinear static.
pub const CONTACT_LINEAR_STEP_HINT: &str = "contact needs a nonlinear static step";

/// How serious a [`Diagnostic`] is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Severity {
    /// The model cannot be analysed until it is fixed.
    Error,
    /// The model can be analysed but something looks wrong.
    Warning,
}

/// One finding of the check.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub struct Diagnostic {
    pub severity: Severity,
    /// The item it is about, such as ``section `web` `` or `model`.
    pub subject: String,
    pub message: String,
}

impl std::fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let s = match self.severity {
            Severity::Error => "error",
            Severity::Warning => "warning",
        };
        write!(f, "{s}: {}: {}", self.subject, self.message)
    }
}

/// A set resolved against the mesh. Every list is sorted and has no repeats.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedSet {
    pub nodes: Vec<u32>,
    pub elements: Vec<u32>,
    pub faces: Vec<crate::ElementFace>,
    /// Element edges (every element kind; 2D models load the edges of their 2D elements).
    #[serde(default)]
    pub edges: Vec<crate::ElementEdge>,
}

impl ResolvedSet {
    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty() && self.elements.is_empty() && self.faces.is_empty() && self.edges.is_empty()
    }
}

/// The model resolved against its mesh: what writers and the solver read besides the
/// definitions themselves. When resolution succeeds, every element is in exactly one section's
/// set (`sets[&section.set].elements`).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Resolved {
    /// Every set, by name.
    pub sets: BTreeMap<String, ResolvedSet>,
    /// The node label of every reference point ([`Model::reference_point_nodes`]).
    pub reference_point_nodes: BTreeMap<String, u32>,
    /// Forces, moments and tractions as nodal values, sorted by node: what writers and the solver
    /// apply, so every one of them distributes a load the same way. A force or traction gives
    /// force components, a moment moment components.
    pub nodal_loads: BTreeMap<String, Vec<(u32, [f64; 3])>>,
    /// Every point mass at every node of its target, by definition name, then node.
    pub masses: Vec<crate::ResolvedMass>,
    /// Every spring and dashpot at every node of its target (or between its two ends), by
    /// definition name, then node.
    pub springs: Vec<crate::ResolvedSpring>,
    /// Every connector at every node of its target (or between its two ends), by definition name,
    /// then node.
    pub connectors: Vec<crate::ResolvedConnector>,
    /// The check's warnings (a resolved model has no errors).
    pub warnings: Vec<Diagnostic>,
    /// How each element of a 2D section (plane stress, plane strain, axisymmetric, and the line
    /// elements of an axisymmetric shell) extends out of its plane; empty for a model without 2D
    /// sections. A model is 2D or not as a whole.
    pub planar: BTreeMap<u32, Extent>,
    /// Whether the model's axisymmetric sections carry twist (the hoop displacement as a third
    /// unknown); a model has it in all of them or in none.
    pub twist: bool,
}

impl Resolved {
    /// Whether the model is a 2D model (its sections are plane stress, plane strain or
    /// axisymmetric).
    pub fn is_planar(&self) -> bool {
        !self.planar.is_empty()
    }

    /// How a 2D model extends out of its plane: revolved when any of its sections is
    /// axisymmetric (the check refuses a mix), else the first element's thickness; `None` for a
    /// model without 2D sections.
    pub fn extent(&self) -> Option<Extent> {
        if self.planar.values().any(|e| *e == Extent::Revolved) { Some(Extent::Revolved) } else { self.planar.values().next().copied() }
    }

    /// The edges of a set that belong to the elements of 2D sections (an axisymmetric shell
    /// element's one edge is the element itself): where a 2D model's surface loads act.
    pub fn planar_edges(&self, set: &str) -> Vec<crate::ElementEdge> {
        self.sets.get(set).map(|s| s.edges.iter().filter(|e| self.planar.contains_key(&e.element)).copied().collect()).unwrap_or_default()
    }

    /// The node labels point masses, springs, dashpots and connectors act on (repeats possible).
    pub fn discrete_labels(&self) -> impl Iterator<Item = u32> + '_ {
        self.masses
            .iter()
            .map(|m| m.node)
            .chain(self.springs.iter().flat_map(|s| std::iter::once(s.first).chain(s.second)))
            .chain(self.connectors.iter().flat_map(|c| std::iter::once(c.first).chain(c.second)))
    }

    /// The nodes a boundary condition, force or moment acts on.
    pub fn target_nodes(&self, target: &Target) -> &[u32] {
        match target {
            Target::Set(s) => self.sets.get(s).map(|r| r.nodes.as_slice()).unwrap_or_default(),
            Target::ReferencePoint(r) => self.reference_point_nodes.get(r).map(std::slice::from_ref).unwrap_or_default(),
        }
    }
}

/// Labels listed in a message before it says how many more there are.
const LISTED: usize = 5;

fn first_labels(labels: &[u32]) -> String {
    let shown: Vec<String> = labels.iter().take(LISTED).map(u32::to_string).collect();
    match labels.len().saturating_sub(LISTED) {
        0 => shown.join(", "),
        more => format!("{}, and {more} more", shown.join(", ")),
    }
}

#[derive(Default)]
struct Diagnostics(Vec<Diagnostic>);

impl Diagnostics {
    fn error(&mut self, subject: impl Into<String>, message: impl Into<String>) {
        self.0.push(Diagnostic { severity: Severity::Error, subject: subject.into(), message: message.into() });
    }

    fn warning(&mut self, subject: impl Into<String>, message: impl Into<String>) {
        self.0.push(Diagnostic { severity: Severity::Warning, subject: subject.into(), message: message.into() });
    }

    /// A warning when a magnitude check found one.
    fn warning_if(&mut self, subject: &str, message: Option<String>) {
        if let Some(m) = message {
            self.warning(subject, m);
        }
    }
}

impl Model {
    /// Everything that keeps the model from being analysed or looks wrong, errors first, each
    /// naming its item.
    pub fn check(&self) -> Vec<Diagnostic> {
        self.analyze().1
    }

    /// The static steps (static, nonlinear static, buckling) that activate none of the model's
    /// boundary conditions and loads although it has some: such a step holds and loads nothing,
    /// so it cannot be solved. A frequency step may be free-free; a dynamic one may fly free.
    pub fn idle_steps(&self) -> impl Iterator<Item = &crate::Step> {
        let defined = !self.boundary_conditions.is_empty() || !self.loads.is_empty();
        self.steps.iter().filter(move |s| {
            defined
                && s.boundary_conditions.is_empty()
                && s.loads.is_empty()
                && matches!(s.procedure, Procedure::Static {} | Procedure::NonlinearStatic(_) | Procedure::Buckle { .. })
        })
    }

    /// Resolve the model for writing or solving. Fails with every error the check finds.
    pub fn resolve(&self) -> Result<Resolved> {
        let (mut resolved, diagnostics) = self.analyze();
        let errors: Vec<String> = diagnostics.iter().filter(|d| d.severity == Severity::Error).map(ToString::to_string).collect();
        if !errors.is_empty() {
            return Err(Error::Invalid(format!("the model is not ready for analysis: {}", errors.join("; "))));
        }
        resolved.warnings = diagnostics;
        Ok(resolved)
    }

    /// The mesh nodes with rotational degrees of freedom: those of shells (2D elements that are
    /// not `planar`: plane stress, plane strain or axisymmetric) and of beams (`beam2`), which
    /// includes the meridians of axisymmetric shells. Reference points rotate too.
    pub fn rotational_nodes(&self, planar: impl Fn(u32) -> bool) -> BTreeSet<u32> {
        self.elements
            .iter()
            .filter(|(l, e)| (e.kind.dimension() == 2 && !planar(**l)) || matches!(e.kind, ElementKind::Beam2 | ElementKind::Beam3))
            .flat_map(|(_, e)| e.nodes.iter().copied())
            .collect()
    }

    /// The mesh nodes with rotational degrees of freedom under the model's own sections: those of
    /// shells and beams (`beam2`, and so axisymmetric shells), not of plane stress, plane strain or
    /// axisymmetric elements.
    pub fn rotating_nodes(&self) -> BTreeSet<u32> {
        let planar: BTreeSet<u32> = self
            .sections
            .values()
            .filter(|s| s.kind.extent().is_some())
            .filter_map(|s| self.resolve_set_partial(&s.set))
            .flat_map(|r| r.elements)
            .collect();
        self.rotational_nodes(|l| planar.contains(&l))
    }

    pub(crate) fn analyze(&self) -> (Resolved, Vec<Diagnostic>) {
        let mut d = Diagnostics::default();
        let mut resolved = Resolved::default();
        let shown = self.display_units.clone().unwrap_or_default();
        let modulus =
            |what: &str, v: f64| crate::units::check_magnitude(what, crate::units::Quantity::Pressure, v, crate::units::MODULUS_RANGE, &shown);
        // Whether a step needs elasticity (every step but pure heat transfer).
        let structural = self.steps.is_empty() || self.steps.iter().any(|s| s.procedure.is_structural());

        // A model of fluid steps alone needs no mesh: its domains carry their own grid; one of
        // point masses, springs and dashpots alone is its own mesh.
        let fluid_only = !self.steps.is_empty() && self.steps.iter().all(|s| s.procedure.is_fluid());
        if self.elements.is_empty() && !fluid_only && self.masses.is_empty() && self.springs.is_empty() && self.connectors.is_empty() {
            d.error("model", "the mesh has no elements");
        }
        // Sets.
        for (name, set) in &self.sets {
            let (r, missing) = self.resolve_definition(set);
            for m in missing {
                d.error(format!("set `{name}`"), m);
            }
            if r.is_empty() {
                // Name what it lists that the mesh lacks: a face the design renamed or lost.
                let gone: Vec<String> = set.geometry.iter().filter(|g| !self.classification.has_set_tags(g)).map(|g| g.to_string()).collect();
                let message = if gone.is_empty() {
                    "resolves to nothing on the current mesh".to_string()
                } else {
                    format!(
                        "resolves to nothing on the current mesh: the mesh has no {} (renamed or gone from the design: pick it again)",
                        gone.join(", ")
                    )
                };
                if self.set_users(name).is_empty() {
                    d.warning(format!("set `{name}`"), message);
                } else {
                    d.error(format!("set `{name}`"), message);
                }
            }
            resolved.sets.insert(name.clone(), r);
        }
        // The elements of 2D sections.
        for sec in self.sections.values() {
            if let (Some(extent), Some(r)) = (sec.kind.extent(), resolved.sets.get(&sec.set)) {
                for &e in &r.elements {
                    resolved.planar.insert(e, extent);
                }
            }
        }
        resolved.twist = self.sections.values().any(|s| s.kind.twist());
        let empty = crate::ResolvedSet::default();
        let set_of = |name: &str| resolved.sets.get(name).unwrap_or(&empty);

        // Materials: magnitudes for the unit system.
        for (name, m) in &self.materials {
            let subject = format!("material `{name}`");
            match m.elastic {
                Some(Elastic::Isotropic { young, .. }) => d.warning_if(&subject, modulus("Young's modulus", young)),
                Some(Elastic::EngineeringConstants { young, shear, .. }) => {
                    for (i, e) in young.iter().enumerate() {
                        d.warning_if(&subject, modulus(&format!("E{}", i + 1), *e));
                    }
                    for (n, g) in crate::materials::SHEAR_MODULI.iter().zip(shear) {
                        d.warning_if(&subject, modulus(n, g));
                    }
                }
                None => {}
            }
            if let Some(rho) = m.density {
                let check = crate::units::check_magnitude("density", crate::units::Quantity::Density, rho, crate::units::DENSITY_RANGE, &shown);
                d.warning_if(&subject, check);
            }
        }

        // Sections: element kinds, formulation, one section per element.
        let mut owner: BTreeMap<u32, &str> = BTreeMap::new();
        for (name, sec) in &self.sections {
            let subject = format!("section `{name}`");
            let r = set_of(&sec.set);
            if r.elements.is_empty() {
                d.error(&subject, format!("set `{}` has no elements", sec.set));
            }
            let fits = |k: ElementKind| match sec.kind {
                SectionKind::Solid {} => k.dimension() == 3,
                SectionKind::Shell { .. }
                | SectionKind::PlaneStress { .. }
                | SectionKind::PlaneStrain { .. }
                | SectionKind::GeneralizedPlaneStrain { .. }
                | SectionKind::Axisymmetric { .. } => k.dimension() == 2,
                SectionKind::Beam { .. } => matches!(k, ElementKind::Beam2 | ElementKind::Beam3),
                SectionKind::AxisymmetricShell { .. } => k == ElementKind::Beam2,
                SectionKind::Rod { .. } => matches!(k, ElementKind::Rod2 | ElementKind::Rod3),
            };
            // The linear element with an incompatible-modes formulation for this kind of section.
            let incompatible_kind = if sec.kind.is_continuum_2d() { ElementKind::Quad4 } else { ElementKind::Hex8 };
            let mut wrong = Vec::new();
            let mut not_hex8 = Vec::new();
            let mut along = Vec::new();
            let mut shear_rigid_beam3 = Vec::new();
            let mut folded = Vec::new();
            let mut taken: BTreeMap<&str, Vec<u32>> = BTreeMap::new();
            for &e in &r.elements {
                let Some(el) = self.elements.get(&e) else { continue };
                if !fits(el.kind) {
                    wrong.push(e);
                }
                if sec.formulation.incompatible_modes && el.kind != incompatible_kind {
                    not_hex8.push(e);
                }
                if let SectionKind::Beam { orientation, .. } = sec.kind {
                    match self.axis_problem(&el.nodes, orientation) {
                        Some(crate::AxisProblem::Parallel) => along.push(e),
                        Some(crate::AxisProblem::Folded) => folded.push(e),
                        _ => {}
                    }
                }
                if el.kind == ElementKind::Beam3 && !sec.formulation.beam_theory.is_timoshenko() {
                    shear_rigid_beam3.push(e);
                }
                match owner.get(&e) {
                    Some(other) => taken.entry(other).or_default().push(e),
                    None => {
                        owner.insert(e, name);
                    }
                }
            }
            if !wrong.is_empty() {
                d.error(&subject, format!("a {} section cannot hold elements {}", sec.kind.name(), first_labels(&wrong)));
            }
            if !not_hex8.is_empty() {
                d.error(
                    &subject,
                    format!(
                        "incompatible modes apply to {} elements only, not elements {} (in a {} section)",
                        incompatible_kind.name(),
                        first_labels(&not_hex8),
                        sec.kind.name()
                    ),
                );
            }

            if !along.is_empty() {
                d.error(&subject, format!("the orientation vector is parallel to elements {}", first_labels(&along)));
            }
            if !folded.is_empty() {
                d.error(&subject, format!("elements {}: {}", first_labels(&folded), crate::AxisProblem::Folded));
            }
            if !shear_rigid_beam3.is_empty() {
                d.error(
                    &subject,
                    format!("beam3 elements {} are Timoshenko beams: the Euler-Bernoulli theory is for beam2 only", first_labels(&shear_rigid_beam3)),
                );
            }
            for (other, labels) in taken {
                d.error(&subject, format!("elements {} are also in section `{other}`", first_labels(&labels)));
            }
            if structural && self.materials.get(&sec.material).is_some_and(|m| m.elastic.is_none()) {
                d.error(&subject, format!("material `{}` has no elastic constants", sec.material));
            }
        }
        // A finite-volume region's cells are its grid: they need no section (no solid behaviour applies to them).
        let fluid_cells: std::collections::BTreeSet<u32> = self
            .fluid_regions
            .values()
            .flat_map(|r| {
                if r.bodies.is_empty() {
                    self.elements
                        .iter()
                        .filter(|(_, e)| matches!(e.kind, ElementKind::Hex8 | ElementKind::Wedge6))
                        .map(|(l, _)| *l)
                        .collect::<Vec<u32>>()
                } else {
                    r.bodies.iter().flat_map(|b| self.body_elements(b)).collect()
                }
            })
            .collect();
        let unsectioned: Vec<u32> = self.elements.keys().filter(|e| !owner.contains_key(e) && !fluid_cells.contains(e)).copied().collect();
        if !unsectioned.is_empty() {
            d.error("model", format!("elements {} have no section", first_labels(&unsectioned)));
        }
        self.check_planar(&resolved, &mut d);

        // Mass: frequency steps and gravity need a density in every material in use.
        let needs_mass = self
            .steps
            .iter()
            .find_map(|s| {
                let why = match s.procedure {
                    Procedure::Frequency { .. } => "extracts frequencies",
                    Procedure::Harmonic(_) => "is a harmonic response",
                    Procedure::ExplicitDynamic(_) => "is dynamic",
                    Procedure::HeatTransfer { transient: Some(_) } => "is transient heat transfer",
                    Procedure::ImplicitDynamic(_) => "is implicit dynamic",
                    Procedure::Static {}
                    | Procedure::Buckle { .. }
                    | Procedure::NonlinearStatic(_)
                    | Procedure::Fluid { .. }
                    | Procedure::FluidFv(_)
                    | Procedure::HeatTransfer { transient: None }
                    | Procedure::CoupledTemperatureDisplacement {}
                    | Procedure::Cavity { .. }
                    | Procedure::Driven { .. }
                    | Procedure::Magnetostatic {} => {
                        return None;
                    }
                };
                Some(format!("step `{}` {why}", s.name))
            })
            .or_else(|| {
                self.loads.iter().find_map(|(n, l)| match l {
                    Load::Gravity { .. } => Some(format!("load `{n}` is gravity")),
                    Load::Centrifugal { .. } => Some(format!("load `{n}` is centrifugal")),
                    _ => None,
                })
            });
        if let Some(why) = needs_mass {
            let used: BTreeSet<&str> = self.sections.values().map(|s| s.material.as_str()).collect();
            for m in used {
                if self.materials.get(m).is_some_and(|m| m.density.is_none()) {
                    d.error(format!("material `{m}`"), format!("has no density, and {why}"));
                }
            }
        }

        // Electromagnetic steps need every material in use to say how it acts on the fields, and a
        // conductor is a set of faces.
        if let Some(s) = self.steps.iter().find(|s| s.procedure.is_electromagnetic()) {
            for m in self.sections.values().map(|s| s.material.as_str()).collect::<BTreeSet<_>>() {
                if self.materials.get(m).is_some_and(|m| m.electromagnetic.is_none()) {
                    d.error(
                        format!("material `{m}`"),
                        format!("has no electromagnetic properties, and step `{}` is electromagnetic ({})", s.name, s.procedure.name()),
                    );
                }
            }
        }
        if let Some(s) = self.steps.iter().find(|s| s.procedure.is_magnetostatic()) {
            for (name, section) in self.sections() {
                if !matches!(section.kind, SectionKind::PlaneStress { .. } | SectionKind::PlaneStrain { .. }) {
                    d.error(
                        format!("section `{name}`"),
                        format!(
                            "magnetostatic steps use plane stress or plane strain sections (docs/rfc/0004-magnetostatics.md); step `{}` is magnetostatic",
                            s.name
                        ),
                    );
                }
            }
        }
        for (n, b) in self.boundary_conditions.iter().filter(|(_, b)| b.is_electromagnetic()) {
            let layer = matches!(b, BoundaryCondition::MatchedLayer { .. });
            if let Some(set) = b.target().set()
                && let Some(r) = resolved.sets.get(set)
            {
                if layer && r.elements.is_empty() {
                    d.error(format!("boundary condition `{n}`"), format!("set `{set}` has no elements for the matched layer to fill"));
                } else if !layer && r.faces.is_empty() {
                    d.error(
                        format!("boundary condition `{n}`"),
                        format!("set `{set}` has no element faces for the {} to lie on", b.em_kind().unwrap_or("conductor")),
                    );
                }
            }
            for s in self.steps.iter().filter(|s| s.boundary_conditions.contains(n) && !s.procedure.is_electromagnetic()) {
                d.warning(
                    format!("boundary condition `{n}`"),
                    format!("is a {}, which has no effect in {} step `{}`", b.em_kind().unwrap_or("conductor"), s.procedure.name(), s.name),
                );
            }
        }

        // Heat transfer needs conductivities (and heat capacities when transient); thermal strain
        // needs expansion coefficients.
        let used: BTreeSet<&str> = self.sections.values().map(|s| s.material.as_str()).collect();
        let thermal = |m: &str| self.materials.get(m).and_then(|m| m.thermal);
        for s in self.steps.iter().filter(|s| s.procedure.is_thermal()) {
            for &m in &used {
                let t = thermal(m);
                if t.and_then(|t| t.conductivity).is_none() {
                    d.error(format!("material `{m}`"), format!("has no conductivity, and step `{}` conducts heat", s.name));
                }
                if matches!(s.procedure, Procedure::HeatTransfer { transient: Some(_) }) && t.and_then(|t| t.specific_heat).is_none() {
                    d.error(format!("material `{m}`"), format!("has no specific heat, and step `{}` is transient heat transfer", s.name));
                }
            }
        }
        let strains_thermally = self.steps.iter().any(|s| {
            matches!(s.procedure, Procedure::CoupledTemperatureDisplacement {})
                || s.loads.iter().any(|l| matches!(self.loads.get(l), Some(Load::Temperature { .. })))
        });
        if strains_thermally {
            for &m in &used {
                if thermal(m).and_then(|t| t.expansion).is_none() {
                    d.warning(format!("material `{m}`"), "has no expansion coefficient, so temperatures do not strain it");
                }
            }
        }

        // Initial fields: one value per node, at nodes the mesh has.
        if let Err(e) = self.initial_state() {
            d.error("initial fields", e.to_string());
        }
        for (name, field) in &self.initial_fields {
            let missing = field.nodes().iter().filter(|n| !self.nodes.contains_key(n)).count();
            if missing > 0 {
                d.warning(
                    format!("initial field `{name}`"),
                    format!("{missing} of its {} nodes are not in the mesh (map it again after remeshing)", field.len()),
                );
            }
        }

        // Reference points and couplings.
        resolved.reference_point_nodes = self.reference_point_nodes();
        for (name, label) in &resolved.reference_point_nodes {
            if self.nodes.contains_key(label) {
                d.error(format!("reference point `{name}`"), format!("its node label {label} is also a mesh node"));
            }
        }
        for (name, c) in &self.couplings {
            if set_of(&c.set).nodes.is_empty() {
                d.error(format!("coupling `{name}`"), format!("set `{}` has no nodes", c.set));
            }
        }

        // Contacts: their surfaces are element faces of solids, or edges of 2D elements.
        for (name, c) in &self.contacts {
            for set in c.surfaces.sets() {
                let faces = &set_of(set).faces;
                let solid = |f: &crate::ElementFace| self.elements.get(&f.element).is_some_and(|e| e.kind.dimension() == 3);
                if faces.is_empty() && resolved.planar_edges(set).is_empty() {
                    d.error(
                        format!("contact `{name}`"),
                        format!("set `{set}` has no element faces (a contact surface is a set of faces, or of 2D element edges)"),
                    );
                } else if !faces.iter().all(solid) {
                    d.error(
                        format!("contact `{name}`"),
                        format!("set `{set}` has faces of elements that are not solids (contact acts on the faces of solid elements so far)"),
                    );
                }
            }
        }

        // Ties: their surfaces are element faces of solids too.
        for (name, t) in &self.ties {
            for set in [&t.main, &t.secondary] {
                let faces = &set_of(set).faces;
                let solid = |f: &crate::ElementFace| self.elements.get(&f.element).is_some_and(|e| e.kind.dimension() == 3);
                if faces.is_empty() {
                    d.error(format!("tie `{name}`"), format!("set `{set}` has no element faces (a tie surface is a set of faces)"));
                } else if !faces.iter().all(solid) {
                    d.error(
                        format!("tie `{name}`"),
                        format!("set `{set}` has faces of elements that are not solids (ties bond the faces of solid elements so far)"),
                    );
                }
            }
        }

        // Bonds join bodies of the design in the finite cell solve; a mesh is joined by ties.
        for name in self.bonds.keys() {
            d.error(
                format!("bond `{name}`"),
                "bonds join bodies in the grid solve (solve.static.grid); the mesh solvers and decks join meshes with ties",
            );
        }

        // Nodes with rotational degrees of freedom: those of shells and beams, and reference points
        // (worked out only when a boundary condition or load needs it).
        let rotational = std::cell::OnceCell::new();
        let rp_labels = std::cell::OnceCell::new();
        let has_rotations = |t: &Target| match t {
            Target::ReferencePoint(_) => true,
            Target::Set(s) => {
                let rotational = rotational.get_or_init(|| self.rotational_nodes(|l| resolved.planar.contains_key(&l)));
                set_of(s).nodes.iter().any(|n| rotational.contains(n))
            }
        };
        let node_has_rotations = |n: u32| {
            rp_labels.get_or_init(|| resolved.reference_point_nodes.values().copied().collect::<BTreeSet<u32>>()).contains(&n)
                || rotational.get_or_init(|| self.rotational_nodes(|l| resolved.planar.contains_key(&l))).contains(&n)
        };

        // Boundary conditions.
        for (name, bc) in &self.boundary_conditions {
            let subject = format!("boundary condition `{name}`");
            if let Target::Set(s) = bc.target()
                && set_of(s).nodes.is_empty()
            {
                d.error(&subject, format!("set `{s}` has no nodes"));
            }
            if let BoundaryCondition::Displacement { values, target } = bc
                && values.get(3..).is_some_and(|r| r.iter().any(Option::is_some))
                && !has_rotations(target)
            {
                d.warning(&subject, format!("{target} has only solid-element nodes, which have no rotations to prescribe"));
            }
            // A frictionless support holds the normal of element faces (2D models: element edges).
            if let BoundaryCondition::Frictionless { target: Target::Set(s) } = bc
                && !set_of(s).nodes.is_empty()
                && set_of(s).faces.is_empty()
                && resolved.planar_edges(s).is_empty()
            {
                d.error(&subject, format!("set `{s}` has no element faces (or 2D element edges) whose normal a frictionless support holds"));
            }
        }

        // Point masses, springs, dashpots and connectors.
        let (masses, springs, connectors) = self.resolve_discrete(&resolved, &mut d, &has_rotations, &node_has_rotations);
        resolved.masses = masses;
        resolved.springs = springs;
        resolved.connectors = connectors;

        // Loads.
        let mut nodal_loads = BTreeMap::new();
        for (name, load) in &self.loads {
            let subject = format!("load `{name}`");
            match self.nodal_values(load, &resolved) {
                Ok(Some(values)) => {
                    nodal_loads.insert(name.clone(), values);
                }
                Ok(None) => {}
                Err(m) => d.error(&subject, m),
            }
            match load {
                Load::Moment { target, .. } if !has_rotations(target) && !(resolved.twist && matches!(target, Target::Set(_))) => {
                    d.error(&subject, format!("{target} has no nodes with rotations; apply the moment to a reference point coupled to it"))
                }
                Load::Pressure { set, .. } if set_of(set).faces.is_empty() && resolved.planar_edges(set).is_empty() => {
                    d.error(&subject, format!("set `{set}` has no element faces (or 2D element edges) to press on"))
                }
                Load::CurrentDensity { set, .. } if set_of(set).elements.is_empty() => {
                    d.error(&subject, format!("set `{set}` has no elements to carry the current"))
                }
                Load::BodyForce { set, .. } if set_of(set).elements.is_empty() => d.error(&subject, format!("set `{set}` has no elements")),
                Load::Gravity { acceleration, set } => {
                    let g = acceleration.iter().map(|c| c * c).sum::<f64>().sqrt();
                    let check =
                        crate::units::check_magnitude("gravity", crate::units::Quantity::Acceleration, g, crate::units::GRAVITY_RANGE, &shown);
                    d.warning_if(&subject, check);
                    if let Some(s) = set
                        && set_of(s).elements.is_empty()
                    {
                        d.error(&subject, format!("set `{s}` has no elements"));
                    }
                }
                Load::Centrifugal { set: Some(s), .. } if set_of(s).elements.is_empty() => d.error(&subject, format!("set `{s}` has no elements")),
                Load::PipePressure { set, .. } => {
                    let elements = &set_of(set).elements;
                    if elements.is_empty() {
                        d.error(&subject, format!("set `{set}` has no elements"));
                    }
                    if resolved.is_planar() {
                        d.error(&subject, "a pipe pressure is not supported in a 2D model: planar beams carry no pipe wall");
                    }
                    let pipe = |e: &u32| {
                        let section = owner.get(e).and_then(|s| self.sections.get(*s));
                        section.is_some_and(|s| matches!(s.kind, SectionKind::Beam { profile, .. } if profile.bore().is_some()))
                    };
                    let other: Vec<u32> = elements.iter().copied().filter(|e| !pipe(e)).collect();
                    if !other.is_empty() {
                        d.error(
                            &subject,
                            format!(
                                "elements {} are not beams with a pipe profile that has a bore; a pipe pressure acts on those only",
                                first_labels(&other)
                            ),
                        );
                    }
                    let curved: Vec<u32> =
                        elements.iter().copied().filter(|e| self.elements.get(e).is_some_and(|el| el.kind == ElementKind::Beam3)).collect();
                    if !curved.is_empty() {
                        d.error(&subject, format!("a pipe pressure on beam3 elements ({}) is not supported yet: beam2 only", first_labels(&curved)));
                    }
                }
                _ => {}
            }
            if resolved.is_planar() {
                let generalized = load.reference_point().is_some_and(|p| self.sections.values().any(|s| s.reference_point.as_deref() == Some(p)));
                Self::check_planar_load(load, resolved.extent(), resolved.twist, generalized, &subject, &mut d);
            }
        }

        // Steps and the activity table.
        if self.steps.is_empty() {
            d.error("model", "there is no analysis step");
        }
        let all_grounded = std::cell::OnceCell::new();
        let idle: BTreeSet<&str> = self.idle_steps().map(|s| s.name.as_str()).collect();
        for s in &self.steps {
            let subject = format!("step `{}`", s.name);
            // A step that leaves every boundary condition and load out: named with what it leaves
            // out, rather than the singular stiffness the solver would meet (A4-3).
            if idle.contains(s.name.as_str()) {
                let names = |kind: &str, n: Vec<&String>| {
                    (!n.is_empty()).then(|| format!("{kind} {}", n.iter().map(|x| format!("`{x}`")).collect::<Vec<_>>().join(", ")))
                };
                let left: Vec<String> =
                    [names("boundary conditions", self.boundary_conditions.keys().collect()), names("loads", self.loads.keys().collect())]
                        .into_iter()
                        .flatten()
                        .collect();
                d.error(&subject, format!("activates none of the model's {}: activate them in the step (Steps › Activate)", left.join(" and ")));
                continue;
            }
            let prescribes_motion = s
                .boundary_conditions
                .iter()
                .filter_map(|b| self.boundary_conditions.get(b))
                .any(|b| (1..=6).any(|dof| b.value(dof).is_some_and(|v| v != 0.0)) || (b.holds_directions() && b.drives()));
            for set in s.procedure.sets() {
                if set_of(set).nodes.is_empty() {
                    d.error(&subject, format!("set `{set}` has no nodes"));
                }
            }
            // A fluid step writes its flow fields always and lists no output.
            if !s.procedure.is_fluid() {
                if s.output.is_empty() {
                    d.warning(&subject, "requests no output, so it writes no results");
                }
                for v in s.output.iter().filter(|v| !v.computed_by(&s.procedure)) {
                    d.warning(&subject, format!("requests {}, which a {} step does not compute", v.name(), s.procedure.name()));
                }
            }
            // Sources drive driven steps only (a cavity step says it ignores its loads).
            if !s.procedure.is_electromagnetic() {
                for l in s.loads.iter().filter(|l| self.loads.get(*l).is_some_and(Load::is_electromagnetic)) {
                    d.error(
                        &subject,
                        format!("load `{l}` is an electromagnetic source, which drives driven steps only, not a {} step", s.procedure.name()),
                    );
                }
            }
            match &s.procedure {
                Procedure::Static {} => {
                    if s.loads.is_empty() && !prescribes_motion {
                        d.warning(&subject, "nothing loads the model in this step");
                    }
                    if !self.contacts.is_empty() {
                        d.warning(
                            &subject,
                            format!("{CONTACT_LINEAR_STEP_HINT}: change step `{}`'s procedure (one increment is enough for small sliding)", s.name),
                        );
                    }
                }
                Procedure::Buckle { .. } => {
                    if s.loads.is_empty() && !prescribes_motion {
                        d.warning(&subject, "nothing loads the model in this step");
                    }
                    if !self.contacts.is_empty() {
                        d.warning(
                            &subject,
                            "this model has contacts, which buckling steps do not carry: solve a nonlinear static or explicit dynamic step, or remove the contacts",
                        );
                    }
                }
                Procedure::NonlinearStatic(n) => {
                    if s.loads.is_empty() && !prescribes_motion && n.continues_from.is_none() {
                        d.warning(&subject, "nothing loads the model in this step");
                    }
                }
                Procedure::Frequency { .. } => {
                    if !s.loads.is_empty() {
                        d.warning(&subject, "loads have no effect on natural frequencies");
                    }
                    if !self.contacts.is_empty() {
                        d.warning(
                            &subject,
                            "this model has contacts, which frequency steps do not carry: solve a nonlinear static or explicit dynamic step, or remove the contacts",
                        );
                    }
                }
                // The loads drive the response; the boundary conditions hold at zero.
                Procedure::Harmonic(_) => {
                    if s.loads.is_empty() {
                        d.warning(&subject, "nothing loads the model in this step, so its response is zero");
                    }
                    if prescribes_motion {
                        d.error(
                            &subject,
                            "a harmonic step holds its boundary conditions at zero: a prescribed motion (base excitation) is not supported yet",
                        );
                    }
                }
                // A cavity's walls are its perfect conductors; loads and the other conditions do
                // not act on the field.
                Procedure::Cavity { .. } => {
                    if !s.loads.is_empty() {
                        d.warning(&subject, "loads have no effect on resonant modes");
                    }
                    for b in s.boundary_conditions.iter().filter(|b| self.boundary_conditions.get(*b).is_some_and(|c| !c.is_electromagnetic())) {
                        d.warning(&subject, format!("boundary condition `{b}` holds no electric field, so it has no effect in a cavity step"));
                    }
                    // A closed cavity has nothing to absorb: its open faces are magnetic walls.
                    for b in s.boundary_conditions.iter().filter(|b| {
                        matches!(self.boundary_conditions.get(*b), Some(BoundaryCondition::Absorbing { .. } | BoundaryCondition::MatchedLayer { .. }))
                    }) {
                        d.warning(&subject, format!("boundary condition `{b}` absorbs a driven step's waves; a cavity step ignores it"));
                    }
                    continue;
                }
                Procedure::Magnetostatic {} => {
                    let bcs = s.boundary_conditions.iter().filter_map(|b| self.boundary_conditions.get(b));
                    if !bcs.clone().any(BoundaryCondition::is_magnetostatic) {
                        d.warning(&subject, "no magnetic-potential boundary condition is active, so the magnetic potential is undetermined");
                    }
                    for b in s
                        .boundary_conditions
                        .iter()
                        .filter(|b| self.boundary_conditions.get(*b).is_some_and(|c| !(c.is_magnetostatic() || c.is_electromagnetic())))
                    {
                        d.warning(
                            &subject,
                            format!("boundary condition `{b}` holds no magnetic potential, so it has no effect in a magnetostatic step"),
                        );
                    }
                    let driven = bcs.clone().any(|b| b.is_magnetostatic() && b.drives())
                        || s.loads.iter().any(|l| self.loads.get(l).is_some_and(Load::is_magnetostatic))
                        || self.sections.values().any(|sec| {
                            self.materials.get(&sec.material).and_then(|m| m.electromagnetic.as_ref()).is_some_and(|e| e.magnetization != [0.0, 0.0])
                        });
                    if !driven {
                        d.warning(&subject, "no current density, magnetization or non-zero magnetic potential is active, so the field is zero");
                    }
                    continue;
                }
                // Its ports or its sources drive the field; other loads and the conditions that
                // hold no field do not act.
                Procedure::Driven { .. } => {
                    for l in s.loads.iter().filter(|l| self.loads.get(*l).is_some_and(|l| !l.is_electromagnetic())) {
                        d.warning(&subject, format!("load `{l}` is no electromagnetic source, so it has no effect in a driven step"));
                    }
                    for b in s.boundary_conditions.iter().filter(|b| self.boundary_conditions.get(*b).is_some_and(|c| !c.is_electromagnetic())) {
                        d.warning(&subject, format!("boundary condition `{b}` holds no electric field, so it has no effect in a driven step"));
                    }
                    let ports = s
                        .boundary_conditions
                        .iter()
                        .filter(|b| matches!(self.boundary_conditions.get(*b), Some(BoundaryCondition::WaveguidePort { .. })))
                        .count();
                    let sources = s.loads.iter().any(|l| self.loads.get(l).is_some_and(Load::is_electromagnetic));
                    if ports == 0 && !sources {
                        d.error(
                            &subject,
                            "a driven step needs a waveguide port (a waveguide_port boundary condition) or a source (a dipole or plane_wave load) to drive it",
                        );
                    } else if ports > 0 && sources {
                        d.error(&subject, "a driven step is driven by its waveguide ports or by its sources, not both (not supported yet)");
                    }
                    continue;
                }
                // The fluid region holds its own conditions: nothing structural applies to it.
                Procedure::FluidFv(_) => continue,
                Procedure::ExplicitDynamic(e) => {
                    let moves = e.initial_velocities.iter().any(|v| v.velocity.iter().any(|c| *c != 0.0));
                    if s.loads.is_empty() && !prescribes_motion && !moves {
                        d.warning(&subject, "nothing loads or moves the model in this step");
                    }
                }
                // The loads act from the start; the boundary conditions hold at zero.
                Procedure::ImplicitDynamic(i) => {
                    let moves = i.initial_velocities.iter().any(|v| v.velocity.iter().any(|c| *c != 0.0));
                    if s.loads.is_empty() && !moves {
                        d.warning(&subject, "nothing loads or moves the model in this step");
                    }
                    if prescribes_motion {
                        d.error(&subject, "an implicit dynamic step holds its boundary conditions at zero: a prescribed motion is not supported yet");
                    }
                }
                // The fluid domain holds its own conditions; nothing structural applies but the
                // symmetry of a half model.
                Procedure::Fluid { domain, .. } => {
                    for w in self.fluid_domains.get(domain).map(FluidDomain::symmetry_warnings).unwrap_or_default() {
                        d.warning(&subject, w);
                    }
                    continue;
                }
                Procedure::HeatTransfer { .. } | Procedure::CoupledTemperatureDisplacement {} => {
                    let bcs = s.boundary_conditions.iter().filter_map(|b| self.boundary_conditions.get(b));
                    let loads: Vec<&Load> = s.loads.iter().filter_map(|l| self.loads.get(l)).collect();
                    let held = bcs.clone().any(BoundaryCondition::is_thermal)
                        || loads.iter().any(|l| matches!(l, Load::Convection { .. } | Load::Radiation { .. }));
                    if !held && matches!(s.procedure, Procedure::HeatTransfer { transient: None } | Procedure::CoupledTemperatureDisplacement {}) {
                        d.warning(
                            &subject,
                            "no temperature boundary condition, convection or radiation is active, so the temperature level is undetermined",
                        );
                    }
                }
            }
            for l in s.loads.iter().filter(|l| self.loads.get(*l).is_some_and(|l| l.is_thermal() && !s.procedure.is_thermal())) {
                d.warning(&subject, format!("heat load `{l}` has no effect in a {} step", s.procedure.name()));
            }
            for l in s.loads.iter().filter(|l| self.loads.get(*l).is_some_and(|l| l.is_magnetostatic() && !s.procedure.is_magnetostatic())) {
                d.warning(&subject, format!("current-density load `{l}` has no effect in a {} step", s.procedure.name()));
            }
            // A free body is a natural case of transient dynamics (flight, impact); heat transfer
            // has no rigid motion. Grounded rigid connectors or full 6-DOF grounded bushings
            // also hold rigid body motion without a separate boundary condition, provided every
            // structural component is connected to one.
            if s.procedure.is_structural()
                && s.boundary_conditions.iter().filter_map(|b| self.boundary_conditions.get(b)).all(BoundaryCondition::is_thermal)
                && !s.procedure.is_dynamic()
                && !*all_grounded.get_or_init(|| self.all_components_grounded(&resolved))
            {
                d.warning(&subject, "no boundary condition is active, so the model is free to move as a rigid body");
            }
        }
        // Amplitudes are functions of the step time ([`crate::amplitudes`]): a step that applies
        // its loads and prescribed values without a time refuses them rather than guess one.
        for s in &self.steps {
            let timeless = match &s.procedure {
                Procedure::Static {}
                | Procedure::NonlinearStatic(_)
                | Procedure::Harmonic(_)
                | Procedure::ImplicitDynamic(_)
                | Procedure::Buckle { .. }
                | Procedure::HeatTransfer { transient: None }
                | Procedure::CoupledTemperatureDisplacement {}
                | Procedure::Magnetostatic {} => true,
                // Timed, or loads and prescribed values do not act.
                Procedure::ExplicitDynamic(_)
                | Procedure::HeatTransfer { transient: Some(_) }
                | Procedure::Frequency { .. }
                | Procedure::Cavity { .. }
                | Procedure::Driven { .. }
                | Procedure::Fluid { .. }
                | Procedure::FluidFv(_) => false,
            };
            if !timeless {
                continue;
            }
            let kind = if matches!(s.procedure, Procedure::HeatTransfer { .. }) { "steady heat_transfer" } else { s.procedure.name() };
            let loads = s.loads.iter().filter_map(|l| self.load_amplitude(l).map(|a| ("load", l, a)));
            let bcs = s.boundary_conditions.iter().filter_map(|b| self.boundary_condition_amplitude(b).map(|a| ("boundary condition", b, a)));
            for (what, name, amplitude) in loads.chain(bcs) {
                d.error(
                    format!("step `{}`", s.name),
                    format!(
                        "{what} `{name}` follows amplitude `{amplitude}`, but a {kind} step has no time to evaluate it at: amplitudes act in explicit dynamic and transient heat transfer steps (leave the amplitude out here, or give a nonlinear step a load path)"
                    ),
                );
            }
        }
        let active_bcs: BTreeSet<&String> = self.steps.iter().flat_map(|s| &s.boundary_conditions).collect();
        let active_loads: BTreeSet<&String> = self.steps.iter().flat_map(|s| &s.loads).collect();
        for n in self.boundary_conditions.keys().filter(|n| !active_bcs.contains(n)) {
            d.warning(format!("boundary condition `{n}`"), "is not active in any step");
        }
        for n in self.loads.keys().filter(|n| !active_loads.contains(n)) {
            d.warning(format!("load `{n}`"), "is not active in any step");
        }

        resolved.nodal_loads = nodal_loads;
        let mut out = d.0;
        out.sort_by_key(|a| a.severity);
        (resolved, out)
    }

    /// Point masses, springs, dashpots and connectors expanded to their nodes, reporting what cannot
    /// be expanded.
    fn resolve_discrete(
        &self,
        resolved: &Resolved,
        d: &mut Diagnostics,
        has_rotations: &dyn Fn(&Target) -> bool,
        node_has_rotations: &dyn Fn(u32) -> bool,
    ) -> (Vec<crate::ResolvedMass>, Vec<crate::ResolvedSpring>, Vec<crate::ResolvedConnector>) {
        use crate::{ConnectorKind, Direction, ResolvedConnector, ResolvedDirection, ResolvedMass, ResolvedSpring};
        let scale = self.coordinate_scale();
        let mut masses = Vec::new();
        let mut springs = Vec::new();
        let mut connectors = Vec::new();
        let mut count = 0usize;
        let mut over = false;
        let mut take = |n: usize| {
            count = count.saturating_add(n);
            over |= count > crate::discrete::MAX_DISCRETE;
            !over
        };
        for (name, m) in &self.masses {
            let subject = format!("point mass `{name}`");
            let nodes = resolved.target_nodes(&m.target);
            if nodes.is_empty() {
                d.error(&subject, format!("{} has no nodes", m.target));
                continue;
            }
            if m.inertia.is_some_and(|i| i.iter().any(|c| *c != 0.0)) && !has_rotations(&m.target) {
                d.error(&subject, format!("{} has no nodes with rotations for its inertia; put it on a reference point", m.target));
            }
            if resolved.is_planar() && m.inertia.is_some_and(|i| [0, 1, 3, 4, 5].iter().any(|k| i[*k] != 0.0)) {
                d.error(&subject, "in a 2D model a rotary inertia turns about Z only (I33); I11, I22 and the products of inertia leave the plane");
            }
            if !take(nodes.len()) {
                break;
            }
            let mass = m.mass.map_or([0.0; 3], crate::Mass::components);
            let inertia = m.inertia.unwrap_or_default();
            masses.extend(nodes.iter().map(|n| ResolvedMass { name: name.clone(), node: *n, mass, inertia }));
        }
        for (name, s) in &self.springs {
            let subject = format!("{} `{name}`", s.kind());
            let first = resolved.target_nodes(s.first());
            let rotational = s.direction().is_rotational();
            if first.is_empty() {
                d.error(&subject, format!("{} has no nodes", s.first()));
                continue;
            }
            if rotational && s.targets().any(|t| !has_rotations(t)) {
                d.error(&subject, "acts on a rotation, and its nodes have none; connect reference points (or shell and beam nodes)");
            }
            if resolved.is_planar() {
                let out_of_plane = match s.direction() {
                    Direction::Dof(k) => matches!(k, 3..=5),
                    Direction::Vector(v) => v[2] != 0.0,
                    Direction::Line => false,
                };
                if out_of_plane {
                    d.error(&subject, "in a 2D model a spring or dashpot acts along X or Y, or about Z; its direction leaves the plane");
                }
            }
            let unit = |v: [f64; 3]| {
                let len = (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
                (len > 0.0 && len.is_finite()).then(|| v.map(|c| c / len))
            };
            let pairs: Vec<(u32, Option<u32>)> = match s.second() {
                None => first.iter().map(|n| (*n, None)).collect(),
                Some(t) => {
                    let second = resolved.target_nodes(t);
                    if first.len() != 1 || second.len() != 1 {
                        d.error(
                            &subject,
                            format!(
                                "a two-point {} connects one node to one node; {} has {} and {t} has {} (use a vertex set or a reference point at each end)",
                                s.kind(),
                                s.first(),
                                first.len(),
                                second.len()
                            ),
                        );
                        continue;
                    }
                    match (first.first(), second.first()) {
                        (Some(a), Some(b)) if a == b => {
                            d.error(&subject, format!("both ends are node {a}"));
                            continue;
                        }
                        (Some(a), Some(b)) => vec![(*a, Some(*b))],
                        _ => continue,
                    }
                }
            };
            if !take(pairs.len()) {
                break;
            }
            for (a, b) in pairs {
                let direction = match s.direction() {
                    Direction::Dof(k) => ResolvedDirection::Dof(k),
                    Direction::Vector(v) => match unit(v) {
                        Some(n) => ResolvedDirection::Vector(n),
                        None => {
                            d.error(&subject, "its direction vector has no length");
                            break;
                        }
                    },
                    Direction::Line => {
                        let ends = b.and_then(|b| Some((self.label_xyz(a)?, self.label_xyz(b)?)));
                        match ends.and_then(|(x, y)| unit([y[0] - x[0], y[1] - x[1], y[2] - x[2]])) {
                            Some(n) => ResolvedDirection::Line(n),
                            None => {
                                d.error(&subject, "its two ends are at the same point, so it has no line to act along");
                                break;
                            }
                        }
                    }
                };
                springs.push(ResolvedSpring { name: name.clone(), dashpot: s.is_dashpot(), first: a, second: b, direction, value: s.value() });
            }
        }
        for (name, c) in &self.connectors {
            let subject = format!("{} connector `{name}`", c.kind.label());
            let first = resolved.target_nodes(&c.first);
            if first.is_empty() {
                d.error(&subject, format!("{} has no nodes", c.first));
                continue;
            }
            let frame = match c.frame() {
                Ok(f) => f,
                Err(e) => {
                    d.error(&subject, e.to_string());
                    continue;
                }
            };
            let stiffness = c.stiffness.unwrap_or([0.0; 6]);
            let damping = c.damping.unwrap_or([0.0; 6]);
            if resolved.is_planar() {
                match c.kind {
                    ConnectorKind::Cylindrical | ConnectorKind::Spherical | ConnectorKind::Planar => {
                        d.error(
                            &subject,
                            format!("in a 2D model a {} connector requires 3D axes; use rigid, hinge, slider or bushing", c.kind.label()),
                        );
                    }
                    ConnectorKind::Hinge if !axis_zero(frame[0][0]) || !axis_zero(frame[0][1]) => {
                        d.error(&subject, "in a 2D model a hinge rotates about Z (set axis to [0, 0, 1])");
                    }
                    ConnectorKind::Slider if !axis_zero(frame[0][2]) => {
                        d.error(&subject, "in a 2D model a slider's axis lies in the XY plane");
                    }
                    _ => {}
                }
                if frame.iter().any(|axis| !axis_zero(axis[2]) && (!axis_zero(axis[0]) || !axis_zero(axis[1]))) {
                    d.error(&subject, "in a 2D model local axes stay in the XY plane or along Z");
                }
                for (i, axis) in frame.iter().enumerate() {
                    if !resolved.twist && (stiffness[i] > 0.0 || damping[i] > 0.0) && !axis_zero(axis[2]) {
                        d.error(&subject, "in a 2D model translational stiffness and damping lie in the XY plane");
                        break;
                    }
                    if (stiffness[i + 3] > 0.0 || damping[i + 3] > 0.0) && (!axis_zero(axis[0]) || !axis_zero(axis[1])) {
                        d.error(&subject, "in a 2D model rotational stiffness and damping act about Z");
                        break;
                    }
                }
            }
            let pairs: Vec<(u32, Option<u32>)> = match &c.second {
                None => first.iter().map(|n| (*n, None)).collect(),
                Some(t) => {
                    let second = resolved.target_nodes(t);
                    if first.len() != 1 || second.len() != 1 {
                        d.error(
                            &subject,
                            format!(
                                "a two-point connector connects one node to one node; {} has {} and {t} has {} (use a vertex set or a reference point at each end)",
                                c.first,
                                first.len(),
                                second.len()
                            ),
                        );
                        continue;
                    }
                    match (first.first(), second.first()) {
                        (Some(a), Some(b)) if a == b => {
                            d.error(&subject, format!("both ends are node {a}"));
                            continue;
                        }
                        (Some(a), Some(b)) => vec![(*a, Some(*b))],
                        _ => continue,
                    }
                }
            };
            if c.needs_rotations() {
                if let Some(missing) = pairs.iter().flat_map(|&(a, b)| std::iter::once(a).chain(b)).find(|&n| !node_has_rotations(n)) {
                    d.error(&subject, format!("acts on rotations, and node {missing} has none; connect reference points (or shell and beam nodes)"));
                    continue;
                }
            } else if c.kind == ConnectorKind::Spherical
                && let Some(&(a, Some(b))) = pairs.first()
                && !node_has_rotations(a)
                && let (Some(xa), Some(xb)) = (self.label_xyz(a), self.label_xyz(b))
                && !crate::connector::endpoints_coincide(xa, xb, scale)
            {
                d.error(
                    &subject,
                    "a non-coincident spherical connector needs rotations on `first`; connect a reference point (or beam or shell node) as `first`",
                );
            }
            // The solver and the decks apply a bushing to the endpoint DOFs without a lever arm.
            if c.kind == ConnectorKind::Bushing
                && pairs.iter().any(|&(a, b)| {
                    b.and_then(|b| Some((self.label_xyz(a)?, self.label_xyz(b)?)))
                        .is_some_and(|(xa, xb)| !crate::connector::endpoints_coincide(xa, xb, scale))
                })
            {
                d.error(
                    &subject,
                    "a two-point bushing acts on the endpoint DOFs without a lever arm and needs coincident endpoints (place both at the same point or ground it)",
                );
                continue;
            }
            if !take(pairs.len()) {
                break;
            }
            for (a, b) in pairs {
                connectors.push(ResolvedConnector { name: name.clone(), kind: c.kind, first: a, second: b, frame, stiffness, damping });
            }
        }
        if over {
            d.error("model", format!("point masses, springs, dashpots and connectors resolve to more than {} copies", crate::discrete::MAX_DISCRETE));
        }
        (masses, springs, connectors)
    }

    /// A force, moment, traction, hydrostatic pressure, bearing load or remote load as nodal
    /// values (`None` for other loads), or why it cannot be distributed.
    fn nodal_values(&self, load: &Load, r: &Resolved) -> std::result::Result<Option<Vec<(u32, [f64; 3])>>, String> {
        let scale = |v: [f64; 3], k: f64| v.map(|c| c * k);
        let (target, vector, distribution) = match load {
            Load::Force { target, vector, distribution } | Load::Moment { target, vector, distribution } => (target, *vector, *distribution),
            Load::Traction { set, vector } => {
                let faces = r.sets.get(set).map(|s| s.faces.as_slice()).unwrap_or_default();
                let edges = r.planar_edges(set);
                if faces.is_empty() && edges.is_empty() {
                    return Err(format!("set `{set}` has no element faces (or 2D element edges) to load"));
                }
                let w = if faces.is_empty() { self.edge_weights(&edges, &r.planar) } else { self.surface_weights(faces) };
                return Ok(Some(w.map_err(|e| e.to_string())?.into_iter().map(|(n, a)| (n, scale(*vector, a))).collect()));
            }
            Load::HydrostaticPressure { set, density, level, gravity, up } => {
                return self.hydrostatic_values(set, *density, *level, *gravity, *up, r).map(Some);
            }
            Load::BearingLoad { set, origin, axis, force } => return self.bearing_values(set, *origin, *axis, *force, r).map(Some),
            Load::RemoteLoad { set, point, force, moment } => {
                let empty = ResolvedSet::default();
                return self.remote_values(set, r.sets.get(set).unwrap_or(&empty), *point, *force, *moment).map(Some);
            }
            _ => return Ok(None),
        };
        let empty = ResolvedSet::default();
        let set = match target {
            Target::ReferencePoint(rp) => {
                return r
                    .reference_point_nodes
                    .get(rp)
                    .map(|n| Some(vec![(*n, vector)]))
                    .ok_or_else(|| format!("reference point `{rp}` has no node"));
            }
            Target::Set(s) => r.sets.get(s).unwrap_or(&empty),
        };
        let name = target.set().unwrap_or_default();
        if set.nodes.is_empty() {
            return Err(format!("set `{name}` has no nodes"));
        }
        let edges = if set.faces.is_empty() { r.planar_edges(name) } else { Vec::new() };
        if r.twist && matches!(load, Load::Moment { .. }) {
            return self.torque_values(name, set, &edges, vector, distribution, r).map(Some);
        }
        Ok(Some(match distribution {
            Distribution::PerNode => set.nodes.iter().map(|n| (*n, vector)).collect(),
            Distribution::Total if set.faces.is_empty() && edges.is_empty() => {
                let share = 1.0 / set.nodes.len() as f64;
                set.nodes.iter().map(|n| (*n, scale(vector, share))).collect()
            }
            Distribution::Total => {
                let w = if edges.is_empty() { self.surface_weights(&set.faces) } else { self.edge_weights(&edges, &r.planar) };
                let w = w.map_err(|e| e.to_string())?;
                let area: f64 = w.values().sum();
                if !(area > 0.0 && area.is_finite()) {
                    return Err(format!("the faces of set `{name}` have no area to share the load by"));
                }
                w.into_iter().map(|(n, a)| (n, scale(vector, a / area))).collect()
            }
        }))
    }

    /// A torque about the axis of an axisymmetric model with twist as nodal ring torques
    /// (moments about Y, summing to `vector`). On element edges the hoop shear grows with the
    /// radius (Saint-Venant's distribution, the forces a rigid rotation of the surface works
    /// against): node i takes rᵢ qᵢ / Σ rⱼ qⱼ with qᵢ = ∫ Nᵢ r 2πr dL
    /// ([`Model::edge_torque_weights`]). On nodes alone the shares are equal. A node on the axis
    /// has no lever arm.
    fn torque_values(
        &self,
        name: &str,
        set: &ResolvedSet,
        edges: &[crate::ElementEdge],
        vector: [f64; 3],
        distribution: Distribution,
        r: &Resolved,
    ) -> std::result::Result<Vec<(u32, [f64; 3])>, String> {
        let radius = |n: u32| self.nodes.get(&n).map(|p| p.xyz[0]).ok_or_else(|| format!("load node {n} of set `{name}` is not in the model"));
        let scale = |k: f64| vector.map(|c| c * k);
        if distribution == Distribution::Total && !edges.is_empty() {
            let q = self.edge_torque_weights(edges, &r.planar).map_err(|e| e.to_string())?;
            let polar = q.iter().try_fold(0.0, |acc, (n, w)| radius(*n).map(|r| acc + r * w))?;
            if !(polar > 0.0 && polar.is_finite()) {
                return Err(format!("the edges of set `{name}` lie on the axis, where a torque has no lever arm"));
            }
            return q.into_iter().map(|(n, w)| Ok((n, scale(radius(n)? * w / polar)))).collect();
        }
        for n in &set.nodes {
            if !(radius(*n)? > 0.0) {
                return Err(format!("node {n} of set `{name}` is on the axis, where a torque has no lever arm (apply it to a set of element edges)"));
            }
        }
        let share = if distribution == Distribution::PerNode { 1.0 } else { 1.0 / set.nodes.len() as f64 };
        Ok(set.nodes.iter().map(|n| (*n, scale(share))).collect())
    }

    /// The rules of a 2D model: one kind of 2D model (plane or axisymmetric), nothing else but
    /// trusses (plane models only) and the meridians of axisymmetric shells, in the XY plane (x ≥ 0
    /// when axisymmetric), elements numbered counter-clockwise; a shell meridian has no area, so it
    /// needs two distinct nodes, not both on the axis.
    fn check_planar(&self, r: &Resolved, d: &mut Diagnostics) {
        if !r.is_planar() {
            return;
        }
        let axisymmetric = r.extent() == Some(Extent::Revolved);
        // Trusses and beams join a plane model: its two in-plane translations per node, and the
        // rotation about Z at a beam's nodes.
        let line = |s: &crate::Section| matches!(s.kind, SectionKind::Rod { .. } | SectionKind::Beam { .. }) && !axisymmetric;
        let others: Vec<&str> = self
            .sections
            .iter()
            .filter(|(_, s)| !s.kind.is_continuum_2d() && !line(s) && !matches!(s.kind, SectionKind::AxisymmetricShell { .. }))
            .map(|(n, _)| n.as_str())
            .collect();
        if !others.is_empty() {
            d.error(
                "model",
                format!(
                    "2D sections (plane stress, plane strain, generalized plane strain, axisymmetric) and other sections ({}) cannot be mixed in one model yet",
                    others.join(", ")
                ),
            );
        }
        if axisymmetric && r.planar.values().any(|e| *e != Extent::Revolved) {
            d.error("model", "axisymmetric and plane (stress or strain) sections cannot be mixed in one model");
        }
        let twists = |on: bool| self.sections.values().any(|s| matches!(s.kind, SectionKind::Axisymmetric { twist } if twist == on));
        if twists(true) && twists(false) {
            d.error("model", "axisymmetric sections with and without twist cannot be mixed in one model");
        }
        if twists(true) && self.sections.values().any(|s| matches!(s.kind, SectionKind::AxisymmetricShell { .. })) {
            d.error("model", "axisymmetric shells cannot be mixed with axisymmetric sections with twist yet (a shell node has no hoop displacement)");
        }
        let (mut off_plane, mut negative_radius, mut clockwise, mut on_axis): (Vec<u32>, Vec<u32>, Vec<u32>, Vec<u32>) = Default::default();
        for &label in r.planar.keys() {
            let Some(e) = self.elements.get(&label) else { continue };
            let xyz: Vec<[f64; 3]> = e.nodes.iter().filter_map(|n| self.nodes.get(n)).map(|n| n.xyz).collect();
            if xyz.iter().any(|p| p[2] != 0.0) {
                off_plane.push(label);
            }
            if axisymmetric && xyz.iter().any(|p| p[0] < 0.0) {
                negative_radius.push(label);
            }
            if e.kind.dimension() == 2 {
                // Twice the signed area of the corner polygon (shoelace).
                let corners = xyz.get(..e.kind.corner_count()).unwrap_or_default();
                let area2: f64 = corners.iter().zip(corners.iter().cycle().skip(1)).map(|(a, b)| a[0] * b[1] - b[0] * a[1]).sum();
                if !(area2 > 0.0) {
                    clockwise.push(label);
                }
            } else if xyz.iter().all(|p| p[0] == 0.0) || xyz.first() == xyz.last() {
                on_axis.push(label);
            }
        }
        for (name, sec) in self.sections.iter().filter(|(_, s)| line(s)) {
            for label in r.sets.get(&sec.set).map(|s| s.elements.as_slice()).unwrap_or_default() {
                let Some(e) = self.elements.get(label) else { continue };
                if e.nodes.iter().filter_map(|n| self.nodes.get(n)).any(|n| n.xyz[2] != 0.0) {
                    off_plane.push(*label);
                }
            }
            // A beam bends in the plane about a principal axis of its profile, so nothing couples
            // the plane to what is out of it: the orientation (the profile's width) is along Z.
            if let SectionKind::Beam { orientation, .. } = sec.kind
                && (orientation[0] != 0.0 || orientation[1] != 0.0)
            {
                d.error(
                    format!("section `{name}`"),
                    "in a 2D model a beam's orientation vector is along Z (the profile's width out of the plane, its height in it)",
                );
            }
            if matches!(sec.kind, SectionKind::Beam { .. }) && !sec.formulation.beam_theory.is_timoshenko() {
                d.error(
                    format!("section `{name}`"),
                    "an Euler-Bernoulli beam is not supported in a 2D model yet: the planar beam is a Timoshenko beam",
                );
            }
        }
        if !off_plane.is_empty() {
            d.error("model", format!("2D elements {} have nodes off the XY plane (z ≠ 0); 2D models lie in the XY plane", first_labels(&off_plane)));
        }
        if !negative_radius.is_empty() {
            d.error(
                "model",
                format!(
                    "axisymmetric elements {} have nodes at negative x; x is the radius, so the model lies in x ≥ 0",
                    first_labels(&negative_radius)
                ),
            );
        }
        if !clockwise.is_empty() {
            d.error(
                "model",
                format!(
                    "2D elements {} are clockwise or have no area in the XY plane (2D elements number their nodes counter-clockwise)",
                    first_labels(&clockwise)
                ),
            );
        }
        if !on_axis.is_empty() {
            d.error(
                "model",
                format!(
                    "axisymmetric shell elements {} lie on the axis or have no length (a meridian element needs two different nodes, at most one of them at x = 0)",
                    first_labels(&on_axis)
                ),
            );
        }
    }

    /// A load in a 2D model: in the XY plane, and a rotation about the axis the model can carry.
    /// With twist the Z component of a force or traction is the hoop one (a ring force, a hoop
    /// shear traction), and a moment is a torque about the Y axis. `generalized`: the load acts
    /// on a generalized plane strain section's reference point, which takes only the axial force
    /// (Z) and moments about X and Y.
    fn check_planar_load(load: &Load, extent: Option<Extent>, twist: bool, generalized: bool, subject: &str, d: &mut Diagnostics) {
        if generalized {
            let along = match load {
                Load::Force { vector, .. } => vector[0] == 0.0 && vector[1] == 0.0,
                Load::Moment { vector, .. } => vector[2] == 0.0,
                _ => true,
            };
            if !along {
                d.error(subject, "a generalized plane strain reference point takes an axial force along Z and moments about X and Y only");
            }
            return;
        }
        let in_plane = match load {
            // With twist the Z component is the hoop one: a ring force or a hoop shear traction.
            Load::Force { vector, .. } | Load::Traction { vector, .. } => twist || vector[2] == 0.0,
            Load::BodyForce { vector, .. } => vector[2] == 0.0,
            Load::Gravity { acceleration, .. } => acceleration[2] == 0.0,
            Load::Moment { vector, .. } => {
                if twist {
                    if vector[0] != 0.0 || vector[2] != 0.0 {
                        d.error(subject, "in an axisymmetric model with twist a moment is a torque about the Y axis; this one has X or Z components");
                    }
                } else if vector[0] != 0.0 || vector[1] != 0.0 {
                    d.error(subject, "in a 2D model a moment is about the Z axis; this moment has an X or Y component");
                }
                true
            }
            Load::Pressure { .. } => true,
            Load::HydrostaticPressure { .. } | Load::BearingLoad { .. } | Load::RemoteLoad { .. } => {
                d.error(subject, format!("a {} is not supported in a 2D model yet", load.kind().replace('_', " ")));
                true
            }
            // A 2D model has no pipes, which the load's own check reports.
            Load::PipePressure { .. } => true,
            // Electromagnetic steps refuse a 2D model on their own.
            Load::Dipole { .. } | Load::PlaneWave { .. } => true,
            // Scalars.
            Load::SurfaceFlux { .. }
            | Load::Convection { .. }
            | Load::Radiation { .. }
            | Load::HeatSource { .. }
            | Load::CurrentDensity { .. }
            | Load::Temperature { .. } => true,
            Load::Centrifugal { point, axis, .. } => {
                let ok = if extent == Some(Extent::Revolved) {
                    axis[0] == 0.0 && axis[2] == 0.0 && point[0] == 0.0 && point[2] == 0.0
                } else {
                    axis[0] == 0.0 && axis[1] == 0.0
                };
                if !ok {
                    d.error(
                        subject,
                        "in a 2D model a rotation is about the Y axis (axisymmetric: through x = 0, z = 0) or about an axis along Z (plane models)",
                    );
                }
                true
            }
        };
        if !in_plane {
            d.error(subject, "a 2D model is loaded in the XY plane; this load has a Z component");
        }
    }

    /// Whether a connector leaves no active rigid-body DOF free (in 3D, all 6 DOFs; in 2D planar,
    /// both in-plane XY translations and rotation about Z, plus Z hoop translation when `twist`).
    fn connector_restrains_all_dofs(c: &crate::ResolvedConnector, planar: bool, twist: bool) -> bool {
        let locked = c.kind.locked_dofs();
        if !planar {
            return (0..6).all(|i| locked[i] || c.stiffness[i] > 0.0);
        }
        let mut xy_count = 0usize;
        let mut z_rot_ok = false;
        let mut z_tr_ok = !twist;
        for (i, axis) in c.frame.iter().enumerate() {
            if axis_zero(axis[2]) {
                if locked[i] || c.stiffness[i] > 0.0 {
                    xy_count += 1;
                }
            } else if axis_zero(axis[0]) && axis_zero(axis[1]) {
                if locked[3 + i] || c.stiffness[3 + i] > 0.0 {
                    z_rot_ok = true;
                }
                if twist && (locked[i] || c.stiffness[i] > 0.0) {
                    z_tr_ok = true;
                }
            }
        }
        xy_count == 2 && z_rot_ok && z_tr_ok
    }

    /// Whether every structural component (elements, masses, springs, connectors, couplings, ties)
    /// is connected via full rigid restraint to at least one fully grounded connector.
    fn all_components_grounded(&self, resolved: &Resolved) -> bool {
        let (planar, twist) = (resolved.is_planar(), resolved.twist);
        let grounded: Vec<u32> = resolved
            .connectors
            .iter()
            .filter(|c| c.second.is_none() && Self::connector_restrains_all_dofs(c, planar, twist))
            .map(|c| c.first)
            .collect();
        if grounded.is_empty() {
            return false;
        }
        let mut ids: BTreeMap<u32, usize> = BTreeMap::new();
        let mut parent: Vec<usize> = Vec::new();
        let id = |ids: &mut BTreeMap<u32, usize>, parent: &mut Vec<usize>, label: u32| -> usize {
            *ids.entry(label).or_insert_with(|| {
                let i = parent.len();
                parent.push(i);
                i
            })
        };
        let find = |parent: &mut Vec<usize>, mut x: usize| -> usize {
            while parent[x] != x {
                parent[x] = parent[parent[x]];
                x = parent[x];
            }
            x
        };
        let union_pair = |ids: &mut BTreeMap<u32, usize>, parent: &mut Vec<usize>, a: u32, b: u32| {
            let ia = id(ids, parent, a);
            let ib = id(ids, parent, b);
            let ra = find(parent, ia);
            let rb = find(parent, ib);
            parent[rb] = ra;
        };
        let union_all = |ids: &mut BTreeMap<u32, usize>, parent: &mut Vec<usize>, nodes: &[u32]| {
            let Some(&first) = nodes.first() else { return };
            let i0 = id(ids, parent, first);
            let r0 = find(parent, i0);
            for &n in &nodes[1..] {
                let ik = id(ids, parent, n);
                let rk = find(parent, ik);
                parent[rk] = r0;
            }
        };
        for el in self.elements.values() {
            union_all(&mut ids, &mut parent, &el.nodes);
        }
        for m in &resolved.masses {
            id(&mut ids, &mut parent, m.node);
        }
        for s in &resolved.springs {
            id(&mut ids, &mut parent, s.first);
            if let Some(b) = s.second {
                id(&mut ids, &mut parent, b);
            }
        }
        for c in &resolved.connectors {
            id(&mut ids, &mut parent, c.first);
            if let Some(b) = c.second {
                id(&mut ids, &mut parent, b);
                if Self::connector_restrains_all_dofs(c, planar, twist) {
                    union_pair(&mut ids, &mut parent, c.first, b);
                }
            }
        }
        for c in self.couplings.values() {
            if let (Some(&rp), Some(set)) = (resolved.reference_point_nodes.get(&c.reference_point), resolved.sets.get(&c.set))
                && !set.nodes.is_empty()
            {
                let irp = id(&mut ids, &mut parent, rp);
                let rp_id = find(&mut parent, irp);
                for &n in &set.nodes {
                    let in_id = id(&mut ids, &mut parent, n);
                    let rn = find(&mut parent, in_id);
                    parent[rn] = rp_id;
                }
            }
        }
        for t in self.ties.values() {
            if let (Some(main), Some(sec)) = (resolved.sets.get(&t.main), resolved.sets.get(&t.secondary))
                && let Some(&anchor) = main.nodes.first()
                && !sec.nodes.is_empty()
            {
                union_all(&mut ids, &mut parent, &main.nodes);
                let ia = id(&mut ids, &mut parent, anchor);
                let r0 = find(&mut parent, ia);
                for &n in &sec.nodes {
                    let ik = id(&mut ids, &mut parent, n);
                    let rk = find(&mut parent, ik);
                    parent[rk] = r0;
                }
            }
        }
        if parent.is_empty() {
            return false;
        }
        let grounded_roots: BTreeSet<usize> = grounded.into_iter().filter_map(|l| ids.get(&l).copied()).map(|i| find(&mut parent, i)).collect();
        (0..parent.len()).all(|i| grounded_roots.contains(&find(&mut parent, i)))
    }

    /// What [`check_line_axis`](crate::check_line_axis) finds wrong with a line element's axis and
    /// a section orientation along it: the same test the beam kernels make.
    fn axis_problem(&self, nodes: &[u32], v: [f64; 3]) -> Option<crate::AxisProblem> {
        let xyz = nodes.iter().map(|n| self.nodes.get(n).map(|n| n.xyz)).collect::<Option<Vec<_>>>()?;
        crate::check_line_axis(&xyz, v).err()
    }
}
