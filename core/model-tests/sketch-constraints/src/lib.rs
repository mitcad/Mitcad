// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sketch
//! constraints and dimensions: Symmetry, automatic constraints and Auto
//! Constrain, tangent and perpendicular cases, conflicts and refusals in
//! words, partly implied constraints, Show Unconstrained, driven and
//! driving dimensions, and geometry tied to linked projections.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

// Symmetry of circles and arcs whose radii are fixed (mitcad#865).
mod sketch_symmetry_865_tests;
// Constraints a drawing tool adds automatically, only when safe (mitcad#1024).
mod sketch_auto_1024_tests;
// Geometry tied to a linked projection keeps its side when the source moves
// (mitcad#1047).
mod sketch_projection_side_1047_tests;
// Tangent dimensions between circles and from a circle to a point
// (mitcad#1540).
mod sketch_tangent_dimensions_1540_tests;
// Conflicting constraints in the user's words, the blocking one named
// (mitcad#1566).
mod sketch_conflict_message_1566_tests;
// Sketch refusals as whole messages, no English word put in as a value
// (mitcad#1626).
mod sketch_whole_messages_1626_tests;
// A constraint the others imply only in part is information, not a
// redundancy warning (mitcad#1992).
mod sketch_partly_redundant_1992_tests;
// Tangent between a line and an arc whose start a midpoint, a shared end
// or a coincident holds on the line (mitcad#2006).
mod sketch_tangent_midpoint_2006_tests;
// Auto Constrain: a sketch's relations, then dimensions for what is left
// free (mitcad#2019).
mod sketch_auto_constrain_2019_tests;
// The curves and points that are not fully constrained, which Show
// Unconstrained selects (mitcad#2026).
mod sketch_unconstrained_2026_tests;
// Make Driven and Make Driving on an existing sketch dimension, named undo
// steps (mitcad#2055).
mod sketch_driven_switch_2055_tests;
// Perpendicular takes a line and a circle or arc, and two circles or arcs
// (mitcad#2114).
mod sketch_perpendicular_rounds_2114_tests;
// `sketch.add_constraint` with `check`: nothing changes, the answer says
// whether the constraint would be added (mitcad#2184).
mod sketch_constraint_check_2184_tests;
// Sketch Dimension refused by the memory guard before it started: the
// sketch stays as it was; with enough memory both arcs take a radius
// (mitcad#2437).
mod sketch_memory_refusal_2437_tests;
// Tangent dimensions to a circle's or arc's far side (mitcad#2451).
mod sketch_tangent_far_2451_tests;
// A line's or an arc's midpoint as a constraint's point, `c4:mid`
// (mitcad#3356, GitHub mitcad/Mitcad#1049).
mod sketch_midpoint_picks_3356_tests;
// Tangent between an ellipse and a circular arc (mitcad#3235).
mod sketch_ellipse_arc_tangent_3235_tests;
// An arc's sweep as a dimension, also 180 degrees and more (mitcad#3389).
mod sketch_arc_angle_3389_tests;
// Symmetry about a centre point: two points or curves a half turn apart
// (mitcad#3394, GitHub mitcad/Mitcad#1137).
mod sketch_symmetry_center_3394_tests;
// Symmetry about a centre point in a sketch converted to a 3D sketch
// (mitcad#3455).
mod sketch_symmetry_center_3d_3455_tests;
// Constraints and dimensions on Fit Point Spline tangent handles
// (mitcad#3619, cloud report #1259).
mod sketch_spline_handles_3619_tests;
// The profile curves that are not fully constrained, which Show
// Unconstrained Profile Curves selects (mitcad#3859).
mod sketch_profile_unconstrained_3859_tests;
// A conflicting sketch and a sketch whose solve failed, as Show
// Unconstrained Profile Curves reads them (mitcad#3915).
mod sketch_profile_unconstrained_solve_3915_tests;
// Perpendicular between a line and a spline, or an offset of a spline,
// at their contact (mitcad#3902, GitHub mitcad/Mitcad#1344).
mod sketch_perpendicular_spline_3902_tests;
// A tangent distance from a line that cuts the circle: the depth across
// it drives a 3-Point Arc over a chord (mitcad#3901).
mod sketch_tangent_inside_3901_tests;
// Perpendicular between a line and a spline picked at a place: the pick
// chooses the crossing and the relation keeps it (mitcad#3946).
mod sketch_perpendicular_spline_pick_3946_tests;
// A full circle's Tangent Near inside depth keeps its cap past the radius
// (mitcad#3971).
mod sketch_tangent_inside_circle_3971_tests;
// Coincident of a point and a circle, an arc or an ellipse: the point at the
// place on the curve nearest where it stood, the curve kept still
// (mitcad#4497, GitHub mitcad/Mitcad#1458).
mod sketch_coincident_round_nearest_4497_tests;
// Auto Constrain dimensions the free tangents of fit point splines
// (mitcad#4567, GitHub mitcad/Mitcad#1597).
mod sketch_auto_constrain_handles_4567_tests;
// Tangent between a line and a full ellipse, shared and free contact
// (mitcad#4623, cloud report #1819).
mod sketch_ellipse_line_tangent_4623_tests;
// An arc's length and sweep placed by Sketch Dimension on one arc by itself,
// driving and driven, across 180 degrees (mitcad#4709, GitHub
// mitcad/Mitcad#1600).
mod sketch_arc_measures_4709_tests;

// Constraints and dimensions on the control polygon segments of control
// point splines, planar and 3D (mitcad#4706, GitHub mitcad/Mitcad#1584).
mod sketch_polygon_segments_4706_tests;

// Driving angles of 0 and 180 degrees on control polygon segments, the
// segment along or against its line (mitcad#4836).
mod sketch_polygon_segments_4836_tests;

// The sketch commands refuse an entity or a dimension of the wrong kind in
// whole messages, the kind no value in them (mitcad#4840).
mod sketch_kind_messages_4840_tests;

// Midpoint on three points: the third held at the middle of the other two
// as a Symmetry about it (mitcad#5711, GitHub mitcad/Mitcad#1775).
mod sketch_midpoint_three_points_5711_tests;

// Symmetry of a line's ends about a point of an ellipse or an elliptical
// arc, its major point or a point held on it (mitcad#6371, GitHub
// mitcad/Mitcad#1898).
mod sketch_symmetry_ellipse_point_6371_tests;
// Perpendicular of a horizontal line and a fixed one parallel to it: the
// Horizontal is named, and without it the line turns (mitcad#6365).
mod sketch_perpendicular_fixed_6365_tests;

// Points on control polygon segments and at their middles, and segments on
// one line with a line or another segment (mitcad#6573, GitHub
// mitcad/Mitcad#1920).
mod sketch_polygon_segments_6573_tests;

// Equal and an angle between the handles of a Fit Point Spline's two ends
// kept when a line's end joins one of them (mitcad#6584).
mod sketch_spline_handles_6584_tests;

// An added constraint or dimension solves the sketch twice, its recompute
// included (mitcad#6627).
mod sketch_solves_counted_6627_tests;

// A Fit Point Spline handle's tip as a point, and handles with lines,
// circles and arcs (mitcad#6707, GitHub mitcad/Mitcad#1931).
mod sketch_handle_tips_6707_tests;

// Dimensions whose value is a parameter's name alone, marked in the sketch
// query (mitcad#7410).
mod sketch_parameter_links_7410_tests;

// Tangent between an arc and a spline its end is held on, inside the spline
// (mitcad#8057, GitHub mitcad/Mitcad#2119).
mod sketch_tangent_spline_shared_8057_tests;
