// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): Profile
//! features (extrude options, revolve, hole, thread), extents up to a
//! point and Extrude To Next.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md). Extrude scopes and extrudes
//! from faces, revolves and sweeps, the curve tools, and holes and threads
//! are crates of their own (`features-extrude`, `features-sweep`,
//! `features-curves`, `features-holes`), so that cargo compiles them in
//! parallel (mitcad#2867).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod profile_feature_tests;
// Extents up to a point and starts from a point (mitcad#1329).
mod extent_point_tests;
// Extrude To Next: up to the first face of the bodies ahead, without a
// pick (GitHub mitcad/Mitcad#674).
mod extrude_to_next_tests;
// A surface body's free edges as paths: Surface Sweep, a loft's rails
// (mitcad#2820).
mod free_edge_path_tests;
// A straight free edge of a surface body as the axis of Surface Revolve
// and Surface Helix, and free edges along a path (mitcad#2889).
mod free_edge_axis_tests;
// A symmetric extrusion with a negative distance, as a reported `.f3d`
// design gives one (mitcad#4090).
mod symmetric_negative_4090_tests;
