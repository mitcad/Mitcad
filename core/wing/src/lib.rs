// SPDX-License-Identifier: MIT
//! The evaluated wing (mitcad#7196, `docs/wings.md`): where the surface of
//! a wing of several panels is, its outer shape with a wingtip as surface
//! patches, and what fits inside it: ribs, spars and their openings. Plain
//! numbers in and plain curves out; no kernel, no parameters, no
//! definition. The Wing and Wing Structure features, the queries and later
//! tools ask here where the wing is, never the wing's body.
//!
//! Coordinates are those of the root's plane: x towards the trailing edge, y
//! up, z along the span from the root outwards, never negative. A mirrored
//! half has the same numbers. Millimetres and radians.

pub mod checks;
pub mod controls;
mod cut;
pub mod edges;
pub mod envelope;
mod fit;
mod flow;
mod guided;
pub mod joints;
pub mod keys;
mod law;
pub mod layout;
pub mod level;
pub mod lightening;
mod loft;
pub mod measure;
pub mod openings;
mod planar;
mod rake;
mod refusal;
pub mod shell;
pub mod skins;
pub mod spars;
pub mod spec;
mod spline;
mod tips;
pub mod wing;
mod winglet;

pub use refusal::Refusal;
pub use shell::{Cap, Patch, Piece, Role, Shell};
pub use spec::*;
pub use tips::TipAlignment;
pub use wing::{ChordPoint, Panel, SplitStation, StationPlace, SurfacePoint, Wing};
pub use winglet::{Winglet, WingletStation};
