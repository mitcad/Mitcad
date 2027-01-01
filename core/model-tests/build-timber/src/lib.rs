// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): BUILD:
//! timber, wall bearings and splices, fasteners, profiled boards, the cut
//! list, bound lengths, the easy tools, library sources and members along
//! an edge.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

mod bound_tests;
mod cut_list_tests;
mod easy_tests;
mod edge_tests;
mod fastener_tests;
mod profiled_tests;
mod roof_fastener_tests;
mod source_tests;
mod timber_tests;
mod wall_bearing_tests;
mod wall_splice_tests;
// Convert to Features: a placed part replaced by its source's features
// (mitcad#1815).
mod convert_tests;
// Panel joints: a panel's edge in a dado or groove (mitcad#2604).
mod panel_joint_tests;
// Lumber of nominal inch sizes: the 2x4 (mitcad#3210).
mod lumber_tests;
// The metals of library parts: aluminium profiles and plates (mitcad#3660).
mod library_metal_tests;
// Convert to Features keeps the part's bodies in explode views, the
// isolation and what the view does not pick (mitcad#6325).
mod convert_keeps_6325_tests;
// A timber offcut after the cut that separates it (mitcad#7302).
mod cut_list_offcut_7302_tests;
// BUILD's planning without a document: single functions of
// core/model-build, piping and mounts too.
mod planning_tests;
