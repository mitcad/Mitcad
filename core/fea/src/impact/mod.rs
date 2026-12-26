// SPDX-License-Identifier: MIT
//! Impact (mitcad#6432): bodies that fall on a hard floor, are hit by a hard
//! ball or fly into each other, in time and with their inertia.
//!
//! **Method.** Central differences with the masses at the nodes (Belytschko,
//! Liu, Moran and Elkhodary, "Nonlinear Finite Elements for Continua and
//! Structures", 2nd edition, 2014, box 6.1): each step is one pass over the
//! elements, and its length is bounded by the time a stress wave takes
//! through the smallest of them. No system of equations is solved, so
//! large motion, yielding, breaking and contact cost little more than an
//! elastic body does.
//!
//! - `linear.rs`: the study's quadratic tetrahedra cut into linear ones
//!   through their own nodes;
//! - `blocks.rs`: the elements (Bonet and Burton's averaged nodal pressure),
//!   their longest step and the threads;
//! - `material.rs`: yielding, the speed of straining, breaking;
//! - `contact.rs`: the floor, the ball, the bodies against each other and
//!   the bonded faces;
//! - `integrate.rs`: the steps, the energies and what is kept of them;
//! - `results.rs`: the results and their moments;
//! - `estimate.rs`: how long to solve for, and how long that takes.
//!
//! **Where it comes from.** Our own code, written from the papers the
//! modules name and from the description of the same method in FieldCraft's
//! manual (<https://github.com/tangency-labs/fieldcraft>, MIT OR Apache-2.0,
//! docs/manual/structural/explicit-dynamics.md and contact.md at commit
//! `d324cb60`), whose way of choosing the contact's stiffness from the
//! masses and the step it follows. Its solver was not taken: it stands on a
//! model, materials and results of its own beside ours, stops at flat walls
//! only and has no ball. This one reads the study's mesh, materials,
//! supports and contacts, and its results are the study's own kind.
//!
//! **What it does not do:** beams and shells, bolts, a body against itself,
//! the air in between, heat, cracks finer than an element, and materials
//! that depend on the direction (wood, printed layers).

mod blocks;
mod contact;
pub mod estimate;
mod integrate;
mod linear;
mod material;
pub mod results;

pub use contact::{Ball, Floor};
pub use estimate::{Estimate, Impact, automatic_end, estimate_impact, solve_seconds};
pub use integrate::{ImpactSolution, precheck_impact, solve_impact};
pub use material::{BodyLaw, RateLaw};
pub use results::{BodyImpact, BrokenElement, Energies, Frame, History, ImpactResults, Peak};

use mitcad_vec3::Vec3;

use crate::contacts::Contact;
use crate::material::Material;
use crate::mesh::Mesh;
use crate::setup::{BodySetup, Support};

/// The moments kept of a solve without a number of its own.
pub const FRAMES: usize = 40;
/// The most moments a solve keeps.
pub const MAX_FRAMES: usize = 400;
/// The points of the curves over time.
pub const SAMPLES: usize = 400;

/// What an impact analysis solves. Units are the caller's, consistent: for
/// millimetres, newtons, megapascals and seconds, tonnes.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ImpactProblem {
    /// The mesh of every body.
    pub mesh: Mesh,
    /// The bodies (the elements' `body` indices).
    pub bodies: Vec<BodySetup>,
    /// The materials; each body needs its density.
    pub materials: Vec<Material>,
    /// What each body does past its elastic limit, in the bodies' order; a
    /// body beyond the list stays elastic.
    pub laws: Vec<BodyLaw>,
    /// The speed each body starts with; a body beyond the list rests.
    pub velocities: Vec<Vec3>,
    /// What holds the bodies: every kind but an elastic one, and none that
    /// moves them.
    pub supports: Vec<Support>,
    /// How the bodies meet; a pair without one meets with
    /// [`ImpactSettings::friction`].
    pub contacts: Vec<Contact>,
    /// The acceleration of gravity.
    pub gravity: Vec3,
    pub floor: Option<Floor>,
    pub ball: Option<Ball>,
    pub settings: ImpactSettings,
}

/// How an impact is solved.
#[derive(Clone, Debug, PartialEq)]
pub struct ImpactSettings {
    /// The time solved. None: found from the size, the speed and the
    /// materials ([`automatic_end`]), and ended earlier when the impact is
    /// over.
    pub end: Option<f64>,
    /// The share of the longest stable step that is taken.
    pub step_share: f64,
    /// Elements that allow only a shorter step than this are made heavier
    /// until they allow it; none: no mass is added.
    pub mass_scaling: Option<f64>,
    /// The moments kept, besides the start.
    pub frames: usize,
    /// The coefficient of friction of bodies without a contact of their own.
    pub friction: f64,
    /// The threads; none: as many as the computer has, fewer for a small
    /// mesh. The results are the same with any number.
    pub threads: Option<usize>,
}

impl Default for ImpactSettings {
    fn default() -> Self {
        Self {
            end: None,
            step_share: 0.9,
            mass_scaling: None,
            frames: FRAMES,
            friction: 0.0,
            threads: None,
        }
    }
}
