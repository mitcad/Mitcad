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
