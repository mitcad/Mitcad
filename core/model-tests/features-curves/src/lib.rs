// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): the curve
//! tools: Intersection Curve, Helix Curve, a surface Helix, Isoparametric
//! Curve, Blend Curve and 3D Equation Curve.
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
