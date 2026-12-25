// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): Patterns,
//! mirrors, combine, moves, alignments, scales and primitives (F4), the
//! picked edges of fillets and chamfers, Dogbone, a thread's end pieces and
//! fillets on faces joined from pieces.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md). Construction geometry, Flex,
//! surface modelling, and the pattern and reference tests are crates of
//! their own (`features-construction`, `features-flex`, `features-surface`,
//! `features-patterns`), so that cargo compiles them in parallel
//! (mitcad#2867).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod f4_tests;
// A Fillet's and a Chamfer's picked edges kept with the result (mitcad#957).
mod feature_inputs_tests;
// Dogbone: relief cuts at a body's inside corners (mitcad#1011).
mod dogbone_tests;
// The end pieces of a modelled thread keep their names (mitcad#1231).
mod thread_end_tests;
// A fillet on a face joined from pieces on one surface (mitcad#1261).
mod same_surface_join_tests;
// A Combine that leaves the solid geometry unchanged says so (mitcad#2810).
mod combine_unchanged_tests;
// A Combine cut's clearance grows copies of its tools (mitcad#2928).
mod combine_clearance_tests;
// Kerf Cuts: kerfs cut into a board so that it bends (mitcad/Mitcad#964).
mod kerf_cuts_tests;
// A Delete Face closed over on the same surfaces says so (mitcad#3795).
mod delete_face_closed_over_tests;
// Chamfer's vertex form: corners cut off (mitcad#3943).
mod vertex_chamfer_3943_tests;
// Setback distances per corner of a Fillet and a Chamfer (mitcad#3952).
mod setback_distances_3952_tests;
// Vertex chamfers among a pattern's features (mitcad#4022).
mod vertex_chamfer_pattern_4022_tests;
// Setback Corners refused by the geometry with nothing changed, and every
// body's corners in the preview (mitcad#4000).
mod setback_refusal_4000_tests;
// A Combine Join whose union lost a body names it (mitcad#4219).
mod combine_lost_body_4219_tests;
// What a Combine Cut leaves of its target and tools: a cut, no material
// removed, or refused with no body changed (mitcad#4589).
mod combine_cut_outcomes_4589_tests;
// A Combine Join that leaves tool bodies apart says which and where
// (mitcad#5701).
mod combine_left_apart_5701_tests;
// Bend Board: a board cut by Kerf Cuts bent around its kerfs.
mod bend_board_tests;
// Flatten Board: a bent board laid flat with what changed while it was bent.
mod flatten_board_tests;
// Bend Again: a flattened board bent back with what changed while it was flat.
mod bend_again_tests;
