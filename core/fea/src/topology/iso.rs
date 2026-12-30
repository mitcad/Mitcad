// SPDX-License-Identifier: MIT
//! The optimised densities as a closed surface (mitcad#1335 section 13:
//! "an iso-surface at the chosen threshold, smoothed"), for the model's
//! mesh conversion into a body: `mitcad-voxel`'s (mitcad#6076), under its
//! names here as before.

pub use mitcad_voxel::iso::{IsoSurface, filled_within, iso_surface, iso_surface_within};
pub(super) use mitcad_voxel::iso::{flatten, taubin};
