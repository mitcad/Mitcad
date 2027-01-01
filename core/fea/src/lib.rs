// SPDX-License-Identifier: MIT
//! Finite element analysis of solid bodies (mitcad#1335): our own solver,
//! written from textbooks and papers (the ticket's licence rules), with no
//! OCCT, no kernel and no model types. A mesh comes in as plain data
//! (nodes, quadratic tetrahedra, tagged boundary faces, edges and
//! vertices); supports and loads select the tags.
//!
//! This first part is phase 1's solver core: the tet10 element with an
//! isotropic linear elastic material ([`element`], [`material`]), the
//! supports in any direction ([`constraints`]), the loads as consistent
//! nodal forces ([`loads`]), the rigid-body pre-check ([`rigid`]), the
//! direct and iterative linear solvers behind one interface ([`solver`]),
//! and the linear static analysis with several load cases ([`analysis`]).
//! Phase 3 adds steady-state heat conduction ([`thermal`]) and thermal
//! stress ([`analysis::solve_static_with_temperature`]); phase 7 topology
//! optimisation on a voxel grid ([`topology`]).
//!
//! Units are the caller's, consistent: for millimetres, newtons,
//! megapascals and tonnes per cubic millimetre.

// Dense element and tensor code indexes several arrays with one index.
#![allow(clippy::needless_range_loop)]

// The unit tests build their meshes with the integration tests' helpers,
// which name this crate.
#[cfg(test)]
extern crate self as mitcad_fea;

pub mod amg;
pub mod analysis;
pub mod constraints;
pub mod contacts;
pub mod control;
pub mod convergence;
pub mod element;
pub mod error;
pub mod estimate;
pub mod linalg;
pub mod loads;
pub mod material;
pub mod mesh;
pub mod probe;
pub mod rigid;
pub mod setup;
pub mod solver;
pub mod sparse;
pub mod store;
pub mod surface;
pub mod tensor;
pub mod vtk;
// Phase 3: steady-state heat conduction (mitcad#3277).
pub mod thermal;

pub use analysis::{Reaction, StaticResult, StaticSolution, precheck, solve_static};
pub use analysis::{ThermalStrain, curved_temperature_stress, solve_static_with_temperature};
pub use contacts::{Contact, ContactKind, ContactSurface, DetectedContact};
pub use control::{
    ContactRound, ContactStep, Control, DirectTimes, IncrementEnd, LoadStep, LoopProgress,
    RoundCorner, RoundIteration, Stage,
};
pub use error::FeaError;
pub use material::Material;
pub use mesh::{BoundaryEdge, BoundaryFace, Mesh, TaggedVertex, Tet10};
pub use setup::{
    Axis, BodySetup, Load, LoadCase, LoadKind, Selection, StaticProblem, Support, SupportKind,
    Target,
};
pub use solver::{Method, SolverChoice, SolverSettings};
pub use tensor::SymTensor;

// Phase 2 (mitcad#1335 section 8, mitcad#3276): modal analysis and linear
// buckling.
pub mod dynamics;
pub mod eigen;
pub mod modal;

pub use modal::{
    BucklingSettings, EigenKind, EigenSolution, EigenSummary, ModalSettings, ModeInfo, ModeRequest,
    solve_buckling, solve_modal,
};
pub use thermal::{
    ConditionHeat, ThermalCondition, ThermalKind, ThermalMaterial, ThermalProblem, ThermalSolution,
    precheck_thermal, solve_thermal,
};

// Phase 1, the rest (mitcad#3330): the mortar tie of bonded contacts.
pub mod mortar;

// Phase 5 (mitcad#1335 section 11, mitcad#3279): large displacements and
// plasticity.
pub mod nonlinear;
pub mod plasticity;

pub use nonlinear::{
    Increment, NonlinearResults, NonlinearSettings, NonlinearSolution, NonlinearSummary,
    precheck_nonlinear, solve_nonlinear,
};
pub use plasticity::Hardening;

// Phase 4 (mitcad#1335 section 10, mitcad#3278): contacts that open, close
// and slide, and bolt preload.
pub mod bolts;
pub mod contact_analysis;
mod contact_reduction;

pub use bolts::{Bolt, BoltKind, Preload};
pub use contact_analysis::{
    BoltForce, ContactCase, ContactNode, ContactQuantity, ContactResults, ContactSettings,
    ContactSolution, ContactStatus, ContactSummary, solve_contact_static,
};

// Phase 1, the views (mitcad#3352): the elements' quality for Show Mesh.
pub mod quality;

// Phase 6 (mitcad#1335 section 12, mitcad#3280): beams, shells and mixed
// models.
pub mod beam;
pub mod section;
pub mod shell;
pub mod structural_results;
pub mod structure;

pub use beam::{BeamForces, BeamStress};
pub use section::{SectionProperties, SectionShape, section_properties};
pub use structural_results::{
    DisplayCase, MemberDiagram, MemberQuantity, MemberResults, MemberStation, ShellResults,
    ShellSummary, StructuralResults,
};
pub use structure::{
    BeamElement, Coupling, CouplingTarget, Member, ShellBody, ShellElement, StructuralCase,
    StructuralLoad, StructuralProblem, StructuralSolution, StructuralSupport, precheck_structure,
    solve_structure,
};
// Phase 8 (mitcad#1335 section 6, mitcad#3282): compute backends, the GPU
// backend for the iterative solver and topology optimisation's
// matrix-free voxel solver.
pub mod compute;
#[cfg(feature = "gpu")]
mod gpu;
pub mod voxel;

pub use compute::{ComputeChoice, GPU_MIN_DOFS};
pub use error::GpuFailure;
pub use voxel::{VoxelGrid, VoxelSolver, VoxelSystem};
// Phase 1, the rest (3): section views of results (mitcad#3881).
pub mod cut;

// Phase 7 (mitcad#1335 section 13, mitcad#3281): topology optimisation on
// a voxel grid.
pub mod topology;

pub use topology::{
    Direction, Milling, TopologyIteration, TopologyResult, TopologySettings, TopologySnapshot,
    TopologyStatus, UpdateMethod, Verification,
};

// Section 14 of mitcad#1335, the rest (mitcad#5178): iso-surfaces of the
// results.
pub mod iso;

// A part as printed by fused filament (mitcad#5986): each element's own
// material, the shell and infill law and the layer adhesion.
pub mod printed;

// Criterion 4 on real adapters (mitcad#3882, mitcad#5694): when the GPU
// comparisons run, skip or fail, and their record. Used only by the tests
// of this crate and of core/tetmesh, so named as a test's file: its texts
// are no messages to translate.
pub mod test_gpu;

pub use analysis::solve_static_with_materials;
pub use element::Constitutive;

// The loads of a body that turns or flies (mitcad#6074): along blades and
// wings, and of the rotation.
mod loads_along;

pub use loads_along::{AlongPart, LineStrip, LoadLine};

// What a load case applies in all, beside the reactions (mitcad#6149).
pub mod applied;

pub use applied::Applied;

// The memory a solve will need, before there is a mesh (mitcad#6149).
pub mod memory_estimate;

pub use memory_estimate::SystemEstimate;

// Elastic supports, masses at points, and loads on a part of a face
// (mitcad#6151).
pub mod face_part;
pub mod foundation;
pub mod point_mass;

pub use face_part::{Liquid, LoadArea, PartLoad};

// Phase 3, over time (mitcad#6152): how bodies warm up and cool down.
pub mod transient;

pub use transient::{
    Extreme, TimeTable, TransientProblem, TransientResults, TransientSettings, precheck_transient,
    solve_transient,
};

// Fatigue by the stress life method on static results (mitcad#6150).
pub mod fatigue;

// What bonded contacts leave of a face to a convection or a radiation.
mod outside;

// Moments and loads at a point on faces that move far (a nonlinear
// analysis).
mod carried;

// The logarithmic strain that a nonlinear analysis' material law reads.
mod log_strain;

// The stiffness of pressures that turn with the wall, in buckling and
// prestressed modal analyses.
mod pressure_stiffness;

// The response of held bodies to swinging loads and shaking supports, by
// their modes (mitcad#6433).
pub use modal::vibration;

// Rubber and contacts that slide far, in the nonlinear analysis
// (mitcad#6434).
pub mod rubber;
mod sliding;
// Where the contacts' rounds are paired, how a gap follows the surfaces that
// move, and the tangent of bodies held by contacts (mitcad#7034).
mod help;
mod moving_gap;
mod rounds;

pub use nonlinear::{BodyLaws, solve_nonlinear_laws};
pub use rubber::{Rubber, RubberFit, RubberKind, RubberLaw};

// The iterative solver on the machine's cores (mitcad#6544): work shared by a
// matrix' rows, and the multigrid's smoother by colors.
mod parallel;
mod smoother;

// Impact (mitcad#6432): bodies dropped, struck or thrown at each other, in
// time and with their inertia.
pub mod impact;

pub use impact::{
    BodyLaw, ImpactProblem, ImpactResults, ImpactSettings, ImpactSolution, RateLaw,
    precheck_impact, solve_impact,
};

// What is drawn over a result's surface: the elements' edges, a grid, and
// the supports' and loads' places on the deformed shape (mitcad#6728).
pub mod surface_lines;

// The exact normals of round faces, from the mesh's nodes on them.
mod quadric;

// The turns of a truss's joints that nothing resists (mitcad#6634).
mod idle_turns;

// A nonlinear analysis' kept load steps, seen while it runs (mitcad#6969).
mod kept_steps;

pub use kept_steps::{KeptStep, SolvedSoFar, StepKeeper};

// A large sparse factorisation on the machine's cores (mitcad#7082).
mod supernodes;

// The solvers' large arrays, asked for before they are made, and what a
// solve tells of its system for the log (mitcad#7364).
mod memory;
mod system_note;

pub use system_note::SystemNote;
