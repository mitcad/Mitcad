// SPDX-License-Identifier: MIT
//! Topology optimisation (mitcad#1335 section 13, mitcad#3281): the
//! material of a design space that carries the loads of a static study
//! most stiffly with a given share of its volume (minimum compliance for a
//! target volume fraction).
//!
//! Written from the SIMP papers (Bendsøe and Sigmund, "Topology
//! Optimization", 2003; Sigmund, "A 99 line topology optimization code",
//! 2001; Andreassen, Clausen, Schevenels, Lazarov and Sigmund, "Efficient
//! topology optimization in MATLAB using 88 lines of code", 2011; Liu and
//! Tovar, "An efficient 3D topology optimization code written in Matlab",
//! 2014) and the papers named in [`design`] and [`multigrid`]:
//!
//! - **Grid** ([`grid`]): a structured voxel grid over the design space's
//!   box; a voxel belongs to the design space when its centre lies inside
//!   one of the study's bodies (their tet10 mesh's boundary). Preserved
//!   voxels (around the faces with supports and loads, within an offset,
//!   faces and bodies the user marks) stay full, obstacle voxels stay
//!   empty.
//! - **Supports and loads** are those of the static study: a load on faces
//!   as forces at points over its faces no more than a voxel apart (the
//!   tractions of its consistent nodal forces), other loads as the tet10
//!   mesh's consistent nodal forces, carried to the voxel nodes with
//!   trilinear weights of the nearest voxel of the design space; its
//!   supports as the directions they hold at the mesh's nodes, held at the
//!   nearest voxel node, and on a support's faces every voxel node within
//!   half a voxel of them held as the nearest held mesh node is (a mesh
//!   coarser than the voxels would otherwise hold and load a face at a few
//!   points only).
//! - **Material model:** SIMP, `E(ρ) = E_min + ρᵖ (E − E_min)`,
//!   `E_min = 10⁻⁹ E`, `p = 3`.
//! - **Densities** ([`design`]): the design variables, the density filter,
//!   the Heaviside projection, the milling and overhang constraints.
//! - **Analysis** ([`multigrid`]): every load case solved matrix-free by
//!   multigrid-preconditioned conjugate gradients, started from the best
//!   combination of the last iterations' displacements.
//! - **Stress constraint** ([`stress`], mitcad#4810): with a minimum
//!   safety factor, the design voxels' stresses (relaxed, their P-norm)
//!   are held under the material's yield strength over the factor during
//!   the optimisation, and the update is the method of moving asymptotes
//!   ([`mma`], recorded as [`UpdateMethod::Mma`]) with the compliance as
//!   its objective and the volume and the stress as its constraints.
//! - **Update:** the optimality criteria method (recorded as
//!   [`UpdateMethod::OptimalityCriteria`]) with a move limit of 0.2 and
//!   the damping ½, its Lagrange multiplier found by bisection on the
//!   volume of the projected densities (the 88-line code's third variant);
//!   β doubled from 1 to its largest when the design changes by less than
//!   0.01 or after 50 iterations, fewer when the iterations would else end
//!   before the largest β: it always has a fifth of them, and the last
//!   design analysed is always one of it. At the largest β the move limit starts
//!   at 0.05 and halves every ten iterations down to 0.001 (a few voxels
//!   otherwise go on flipping between solid and void), and
//!   the optimisation is done when the design changes by less than the
//!   tolerance or its compliance has settled (over ten iterations within a
//!   thousandth, the volume on its target). A design whose iterations end
//!   before that has not settled ([`TopologyStatus::IterationLimit`]).
//! - **The lightest shape** ([`lightest_shape`], mitcad#6645): the least
//!   volume whose stresses and displacement stay under their limits, in
//!   rounds in which the shape's own body decides ([`lightest`]).
//! - **Objective:** the compliance `fᵀu` summed over the load cases.
//! - **Stopping:** a cancel during the optimisation keeps the last design
//!   analysed ([`TopologyStatus::Stopped`]); before the first one, the
//!   optimisation is cancelled.
//! - **Shape** ([`iso`]): the densities' iso-surface at a threshold,
//!   smoothed.

mod band;
pub mod design;
pub mod grid;
pub mod growth;
pub mod hex;
pub mod infill;
pub mod iso;
pub mod lightest;
pub mod lightest_shape;
pub mod local_limits;
pub mod mma;
pub mod multigrid;
mod operator;
mod slender;
pub mod stiffen;
pub mod stress;
#[cfg(test)]
mod tests;
mod walls;
mod wide;

use std::collections::{BTreeMap, BTreeSet};

use mitcad_vec3::Vec3;

use crate::constraints::Constraints;
use crate::control::{Control, Stage};
use crate::error::FeaError;
use crate::loads::nodal_forces;
use crate::setup::{LoadCase, LoadKind, StaticProblem, SupportKind};

pub use design::{Direction, Milling, held_overhang};
pub use grid::{Role, Surface, VoxelGrid};
pub use walls::{RoundedWall, rounded_wall};

/// The ratio of the void voxels' modulus to the material's.
pub const VOID_MODULUS: f64 = 1e-9;
/// The SIMP penalty.
pub const PENALTY: f64 = 3.0;
/// The voxels of a grid when no size is given.
pub const DEFAULT_VOXELS: usize = 60_000;
/// The most voxels a grid may have.
pub const MAX_VOXELS: usize = 4_000_000;

/// How the design variables are updated.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum UpdateMethod {
    /// The optimality criteria method.
    OptimalityCriteria,
    /// The method of moving asymptotes (with a stress constraint).
    Mma,
}

/// A topology optimisation's set-up besides its static problem.
#[derive(Clone, Debug, PartialEq)]
pub struct TopologySettings {
    /// The share of the design space's volume the result keeps (0 to 1,
    /// preserved regions included).
    pub volume_fraction: f64,
    /// The voxels' side; none: the box divided into about
    /// [`DEFAULT_VOXELS`] voxels, a whole number of them across its
    /// thinnest side.
    pub voxel_size: Option<f64>,
    /// The density filter's radius; none: 1.5 voxels. The thinnest members
    /// come out about as thick, some down to half of it: one projection at
    /// ½ holds no member size (Zhou, Lazarov, Wang and Sigmund 2015).
    pub filter_radius: Option<f64>,
    /// How far around the faces of the supports and loads the material is
    /// kept beyond the voxels the faces pass through; none: 0.
    pub preserve_offset: Option<f64>,
    /// More faces (tags) kept with the same offset.
    pub preserve_faces: Vec<u32>,
    /// Bodies (indices) kept whole.
    pub preserve_bodies: Vec<usize>,
    /// Symmetry planes: an axis and the plane's coordinate along it.
    pub symmetry: Vec<(usize, f64)>,
    /// The direction the result is extruded along (densities constant
    /// along it; its sense does not matter).
    pub extrusion: Option<Direction>,
    /// The direction a milling tool moves in: the density may only grow
    /// along it (from either end when two-sided).
    pub milling: Option<Milling>,
    /// The build direction of additive manufacturing and the smallest
    /// angle (radians, from the build plate) an overhang may have.
    pub overhang: Option<(Direction, f64)>,
    /// The lowest safety factor (yield strength over von Mises stress) the
    /// design voxels may have: a stress constraint during the
    /// optimisation, updated by the method of moving asymptotes. Needs the
    /// material's yield strength.
    pub min_safety_factor: Option<f64>,
    /// The most design iterations.
    pub max_iterations: usize,
    /// The largest change of a variable at which the design is done.
    pub tolerance: f64,
    /// Whether the Heaviside projection is used (else β stays 0: the
    /// filtered densities themselves).
    pub projection: bool,
    /// The projection's largest β.
    pub beta_max: f64,
    /// The relative residual each analysis is solved to.
    pub solver_tolerance: f64,
    /// The memory the optimisation may use, in bytes.
    pub memory_limit: u64,
}

impl Default for TopologySettings {
    fn default() -> Self {
        Self {
            volume_fraction: 0.3,
            voxel_size: None,
            filter_radius: None,
            preserve_offset: None,
            preserve_faces: Vec::new(),
            preserve_bodies: Vec::new(),
            symmetry: Vec::new(),
            extrusion: None,
            milling: None,
            overhang: None,
            min_safety_factor: None,
            max_iterations: 200,
            tolerance: 0.01,
            projection: true,
            beta_max: 16.0,
            solver_tolerance: 1e-6,
            memory_limit: 1 << 30,
        }
    }
}

/// One design iteration's figures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TopologyIteration {
    /// The compliance summed over the load cases (N·mm).
    pub compliance: f64,
    /// The share of the design space's volume the design keeps.
    pub volume_fraction: f64,
    /// The largest change of a variable from the iteration before.
    pub change: f64,
    /// The projection's β.
    pub beta: f64,
    /// The conjugate gradient iterations of its analyses.
    pub solver_iterations: usize,
    /// The design voxels' largest von Mises stress (MPa; relaxed: the
    /// solid's times the density's square root) over the load cases, at the
    /// voxels' corners outside the preserved ones.
    pub stress: f64,
}

/// How an optimisation ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TopologyStatus {
    /// The design changes by less than the tolerance.
    Converged,
    /// The iterations ran out first.
    IterationLimit,
    /// Stopped by the user: the last design analysed.
    Stopped,
}

/// An optimisation's result: the voxels' densities and the history.
#[derive(Clone, Debug, PartialEq)]
pub struct TopologyResult {
    pub grid: VoxelGrid,
    /// Each voxel's role.
    pub roles: Vec<Role>,
    /// Each voxel's density (0 to 1) of the last design analysed.
    pub density: Vec<f64>,
    /// Per design iteration.
    pub history: Vec<TopologyIteration>,
    pub status: TopologyStatus,
    pub update: UpdateMethod,
    /// The SIMP penalty.
    pub penalty: f64,
    /// The volume of the design space (preserved voxels included).
    pub design_volume: f64,
    /// The target share of it; 0 for the lightest shape, which has none.
    pub target: f64,
    /// The analysed body's check (mitcad#1335 section 13: the result
    /// checked with a static analysis), filled in by the study.
    pub verification: Option<Verification>,
    /// The voxels a support holds (a corner on a held node), ascending:
    /// where the load path starts.
    pub anchors: Vec<u32>,
    /// The stress the optimisation held the design voxels under (the
    /// yield strength over the minimum safety factor); none without one.
    pub stress_limit: Option<f64>,
    /// How the search for the lightest shape went (mitcad#6645); none with
    /// a target volume.
    pub lightest: Option<lightest::Lightest>,
}

impl TopologyResult {
    /// Whether it is of the search for the lightest shape, or a design in it: one
    /// without a target share.
    pub fn is_lightest(&self) -> bool {
        self.lightest.is_some() || self.target <= 0.0
    }

    /// The last design's compliance.
    pub fn compliance(&self) -> f64 {
        self.history.last().map_or(0.0, |h| h.compliance)
    }

    /// The last design's share of the design space.
    pub fn volume_fraction(&self) -> f64 {
        self.history.last().map_or(0.0, |h| h.volume_fraction)
    }

    /// The densities with the material that carries no load taken out: a
    /// voxel above `threshold` that no chain of voxels above it, joined by
    /// their faces, links to a supported voxel is set to 0 (it floats,
    /// held only by void, and a body of it could move freely). The others
    /// stay as they are.
    pub fn load_path(&self, threshold: f64) -> Vec<f64> {
        let grid = &self.grid;
        let count = grid.cell_count();
        let above = |cell: usize| self.density.get(cell).is_some_and(|d| *d > threshold);
        let mut reached = vec![false; count];
        let mut queue: Vec<usize> = Vec::new();
        for &anchor in &self.anchors {
            let cell = anchor as usize;
            if cell < count && above(cell) && !reached[cell] {
                reached[cell] = true;
                queue.push(cell);
            }
        }
        while let Some(cell) = queue.pop() {
            let ijk = grid.cell_coords(cell);
            for d in 0..3 {
                for step in [-1isize, 1] {
                    let v = ijk[d] as isize + step;
                    if v < 0 || v >= grid.cells[d] as isize {
                        continue;
                    }
                    let mut other = ijk;
                    other[d] = v as usize;
                    let next = grid.cell_index(other);
                    if !reached[next] && above(next) {
                        reached[next] = true;
                        queue.push(next);
                    }
                }
            }
        }
        self.density
            .iter()
            .enumerate()
            .map(|(cell, &d)| {
                if d > threshold && !reached[cell] {
                    0.0
                } else {
                    d
                }
            })
            .collect()
    }
}

/// A load as forces at points (place, force) for the voxels: a load on
/// faces at points over its faces no more than a voxel apart
/// ([`crate::loads::face_point_forces`]), the others at the mesh's nodes
/// (their consistent nodal forces). A mesh coarser than the voxels loads
/// a face at its few nodes only (a tet10 face's corners take none of a
/// uniform traction), which on the voxels would be point loads.
fn load_points(
    mesh: &crate::mesh::Mesh,
    load: &crate::setup::Load,
    density: &dyn Fn(usize) -> Result<f64, FeaError>,
    size: f64,
) -> Result<Vec<(Vec3, Vec3)>, FeaError> {
    if let Some(points) = crate::loads::face_point_forces(mesh, load, size)? {
        return Ok(points);
    }
    let nodal = nodal_forces(mesh, load, density)?;
    Ok(mesh
        .nodes
        .iter()
        .copied()
        .zip(nodal)
        .filter(|(_, force)| force.iter().any(|v| *v != 0.0))
        .collect())
}

/// Holds every voxel node on the faces of the supports (within half a
/// voxel of one of their triangles) that is a corner of a voxel of the
/// design space, in the directions the face's own supports give the
/// triangle's held mesh node nearest to it: a node on the edge to another
/// supported face has that one's directions too, which hold nothing beside
/// the edge. The mesh's held nodes alone hold a face only at as many
/// points as the mesh has there: a mesh coarser than the voxels would hold
/// a fixed face at a few points, as pins.
fn hold_face_nodes(
    problem: &StaticProblem,
    directions: &[Vec<(Vec3, usize)>],
    grid: &VoxelGrid,
    roles: &[Role],
    held: &mut [Vec<Vec3>],
) {
    let mesh = &problem.mesh;
    let mut tags: Vec<u32> = problem
        .supports
        .iter()
        .flat_map(|s| s.selection.faces.iter().copied())
        .collect();
    tags.sort_unstable();
    tags.dedup();
    if tags.is_empty() {
        return;
    }
    let h = grid.size;
    let reach = 0.5 * h * (1.0 + 1e-9);
    let dims = grid.node_dims();
    let touches_material = |ijk: [usize; 3]| {
        (0..8).any(|a| {
            let c = hex::corner(a);
            (0..3).all(|d| ijk[d] >= c[d] && ijk[d] - c[d] < grid.cells[d])
                && roles[grid.cell_index(std::array::from_fn(|d| ijk[d] - c[d]))] != Role::Void
        })
    };
    for face in mesh.faces_tagged(&tags) {
        let nodes = mesh.face_nodes(face);
        let own = |support: usize| {
            problem.supports[support]
                .selection
                .faces
                .contains(&face.face)
        };
        let sources: Vec<usize> = nodes
            .iter()
            .copied()
            .filter(|&n| directions[n].iter().any(|(_, support)| own(*support)))
            .collect();
        if sources.is_empty() {
            continue;
        }
        let corners = [0, 1, 2].map(|k| mesh.nodes[nodes[k]]);
        let span: [(usize, usize); 3] = std::array::from_fn(|d| {
            let low = corners.iter().map(|p| p[d]).fold(f64::INFINITY, f64::min) - reach;
            let high = corners
                .iter()
                .map(|p| p[d])
                .fold(f64::NEG_INFINITY, f64::max)
                + reach;
            let first = ((low - grid.origin[d]) / h).ceil().max(0.0) as usize;
            let last = ((high - grid.origin[d]) / h).floor();
            if last < 0.0 {
                return (1, 0);
            }
            (first, (last as usize).min(dims[d] - 1))
        });
        for k in span[2].0..=span[2].1 {
            for j in span[1].0..=span[1].1 {
                for i in span[0].0..=span[0].1 {
                    let ijk = [i, j, k];
                    let p = grid.node_point(ijk);
                    let on = grid::closest_on_triangle(p, corners[0], corners[1], corners[2]);
                    if mitcad_vec3::distance(p, on) > reach || !touches_material(ijk) {
                        continue;
                    }
                    let nearest = sources.iter().copied().min_by(|&a, &b| {
                        mitcad_vec3::distance(p, mesh.nodes[a])
                            .total_cmp(&mitcad_vec3::distance(p, mesh.nodes[b]))
                    });
                    if let Some(source) = nearest {
                        held[grid.node_index(ijk)].extend(
                            directions[source]
                                .iter()
                                .filter(|(_, support)| own(*support))
                                .map(|(d, _)| *d),
                        );
                    }
                }
            }
        }
    }
}

/// The voxels that are not void with a corner on a held node, ascending.
fn anchor_cells(model: &VoxelModel) -> Vec<u32> {
    let grid = &model.plan.grid;
    let mut cells: Vec<u32> = Vec::new();
    for &node in &model.supports.nodes {
        let ijk = grid.node_coords(node);
        for a in 0..8 {
            let c = hex::corner(a);
            if (0..3).any(|d| ijk[d] < c[d] || ijk[d] - c[d] >= grid.cells[d]) {
                continue;
            }
            let cell = grid.cell_index(std::array::from_fn(|d| ijk[d] - c[d]));
            if model.roles[cell] != Role::Void {
                cells.push(cell as u32);
            }
        }
    }
    cells.sort_unstable();
    cells.dedup();
    cells
}

/// The optimised shape analysed again as a body (tet10 elements on its
/// smoothed surface), against the voxels' compliance.
#[derive(Clone, Debug, PartialEq)]
pub struct Verification {
    /// The body's compliance, or why it could not be analysed.
    pub compliance: Result<f64, String>,
    /// The voxels' compliance it is compared with: the model's is the
    /// design cut at the shape's threshold.
    pub voxel_compliance: f64,
    /// The body's volume.
    pub volume: f64,
}

impl Verification {
    /// `(body − voxels) / voxels`.
    pub fn difference(&self) -> Option<f64> {
        match self.compliance {
            Ok(c) if self.voxel_compliance > 0.0 => {
                Some((c - self.voxel_compliance) / self.voxel_compliance)
            }
            _ => None,
        }
    }
}

/// What the optimisation shows after each iteration.
pub struct TopologySnapshot<'a> {
    pub grid: &'a VoxelGrid,
    pub roles: &'a [Role],
    pub density: &'a [f64],
    pub history: &'a [TopologyIteration],
    /// The round of a search for the lightest shape, from 1; 0 without one.
    pub round: usize,
}

/// The voxel model of a problem: the grid, the voxels' roles, the loads
/// per case and the held nodes.
pub struct VoxelModel {
    pub plan: grid::Plan,
    pub roles: Vec<Role>,
    /// Per load case, the forces at the nodes (3 per node).
    pub forces: Vec<Vec<f64>>,
    pub supports: multigrid::NodeSupports,
    /// The material's Young's modulus and Poisson's ratio.
    pub youngs: f64,
    pub poisson: f64,
    /// The material's yield strength (the lowest of the design space's
    /// bodies); none when one has none.
    pub yield_strength: Option<f64>,
}

/// Below this length a direction left after removing the earlier ones'
/// parts is dependent on them (sin 3°, as the supports of the tet10
/// analysis).
const INDEPENDENT: f64 = 0.05;

fn axis_name(axis: usize) -> &'static str {
    ["X", "Y", "Z"][axis.min(2)]
}

/// Checks the settings' own values.
pub fn check_settings(settings: &TopologySettings) -> Result<(), FeaError> {
    let setup = |text: &str| Err(FeaError::Setup(text.to_owned()));
    let f = settings.volume_fraction;
    if !(f.is_finite() && f > 0.0 && f < 1.0) {
        return setup("the volume fraction must be between 0 and 1");
    }
    let positive = |v: Option<f64>| v.is_none_or(|v| v.is_finite() && v > 0.0);
    if !positive(settings.voxel_size) {
        return setup("the voxel size must be positive");
    }
    if !positive(settings.filter_radius) {
        return setup("the filter radius must be positive");
    }
    if settings
        .preserve_offset
        .is_some_and(|v| !(v.is_finite() && v >= 0.0))
    {
        return setup("the offset kept around supports and loads must not be negative");
    }
    for (i, &(axis, at)) in settings.symmetry.iter().enumerate() {
        if axis > 2 || !at.is_finite() {
            return setup("a symmetry plane needs an axis and a finite position");
        }
        if settings.symmetry[..i].iter().any(|&(a, _)| a == axis) {
            return Err(FeaError::Setup(format!(
                "two symmetry planes across {}",
                axis_name(axis)
            )));
        }
    }
    if settings
        .min_safety_factor
        .is_some_and(|v| !(v.is_finite() && v > 0.0))
    {
        return setup("the minimum safety factor must be positive");
    }
    if let Some((_, angle)) = settings.overhang
        && !(angle.is_finite() && angle > 0.0 && angle < std::f64::consts::FRAC_PI_2)
    {
        return setup("the overhang angle must be between 0° and 90°");
    }
    if settings.max_iterations == 0 {
        return setup("the optimization needs at least one iteration");
    }
    if !(settings.tolerance.is_finite() && settings.tolerance > 0.0) {
        return setup("the optimization's tolerance must be positive");
    }
    if !(settings.beta_max.is_finite() && settings.beta_max >= 1.0) {
        return setup("the projection's largest β must be at least 1");
    }
    if !(settings.solver_tolerance.is_finite()
        && settings.solver_tolerance > 0.0
        && settings.solver_tolerance < 1.0)
    {
        return setup("the solver's tolerance must be between 0 and 1");
    }
    Ok(())
}

/// Builds the voxel model of `problem` (its bodies are the design space)
/// with the settings and obstacle surfaces.
pub fn voxel_model(
    problem: &StaticProblem,
    settings: &TopologySettings,
    obstacles: &[Surface],
) -> Result<VoxelModel, FeaError> {
    voxel_model_until(problem, settings, obstacles, &Control::none())
}

/// [`voxel_model`] that looks at `control`'s cancel between its parts
/// (mitcad#6426): each body's and obstacle's voxels, the regions kept.
pub fn voxel_model_until(
    problem: &StaticProblem,
    settings: &TopologySettings,
    obstacles: &[Surface],
    control: &Control,
) -> Result<VoxelModel, FeaError> {
    check_settings(settings)?;
    for load in &problem.loads {
        if matches!(load.kind, LoadKind::Gravity { .. }) {
            return Err(FeaError::Setup(format!(
                "load {}: gravity is not taken by a topology optimization, whose weight changes with its shape",
                load.name
            )));
        }
        // mitcad#6074: the same for the mass that turns; and the faces a
        // load along blades acts on are not kept.
        if matches!(
            load.kind,
            LoadKind::Rotation { .. } | LoadKind::Along { .. }
        ) {
            return Err(FeaError::Setup(format!(
                "load {}: rotation and loads along blades are not taken by a topology optimization, whose shape and weight change",
                load.name
            )));
        }
        // mitcad#6151: only gravity and rotation would pull it.
        if matches!(load.kind, LoadKind::PointMass { .. }) {
            return Err(FeaError::Setup(format!(
                "load {}: a point mass is not taken by a topology optimization, which takes no gravity and no rotation",
                load.name
            )));
        }
    }
    for support in &problem.supports {
        if matches!(support.kind, SupportKind::Elastic { .. }) {
            return Err(FeaError::Setup(format!(
                "support {}: an elastic support is not taken by a topology optimization; hold the faces instead",
                support.name
            )));
        }
        if let SupportKind::Displacement { values, .. } = &support.kind
            && values.iter().flatten().any(|v| *v != 0.0)
        {
            return Err(FeaError::Setup(format!(
                "support {}: a topology optimization's supports hold, they do not move: its displacements must be 0",
                support.name
            )));
        }
    }
    crate::analysis::precheck(problem)?;
    control.check()?;
    let mesh = &problem.mesh;
    // One material for the design space.
    let mut material: Option<(f64, f64, String)> = None;
    for body in &problem.bodies {
        let m = &problem.materials[body.material];
        m.elastic()?;
        let (e, nu) = (
            m.youngs_modulus.unwrap_or_default(),
            m.poisson_ratio.unwrap_or_default(),
        );
        match &material {
            None => material = Some((e, nu, m.name.clone())),
            Some((e0, nu0, name)) => {
                if (e - e0).abs() > 1e-9 * e0.abs() || (nu - nu0).abs() > 1e-12 {
                    return Err(FeaError::Setup(format!(
                        "the design space's bodies must share one material; {name} and {} differ",
                        m.name
                    )));
                }
            }
        }
    }
    let (youngs, poisson, _) =
        material.ok_or_else(|| FeaError::Setup("the design space has no body".to_owned()))?;
    // The lowest yield strength of the design space's bodies.
    let yield_strength = problem
        .bodies
        .iter()
        .map(|body| problem.materials[body.material].yield_strength)
        .try_fold(f64::INFINITY, |low, s| {
            s.filter(|v| *v > 0.0).map(|s| low.min(s))
        })
        .filter(|v| v.is_finite());
    if settings.min_safety_factor.is_some() && yield_strength.is_none() {
        return Err(FeaError::Setup(
            "a minimum safety factor needs the material's yield strength".to_owned(),
        ));
    }
    if mesh.nodes.is_empty() {
        return Err(FeaError::Setup("the design space has no mesh".to_owned()));
    }
    let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
    for p in &mesh.nodes {
        for d in 0..3 {
            low[d] = low[d].min(p[d]);
            high[d] = high[d].max(p[d]);
        }
    }
    let extent: Vec<f64> = (0..3).map(|d| (high[d] - low[d]).max(0.0)).collect();
    let size = match settings.voxel_size {
        Some(size) => size,
        None => {
            let longest = extent.iter().copied().fold(0.0, f64::max);
            let volume: f64 = extent.iter().map(|e| e.max(longest * 1e-3)).product();
            let size = (volume / DEFAULT_VOXELS as f64).cbrt();
            whole_across_the_thinnest(low, high, size, &settings.symmetry)
        }
    };
    let plan = grid::plan(low, high, size, &settings.symmetry)?;
    let grid = plan.grid;
    let count = grid.cell_count();
    if count > MAX_VOXELS {
        return Err(FeaError::Setup(format!(
            "the grid would have {count} voxels, more than {MAX_VOXELS}: take larger voxels"
        )));
    }
    let cases_count = problem.load_cases.len().max(1);
    let needed = multigrid::memory(&grid, plan.halvings, cases_count);
    if needed > settings.memory_limit {
        return Err(FeaError::TooLarge {
            dofs: grid.node_count() * 3,
            needed,
            limit: settings.memory_limit,
        });
    }
    // The design space.
    let mut roles = vec![Role::Void; count];
    let mut owners = vec![0; count];
    let surfaces = grid::body_surfaces(mesh, problem.bodies.len());
    for (body, surface) in surfaces.iter().enumerate() {
        control.check()?;
        let inside = grid::inside(&grid, surface);
        let kept = settings.preserve_bodies.contains(&body);
        for ((role, owner), is_inside) in roles.iter_mut().zip(&mut owners).zip(inside) {
            if is_inside {
                *role = if kept { Role::Solid } else { Role::Design };
                *owner = body;
            }
        }
    }
    if roles.iter().all(|r| *r == Role::Void) {
        return Err(FeaError::Setup(format!(
            "no voxel of {} lies in the design space: take smaller voxels",
            fmt_length(size)
        )));
    }
    // The regions kept around the supports' and loads' faces.
    // A frictionless support is most often a symmetry plane, which keeps
    // no material: its faces are kept only when marked.
    let mut tags: Vec<u32> = settings.preserve_faces.clone();
    for support in &problem.supports {
        if support.kind != SupportKind::Frictionless {
            tags.extend(&support.selection.faces);
        }
    }
    for load in &problem.loads {
        match &load.kind {
            LoadKind::Force {
                target: crate::setup::Target::Faces(faces),
                ..
            }
            | LoadKind::Pressure { faces, .. }
            | LoadKind::Moment { faces, .. }
            | LoadKind::Remote { faces, .. }
            | LoadKind::Bearing { faces, .. }
            | LoadKind::OnPart { faces, .. } => tags.extend(faces),
            _ => {}
        }
    }
    tags.sort_unstable();
    tags.dedup();
    control.check()?;
    let kept_triangles: Vec<[Vec3; 3]> = mesh
        .faces_tagged(&tags)
        .map(|face| {
            let nodes = mesh.face_nodes(face);
            [
                mesh.nodes[nodes[0]],
                mesh.nodes[nodes[1]],
                mesh.nodes[nodes[2]],
            ]
        })
        .collect();
    // Within half a voxel's diagonal: the voxels the faces pass through,
    // and the offset beyond them.
    let offset = settings.preserve_offset.unwrap_or(0.0);
    let mut kept = vec![false; count];
    let design_roles = roles.clone();
    grid::near_triangles(
        &grid,
        &kept_triangles,
        offset + size * 3f64.sqrt() / 2.0,
        &|cell| design_roles[cell] == Role::Design,
        &mut kept,
    );
    for (role, keep) in roles.iter_mut().zip(&kept) {
        if *keep {
            *role = Role::Solid;
        }
    }
    // The points of the edges and vertices a support or load names are
    // kept as well (their voxel and its neighbours).
    let mut points: Vec<Vec3> = Vec::new();
    for support in &problem.supports {
        for edge in mesh.edges_tagged(&support.selection.edges) {
            points.extend(edge.nodes.iter().map(|&n| mesh.nodes[n]));
        }
        points.extend(
            mesh.vertices_tagged(&support.selection.vertices)
                .map(|n| mesh.nodes[n]),
        );
    }
    for load in &problem.loads {
        if let LoadKind::Force { target, .. } = &load.kind {
            match target {
                crate::setup::Target::Edges(tags) => {
                    for edge in mesh.edges_tagged(tags) {
                        points.extend(edge.nodes.iter().map(|&n| mesh.nodes[n]));
                    }
                }
                crate::setup::Target::Vertices(tags) => {
                    points.extend(mesh.vertices_tagged(tags).map(|n| mesh.nodes[n]));
                }
                crate::setup::Target::Faces(_) => {}
            }
        }
    }
    control.check()?;
    let point_triangles: Vec<[Vec3; 3]> = points.iter().map(|&p| [p, p, p]).collect();
    let mut kept = vec![false; count];
    let design_roles = roles.clone();
    grid::near_triangles(
        &grid,
        &point_triangles,
        offset + size * 3f64.sqrt() / 2.0,
        &|cell| design_roles[cell] == Role::Design,
        &mut kept,
    );
    for (role, keep) in roles.iter_mut().zip(&kept) {
        if *keep {
            *role = Role::Solid;
        }
    }
    // Obstacles empty every voxel of the design they pass through
    // (preserved regions stay): by the centres alone one thinner than a
    // voxel would most often empty none.
    for obstacle in obstacles {
        control.check()?;
        let mut taken = grid::inside(&grid, obstacle);
        grid::touched(
            &grid,
            obstacle,
            &|cell| roles[cell] == Role::Design,
            &mut taken,
        );
        for (role, is_taken) in roles.iter_mut().zip(taken) {
            if is_taken && *role == Role::Design {
                *role = Role::Void;
            }
        }
    }
    if let Some([a, b]) = joined_apart(problem, &grid, &roles, &owners) {
        let name = |body: usize| &problem.bodies[body].name;
        return Err(FeaError::Setup(format!(
            "{} and {} have no bonded contact, but voxels of {} would join them into one piece: take voxels smaller than the gap between them, or bond the contact if they are joined",
            name(a),
            name(b),
            fmt_length(size)
        )));
    }
    let (forces, supports) = carried(problem, &grid, &roles)?;
    Ok(VoxelModel {
        plan,
        roles,
        forces,
        supports,
        youngs,
        poisson,
        yield_strength,
    })
}

/// Two bodies the voxels join though no bonded contact does: they meet at
/// a voxel node, and the bodies there are not all joined to one another by
/// bonded contacts. (Two bodies that only meet at the corner of a third one
/// bonded to both are held together there by that one.)
fn joined_apart(
    problem: &StaticProblem,
    grid: &VoxelGrid,
    roles: &[Role],
    owners: &[usize],
) -> Option<[usize; 2]> {
    if problem.bodies.len() < 2 {
        return None;
    }
    let mesh = &problem.mesh;
    let mut bonded: BTreeSet<[usize; 2]> = BTreeSet::new();
    for contact in problem.contacts.iter().filter(|c| c.kind.is_bonded()) {
        let [a, b] = [0, 1].map(|side| -> BTreeSet<usize> {
            mesh.faces_tagged(&contact.sides[side])
                .map(|face| mesh.elements[face.element].body)
                .collect()
        });
        for &x in &a {
            bonded.extend(b.iter().flat_map(|&y| [[x, y], [y, x]]));
        }
    }
    // The bodies at each node, where there are several.
    const NONE: usize = usize::MAX;
    let mut first = vec![NONE; grid.node_count()];
    let mut meeting: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for z in 0..grid.cells[2] {
        for y in 0..grid.cells[1] {
            for x in 0..grid.cells[0] {
                let cell = grid.cell_index([x, y, z]);
                if roles[cell] == Role::Void {
                    continue;
                }
                let body = owners[cell];
                for node in grid.cell_nodes([x, y, z]) {
                    if first[node] == NONE {
                        first[node] = body;
                    } else if first[node] != body {
                        meeting
                            .entry(node)
                            .or_insert_with(|| BTreeSet::from([first[node]]))
                            .insert(body);
                    }
                }
            }
        }
    }
    let mut seen: BTreeSet<&BTreeSet<usize>> = BTreeSet::new();
    for bodies in meeting.values() {
        if !seen.insert(bodies) {
            continue;
        }
        // What the bonded contacts join to the first body.
        let start = *bodies.first()?;
        let mut joined = BTreeSet::from([start]);
        let mut open = vec![start];
        while let Some(body) = open.pop() {
            for &other in bodies {
                if bonded.contains(&[body, other]) && joined.insert(other) {
                    open.push(other);
                }
            }
        }
        if let Some(&apart) = bodies.iter().find(|body| !joined.contains(*body)) {
            return Some([start, apart]);
        }
    }
    None
}

/// The study's loads and supports carried onto the voxels that are not
/// void: per load case the forces at the grid's nodes, and the held nodes.
pub(crate) fn carried(
    problem: &StaticProblem,
    grid: &VoxelGrid,
    roles: &[Role],
) -> Result<(Vec<Vec<f64>>, multigrid::NodeSupports), FeaError> {
    let mesh = &problem.mesh;
    let size = grid.size;
    // The loads per case.
    let cases: Vec<LoadCase> = if problem.load_cases.is_empty() {
        vec![LoadCase {
            name: "Load case 1".to_owned(),
            loads: (0..problem.loads.len()).map(|load| (load, 1.0)).collect(),
        }]
    } else {
        problem.load_cases.clone()
    };
    let density = |body: usize| problem.materials[problem.bodies[body].material].required_density();
    let mut per_load: Vec<Option<Vec<(Vec3, Vec3)>>> = vec![None; problem.loads.len()];
    let mut forces = Vec::with_capacity(cases.len());
    let nodes = grid.node_count();
    for case in &cases {
        let mut f = vec![0.0; 3 * nodes];
        for &(load, factor) in &case.loads {
            if per_load[load].is_none() {
                per_load[load] = Some(load_points(mesh, &problem.loads[load], &density, size)?);
            }
            let points = per_load[load].as_ref().map_or(&[][..], |v| v.as_slice());
            for (point, force) in points {
                if force.iter().all(|v| *v == 0.0) {
                    continue;
                }
                let cell = grid::nearest_material_cell(grid, roles, *point).ok_or_else(|| {
                    FeaError::Setup(format!(
                        "load {} lies outside the design space",
                        problem.loads[load].name
                    ))
                })?;
                let weights = grid::trilinear(grid, cell, *point);
                for (node, w) in grid.cell_nodes(cell).iter().zip(weights) {
                    for c in 0..3 {
                        f[3 * node + c] += factor * w * force[c];
                    }
                }
            }
        }
        if f.iter().all(|v| *v == 0.0) {
            return Err(FeaError::Setup(format!(
                "load case {} loads nothing",
                case.name
            )));
        }
        forces.push(f);
    }
    // The supports.
    let constraints = Constraints::build(mesh, &problem.supports)?;
    let mut held: Vec<Vec<Vec3>> = vec![Vec::new(); nodes];
    for (point, directions) in mesh.nodes.iter().zip(&constraints.directions) {
        if directions.is_empty() {
            continue;
        }
        let cell = grid::nearest_material_cell(grid, roles, *point).ok_or_else(|| {
            FeaError::Setup(format!(
                "support {} lies outside the design space",
                problem.supports[directions[0].1].name
            ))
        })?;
        let corner = grid.node_point(cell);
        let local: [usize; 3] =
            std::array::from_fn(|d| usize::from(point[d] - corner[d] > grid.size / 2.0));
        let node = grid.node_index(std::array::from_fn(|d| cell[d] + local[d]));
        held[node].extend(directions.iter().map(|(d, _)| *d));
    }
    hold_face_nodes(problem, &constraints.directions, grid, roles, &mut held);
    let mut supports = multigrid::NodeSupports::new(nodes);
    for (node, directions) in held.iter().enumerate() {
        if directions.is_empty() {
            continue;
        }
        let mut basis: Vec<Vec3> = Vec::with_capacity(3);
        for d in directions {
            let mut v = *d;
            for b in &basis {
                let along = mitcad_vec3::dot(v, *b);
                v = mitcad_vec3::add_scaled(v, *b, -along);
            }
            let length = mitcad_vec3::norm(v);
            if length > INDEPENDENT && basis.len() < 3 {
                basis.push(mitcad_vec3::scale(v, 1.0 / length));
            }
        }
        supports.hold(node, &basis);
    }
    Ok((forces, supports))
}

/// The voxel size nearest to `size` that a whole number of times makes the
/// thinnest side of the box `[low, high]` (with a symmetry plane across
/// it, the longer part beside the plane): the voxels then have the side's
/// thickness, whose cube the bending stiffness follows. A side much
/// thinner than a voxel keeps `size`: voxels as small as it would be many
/// times as many.
fn whole_across_the_thinnest(low: Vec3, high: Vec3, size: f64, symmetry: &[(usize, f64)]) -> f64 {
    let thinnest = (0..3)
        .min_by(|&a, &b| (high[a] - low[a]).total_cmp(&(high[b] - low[b])))
        .unwrap_or(0);
    let side = match symmetry.iter().find(|(axis, _)| *axis == thinnest) {
        Some(&(_, at)) => (at - low[thinnest]).max(high[thinnest] - at),
        None => high[thinnest] - low[thinnest],
    };
    let across = side / size;
    if across.is_finite() && across >= 0.8 {
        side / across.round().max(1.0)
    } else {
        size
    }
}

/// The volume of the design space's bodies (mm³), and that of the voxels
/// whose centres lie inside them, obstacles not taken out: apart where a
/// side of a body is not a whole number of voxels.
pub fn body_volumes(problem: &StaticProblem, grid: &VoxelGrid) -> (f64, f64) {
    let mesh = &problem.mesh;
    let bodies: f64 = (0..mesh.elements.len())
        .map(|e| crate::element::volume(&mesh.element_points(e)))
        .sum();
    let voxels: usize = grid::body_surfaces(mesh, problem.bodies.len())
        .iter()
        .map(|surface| {
            grid::inside(grid, surface)
                .into_iter()
                .filter(|inside| *inside)
                .count()
        })
        .sum();
    (bodies, voxels as f64 * grid.size.powi(3))
}

/// How many of the bodies' faces the voxels of `model` have lost to their
/// own body: most of the face has the body's own voxels before it up to a
/// voxel's side away, as the wall of a hole or of a gap thinner than a voxel
/// does. The optimised shape is filled there.
pub fn filled_faces(problem: &StaticProblem, model: &VoxelModel) -> usize {
    let mesh = &problem.mesh;
    let grid = &model.plan.grid;
    let mut owners = vec![usize::MAX; grid.cell_count()];
    for (body, surface) in grid::body_surfaces(mesh, problem.bodies.len())
        .iter()
        .enumerate()
    {
        for (owner, inside) in owners.iter_mut().zip(grid::inside(grid, surface)) {
            if inside {
                *owner = body;
            }
        }
    }
    // Each face's area, and that with the body itself before it.
    let mut areas: BTreeMap<u32, [f64; 2]> = BTreeMap::new();
    for face in &mesh.faces {
        let nodes = mesh.face_nodes(face);
        let [a, b, c] = [nodes[0], nodes[1], nodes[2]].map(|n| mesh.nodes[n]);
        let normal = mitcad_vec3::cross(mitcad_vec3::sub(b, a), mitcad_vec3::sub(c, a));
        let twice = mitcad_vec3::norm(normal);
        if twice <= 0.0 {
            continue;
        }
        let middle = [0, 1, 2].map(|d| (a[d] + b[d] + c[d]) / 3.0);
        let body = mesh.elements[face.element].body;
        let filled = [0.25, 0.5, 0.75, 1.0].into_iter().all(|t| {
            let p = mitcad_vec3::add_scaled(middle, normal, t * grid.size / twice);
            let outside = (0..3).any(|d| {
                let at = (p[d] - grid.origin[d]) / grid.size;
                at < 0.0 || at > grid.cells[d] as f64
            });
            let cell = grid.cell_index(grid.cell_of(p));
            !outside && owners[cell] == body && model.roles[cell] != Role::Void
        });
        let of = areas.entry(face.face).or_default();
        of[0] += twice;
        of[1] += if filled { twice } else { 0.0 };
    }
    areas
        .values()
        .filter(|[whole, filled]| *filled > 0.5 * whole)
        .count()
}

pub(crate) fn fmt_length(value: f64) -> String {
    format!("{} mm", (value * 1000.0).round() / 1000.0)
}

/// Optimises `problem`'s bodies as the design space (see the module).
/// `observer` sees each iteration's design.
pub fn optimise(
    problem: &StaticProblem,
    settings: &TopologySettings,
    obstacles: &[Surface],
    control: &Control,
    observer: Option<&dyn Fn(&TopologySnapshot)>,
) -> Result<TopologyResult, FeaError> {
    control.report(Stage::Check, 0.0);
    let model = voxel_model_until(problem, settings, obstacles, control)?;
    control.check()?;
    optimise_model(&model, settings, control, observer)
}

/// Optimises a voxel model (see [`optimise`]).
pub fn optimise_model(
    model: &VoxelModel,
    settings: &TopologySettings,
    control: &Control,
    observer: Option<&dyn Fn(&TopologySnapshot)>,
) -> Result<TopologyResult, FeaError> {
    let grid = model.plan.grid;
    let h = grid.size;
    let count = grid.cell_count();
    let threads = multigrid::thread_count();
    let k0 = hex::stiffness(h, model.poisson);
    let e0 = model.youngs;
    let e_min = VOID_MODULUS * e0;
    let held_scale = e0 * k0[0][0];
    let mirrors: Vec<(usize, usize)> = (0..3)
        .filter_map(|d| model.plan.mirror[d].map(|m| (d, m)))
        .filter(|(d, _)| settings.symmetry.iter().any(|(a, _)| a == d))
        .collect();
    let pipeline = design::Pipeline::new(
        grid,
        model.roles.clone(),
        &mirrors,
        settings.extrusion,
        settings.milling,
        settings.overhang,
        settings.filter_radius.unwrap_or(1.5 * h),
        threads,
    );
    let roles = pipeline.roles();
    let solid = roles.iter().filter(|r| **r == Role::Solid).count();
    let space = roles.iter().filter(|r| **r != Role::Void).count();
    let design = space - solid;
    let target_volume = settings.volume_fraction * space as f64;
    if design == 0 || pipeline.variables() == 0 {
        return Err(FeaError::Setup(
            "the preserved regions and obstacles leave nothing of the design space to optimize"
                .to_owned(),
        ));
    }
    if target_volume <= solid as f64 {
        return Err(FeaError::Setup(format!(
            "the preserved regions alone take {:.0} % of the design space, more than the target {:.0} %",
            100.0 * solid as f64 / space as f64,
            100.0 * settings.volume_fraction
        )));
    }
    // The stress the design voxels are held under, with a minimum safety
    // factor: then the method of moving asymptotes updates the design.
    let stress_limit = match settings.min_safety_factor {
        None => None,
        Some(factor) => {
            let strength = model.yield_strength.ok_or_else(|| {
                FeaError::Setup(
                    "a minimum safety factor needs the material's yield strength".to_owned(),
                )
            })?;
            Some(strength / factor)
        }
    };
    let update = if stress_limit.is_some() {
        UpdateMethod::Mma
    } else {
        UpdateMethod::OptimalityCriteria
    };
    let stress_matrices = stress::corner_stress_matrices(h, model.poisson);
    let kept = stress::kept_nodes(&grid, roles);
    let points = stress::Points {
        grid: &grid,
        roles,
        kept: &kept,
        stress: &stress_matrices,
        youngs: e0,
        threads,
    };
    let mut asymptotes = stress_limit.map(|_| mma::Mma::new(pipeline.variables(), 2));
    let mut adjoints: Vec<Vec<f64>> = if stress_limit.is_some() {
        vec![vec![0.0; 3 * grid.node_count()]; model.forces.len()]
    } else {
        Vec::new()
    };
    // The first compliance (the objective's scale) and the stress
    // measure's scale to the largest stress.
    let mut first_compliance: Option<f64> = None;
    let mut stress_scale: Option<f64> = None;
    let start = ((target_volume - solid as f64) / design as f64).clamp(0.01, 1.0);
    let mut x = vec![start; pipeline.variables()];
    let mut beta = if settings.projection { 1.0 } else { 0.0 };
    let mut since_beta = 0;
    let mut displacements: Vec<Vec<f64>> =
        vec![vec![0.0; 3 * grid.node_count()]; model.forces.len()];
    // Each load case's displacements of the designs before the last.
    let mut earlier = vec![multigrid::Earlier::default(); model.forces.len()];
    // The solver's roughest vectors, from one design to the next.
    let mut roughest = multigrid::Roughest::default();
    let mut history: Vec<TopologyIteration> = Vec::new();
    let mut kept_density: Vec<f64> = Vec::new();
    let mut status = TopologyStatus::IterationLimit;
    let stopped =
        |history: &[TopologyIteration], density: &[f64]| -> Result<TopologyResult, FeaError> {
            if history.is_empty() {
                return Err(FeaError::Cancelled);
            }
            Ok(TopologyResult {
                grid,
                roles: model.roles.clone(),
                density: density.to_vec(),
                history: history.to_vec(),
                status: TopologyStatus::Stopped,
                update,
                penalty: PENALTY,
                design_volume: space as f64 * h * h * h,
                target: settings.volume_fraction,
                verification: None,
                anchors: anchor_cells(model),
                stress_limit,
                lightest: None,
            })
        };
    let steps = steps_per_beta(settings, beta, settings.max_iterations);
    for iteration in 0..settings.max_iterations {
        if control.check().is_err() {
            return stopped(&history, &kept_density);
        }
        control.report(
            Stage::Optimise,
            iteration as f64 / settings.max_iterations as f64,
        );
        // The last design analysed is one of the largest β, whose densities
        // are the shape's.
        if settings.projection && iteration + 1 == settings.max_iterations {
            beta = settings.beta_max;
        }
        let densities = pipeline.forward(&x, beta);
        let physical = &densities.physical;
        let modulus: Vec<f64> = physical
            .iter()
            .zip(roles)
            .map(|(&rho, role)| match role {
                Role::Void => e_min,
                _ => e_min + rho.clamp(0.0, 1.0).powf(PENALTY) * (e0 - e_min),
            })
            .collect();
        let hierarchy = match multigrid::Hierarchy::following(
            &grid,
            model.plan.halvings,
            &k0,
            &modulus,
            &model.supports,
            held_scale,
            &mut roughest,
            control,
        ) {
            Ok(hierarchy) => hierarchy,
            Err(FeaError::Cancelled) => return stopped(&history, &kept_density),
            Err(e) => return Err(e),
        };
        let mut compliance = 0.0;
        let mut solver_iterations = 0;
        let mut energy = vec![0.0; count];
        let cases = displacements.iter_mut().zip(&mut earlier);
        for (f, (u, earlier)) in model.forces.iter().zip(cases) {
            let mut b = f.clone();
            model.supports.project(&mut b);
            hierarchy.start(&b, u, earlier);
            match hierarchy.solve(&b, u, settings.solver_tolerance, 2000, control) {
                Ok(taken) => solver_iterations += taken,
                Err(FeaError::Cancelled) => return stopped(&history, &kept_density),
                Err(e) => return Err(e),
            }
            compliance += multigrid::dot(&b, u);
            let case_energy = cell_energies(&grid, &k0, u, roles, threads);
            for (e, add) in energy.iter_mut().zip(case_energy) {
                *e += add;
            }
        }
        // The sensitivities to the physical densities.
        let d_compliance: Vec<f64> = physical
            .iter()
            .zip(&energy)
            .zip(roles)
            .map(|((&rho, &w), role)| match role {
                Role::Design => {
                    -PENALTY * rho.clamp(0.0, 1.0).powf(PENALTY - 1.0) * (e0 - e_min) * w
                }
                _ => 0.0,
            })
            .collect();
        let d_volume: Vec<f64> = roles
            .iter()
            .map(|role| if *role == Role::Design { 1.0 } else { 0.0 })
            .collect();
        let dc = pipeline.backward(&densities, &d_compliance);
        let dv = pipeline.backward(&densities, &d_volume);
        let volume: f64 = physical
            .iter()
            .zip(roles)
            .filter(|(_, role)| **role != Role::Void)
            .map(|(rho, _)| rho)
            .sum();
        // With a stress limit, the stress measure and its sensitivities
        // (one more solve per load case); else the largest stress only.
        let measured = match stress_limit {
            Some(_) => {
                let analysis = stress::Analysis {
                    points,
                    k0: &k0,
                    void_youngs: e_min,
                    penalty: PENALTY,
                    hierarchy: &hierarchy,
                    supports: &model.supports,
                    tolerance: settings.solver_tolerance,
                };
                match stress::measure(&analysis, physical, &displacements, &mut adjoints, control) {
                    Ok(measure) => Some(measure),
                    Err(FeaError::Cancelled) => return stopped(&history, &kept_density),
                    Err(e) => return Err(e),
                }
            }
            None => None,
        };
        let largest_stress = match &measured {
            Some(measure) => measure.max,
            None => stress::largest(&points, physical, &displacements),
        };
        kept_density.clone_from(physical);
        // At the largest β the move limit starts smaller and halves every
        // few iterations, which damps the voxels that flip between solid
        // and void until the design settles.
        let at_largest = !settings.projection || beta >= settings.beta_max;
        let move_limit = if at_largest && settings.projection {
            final_move(since_beta)
        } else {
            MOVE
        };
        let new_x = match (stress_limit, measured, asymptotes.as_mut()) {
            (Some(limit), Some(measure), Some(method)) => {
                // The method of moving asymptotes: the compliance over the
                // first one, the volume over its target and the scaled
                // stress measure over the limit, each constraint ≤ 0.
                let ratio = if measure.norm > 0.0 {
                    measure.max / measure.norm
                } else {
                    1.0
                };
                let scale = stress_scale.map_or(ratio, |last| 0.5 * ratio + 0.5 * last);
                stress_scale = Some(scale);
                let c0 = *first_compliance.get_or_insert(compliance.max(1e-300));
                let ds = pipeline.backward(&densities, &measure.d_physical);
                let objective: Vec<f64> = dc.iter().map(|v| v / c0).collect();
                let volume_gradient: Vec<f64> = dv.iter().map(|v| v / target_volume).collect();
                let stress_gradient: Vec<f64> = ds.iter().map(|v| v * scale / limit).collect();
                method.update(
                    &x,
                    &mma::Function {
                        value: compliance / c0,
                        gradient: &objective,
                    },
                    &[
                        mma::Function {
                            value: volume / target_volume - 1.0,
                            gradient: &volume_gradient,
                        },
                        mma::Function {
                            value: scale * measure.norm / limit - 1.0,
                            gradient: &stress_gradient,
                        },
                    ],
                    move_limit,
                )
            }
            _ => optimality_criteria(
                &pipeline,
                &x,
                &dc,
                &dv,
                beta,
                target_volume,
                roles,
                move_limit,
                volume,
            ),
        };
        let change = new_x
            .iter()
            .zip(&x)
            .map(|(a, b)| (a - b).abs())
            .fold(0.0, f64::max);
        history.push(TopologyIteration {
            compliance,
            volume_fraction: volume / space as f64,
            change,
            beta,
            solver_iterations,
            stress: largest_stress,
        });
        if let Some(observer) = observer {
            observer(&TopologySnapshot {
                grid: &grid,
                roles,
                density: &kept_density,
                history: &history,
                round: 0,
            });
        }
        x = new_x;
        since_beta += 1;
        // Done when the design no longer changes, or (at the largest β,
        // where a few voxels may go on flipping) when its compliance has
        // settled: over the last iterations at that β it varies by less
        // than a thousandth with the volume on its target.
        if at_largest && (change < settings.tolerance || settled(&history, since_beta)) {
            status = TopologyStatus::Converged;
            break;
        }
        if !at_largest && (since_beta >= steps || change <= 0.01) {
            beta = (beta * 2.0).min(settings.beta_max);
            since_beta = 0;
        }
    }
    control.report(Stage::Optimise, 1.0);
    Ok(TopologyResult {
        grid,
        roles: model.roles.clone(),
        density: kept_density,
        history,
        status,
        update,
        penalty: PENALTY,
        design_volume: space as f64 * h * h * h,
        target: settings.volume_fraction,
        verification: None,
        anchors: anchor_cells(model),
        stress_limit,
        lightest: None,
    })
}

/// The most iterations at each β before the largest when `iterations` are
/// left from `beta` on: 50, or what leaves the largest β a fifth of them.
fn steps_per_beta(settings: &TopologySettings, beta: f64, iterations: usize) -> usize {
    if beta <= 0.0 || beta >= settings.beta_max {
        return iterations;
    }
    let doublings = (settings.beta_max / beta).log2().ceil().max(1.0);
    ((0.8 * iterations as f64 / doublings) as usize).clamp(1, 50)
}

/// The compliance of a design given as each voxel's density (SIMP's
/// modulus of each, void voxels empty), summed over the model's load cases:
/// for reference designs and for the thresholded result.
pub fn compliance_of(
    model: &VoxelModel,
    density: &[f64],
    tolerance: f64,
    control: &Control,
) -> Result<f64, FeaError> {
    let grid = model.plan.grid;
    if density.len() != grid.cell_count() {
        return Err(FeaError::Setup(
            "the densities do not match the voxels".to_owned(),
        ));
    }
    let k0 = hex::stiffness(grid.size, model.poisson);
    let e0 = model.youngs;
    let e_min = VOID_MODULUS * e0;
    let modulus: Vec<f64> = density
        .iter()
        .zip(&model.roles)
        .map(|(&rho, role)| match role {
            Role::Void => e_min,
            _ => e_min + rho.clamp(0.0, 1.0).powf(PENALTY) * (e0 - e_min),
        })
        .collect();
    let hierarchy = multigrid::Hierarchy::new(
        &grid,
        model.plan.halvings,
        &k0,
        &modulus,
        &model.supports,
        e0 * k0[0][0],
        control,
    )?;
    let mut compliance = 0.0;
    for f in &model.forces {
        let mut b = f.clone();
        model.supports.project(&mut b);
        let mut u = vec![0.0; b.len()];
        hierarchy.solve(&b, &mut u, tolerance, 1000, control)?;
        compliance += multigrid::dot(&b, &u);
    }
    Ok(compliance)
}

/// `f(cell)` for every voxel, in parallel on a grid that is worth it.
pub(crate) fn for_cells<T: Copy + Send>(
    count: usize,
    threads: usize,
    empty: T,
    f: &(dyn Fn(usize) -> T + Sync),
) -> Vec<T> {
    let mut out = vec![empty; count];
    if threads <= 1 || count < 8192 {
        for (cell, value) in out.iter_mut().enumerate() {
            *value = f(cell);
        }
        return out;
    }
    let per = count.div_ceil(threads);
    std::thread::scope(|scope| {
        for (t, chunk) in out.chunks_mut(per).enumerate() {
            scope.spawn(move || {
                for (i, value) in chunk.iter_mut().enumerate() {
                    *value = f(t * per + i);
                }
            });
        }
    });
    out
}

/// Each design voxel's `vᵀ K₀ u`: what an adjoint solution `v` makes of its
/// stiffness.
pub(crate) fn cell_couplings(
    grid: &VoxelGrid,
    k0: &hex::HexMatrix,
    v: &[f64],
    u: &[f64],
    roles: &[Role],
    threads: usize,
) -> Vec<f64> {
    for_cells(grid.cell_count(), threads, 0.0, &|cell| {
        if roles[cell] != Role::Design {
            return 0.0;
        }
        let (_, ue) = stress::gather(grid, u, cell);
        let (_, ve) = stress::gather(grid, v, cell);
        k0.iter()
            .zip(&ve)
            .map(|(row, v)| v * row.iter().zip(&ue).map(|(k, u)| k * u).sum::<f64>())
            .sum()
    })
}

/// Each design voxel's `uᵀ K₀ u` (the reference voxel's matrix, modulus 1),
/// 0 for the others.
pub(crate) fn cell_energies(
    grid: &VoxelGrid,
    k0: &hex::HexMatrix,
    u: &[f64],
    roles: &[Role],
    threads: usize,
) -> Vec<f64> {
    let mut out = operator::energies(grid.cells, &hex::HexModes::of(k0), threads, u);
    for (energy, role) in out.iter_mut().zip(roles) {
        if *role != Role::Design {
            *energy = 0.0;
        }
    }
    out
}

/// The optimality criteria' move limit.
const MOVE: f64 = 0.2;
/// The move limit at the projection's largest β, at first.
const FINAL_MOVE: f64 = 0.05;
/// The smallest move limit.
const SMALLEST_MOVE: f64 = 1e-3;

/// The move limit after `iterations` at the largest β: [`FINAL_MOVE`]
/// halved every [`SETTLE_ITERATIONS`], at least [`SMALLEST_MOVE`].
fn final_move(iterations: usize) -> f64 {
    let halvings = (iterations / SETTLE_ITERATIONS).min(30) as i32;
    (FINAL_MOVE * 0.5f64.powi(halvings)).max(SMALLEST_MOVE)
}
/// The iterations at the largest β over which a settled compliance is
/// judged.
const SETTLE_ITERATIONS: usize = 10;
/// How little the compliance may vary over them, relatively.
const SETTLE_SPREAD: f64 = 1e-3;

/// Whether the last [`SETTLE_ITERATIONS`] iterations, all at the current
/// β (`since_beta` of them so far), vary in compliance by less than
/// [`SETTLE_SPREAD`] of it and keep the same volume within a thousandth.
fn settled(history: &[TopologyIteration], since_beta: usize) -> bool {
    if since_beta < SETTLE_ITERATIONS || history.len() < SETTLE_ITERATIONS {
        return false;
    }
    let last = &history[history.len() - SETTLE_ITERATIONS..];
    let (low, high) = last
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), s| {
            (l.min(s.compliance), h.max(s.compliance))
        });
    let (vlow, vhigh) = last
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), s| {
            (l.min(s.volume_fraction), h.max(s.volume_fraction))
        });
    high > 0.0 && (high - low) <= SETTLE_SPREAD * high && vhigh - vlow <= 1e-3
}

/// The optimality criteria update: `x √(−∂c/∂x / (λ ∂V/∂x))` within the
/// move limit and [0, 1], `λ` by bisection (on its logarithm) so that the
/// projected densities' volume is the target. `volume` is that of `x`.
#[allow(clippy::too_many_arguments)]
fn optimality_criteria(
    pipeline: &design::Pipeline,
    x: &[f64],
    dc: &[f64],
    dv: &[f64],
    beta: f64,
    target: f64,
    roles: &[Role],
    move_limit: f64,
    volume: f64,
) -> Vec<f64> {
    let c_scale = dc.iter().map(|v| v.abs()).fold(0.0, f64::max).max(1e-300);
    let v_scale = dv.iter().copied().fold(0.0, f64::max).max(1e-300);
    // Each variable's candidate at λ = 1.
    let whole: Vec<f64> = x
        .iter()
        .zip(dc.iter().zip(dv))
        .map(|(&xi, (&c, &v))| {
            let gain = (-c / c_scale).max(0.0);
            let cost = (v / v_scale).max(1e-9);
            xi * (gain / cost).sqrt()
        })
        .collect();
    let update = |lambda: f64| -> Vec<f64> {
        let share = 1.0 / lambda.sqrt();
        x.iter()
            .zip(&whole)
            .map(|(&xi, &whole)| {
                (whole * share).clamp((xi - move_limit).max(0.0), (xi + move_limit).min(1.0))
            })
            .collect()
    };
    let linear = pipeline.is_linear(beta);
    let volume_of = |candidate: &[f64]| -> f64 {
        // The filter alone is linear: its sensitivities give the volume of
        // every candidate exactly, without filtering it (mitcad#6549).
        if linear {
            let moved = candidate.iter().zip(x).zip(dv);
            return volume + moved.map(|((new, old), v)| v * (new - old)).sum::<f64>();
        }
        pipeline
            .forward(candidate, beta)
            .physical
            .iter()
            .zip(roles)
            .filter(|(_, role)| **role != Role::Void)
            .map(|(rho, _)| rho)
            .sum()
    };
    let (mut low, mut high) = (1e-12_f64, 1e12_f64);
    for _ in 0..200 {
        if high / low < 1.0 + 1e-6 {
            break;
        }
        let middle = (low * high).sqrt();
        if volume_of(&update(middle)) > target {
            low = middle;
        } else {
            high = middle;
        }
    }
    update((low * high).sqrt())
}
