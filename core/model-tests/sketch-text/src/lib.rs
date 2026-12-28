// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): sketch
//! texts and QR codes, SVG drawings, texts moved and copied, Explode Text,
//! and sketches on cylindrical and conical faces.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sketch_text_473_tests;
// An SVG drawing with a DOCTYPE, and a file that is not XML (mitcad#1721).
mod sketch_svg_doctype_1721_tests;
// Sketches on cylindrical and conical faces: developed coordinates, profiles
// raised and sunk, Split Face, lengths on the face (mitcad#1768).
mod sketch_curved_face_1768_tests;
// Sketch texts moved and copied with Move/Copy, a text on a path refused,
// and Edit Text's position (mitcad#1911).
mod sketch_move_text_1911_tests;
// Explode Text and texts in a sketch's DXF export (mitcad#2163).
mod sketch_explode_text_2163_tests;
// The face's own edges and vertices in a sketch on a cylindrical or conical
// face, as its plane geometry (mitcad#3324).
mod sketch_curved_face_edges_3324_tests;
// Sketches on general cones and cylinders: faces of straight lines through
// one point or side by side, developed (mitcad#4290).
mod sketch_general_face_4290_tests;
// Sketches on general cones and cylinders: tapers, Emboss's offsets and
// decals on them (mitcad#4312).
mod sketch_general_face_4312_tests;
// A QR code's module size and corner as parameters from the QR Code tool
// (mitcad#4390).
mod sketch_code_numbers_4390_tests;
// A whole sketch text as one profile that follows the text (mitcad#4339).
mod whole_text_profile_4339_tests;
// Insert SVG placed by its corners: svg_info's box and preview, the
// drawing at half its size where a corner drag leaves it (mitcad#5709).
mod svg_place_5709_tests;
// Insert SVG's preview frame on an angled plane, an offset plane, a face
// and an active sub-component's XY is the new sketch's; OK is one undo
// step (mitcad#5773).
mod svg_place_5773_tests;
// Two texts of one sketch, each raised by its own Extrude: a change of one
// leaves the other's extrusion with its result (mitcad#6080).
mod text_profiles_apart_6080_tests;
// Text in the bundled single-line font: letters of lines, for engraving.
mod single_line_font_tests;
// An SVG drawing whose `use` elements refer to a group they are in, and
// the limit on what uses repeat (mitcad#6472).
mod sketch_svg_use_6472_tests;
// The Angle of a text in a frame turns the frame and the text about its
// corner, through a driving angle dimension where one holds it
// (mitcad#6990).
mod sketch_text_frame_angle_6990_tests;
