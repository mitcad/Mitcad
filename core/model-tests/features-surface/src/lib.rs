// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): surface
//! modelling, Boundary Surface's guides, Midsurface, Panelize, Fill Cavity,
//! Press Pull, Split Body keeping pieces and Cell Grid.
//!
//! Split from `features-solid` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod surface_modelling_tests;
// Fill Cavity: a closed pocket filled up to a plane (mitcad#1818).
mod fill_cavity_tests;
// Press Pull continued Straight or Along the walls, tapered (mitcad#1850).
mod press_pull_tests;
// Panelize: a body's faces split off as panels, step by step (mitcad#2005).
mod panelize_tests;
// Cell Grid: sketch profiles filled with cells cut from bodies (mitcad#2238).
mod cell_grid_tests;
// Split Body keeping only some pieces (mitcad#2504).
mod split_body_keep_tests;
// Boundary Surface's Fill a Loop through guide curves (mitcad#2526).
mod boundary_guides_tests;
// Midsurface: the mid-surface of a thin-walled solid (mitcad#2643).
mod midsurface_tests;
// Portions of sketch curves and profiles assembled across sketches
// (mitcad#3212).
mod curve_portions_3212_tests;
// Split Body's Separate Pieces: the picked solids and sheets of a body kept
// without a splitting tool (mitcad#3208).
mod keep_pieces_tests;
// Panelize's Sheet Parts: each panel a sheet part in the sheet list
// (mitcad#3337).
mod panelize_sheet_tests;
// Profiles of curves and Boundary Surface loops of 10 mm curves 200 km from
// the origin, joined by their size (mitcad#3581).
mod far_curve_loops_3581_tests;
// Extend by a negative distance (a setback) and up to an object
// (mitcad#3666).
mod extend_setback_to_3666_tests;
// Thicken hides the surface bodies it thickens (mitcad#3730).
mod thicken_hides_surface_3730_tests;
// Split Body by a single plane keeps its pieces' ids across large size
// edits (mitcad#3846).
mod split_body_sides_3846_tests;
// Boundary Surface's Network through the curves of Blend Curves and other
// curve features (mitcad#3909).
mod boundary_network_feature_curves_3909_tests;
// Boundary Surface's Network meeting faces along its outer curves with G1
// or G2 (mitcad#4571).
mod boundary_network_continuity_4571_tests;
// Boundary Surface's Fill a Loop through the curves of Blend Curves and
// other curve features, as boundary curves and guides (mitcad#4714).
mod boundary_loop_feature_curves_4714_tests;
// Surface Extrude, Surface Revolve and Surface Loft of a curve feature's
// curve (mitcad#5021).
mod curve_feature_sheets_5021_tests;
// Trim and Split Face by a curve feature's curve on the surface
// (mitcad#5358).
mod curve_feature_cut_5358_tests;
// Flatten: faces laid flat as one net (mitcad#6260).
mod flatten_6260_tests;
// Tapers on surface extrusions of curves (mitcad#6980).
mod curve_tapers_6980_tests;
// Boundary Surface leaving a plane at right angles along curves in it
// (mitcad#6981).
mod boundary_normal_plane_6981_tests;
// Rebuild Surface: faces with fewer control points (mitcad#6976).
mod rebuild_surface_6976_tests;
// Living Hinge: staggered slits cut through a flat plate (mitcad#7214).
mod living_hinge_tests;
