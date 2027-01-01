// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777):
//! construction geometry, Coordinate System, Cone and Point to Point along
//! one axis.
//!
//! Split from `features-solid` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md). The construction tests'
//! kernel (`prism_kernel`, the mock kernel with the geometry of extruded
//! rectangles) is shared by the Coordinate System and move tests, so they
//! stay here together.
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
// Wing: a solid panel from a root and a tip airfoil (mitcad#6185).
mod wing_6185_tests;
// A wing with an airfoil file's section at an end (mitcad#6186).
mod wing_file_6186_tests;
// A wing whose ends are of other NACA families than the four-digit one, each
// its own or following the root's values (mitcad#6187).
mod wing_family_6187_tests;
// A construction point's fraction of a path and its physical distance in an
// inch document (mitcad#662).
mod point_fraction_662_tests;
// A wing's sections: the edits that keep parameters and formulas, the
// queries wing_sections and wing_info (mitcad#7196).
mod wing_7196_sections_tests;
// The elliptical chord distribution and the tip alignment (mitcad#7196).
mod wing_7196_ellipse_tests;
// Wingtips, both halves and separate bodies of a wing (mitcad#7196).
mod wing_7196_tips_tests;
// Wing Structure: ribs and spars, the reference wing, links (mitcad#7196).
mod wing_structure_7196_tests;
// A wing copied and pasted with and without its structure (mitcad#7391).
mod wing_7391_tests;
// A wing's values in parameters, a study linked to a wing (mitcad#7785).
mod measured_wing_7785_tests;
// Guided wingtips, winglets and transitions between panels (mitcad#7785).
mod wing_7785_tips_tests;
// Propeller: a hub and equal blades from stations along the radius
// (mitcad#7254).
mod propeller_7254_tests;
// Fan: axial, ducted and radial, each with its housing (mitcad#8138).
mod fan_8138_tests;
