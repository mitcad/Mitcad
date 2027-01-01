// SPDX-License-Identifier: MIT
//! Airflow around bodies (mitcad#6076): a lattice Boltzmann solver on boxes
//! of cells nested around the bodies, on the CPU or the GPU. No meshing:
//! the bodies come in as closed triangle surfaces.
//!
//! [`solve`] takes a [`Problem`] to its [`Results`]: the drag, the lift and
//! the side force with how sure they are, how often the wake sheds a
//! vortex, and the flow for pictures (the pressure on the surface,
//! [`Results::lines`], [`Results::vortices`], [`Results::slice`]).
//! [`Tunnel::new`] refuses in words what cannot be solved, and
//! [`estimate`] says what a solve takes. The crate's README lists the
//! published cases it is held to.

// The lattice's code indexes several arrays with one direction.
#![allow(clippy::needless_range_loop)]

pub mod along;
pub mod around;
pub mod backend;
pub mod collide;
pub mod control;
pub mod cooling;
pub mod cooling_results;
pub mod cooling_solve;
pub mod cooling_store;
pub mod cpu;
pub mod cuts;
pub mod error;
pub mod field;
pub mod forces;
#[cfg(feature = "gpu")]
pub mod gpu;
pub mod heat;
mod heat_cpu;
mod lanes;
pub mod lattice;
pub mod lines;
pub mod memory;
pub mod openings;
pub mod problem;
pub mod results;
mod sight;
pub mod slice;
pub mod solve;
pub mod store;
pub mod surface;
pub mod tank;
mod thin;
pub mod vortices;
pub mod vtk;

pub use backend::{Backend, Macro, Sample};
pub use control::{Control, Progress};
pub use cooling::{BodyHeat, CooledBody, CoolingNumbers, CoolingProblem, Room};
pub use cooling_results::CoolingResults;
pub use cooling_solve::{estimate_cooling, solve_cooling};
pub use error::FlowError;
pub use field::{At, When};
pub use forces::{Summary, Travel};
pub use mitcad_airfoil::Air;
pub use mitcad_airfoil::air::water;
pub use openings::{Opening, OpeningKind};
pub use problem::{Detail, Frame, Numbers, Problem, Tunnel};
pub use results::{Ended, Results};
pub use solve::{Compute, Estimate, estimate, solve, solve_with};
