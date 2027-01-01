// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): Sketch
//! geometry from elsewhere and kept regular: regular polygons, equal
//! spacing, driven references, dimension names, projections and their
//! offsets, Convert to Unlinked Sketch Geometry, assembly constraints, section
//! curves and selected profile areas.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod constraint_tests;
mod convert_projected_tests;
mod dimension_names_tests;
mod driven_references_tests;
mod equal_spacing_tests;
mod profile_selection_tests;
mod projected_offset_tests;
mod projection_tests;
mod regular_polygon_tests;
mod section_curve_tests;
// Project of another sketch's curves and points (mitcad#904).
mod face_bounded_profiles_tests;
mod sketch_projection_tests;
// Driven dimensions used by their own sketch's dimensions (mitcad#1116).
mod sketch_driven_uses_tests;
// Project of a curved face: its outline seen along the sketch's normal
// (mitcad#1265).
mod face_outline_tests;
// Project Again of a projection that stopped following its source
// (mitcad#1303).
mod project_again_tests;
// A dimension's value that uses its own parameter keeps that parameter as
// a user parameter (mitcad#1535).
mod own_parameter_tests;
// A 3D sketch dimension's value that uses its own parameter keeps that
// parameter as a user parameter, as a planar one does (mitcad#1535).
mod sketch3d_own_parameter_tests;
// Remove Name: a parameter's automatic name back (mitcad#1577).
mod remove_name_tests;
// A linked projection whose source edge was merged with, or split from,
// edges on the same curve (mitcad#1784).
mod projection_successor_tests;
// Letters of a text on a path picked where they overlapped, found again
// when the text moves them apart; a letter whose outline does not close
// (mitcad#1993).
mod text_profiles_1993_tests;
// A sketch on a planar face starts with the face's outline, and Convert to
// Sketch Geometry takes a profile (mitcad#2051).
mod face_outline_on_create_tests;
// A sketch pattern's spacing or angle that uses a driven dimension of its
// own sketch, solved after it like a driving dimension (mitcad#2057).
mod pattern_driven_uses_2057_tests;
// The face's own edges and the outline a sketch got when it was made do
// not split an area the sketch's own curves close (mitcad#2197).
mod own_area_profiles_2197_tests;
// A 3D sketch created on a planar face keeps the frame it was placed with
// when the face leans the other way (mitcad#2465).
mod spatial_face_frame_2465_tests;
// Circles of the automatic face outline chosen to bound profiles: holes in
// an inset of the outline (mitcad#2551).
mod profile_boundary_2551_tests;
// Project with the Construction mode on: guides that bound no profile
// (mitcad#2786).
mod project_construction_2786_tests;
// A circle drawn inside a face is the outline set of a sketch made on it
// with its outline, not a hole of the face's leftover (mitcad#2903).
mod outline_set_face_2903_tests;
// An offset outward around the automatic face outline gives a band that is
// a profile of its own, a wall round the block when extruded (mitcad#3184).
mod offset_band_3184_tests;
// A placed radius made a diameter and back, what uses its parameter kept
// at its scale (mitcad#3213).
mod size_switch_3213_tests;
// Construction planes, axes and points projected into and intersected with
// a later sketch's plane, linked and unlinked (mitcad#3238).
mod datum_references_3238_tests;
// Sketch text whose font draws letters as overlapping strokes: whole
// letters with their counters, and references to the pieces the strokes
// cut (mitcad#3465).
mod text_strokes_3465_tests;
// Project far from the sketch's origin: a bore's rectangle, edges picked
// one at a time, a repeat and a linked outline as near it (mitcad#3422).
mod far_projection_3422_tests;
// The other paths that share Project's tolerance, far from the sketch's
// origin and near it: Intersection Curves, Intersect, the automatic face
// outline, Project Again, snaps' and dimensions' body references and an
// earlier sketch's curves (mitcad#3555).
mod far_projection_paths_3555_tests;
// A drawn line held by a Coincident at a linked projection's end offsets
// with the projected curve as one chain (mitcad#3832, GitHub
// mitcad/Mitcad#1336).
mod offset_coincident_3832_tests;
// A circle tangent inside an ellipse off its axes: two profiles that
// extrude each by itself and keep their references when reopened
// (mitcad#3744).
mod ellipse_contact_profiles_3744_tests;
// Pieces of a ring picked on a face sketch stay in the ring when the face
// gets shorter, never in the face's leftover (mitcad#4410).
mod shorter_face_profiles_4410_tests;
// A joint on an arc of a circle that a shortened face cut otherwise takes
// the circle; Auto Fix of a piece found as the drawn area it lies in
// (mitcad#4490).
mod circle_tie_and_pieces_4490_tests;
// A fillet on an edge a sketch change left tied between two arcs takes
// the arc nearest to where its edge was (mitcad#4547).
mod tied_arc_fillet_4547_tests;
// Project Sketch Again: a master sketch of a parent component projected
// whole into its children brought up to date, or another earlier sketch in
// its place, in one undo step (mitcad#4678, GitHub mitcad/Mitcad#1615).
mod whole_sketch_again_4678_tests;
// Project of a whole body: one record that follows the body where it is
// placed (mitcad#8213).
mod project_body_8213_tests;
