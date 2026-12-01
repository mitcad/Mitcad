// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): Flex
//! items, the direction of gravity, and a Flex item let hang.
//!
//! Split from `features-solid` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

// Flex items: nodes, routes, end ports and warnings (mitcad#1713).
mod flex_tests;
// The direction of gravity and a Flex item's slack hanging toward it
// (mitcad#1713, Part B).
mod gravity_tests;
// A Flex item let hang, pinned, dragged and locked (mitcad#1713).
mod flex_hang_tests;
