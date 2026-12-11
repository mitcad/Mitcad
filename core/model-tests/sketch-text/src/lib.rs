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
// An SVG drawing with a DOCTYPE, and the limits on its entities
// (mitcad#1721).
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
