// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): holes
//! (clearance holes by screw size, press-fit holes, print shapes, nut
//! pockets and inserts, print bridging) and threads (their fit, Auto Fix,
//! mirrored and patterned taps and threads).
//!
//! Split from `features-profile` so that cargo compiles the two in
//! parallel (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod hole_size_tests;
// A thread's fit to its face and the wall behind it (mitcad#1262).
mod thread_fit_tests;
// Press-fit holes for printed parts: hex, square, crush ribs (mitcad#1517).
mod press_fit_hole_tests;
// Print shapes of holes printed lying: teardrop, flat roof (mitcad#1515).
mod print_shape_hole_tests;
// Auto Fix of a thread's face that does not fit it (mitcad#1632).
mod thread_autofix_tests;
// Nut pockets and heat-set insert holes for printed parts (mitcad#1518).
mod nut_pocket_insert_tests;
// Print bridging of counterbores that open toward the bed (mitcad#1516).
mod print_bridging_tests;
// Cosmetic taps of a tapped hole's mirrored and patterned copies
// (mitcad#2501).
mod mirrored_tap_tests;
// A mirrored or patterned cosmetic Thread feature keeps its thread
// (mitcad#2537).
mod mirrored_thread_tests;
// A tapped hole's thread depth and a modelled thread's fade (mitcad#3136).
mod thread_fade_tests;
// Thread undercuts from the public tables (mitcad#3137).
mod thread_undercut_tests;
// The fine pitches of optics in the ISO metric table (mitcad#3869).
mod optics_fine_thread_tests;
// M36x1 in the ISO metric table and large fine-pitch custom threads (mitcad#3908).
mod large_fine_thread_tests;
// Blind rivet nut holes and the grip of a tube's wall (mitcad#4346).
mod rivet_nut_hole_tests;
// A custom thread's basis, designation and class (mitcad#4503).
mod custom_thread_basis_tests;
// Thread libraries of one's own in My library and This project
// (mitcad#4520).
mod thread_library_tests;
// Holes on every point of their sketch, and the placement sketch of holes
// clicked on one face (mitcad#4777).
mod hole_placement_sketch_4777_tests;
// A hole's number of holes in the `feature` query (mitcad#4873).
mod hole_count_4873_tests;
// The mirrored and patterned copies of a partial cosmetic taper pipe
// thread keep its span on its cone (mitcad#5546).
mod taper_thread_copies_5546_tests;
// The mirrored and patterned copies of a cosmetic taper pipe thread over
// the whole face are listed with its span on their cones (mitcad#5554).
mod taper_thread_whole_copies_5554_tests;
// Holes of a sketch's points started on a picked face or plane
// (mitcad#6134).
mod hole_start_object_6134_tests;
// ISO 7-1's parallel internal pipe thread Rp (mitcad#6297).
mod parallel_pipe_thread_6297_tests;
// Thread Location on a straight thread, over the whole face and on part of
// it (mitcad#6672).
mod thread_location_6672_tests;
// NPT's sizes 14 OD to 24 OD (mitcad#6754).
mod npt_od_sizes_6754_tests;
// The finer ISO metric pitches of ISO 261's clause 5.4 (mitcad#7006).
mod clause_5_4_threads_7006_tests;
// Threads in bodies that later features moved and scaled (mitcad#7249).
mod threads_in_moved_bodies_7249_tests;
// A modelled custom thread that gives its profile's diameters
// (mitcad#7288).
mod explicit_profile_threads_7288_tests;
