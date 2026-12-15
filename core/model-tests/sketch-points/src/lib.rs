// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sketch
//! points: points as the drawing tools' inputs and how ids are numbered,
//! the creation order and work steps of a sketch's items, the loop a
//! double-click selects, coordinates written as expressions, and Insert
//! Points from a file.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sketch_points_tests;
// Existing points as the drawing tools' point inputs, how ids are numbered,
// and the profiles of one sketch (mitcad#1269).
mod sketch_point_ids_1269_tests;
// The closed loop a double-click on a sketch curve selects (mitcad#1541).
mod sketch_loop_1541_tests;
// The sketch query's creation order of a sketch's items (mitcad#1492).
mod sketch_order_1492_tests;
// The work steps that made a sketch's items (mitcad#1750).
mod sketch_steps_1750_tests;
// Point coordinates written as expressions of parameters, and the points
// at a drawing command's inputs as written (mitcad#1897).
mod sketch_expression_points_1897_tests;
// Point coordinates written as expressions in 3D sketches, refused in words
// by a move and a scale, and held for a circular pattern's centre
// (mitcad#1912).
mod sketch_expression_points_1912_tests;
// Insert Points: a file's x y coordinates as one spline or as points, an
// airfoil at its chord and angle of attack (mitcad#2232).
mod sketch_import_points_2232_tests;
// A whole sketch edit merged into one undo step keeps a work step per tool
// (mitcad#4790).
mod sketch_steps_4790_tests;
