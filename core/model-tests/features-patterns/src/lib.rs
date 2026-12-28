// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): renamed
//! references, automatic operations and Auto Fix, patterns about two axes,
//! of an earlier pattern's element and of identical copies, mirrors that
//! rebuild what they copy, and a pattern's run of cuts.
//!
//! Split from `features-solid` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod auto_operation_tests;
mod renamed_tests;
// Auto Fix of references a warning found again (mitcad#1223).
mod auto_fix_tests;
// Circular Pattern about two axes; copies that add nothing (mitcad#1588).
mod two_axis_pattern_tests;
// A mirror rebuilds an extrusion to the next face at the image (mitcad#2430).
mod mirror_rebuild_tests;
// A path pattern of one element of an earlier pattern (mitcad#2710).
mod path_pattern_inner_element_tests;
// Patterns of identical copies built once; a grid's copies named by their
// cells (mitcad#2694).
mod copy_once_tests;
// A pattern's run of cuts whose tools cannot be united (mitcad#2756).
mod crossing_cut_run_tests;
// Table Pattern: copies of features per row of a design table (mitcad#2691).
mod table_pattern_tests;
// Table Pattern rows that leave out some of the copied features by their
// suppression conditions, and boolean columns (mitcad#2691).
mod table_pattern_rows_tests;
// Mirrors and patterns repeat face drafts on the copies (mitcad#3069).
mod mirrored_draft_tests;
// Where a pattern's elements are, for its panel's dots (mitcad#3050).
mod element_points_3050_tests;
// Two-sided rectangular patterns: two runs from the original (mitcad#3209).
mod two_sided_pattern_3209_tests;
// Rectangular patterns to an object: the extent measured (mitcad#3316).
mod pattern_to_object_3316_tests;
// Where a path pattern's run starts and bends along a closed chain of a
// body's edges, and its copies turned through the bend (mitcad#3419).
mod path_run_3419_tests;
// A mirror whose images round only the edges they have by name (mitcad#3108).
mod mirror_edges_by_name_tests;
// An edge a feature found before whose faces no longer meet is refused as
// gone because of that; one between faces that never met keeps the general
// refusal (mitcad#3673).
mod edge_faces_apart_3673_tests;
// Patterns and mirrors of a surface loft: a surface body per copy
// (mitcad#4049).
mod surface_loft_pattern_4049_tests;
// A mirror of faces onto themselves warns instead of failing as reaching
// no body (mitcad#4476).
mod faces_on_themselves_4476_tests;
// Mirrors and patterns of Features copy the surface bodies of a standalone
// Patch or Boundary Surface (mitcad#4557).
mod surface_feature_copies_4557_tests;
// A pattern's or mirror's copies of features in timeline order (mitcad#4910).
mod timeline_order_4910_tests;
// An optimized pattern leaves out a copy of a piece of a tool that does not
// fit (mitcad#5012).
mod optimized_piece_fit_5012_tests;
// Pattern increments, a boundary and copies placed by hand (mitcad#5440).
mod pattern_steps_5440_tests;
// Patterns and mirrors of a pattern with a boundary or increments
// (mitcad#5454).
mod pattern_of_stepped_5454_tests;
// Join for Rectangular Pattern, Pattern on Path, Pattern at Points and
// Table Pattern of bodies (mitcad#5483).
mod join_operation_5483_tests;
// Size per Step copies of holes and cuts that keep their start on the face
// (mitcad#5626).
mod scaled_feature_copies_5626_tests;
// Size per Step copies of tapped, press-fit and nut-pocket holes and holes
// with a cut scope (mitcad#5645).
mod scaled_hole_kinds_5645_tests;
// A pattern's own scale about where the features start on their faces
// (`scale_about` contact, mitcad#5630).
mod scale_about_contact_5630_tests;
// Size per Step across the pattern only (`size_step_mode` `in_plane`,
// mitcad#5710).
mod in_plane_size_step_5710_tests;
// The threads query on Size per Step copies of a tapped hole (mitcad#5684).
mod scaled_tap_threads_5684_tests;
// Copies placed by their parameter steps alone with a spacing or angle of 0,
// a slot's pieces found again together, and a Pipe's arch built again per
// copy (mitcad#5891).
mod stepped_placement_5891_tests;
// Stepped copies of slots on undulating curves, fanned between rounded
// squares and shortening toward opposite corners (mitcad#5982).
mod stepped_examples_5982_tests;
// Stepped copies of features with a chamfer among them: left out where they
// say so, and never called suppressed (mitcad#6473).
mod stepped_dressups_6473_tests;
// A fillet's edges rounded only where the body has them, at a pattern's
// copies (`optional_edges`, mitcad#3375).
mod optional_edges_3375_tests;
// A table pattern's rows follow a changed cell of another table that their
// parameters look values up in (mitcad#6721).
mod table_lookup_rows_6721_tests;
// Stepped copies and table rows follow the tables and expressions their
// values are worked out from where the design's own values stay
// (mitcad#6729).
mod copy_formulas_6729_tests;
// A table pattern's rows follow a changed cell of another table that a
// feature's suppression condition reads (mitcad#6715).
mod table_condition_6715_tests;
// Hole callouts on a pattern's copies write the copies' own sizes
// (mitcad#6723).
mod copied_hole_callouts_6723_tests;
// Hole callouts on a Table Pattern's copies, and the threads of copies scaled
// whole (mitcad#6730).
mod copied_hole_rows_6730_tests;
// The threads of copies built with a step's or a table row's values, of
// Table Patterns, and tapering ones on scaled copies (mitcad#6736).
mod copied_threads_6736_tests;
// Thread features on the copies a pattern or mirror scaled, cut at the size
// each copy takes (mitcad#6741).
mod scaled_thread_features_6741_tests;
// The threads of a Thread feature that a pattern or mirror repeats alone, on
// the faces at its places (mitcad#6742).
mod placed_threads_6742_tests;
// A mirror or pattern of a hole, its pattern, its Thread feature and the
// thread's own pattern (mitcad#6745).
mod repeated_placed_threads_6745_tests;
// The tool of an Extrude's preview is made once for all its evaluations
// (mitcad#6402).
mod previewed_tool_6402_tests;
// The threads that a pattern puts on scaled copies by their places
// (mitcad#7129).
mod scaled_placed_threads_7129_tests;
// Callouts on threads in bodies scaled after them (mitcad#7249).
mod scaled_body_callouts_7249_tests;
// Hole callouts on holes whose modelled thread took all or a part of their
// wall (mitcad#7246).
mod threaded_callouts_7246_tests;
