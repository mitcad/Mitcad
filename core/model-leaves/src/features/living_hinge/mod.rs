// SPDX-License-Identifier: MIT
//! The part of `mitcad_model::features::living_hinge` that lives in this crate.

pub mod plan;

/// SolidCraft's planner of the slits (`third_party/solidcraft/README.md`,
/// "living_hinge"): the lattice and what happens at the edges.
#[path = "../../../../../third_party/solidcraft/living_hinge/mod.rs"]
pub mod planner;
