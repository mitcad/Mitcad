// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): design
//! comparison and the tables in it, Reorient Design, a sketch's points in
//! its DXF, and the reporters' designs read from their files.
//!
//! Split from `files` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod diff_tests;
mod reorient_tests;
mod tables_tests;
// A sketch's points in its DXF (mitcad#1963).
mod sketch_dxf_points_1963_tests;
// The reporter's design of GitHub mitcad/Mitcad#570: Tangent and Horizontal
// at the end of an open chain of arcs are not redundant (mitcad#2277).
mod sketch_offset_free_ends_reported_2277_tests;
// A sketch text's height, place, angle and spacing as parameters
// (mitcad#4328).
mod sketch_text_numbers_reported_4328_tests;
// The reporter's design of cloud report #2080: a root cut from a linked
// design's sketch cuts the root's body at the root's own context (mitcad#5413).
mod linked_sketch_cut_reported_5413_tests;
// The reporter's project of cloud report #2289: a design whose drawings' 2D
// drafting is its only data in the project's store opens with it read, and
// copies and report packages keep it (mitcad#5929).
mod drafting_only_store_reported_5929_tests;
// The reporter's project of cloud report #2286: what the formula fields
// read to show the linked parameter beside the driven dimensions of linked
// projections and to inspect each reference of Extrude2's distance
// (mitcad#5898).
mod linked_source_parameters_reported_5898_tests;
// The reporter's design of GitHub mitcad/Mitcad#324 in two versions:
// rounded outlines round a triangle after the reporter's steps, a corner
// arc that keeps its side (mitcad#1774).
mod sketch_rounded_offset_reported_1774_tests;
// Comparisons of designs with CAM: setups, operations, toolpath patterns,
// machines with their tools, nests, posts and holders (mitcad#7223).
mod diff_cam_7223_tests;
// The reporter's design of cloud report #2862: the inside corners of
// mirrored and trimmed tabs rounded (mitcad#8174).
mod sketch_fillet_held_lines_reported_8174_tests;
