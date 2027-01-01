// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sweeps,
//! lofts, pipes, coils, ribs and webs (F3), pipes' corners, tight bends and
//! helix turns, lofts' tangent edges and end conditions, ribs normal to
//! their curves and thin walls along splines.
//!
//! Split from `features-profile` so that cargo compiles the two in
//! parallel (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod f3_tests;
// A pipe's Corners, mitered or rounded (mitcad#1448).
mod pipe_corners_tests;
// A pipe whose path bends tighter than its section warns (mitcad#1497).
mod pipe_tight_bends_tests;
// A pipe along a helix whose turns lie closer than its section is refused
// at once (mitcad#1788).
mod pipe_helix_turns_tests;
// A loft's Tangent Edges, merged or kept (mitcad#2162).
mod loft_tangent_edges_tests;
// A loft's Perpendicular to Face end condition and a surface loft of
// curves with end conditions (mitcad#2345).
mod loft_perpendicular_tests;
// A rib's Direction Normal to Curves: the far side the chain offset by
// the depth (mitcad#2398).
mod rib_normal_tests;
// Thin walls along open and closed splines and chains with splines
// (mitcad#2594).
mod thin_spline_tests;
// FreeCAD 0.21's construction of growing helices (mitcad#2818).
mod freecad_0_21_helix_tests;
// A coil's flat start and end turns (mitcad#3361).
mod coil_flat_ends_tests;
// A hollow loft through two sketch profiles of one hole each (mitcad#3207).
mod loft_hollow_tests;
// Revolve, Sweep and Loft of a profile of two sketches' curves, as of one
// sketch's profile (mitcad#3447).
mod profile_curves_3447_tests;
// Sweep, Pipe, Rib, Loft, Boundary Surface and 3D-sketch paths of 10 mm
// pieces at the origin and 215 km from it (mitcad#3563).
mod far_paths_3563_tests;
// Points as a sweep's profiles at the ends of its path (mitcad#4115).
mod sweep_points_4115_tests;
// A surface loft from sketch curves, a chain of edges or a 3D sketch's
// curve to a point (mitcad#4290).
mod loft_point_4290_tests;
// Surface Loft's Reverse Edge Pairing and Tangent to Face at a chain of
// edges (mitcad#4438).
mod loft_pairing_4438_tests;
// A Sweep's, Pipe's or Loft's path that meets itself or passes closer to
// itself than the profile is wide across its pieces: a 3D sketch's chained
// loop, planar chains and a chain of edges (mitcad#5639).
mod path_meets_itself_5639_tests;
// Loft's Keep Opening between two faces of one opening each (mitcad#5928).
mod loft_keep_opening_5928_tests;
// A loft's matching points, tangency at inner sections and connection
// lines in the preview (mitcad#4669).
mod loft_matching_4669_tests;
// A surface sweep of sketch curves with a guide rail, a second rail, guide
// surfaces, a twist and a taper (mitcad#6975).
mod surface_sweep_options_6975_tests;
// Whether a coil's faces also have the names of whole faces (mitcad#7056).
mod coil_whole_names_7056_tests;
// A sweep between a straight path and one guide rail that end together at a
// wing's tip, with the reported picks (mitcad#7388).
mod sweep_shared_tip_7388_tests;
// A sweep's chained path that ends along the profile itself, in its plane
// (mitcad#7408).
mod path_on_profile_7408_tests;
// How many faces the sides of an older design's sweeps have round a closed
// path (mitcad#7741).
mod sweep_starts_7741_tests;
// A Sweep along connected curves of several sources without a Composite Curve,
// and a Coil cut back from its ends (mitcad#8169).
mod spring_paths_8169_tests;
