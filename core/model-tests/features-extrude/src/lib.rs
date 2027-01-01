// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): extrudes'
//! scopes, extrudes from faces, and the scopes of automatic and inserted
//! cuts.
//!
//! Split from `features-profile` so that cargo compiles the two in
//! parallel (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod extrude_scope_tests;
mod face_extrude_tests;
// Automatic assembly cuts leave alone what moves against them through
// joints (mitcad#1667).
mod joint_motion_cut_tests;
// A cut inserted from another design keeps to the copied design (mitcad#1667).
mod inserted_cut_scope_tests;
// Profile offsets of a solid Extrude and Revolve (mitcad#3211).
mod profile_offset_tests;
// Thin Extrude of a body face or body edges (mitcad#3535).
mod thin_source_tests;
// Taper Edges: walls of picked profile edges leaned (mitcad#3910).
mod taper_edges_tests;
// Taper Edges of Thin Extrude of body geometry or sketch curves, and with
// a profile offset (mitcad#4001).
mod taper_edges_thin_tests;
// A 3D sketch's loop in a plane of its own extruded along that plane's
// normal (mitcad#4223).
mod spatial_loop_plane_4223_tests;
// A crash inside the kernel's profile offset is the feature's error
// (mitcad#4364).
mod profile_offset_crash_4364_tests;
// The later features keep their faces when an Extrude or a Revolve changes
// between one side and two (mitcad#4560).
mod cap_sides_4560_tests;
// A saved explicit cut scope reads only what it names: a cut of its own
// component keeps its result when other parts move (mitcad#4588).
mod explicit_scope_cache_4588_tests;
// Body edges as the profile of Extrude and Revolve, solid from closed
// planar loops, surface otherwise (mitcad#5020).
mod profile_edges_5020_tests;
// Symmetric extrusions up to an object, of the same component or another
// (mitcad#6958).
mod symmetric_to_object_6958_tests;
// Extrusions up to an object of designs saved before MitCad 0.97 keep the
// way they went (mitcad#7491).
mod extrude_directions_7491_tests;
// New Bodies and New Components of Extrude and Revolve: a body or a component
// of its own for each selected area (mitcad#7513).
mod area_operations_7513_tests;
// An older design's extrusion of a whole face named by the first of its
// pieces (W-847).
mod whole_profile_faces_tests;
