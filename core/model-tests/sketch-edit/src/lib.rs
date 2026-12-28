// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): editing
//! sketches: copy and paste, selections dragged, Sketch Scale, Mirror,
//! Trim, Move/Copy, Extend to Meet, and placed dimension values that move
//! and turn with their geometry.
//!
//! Split from `sketch` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod sketch_clipboard_tests;
// A selection dragged together (mitcad#837).
mod sketch_drag_selection_837_tests;
// Scaling a sketch, and the first dimension that scales it (mitcad#860).
mod sketch_scale_860_tests;
// Mirror over a construction diagonal and about the sketch axes (mitcad#876).
mod sketch_mirror_876_tests;
// The pieces of an arc trimmed in the middle keep one radius (mitcad#1314).
mod sketch_trim_arc_1314_tests;
// Move/Copy Point to Point, and Rotate about the middle that turns what
// holds the geometry to the axes (mitcad#1563).
mod sketch_move_1563_tests;
// Move/Copy holds the moved geometry where it was dropped (mitcad#1645).
mod sketch_move_hold_1645_tests;
// Sketch Scale: selected points, curves and texts scaled about a point,
// their dimensions scaled or kept, Create Copy (mitcad#2109).
mod sketch_scale_selection_2109_tests;
// Extend to Meet: two lines or a line and an arc brought to one shared
// corner point (mitcad#2178).
mod sketch_extend_to_meet_2178_tests;
// Placed dimension values move with geometry a selection drag or
// Move/Copy translates together (mitcad#2580).
mod sketch_dimension_text_move_2580_tests;
// Placed dimension values turn with geometry Move/Copy's Rotate turns
// (mitcad#2586).
mod sketch_dimension_text_rotate_2586_tests;
// Sketch Scale's Angle: the selection scaled and turned about the same
// point in one edit, its directional constraints by the rotation rules
// (mitcad#2811).
mod sketch_scale_rotate_2811_tests;
// Trim of a circle's cap cut off by a chord held on it, after a parameter
// change, and its undo (mitcad#2788).
mod sketch_trim_cap_2788_tests;
// A linear diameter's placed value follows its span, from the circle's
// centre to its mirror image across the centre line (mitcad#2999).
mod sketch_linear_diameter_text_2999_tests;
// Mirror holds each point's symmetry once; Auto Fix rewrites what it wrote
// before (mitcad#3491).
mod sketch_mirror_3491_tests;
// Cancel Block and the sketch beside the block: a line trimmed meanwhile
// stays, a text made meanwhile goes (mitcad#6914).
mod sketch_block_cancel_6914_tests;
// What is made in an open block after the sketch's newest curve or text was
// deleted is the block's (mitcad#6922).
mod sketch_block_numbers_6922_tests;
// Finish and Cancel Block and the edits of the sketch beside the block: the
// pieces of a trimmed line stay the sketch's, a pattern made meanwhile goes
// (mitcad#6916).
mod sketch_block_beside_6916_tests;
// Finish Block and what the sketch computes: no pattern or offset is left on
// the block's geometry, a fillet beside the block stays the sketch's
// (mitcad#6919).
mod sketch_block_records_6919_tests;
// Create Block and what the sketch computes: no pattern or offset is left on
// the curves that went into the block (mitcad#6921).
mod sketch_block_create_6921_tests;
// Create Block while another block is open in place: an instance of the
// sketch's curves beside it stays the sketch's, whole (mitcad#6928).
mod sketch_block_instance_6928_tests;
