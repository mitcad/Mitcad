// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): the curve
//! tools: Intersection Curve, Helix Curve, a surface Helix, Isoparametric
//! Curve, Blend Curve, 3D Equation Curve, Curve on Face and Offset Curve.
//!
//! Split from `features-profile` so that cargo compiles the two in
//! parallel (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

// Intersection Curve: a 3D curve from two sketches, a path (mitcad#1405).
mod intersection_curve_tests;
// The curve tools: Helix Curve, Intersection Curve of faces and bodies, a
// surface Helix of sketch curves (mitcad#1777).
mod curve_tools_tests;
// Isoparametric Curve: a face's u or v curves as 3D curves (mitcad#2522).
mod isoparametric_curve_tests;
// Blend Curve: a 3D curve between two sketch curve ends (mitcad#3116).
mod blend_curve_tests;
// Blend Curve from the ends of model edges (mitcad#3118).
mod blend_curve_edges_3118_tests;
// 3D Equation Curve: a feature curve of formulas x(t), y(t), z(t)
// (mitcad#3222).
mod equation_curve_3222_tests;
// A 3D Equation Curve that crosses itself refused as a Pipe or Sweep
// path or a Loft rail (mitcad#3513).
mod equation_curve_crossing_3513_tests;
// The same through a Move's copy or a projected sketch curve, and a Pipe
// wider than the curve comes to itself (mitcad#3579).
mod equation_curve_paths_3579_tests;
// The near pass along a part of a Pipe's path, and a Sweep whose profile
// is wider around the path than the curve comes to itself (mitcad#3590).
mod equation_curve_parts_3590_tests;
// Curve on Face, Offset Curve and an Intersection Curve of a plane and a
// body (mitcad#3532).
mod curves_on_faces_3532_tests;
// Composite Curve: curves of sketches, edges and curve features joined
// into one curve (mitcad#3866).
mod composite_curve_3866_tests;
// Composite Curve as a Loft's rail and center line, Pattern on Path's
// path, a Sweep's rails and in Intersect; the join tolerance's two sides,
// a crossing and ends too close to tell (mitcad#3904).
mod composite_curve_consumers_3904_tests;
