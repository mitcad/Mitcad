// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777):
//! construction geometry, Coordinate System, Cone and Point to Point along
//! one axis.
//!
//! Split from `features-solid` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md). The construction tests'
//! kernel (`GeoKernel`, the mock plus the geometry of extruded rectangles)
//! is shared by the Coordinate System tests and compiles the api for a
//! kernel of its own, so the two stay here together and apart from the
//! other crates.
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod construction_tests;
// Coordinate System: frames at a point and exports in them (mitcad#1775).
mod coordinate_system_tests;
// Cone: a cone or a frustum beside the other primitives (mitcad#2239).
mod cone_tests;
// Point to Point along one axis only (mitcad#2339).
mod move_along_tests;
// Coordinate System to Coordinate System: bodies and curves moved from a
// frame onto a frame (mitcad#3223).
mod frame_move_tests;
// Point Offset from Plane or Face and Points from Coordinates, and the
// Flex items and 3D sketch routes through them (mitcad#3953).
mod point_offset_tests;
// Point at Body Center of Mass: a construction point at one body's volume
// centroid (mitcad#4148).
mod body_center_4148_tests;
// A primitive standing on a face of another component's body by its
// links (mitcad#4306).
mod primitive_links_4306_tests;
// Free Move by values: parameters and expressions kept in Move/Copy's
// and Move Face's Free Move (mitcad#4583).
mod free_values_4583_tests;
// Free Move's Pivot: the middle, a component's origin or a picked point
// (mitcad#4926).
mod free_pivot_4926_tests;
// Tube: a cylinder less a coaxial cylinder beside the other primitives
// (mitcad#5761).
mod tube_5761_tests;
