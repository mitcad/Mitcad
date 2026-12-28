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
// The reporter's arc whose Symmetry partly repeats the others: information,
// not a redundancy warning (mitcad#1992).
mod sketch_partly_redundant_reported_1992_tests;
// The reporter's design of GitHub mitcad/Mitcad#470 and #471: its emptied
// sketch patterns go with the next edit of the sketch (mitcad#2058).
mod sketch_pattern_last_copy_reported_2058_tests;
// The reporter's designs of GitHub mitcad/Mitcad#570: an offset arc's free
// ends stay where they are dragged (mitcad#2277).
mod sketch_offset_free_ends_reported_2277_tests;
// The reporter's design of GitHub mitcad/Mitcad#588: a body split by a face of
// another component, linked where both are seen (mitcad#2299).
mod split_body_other_component_reported_2299_tests;
// The reporter's plunger of GitHub mitcad/Mitcad#828 returns to its rest
// value when a drag lets go (mitcad#2812).
mod slider_return_on_release_reported_2812_tests;
// The sketch rebuilt from the screenshots of GitHub mitcad/Mitcad#859: one
// Trim click removes the circle's cap and keeps the chord (mitcad#3042).
mod sketch_trim_cap_reported_3042_tests;
// The reporter's ellipse of GitHub mitcad/Mitcad#1348: a rim drag changes the
// minor radius its held points leave free (mitcad#3899).
mod sketch_ellipse_rim_reported_3899_tests;
// The reporter's design of GitHub mitcad/Mitcad#1344: Perpendicular between
// a line and a fit point spline at their Coincident (mitcad#3902).
mod sketch_perpendicular_spline_reported_3902_tests;
// A sketch text's height, place, angle and spacing as parameters, and the
// reporter's design of cloud report #1640 (mitcad#4328).
mod sketch_text_numbers_reported_4328_tests;
// The reporter's design of GitHub mitcad/Mitcad#1508: posing the second box
// keeps the hole in place on it (mitcad#4340).
mod posed_cut_reported_4340_tests;
// The reporter's design of GitHub mitcad/Mitcad#1458: Coincident of a line's
// end and a circle puts the end at the near crossing (mitcad#4497).
mod sketch_coincident_round_reported_4497_tests;
// The reporter's design of cloud report #1790: the second Extrude stays on
// its cap when the first changes between one side and two (mitcad#4560).
mod extrude_sides_reported_4560_tests;
// The reporter's design of cloud report #1819: Tangent of a line and an
// ellipse in place of helper lines (mitcad#4623).
mod sketch_ellipse_line_tangent_reported_4623_tests;
// The reporter's designs of GitHub mitcad/Mitcad#1603: dragging keeps the
// cuts of their own components only cached, explicit or Local Bodies
// (mitcad#4588).
mod explicit_cut_drag_reported_4588_tests;
// The reporter's design of cloud report #1880: Auto Constrain holds every
// Fit Point Spline tangent and a held handle does not drag (mitcad#4728).
mod sketch_held_handles_reported_4728_tests;
// The reporter's design of cloud report #2080: a root cut from a linked
// design's sketch cuts the root's body at the root's own context (mitcad#5413).
mod linked_sketch_cut_reported_5413_tests;
// The reporter's design of cloud report #2190: Trim and Break of an offset's
// source circle where its helper line meets it keep the cut, the helper and
// the offset (mitcad#5704).
mod sketch_trim_offset_helper_reported_5704_tests;
// The reporter's project of cloud report #2206: the linked design's
// parameter named beside the driven dimensions of linked projections of its
// circles (mitcad#5756).
mod linked_source_parameters_reported_5756_tests;
// The reporter's project of cloud report #2289: a design whose drawings' 2D
// drafting is its only data in the project's store opens with it read, and
// copies and report packages keep it (mitcad#5929).
mod drafting_only_store_reported_5929_tests;
// The reporter's project of cloud report #2286: what the formula fields
// read to show the linked parameter beside the driven dimensions of linked
// projections and to inspect each reference of Extrude2's distance
// (mitcad#5898).
mod linked_source_parameters_reported_5898_tests;
// The reporter's sketch of cloud report #2323: a Tangent Arc from a point
// where two arcs meet continues the one on the side it ends (mitcad#6010).
mod sketch_tangent_arc_joint_reported_6010_tests;
// The reporter's design of GitHub mitcad/Mitcad#324 in three versions:
// rounded outlines round a triangle after the reporter's steps, distances
// between turned lines, a corner arc that keeps its side (mitcad#1774).
mod sketch_rounded_offset_reported_1774_tests;
// Comparisons of designs with CAM: setups, operations, toolpath patterns,
// machines with their tools, nests, posts and holders (mitcad#7223).
mod diff_cam_7223_tests;
