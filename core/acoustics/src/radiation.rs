// SPDX-License-Identifier: MIT
//! The sound outside the box (section D) by boundary elements.
//!
//! The equation is Burton and Miller's ("The application of integral
//! equation methods to the numerical solution of some exterior
//! boundary-value problems", Proc. R. Soc. A 323, 1971): the pressure's own
//! integral equation plus `α` times its derivative along the normal. Alone,
//! each has false resonances, at the frequencies of the air that would fill
//! the box; together they have none. Kirkup, "The Boundary Element Method
//! in Acoustics: A Survey" (Applied Sciences 9, 2019, CC BY), gives the
//! operators and their use.
//!
//! - **Elements:** flat triangles with one pressure each, met at their
//!   centroids. Near elements are integrated: the still part (`1/r` and its
//!   derivatives) in closed form, the rest by Gauss's rules.
//! - **Every source by itself:** a cone, a mouth, a panel; what they give
//!   together follows from their speeds without another solve.
//! - **A floor or a wall** is a mirror, and so is each plane of symmetry:
//!   half or a quarter of the box is solved, once for the part of a source
//!   that is even about the plane and once for the odd part, when it has
//!   both.
//! - **Two ways**, of the same elements and integrals: the matrix in memory
//!   and its factors ([`Method::Direct`]), or its products worked out each
//!   time they are needed, on the GPU or the CPU, within an iteration
//!   ([`Method::Iterative`]).

mod assemble;
mod direct;
mod elements;
mod estimate;
mod field;
#[cfg(feature = "gpu")]
mod gpu;
mod iterate;
mod kernel;
mod lanes;
mod mirror;
mod near;
mod solve;
mod store;
mod views;

use std::sync::Arc;

use crate::Complex;
use crate::air::Air;
use crate::surface::{Surface, Walls};
use crate::vector::Vector;

pub use estimate::{Estimate, FrequencyEstimate, estimate};
pub use field::field;
pub use solve::{gpu_device, gpu_failure, solve_radiation};
pub use store::{read_results, write_results};
pub use views::{
    Directions, PanelShares, baffled, box_effect, coverage, directivity_index, panel_shares, power,
    together,
};

/// A flat, rigid, endless wall or floor, or a plane of symmetry.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Plane {
    /// A point on it.
    pub point: Vector,
    /// Its direction, to the side the box is on.
    pub normal: Vector,
}

/// What moves, and how. Speeds are m/s (rms).
#[derive(Clone, Debug, PartialEq)]
pub enum Motion {
    /// The faces of the groups go along a direction as one piece, at 1 m/s:
    /// a cone, whatever its form.
    Piston { groups: Vec<u32>, direction: Vector },
    /// The air goes straight out of the faces of the groups, at 1 m/s: a
    /// port's mouth.
    Mouth { groups: Vec<u32> },
    /// The walls' modes at the speeds [`crate::CavityChannel::wall_speed`]
    /// gives, over the faces of the groups: a panel. The speeds by mode,
    /// then by the problem's frequencies.
    Walls {
        groups: Vec<u32>,
        walls: Arc<Walls>,
        speeds: Arc<Vec<Vec<Complex>>>,
    },
}

/// Which planes of symmetry to solve by.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Symmetry {
    /// Those of the axes' planes through the middle of the box that its
    /// outside is alike about.
    #[default]
    Find,
    /// None: the whole box.
    None,
    /// These, square to each other.
    Planes(Vec<Plane>),
}

/// What to solve.
#[derive(Clone, Debug, PartialEq)]
pub struct RadiationProblem {
    pub air: Air,
    /// The closed outside of the box, one mesh or several of the same
    /// outside with the same groups, coarse to fine. Each frequency takes
    /// the coarsest whose edges are short enough, and halves the edges of
    /// the finest when none is.
    pub surfaces: Vec<Surface>,
    pub sources: Vec<Motion>,
    /// Hz.
    pub frequencies: Vec<f64>,
    /// Endless walls and floors the box stands on or at; the faces that lie
    /// in one do not radiate.
    pub floors: Vec<Plane>,
    pub symmetry: Symmetry,
    /// Where the pressure is wanted.
    pub points: Vec<Vector>,
}

/// How the elements' system is solved.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    /// Direct where the matrix fits in the memory and is the quicker one,
    /// else iterative.
    #[default]
    Auto,
    /// The matrix in memory.
    Direct,
    /// Its products worked out as they are needed.
    Iterative,
}

/// What the iteration's products are worked out on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Compute {
    /// The GPU where there is one, it may be used
    /// ([`crate::Control::with_gpu`]) and the box is large enough to gain
    /// from it; the CPU goes on when it stops.
    #[default]
    Auto,
    /// The CPU.
    Cpu,
    /// A GPU, one emulated on the CPU too; an error when there is none.
    Gpu,
}

/// How to solve.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RadiationSettings {
    pub method: Method,
    pub compute: Compute,
    /// Elements to a wavelength along an edge.
    pub elements_per_wavelength: f64,
    /// The relative residual the iteration stops at.
    pub tolerance: f64,
    /// Whether the pressure on the surface is kept, for [`field()`] and for
    /// pictures.
    pub keep_surfaces: bool,
}

impl Default for RadiationSettings {
    fn default() -> Self {
        Self {
            method: Method::Auto,
            compute: Compute::Auto,
            elements_per_wavelength: 6.0,
            tolerance: 1e-5,
            keep_surfaces: false,
        }
    }
}

/// The pressure on the outside at one frequency.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SurfaceSolution {
    /// The whole outside, both halves of a symmetric box.
    pub surface: Surface,
    /// By source, then by triangle, Pa.
    pub pressure: Vec<Vec<Complex>>,
    /// By source, then by triangle: the speed out of it, m/s.
    pub speed: Vec<Vec<Complex>>,
}

/// One frequency solved.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FrequencyResult {
    /// Hz.
    pub frequency: f64,
    /// By source, then by the problem's points, Pa.
    pub pressure: Vec<Vec<Complex>>,
    /// `∫ p_j v_i* dS` of sources i (first) and j: what [`power`] needs. Its
    /// diagonal is the mechanical load of the air on a piston.
    pub load: Vec<Vec<Complex>>,
    /// The elements solved, over all halves and quarters one time.
    pub elements: usize,
    /// How it was solved.
    pub method: Method,
    /// On what: `CPU`, or the GPU's name.
    pub device: String,
    /// The most steps of the iteration for one source; 0 of a direct one.
    pub iterations: usize,
    /// When asked for.
    pub surface: Option<SurfaceSolution>,
}

/// The frequencies solved so far.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RadiationResults {
    /// Ascending; those asked for and not solved yet are not among them.
    pub solved: Vec<FrequencyResult>,
    /// Whether every frequency is solved; false of a stopped run, which
    /// goes on when it is given back ([`solve_radiation`]).
    pub complete: bool,
}
