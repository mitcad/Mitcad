// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sketch
//! patterns bound to their originals, offsets of ellipses, splines and
//! mixed chains, text profiles, the Rectangular Pattern's second direction,
//! patterns freed and emptied, and the Circular Pattern's options.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sketch_p34_tests;
// The sketch Rectangular Pattern's second direction at any angle, a
// honeycomb of hexagons (mitcad#1969).
mod sketch_pattern_direction2_1969_tests;
// A sketch pattern's deleted copy left out, and the pattern freed by Trim,
// Extend, Sketch Fillet, Chamfer or Free Pattern (mitcad#2007).
mod sketch_pattern_free_2007_tests;
// The last copy of a sketch pattern deleted takes its pattern and its
// parameters; a saved emptied record goes with the next edit (mitcad#2058).
mod sketch_pattern_last_copy_2058_tests;
// The sketch Circular Pattern's Flip, Symmetric and radial rows
// (mitcad#2693).
mod sketch_circular_pattern_2693_tests;
// The sketch Rectangular Pattern's Guide Curve and Size Increment
// (mitcad#3525).
mod sketch_pattern_guide_3525_tests;
// The sketch Rectangular Pattern's Distance Type: Extent and Fit to
// Extent (mitcad#3957).
mod sketch_pattern_fit_3957_tests;
// A text's outlines as its file drew it, in an installed font too
// (mitcad#2930).
mod sketch_text_as_drawn_2930_tests;
