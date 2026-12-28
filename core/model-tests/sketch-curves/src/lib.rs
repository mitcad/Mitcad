// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sketch
//! curves: closed splines, their points and tangent handles, rounded
//! rectangles and Sketch Fillet, the line tool's arcs, Blend Curve, conics
//! and Equation Curve.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sketch_closed_spline_783_tests;
// Insert Point on a spline (mitcad#836).
mod sketch_spline_point_836_tests;
// Rounded rectangles and Sketch Fillet on several corners (mitcad#867).
mod sketch_rounded_rectangle_867_tests;
// Sketch Fillet at corners of circular arcs (mitcad#1192).
mod sketch_fillet_arcs_1192_tests;
// The line tool's normal arcs and the Midpoint Line (mitcad#1393).
mod sketch_line_arcs_1393_tests;
// Blend Curve: a spline joining two curve ends with tangent or curvature
// continuity that stays attached (mitcad#2107).
mod sketch_blend_curve_2107_tests;
// Conic curves: ends, a shoulder point and Rho, a parameter they may
// follow, Trim keeping a conic (mitcad#2236).
mod sketch_conic_2236_tests;
// Equation Curve: formulas of the design's parameters placed as a fit
// point spline that follows them (mitcad#2237).
mod sketch_equation_curve_2237_tests;
// Remove Point on a spline, the pair of Insert Point: the spline stays
// with one point fewer (mitcad#2326).
mod sketch_spline_point_remove_2326_tests;
// Tangent handles of planar fit point splines: own tangents set while
// placing points and by dragging handles (mitcad#2627).
mod sketch_spline_tangents_2627_tests;
// A closed fit point spline crossed just past its seam: its profiles and a
// fit point dragged along a line there (mitcad#3402).
mod sketch_spline_seam_3402_tests;
// Sketch Fillet at corners of a line and an elliptical arc, a trimmed
// ellipse's chord (mitcad#3233).
mod sketch_fillet_elliptical_arc_3233_tests;
// Convert to Curve: a path of joined lines as one smooth spline, a closed
// loop still a profile, refused when a later feature uses it (mitcad#3633).
mod sketch_convert_curve_3633_tests;
// Printable Circle: an arc and two tangent flanks to a tip, its Diameter
// and Cap Angle driving (mitcad#3791).
mod sketch_printable_circle_3791_tests;
// Sketch Chamfer at several corners at once: lines or corner points, the
// first corner's dimensions driving the others by expressions, Flip
// (mitcad#3942).
mod sketch_chamfer_corners_3942_tests;
// Sketch Chamfer and Sketch Fillet keep a trimmed line's Midpoint, midpoint
// references and Equal length on its full side between the kept corners
// (mitcad#4086).
mod sketch_chamfer_midpoints_4086_tests;
// Convert to Curve's options: mixed paths, Keep Originals, Maximum Control
// Points, sharp corners and end conditions (mitcad#4133).
mod sketch_convert_curve_4133_tests;
// A stored spline the kernel cannot build: named in the recompute's
// warnings, and opened in the form the kernel builds (mitcad#4817).
mod sketch_kernel_splines_4817_tests;
// Linked Convert to Curve and Edit Convert to Curve (mitcad#4153).
mod sketch_convert_curve_4153_tests;
// Simplify Spline: a spline's points its shape does not need removed
// within a tolerance (mitcad#5550).
mod sketch_simplify_spline_5550_tests;
// Sketch Fillet on a profile with a mirrored arc: the copy stays joined
// and all four corners round, in any order or at once (mitcad#5730).
mod sketch_fillet_mirror_5730_tests;
// Sketch repair for imported outlines: messy SVG and DXF drawings cleaned
// up in one undo step, Check Sketch, the single repairs (mitcad#5835).
mod sketch_repair_5835_tests;
// Tangent and normal arcs from a point where curves meet continue the
// curve on the side they are drawn to, or the one named (mitcad#6010).
mod sketch_tangent_arc_joint_6010_tests;
// Tangent arcs from partway along a line, an arc, a circle or an ellipse:
// held on the curve and tangent there, the curve not split (mitcad#6025).
mod sketch_tangent_arc_partway_6025_tests;
// Airfoils of a sketch: drawn from their values, edited as one object,
// their named values driving a dimension elsewhere (mitcad#6184).
mod sketch_airfoil_6184_tests;
// Airfoils of a sketch from a file's text: their values, the file replaced
// and refused, the design without the file (mitcad#6186).
mod sketch_airfoil_file_6186_tests;
// Airfoils of a sketch of the five-digit, modified four-digit, 6-series and
// 6A-series families, and a change from one to another (mitcad#6187).
mod sketch_airfoil_family_6187_tests;
// Edits that take a tangent handle of a Fit Point Spline away: Remove Point
// at an end, Join Open Ends on its own two ends (mitcad#6586).
mod sketch_spline_lost_handles_6586_tests;
// An Equation Curve after a change of a parameter alone: a copy, a loop, a
// drawing, a 3D sketch and offsets take it as it is drawn now (mitcad#6210).
mod sketch_equation_curve_followed_6210_tests;
// An Equation Curve in a sketch block, by Create Block and by Finish Block:
// a plain spline that a changed parameter leaves alone and that moves with
// its instance (mitcad#6907).
mod sketch_block_equation_6907_tests;
// Cancel Block and airfoils: one of the sketch beside the block stays with
// the values it has now, one drawn while the block was open goes
// (mitcad#6910).
mod sketch_block_cancel_airfoil_6910_tests;
// An airfoil drawn in an open sketch block: Finish Block refuses it until it
// is ordinary geometry; one of the sketch beside the block stays the
// sketch's (mitcad#6909).
mod sketch_block_airfoil_6909_tests;
// Create Block and Finish Block after a change of a parameter alone: the
// block has the sketch as it is drawn now (mitcad#6905).
mod sketch_block_drawn_6905_tests;
