// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sketch
//! offsets: tangent corners, curves that vanish, several outlines, open
//! chains in parts, offsets freed from their source, round corners and
//! points held on derived offsets.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

// Offsets' tangent corners where their curves touch (mitcad#890).
mod sketch_offset_tangent_corners_890_tests;
// Offsets leave out the curves that vanish at their distance and trim the
// overlaps on the source's side (mitcad#1234).
mod sketch_offset_vanishing_1234_tests;
// Offsets that fall into several outlines, lines that run on along each
// other across a closed notch, and offsets of offsets made again with
// them (mitcad#1244).
mod sketch_offset_outlines_1244_tests;
// Offsets of open chains that fall into parts, arcs on one circle across a
// closed notch, tapered waists whose walls' offsets cross, and lobes too
// small for the distance (mitcad#1246).
mod sketch_offset_open_parts_1246_tests;
// Trim, Convert to Unlinked Sketch Geometry and deleting the offset free an
// offset's curves from their source (mitcad#1755).
mod sketch_offset_free_1755_tests;
// A partly implied constraint kept, arcs touching their lines, line distances
// between lines that are not parallel, arcs that keep their side, and
// Offset's Corners: Round (mitcad#1774).
mod sketch_rounded_offset_1774_tests;
// Points held on derived offsets of splines and ellipses: on their curves,
// at their ends and on their round corners (mitcad#2278).
mod sketch_offset_points_2278_tests;
// Offset's Direction: Two Sides and Symmetric offsets of lines, open chains
// and closed loops, edited as a pair from either side (mitcad#3215).
mod sketch_offset_sides_3215_tests;
// Edit Offset's Direction between One Side and a Two Sides or Symmetric
// pair, both ways, in one undo step (mitcad#3374).
mod sketch_offset_switch_sides_3374_tests;
// One sketch dimension label per exact-offset distance: the `sketch`
// query's `offset_label`, a value set on it edits the offset (mitcad#3468).
mod sketch_offset_labels_3468_tests;
// Circles tangent to derived offsets of splines: kept through source and
// distance changes, undo, redo and reopening; round corners and lines
// refused in words, a contact out of reach refuses the change (mitcad#3847).
mod sketch_offset_tangent_3847_tests;
// Offset's Maintain Source Construction Mode: construction copies of
// construction curves through every direction, rebuild, Undo and reopen
// (mitcad#3835).
mod sketch_offset_construction_3835_tests;
// Offset's Constrain to Source and Geometry Type: curves unlinked from the
// source in the same step and construction results, with every direction,
// round corners and a derived offset (mitcad#3860).
mod sketch_offset_kind_3860_tests;
// Deleting a derived offset's whole result: all of its curves, with or
// without their points, go with its record in one undo step; a part alone
// is refused in words, a two-sided offset's other side stays (mitcad#4525).
mod sketch_offset_delete_whole_4525_tests;
// Offsets of the curves an offset of an ellipse or a spline computes: they
// follow the first offset, its source and what vanishes, after reopening
// too (mitcad#6368, GitHub mitcad/Mitcad#1895).
mod sketch_offset_of_derived_6368_tests;
// The distance labels of offsets of ellipses and splines, which have no
// dimension: one per distance in every direction, a value set on one edits
// the offset (mitcad#7206, GitHub mitcad/Mitcad#2005).
mod sketch_offset_derived_labels_7206_tests;
// Offsets inward farther than fits: refused in words, with the outline
// painted, however the distance came about (mitcad#8031).
mod sketch_offset_nothing_left_8031_tests;
