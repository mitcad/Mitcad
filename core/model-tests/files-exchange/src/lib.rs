// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): Import and
//! export, faces and bodies coloured in STEP, IGES and 3MF files, and 3MF
//! files as mesh bodies.
//!
//! Split from `files` so that cargo compiles the two in parallel
//! (mitcad#2867, core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod exchange_tests;
// 3MF files as mesh bodies, a part placed twice as a component (mitcad#2156).
mod threemf_import_2156_tests;
// Faces coloured on their own in STEP and IGES files as face appearances,
// and face appearances written as the faces' colours (mitcad#2313).
mod face_colors_2313_tests;
// Faces coloured on their own written on their triangles in 3MF files
// (mitcad#2385).
mod threemf_face_colors_2385_tests;
// Bodies coloured as a whole in STEP files as the bodies' appearances, in the
// colouring pattern of the reporter's circuit board of GitHub
// mitcad/Mitcad#677 (mitcad#2423).
mod body_colors_2423_tests;
// The export's visible bodies, File › Export's Visible bodies scope for STL
// and 3MF files (mitcad#3191).
mod visible_export_3191_tests;
// Export Drawing Pack: what a design offers a pack and its items written by
// their single exports' commands (mitcad#3493).
mod drawing_pack_3493_tests;
// Export Drawing Pack: the planar faces of every design read, each written
// as Export Face as DXF… writes it (mitcad#3531).
mod drawing_pack_3531_tests;
// A sketch's curves, such as a whole-body Intersect section, written to an
// IGES file as wire geometry (mitcad#3540).
mod sketch_iges_3540_tests;
// Every body of a STEP, IGES or OBJ export written in its look as the view
// shows it, a body without an appearance in the default one (mitcad#3677).
mod body_look_colors_3677_tests;
// Print Regions' colours written to 3MF and OBJ files, a split's pieces
// each in its colour (mitcad#3837).
mod print_regions_3837_tests;
// The occurrences picked limit a body's placements in every format, as
// Export…'s Selected bodies sends them (mitcad#4107).
mod export_picked_occurrences_4107_tests;
// The visible bodies with Isolate on: only what the view shows is written
// (mitcad#4280, GitHub mitcad/Mitcad#1437).
mod visible_export_isolated_4280_tests;
// Mesh exports of large designs stopped by the memory guard between bodies,
// and STL files written as they go (mitcad#5116).
mod export_memory_5116_tests;
// import_file's to_origin: what a file brought moved to the origin by Move
// features in the import's undo step (mitcad#5435, GitHub
// mitcad/Mitcad#1744).
mod import_to_origin_5435_tests;
// Bodies packed for a manufacturing service's online quote
// (mitcad#2043).
mod quote_package_2043_tests;
// An import_file that fails after its first step leaves the user's Redo step
// and none of its own: Move to origin, Find Repeated Parts, STL and STEP
// bodies, a STEP assembly and a 3MF file (mitcad#6775).
mod import_failed_redo_6775_tests;
// A STEP assembly of many parts placed in one edit, not one for each, and an
// import after a cancelled one (mitcad#8130, cloud report 2805).
mod step_assembly_scale_8130_tests;
// The design's annotations in STEP AP242 files: every kind handed to the
// kernel as data with its picture, what is left out in words, a file's made
// the design's in the import's undo step (mitcad#7236).
mod step_annotations_7236_tests;
// Export on Save (mitcad#7241): the setting, which saves write their files
// and where, files of somebody else, failures and the application's run.
mod export_on_save_7241_tests;
