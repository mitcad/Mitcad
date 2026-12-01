// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): The general
//! sketch: entities, constraints, dimensions, patterns, offsets, text, the
//! sketch's axes, inactive constraints, one solve per edit, and copy and paste.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

mod sketch_axes_tests;
mod sketch_clipboard_tests;
mod sketch_closed_spline_783_tests;
mod sketch_inactive_tests;
mod sketch_p34_tests;
mod sketch_points_tests;
mod sketch_solve_once_tests;
mod sketch_tests;
mod sketch_text_473_tests;
// Redefine Sketch Plane (mitcad#787).
mod sketch_plane_tests;
// Insert Point on a spline (mitcad#836).
mod sketch_spline_point_836_tests;
// A selection dragged together (mitcad#837).
mod sketch_drag_selection_837_tests;
// Rounded rectangles and Sketch Fillet on several corners (mitcad#867).
mod sketch_rounded_rectangle_867_tests;
// Scaling a sketch, and the first dimension that scales it (mitcad#860).
mod sketch_scale_860_tests;
// Symmetry of circles and arcs whose radii are fixed (mitcad#865).
mod sketch_symmetry_865_tests;
// Mirror over a construction diagonal and about the sketch axes (mitcad#876).
mod sketch_mirror_876_tests;
// Offsets' tangent corners where their curves touch (mitcad#890).
mod sketch_offset_tangent_corners_890_tests;
// Constraints a drawing tool adds automatically, only when safe (mitcad#1024).
mod sketch_auto_1024_tests;
// Geometry tied to a linked projection keeps its side when the source moves
// (mitcad#1047).
mod sketch_projection_side_1047_tests;
// A new sketch on the XZ origin plane is seen from the front; existing
// sketches keep their frames (mitcad#1060).
mod sketch_xz_front_1060_tests;
// Sketch Fillet at corners of circular arcs (mitcad#1192).
mod sketch_fillet_arcs_1192_tests;
// Offsets leave out the curves that vanish at their distance and trim the
// overlaps on the source's side (mitcad#1234).
mod sketch_offset_vanishing_1234_tests;
// Offsets that fall into several outlines, lines that run on along each
// other across a closed notch, and offsets of offsets made again with
// them (mitcad#1244).
mod sketch_offset_outlines_1244_tests;
// Offsets of open chains that fall into parts, arcs on one circle across a
// closed notch, tapered waists whose walls' offsets cross, and lobes too
// small for the distance (mitcad#1246).
mod sketch_offset_open_parts_1246_tests;
// Existing points as the drawing tools' point inputs, how ids are numbered,
// and the profiles of one sketch (mitcad#1269).
mod sketch_point_ids_1269_tests;
// The pieces of an arc trimmed in the middle keep one radius (mitcad#1314).
mod sketch_trim_arc_1314_tests;
// The line tool's normal arcs and the Midpoint Line (mitcad#1393).
mod sketch_line_arcs_1393_tests;
// Tangent dimensions between circles and from a circle to a point
// (mitcad#1540).
mod sketch_tangent_dimensions_1540_tests;
// The closed loop a double-click on a sketch curve selects (mitcad#1541).
mod sketch_loop_1541_tests;
// Move/Copy Point to Point, and Rotate about the middle that turns what
// holds the geometry to the axes (mitcad#1563).
mod sketch_move_1563_tests;
// Conflicting constraints in the user's words, the blocking one named
// (mitcad#1566).
mod sketch_conflict_message_1566_tests;
// Move/Copy holds the moved geometry where it was dropped (mitcad#1645).
mod sketch_move_hold_1645_tests;
// Sketch refusals as whole messages, no English word put in as a value
// (mitcad#1626).
mod sketch_whole_messages_1626_tests;
// The sketch query's creation order of a sketch's items (mitcad#1492).
mod sketch_order_1492_tests;
// An SVG drawing with a DOCTYPE, and the limits on its entities
// (mitcad#1721).
mod sketch_svg_doctype_1721_tests;
// The work steps that made a sketch's items (mitcad#1750).
mod sketch_steps_1750_tests;
// Trim, Convert to Unlinked Sketch Geometry and deleting the offset free an
// offset's curves from their source (mitcad#1755).
mod sketch_offset_free_1755_tests;
// A partly implied constraint kept, arcs touching their lines, line distances
// between lines that are not parallel, arcs that keep their side, and
// Offset's Corners: Round (mitcad#1774).
mod sketch_rounded_offset_1774_tests;
// Sketches on cylindrical and conical faces: developed coordinates, profiles
// raised and sunk, Split Face, lengths on the face (mitcad#1768).
mod sketch_curved_face_1768_tests;
// Point coordinates written as expressions of parameters, and the points
// at a drawing command's inputs as written (mitcad#1897).
mod sketch_expression_points_1897_tests;
// Sketch texts moved and copied with Move/Copy, a text on a path refused,
// and Edit Text's position (mitcad#1911).
mod sketch_move_text_1911_tests;
// Point coordinates written as expressions in 3D sketches, refused in words
// by a move and a scale, and held for a circular pattern's centre
// (mitcad#1912).
mod sketch_expression_points_1912_tests;
// The sketch Rectangular Pattern's second direction at any angle, a
// honeycomb of hexagons (mitcad#1969).
mod sketch_pattern_direction2_1969_tests;
// A constraint the others imply only in part is information, not a
// redundancy warning (mitcad#1992).
mod sketch_partly_redundant_1992_tests;
// Tangent between a line and an arc whose start a midpoint, a shared end
// or a coincident holds on the line (mitcad#2006).
mod sketch_tangent_midpoint_2006_tests;
// A sketch pattern's deleted copy left out, and the pattern freed by Trim,
// Extend, Sketch Fillet, Chamfer or Free Pattern (mitcad#2007).
mod sketch_pattern_free_2007_tests;
// Auto Constrain: a sketch's relations, then dimensions for what is left
// free (mitcad#2019).
mod sketch_auto_constrain_2019_tests;
// The curves and points that are not fully constrained, which Show
// Unconstrained selects (mitcad#2026).
mod sketch_unconstrained_2026_tests;
// Make Driven and Make Driving on an existing sketch dimension, named undo
// steps (mitcad#2055).
mod sketch_driven_switch_2055_tests;
// Blend Curve: a spline joining two curve ends with tangent or curvature
// continuity that stays attached (mitcad#2107).
mod sketch_blend_curve_2107_tests;
// Sketch Scale: selected points, curves and texts scaled about a point,
// their dimensions scaled or kept, Create Copy (mitcad#2109).
mod sketch_scale_selection_2109_tests;

// Perpendicular takes a line and a circle or arc, and two circles or arcs
// (mitcad#2114).
mod sketch_perpendicular_rounds_2114_tests;
// The last copy of a sketch pattern deleted takes its pattern and its
// parameters; a saved emptied record goes with the next edit (mitcad#2058).
mod sketch_pattern_last_copy_2058_tests;
// Explode Text and texts in a sketch's DXF export (mitcad#2163).
mod sketch_explode_text_2163_tests;
// Extend to Meet: two lines or a line and an arc brought to one shared
// corner point (mitcad#2178).
mod sketch_extend_to_meet_2178_tests;
// `sketch.add_constraint` with `check`: nothing changes, the answer says
// whether the constraint would be added (mitcad#2184).
mod sketch_constraint_check_2184_tests;
// Insert Points: a file's x y coordinates as one spline or as points, an
// airfoil at its chord and angle of attack (mitcad#2232).
mod sketch_import_points_2232_tests;
// Conic curves: ends, a shoulder point and Rho, a parameter they may
// follow, Trim keeping a conic (mitcad#2236).
mod sketch_conic_2236_tests;
// Equation Curve: formulas of the design's parameters placed as a fit
// point spline that follows them (mitcad#2237).
mod sketch_equation_curve_2237_tests;
// Points held on derived offsets of splines and ellipses: on their curves,
// at their ends and on their round corners (mitcad#2278).
mod sketch_offset_points_2278_tests;
// Remove Point on a spline, the pair of Insert Point: the spline stays
// with one point fewer (mitcad#2326).
mod sketch_spline_point_remove_2326_tests;
// Sketch Dimension refused by the memory guard before it started: the
// sketch stays as it was; with enough memory both arcs take a radius
// (mitcad#2437).
mod sketch_memory_refusal_2437_tests;
// Tangent dimensions to a circle's or arc's far side (mitcad#2451).
mod sketch_tangent_far_2451_tests;
// Placed dimension values move with geometry a selection drag or
// Move/Copy translates together (mitcad#2580).
mod sketch_dimension_text_move_2580_tests;
// Placed dimension values turn with geometry Move/Copy's Rotate turns
// (mitcad#2586).
mod sketch_dimension_text_rotate_2586_tests;
// Tangent handles of planar fit point splines: own tangents set while
// placing points and by dragging handles (mitcad#2627).
mod sketch_spline_tangents_2627_tests;
// The sketch Circular Pattern's Flip, Symmetric and radial rows
// (mitcad#2693).
mod sketch_circular_pattern_2693_tests;
