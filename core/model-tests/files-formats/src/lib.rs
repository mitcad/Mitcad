// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): glTF and
//! .serp files as bodies and components, animated USDZ exports and their
//! explode views, and URDF robot descriptions.
//!
//! Split from `files` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

// Animated USDZ export (mitcad#1597).
mod usdz_animation_tests;
// glTF files as mesh bodies and components (mitcad#1826).
mod gltf_tests;
// .serp files as bodies by layer, blocks as components (mitcad#1870).
mod serp_tests;
// URDF robot descriptions for ROS 2 (mitcad#2100).
mod urdf_tests;
// An explode view of a sub-component and the root's own bodies an explode
// moves, as an animated USDZ (mitcad#2328).
mod usdz_explode_2328_tests;
// Mass overrides in URDF links' inertials (mitcad#6172).
mod urdf_mass_override_6172_tests;
// A glTF or .serp import that fails half-way leaves the user's Redo step and
// none of its own (mitcad#6775).
mod import_failed_redo_6775_tests;
// A steel frame's plates, copes and welds saved, opened and rebuilt, and a
// frame without them written as before (mitcad#7286).
mod steel_frame_7286_tests;
