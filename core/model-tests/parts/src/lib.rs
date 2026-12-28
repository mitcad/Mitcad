// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Parts made
//! by features: Place At, plastic part features, printable bearings,
//! pulleys, gears, seats, point patterns, mortise and tenon joints and
//! shaft splines.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod gear_tests;
mod place_at_tests;
mod plastic_tests;
mod point_pattern_tests;
mod printable_bearing_tests;
mod pulley_tests;
mod seat_tests;
// Mortise and Tenon (mitcad#1012).
mod mortise_tenon_tests;
// Laser sheet joints and the flat pack (mitcad#1939).
mod laser_sheet_tests;
// Wood Joint (mitcad#2604).
mod wood_joint_tests;
// Shaft Spline (mitcad#2646).
mod shaft_spline_tests;
// Weld (mitcad#2644).
mod weld_tests;
// Casework (mitcad#2604, step 3).
mod casework_tests;
// Router Edge (mitcad#2604, step 6).
mod router_edge_tests;
// Components in Rectangular, Circular and Path Pattern and Mirror, and
// fastener sets that follow a pattern of holes (mitcad#3111).
mod component_pattern_3111_tests;
// A component pattern with thousands of occurrences: lookups through the
// assembly's indexes (mitcad#3721).
mod component_pattern_many_3721_tests;
// A Pattern at Points with thousands of points: its sync and evaluation
// find the copies through the assembly's indexes (mitcad#3760).
mod point_pattern_many_3760_tests;
// Knurl (mitcad#4614).
mod knurl_tests;
// Wrap Body (mitcad#5024).
mod wrap_body_tests;
// Mirror and patterns of components that pick the active component, or one
// containing it: the refusal says what to do (mitcad#5528).
mod component_pattern_contain_5528_tests;
// Rectangular Pattern of components with Distance Type To Object: up to
// planes, points and faces of other components (mitcad#6559).
mod component_to_object_6559_tests;
// Copies of an assembly with a pattern or a mirror of its components
// (mitcad#6459).
mod component_pattern_copy_6459_tests;
// Shaft Groove (mitcad#6397).
mod shaft_groove_tests;
// Patterns of components in a component below the root whose axis, path,
// plane or followed pattern is the root's (mitcad#6494).
mod component_pattern_root_picks_6494_tests;
// Snap Fit square to a face, on a wall's other side, with a rule and a
// window in a mating body (mitcad#6982).
mod snap_fit_6982_tests;
