// SPDX-License-Identifier: MIT
//! Grids of cubic cells over triangle surfaces (mitcad#6076, moved out of
//! the finite element crate's topology optimisation): the cells inside a
//! closed surface ([`grid`]) and a closed surface at a value of the cells
//! ([`iso`]). No OCCT, no kernel and no model types.

mod flush;
pub mod grid;
pub mod iso;

pub use grid::{Surface, VoxelGrid};
pub use iso::{IsoSurface, filled_within, iso_surface, iso_surface_within};
