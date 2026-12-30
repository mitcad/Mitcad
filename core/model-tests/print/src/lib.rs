// SPDX-License-Identifier: MIT
//! Tests of the Mitcad model through its JSON api (mitcad#777): 3D
//! printing: slicers' print settings files, purge volumes, printed fits,
//! the print library and profiles, Print Analysis and the print bed face.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod filament_appearance_tests;
mod filament_variants_tests;
mod print_bed_tests;
mod print_files_corpus;
mod print_files_tests;
mod print_fits_tests;
mod print_library_tests;
mod print_profile_tests;
mod print_tests;
mod purge_tests;
mod slicer_colour_tests;
mod slicer_presets_tests;
// Print settings that reach the slicer (mitcad#1052).
mod print_send_tests;
// The automatic orientation on the print bed (mitcad#1109).
mod print_orient_tests;
// Print plates: items with counts, plate settings, multi-plate 3MF
// (mitcad#1050).
mod print_plates_tests;
// The printers a process is for (mitcad#1216).
mod process_printers_tests;
// A library material whose file lacks its own colour (mitcad#1242).
mod library_own_colour_tests;
// model_render's overlay from Print Analysis' functions (mitcad#1488).
mod render_overlay_tests;
// Narrow gaps between bodies printed in place (mitcad#1519).
mod print_min_gap_tests;
// Filament changes at print heights: the schedule, the slicers' 3MF
// events and the print colours (mitcad#1596).
mod filament_change_tests;
// The plate an item left when place_on_plate moves it (mitcad#1595).
mod plate_moves_tests;
// A Bambu-family project in the form its loader reads: preset metadata,
// included templates, extruders and nozzle variants (mitcad#2008).
mod slicer_project_form_tests;
// The G92 E0 reset of relative extrusion and the M600 filament change
// G-code left to a printer's own system preset (mitcad#2211, mitcad#2235).
mod layer_reset_preset_tests;
// Split for the print bed: pieces that fit the printer's bed, joined by
// pins or dovetails, alike pieces counted on a plate (mitcad#2691).
mod split_for_bed_tests;
// A body's print orientation: a face or a direction, kept through option
// changes, laid so by the exports, plates and Print Analysis (mitcad#2910).
mod print_orientation_tests;
// Support Regions: support enforcers and blockers written as the slicers'
// support painting in 3MF (mitcad#4406).
mod support_regions_4406_tests;
// Faces coloured on their own as a slicer's multi-filament painting
// (mitcad#4348).
mod painted_faces_tests;
// Infill Zones: the slicers' modifier volumes, the estimate, and Use in
// Print Settings of a study's optimised infill (mitcad#6068).
mod infill_zones_6068_tests;
// Send to Slicer's Merge into One Part: the bodies as one 3MF part or one
// STL mesh, their solids joined in the export only (mitcad#5564).
mod merge_one_part_5564_tests;
// Print Appearance: the appearances' height images as relief in the 3MF and
// STL files (mitcad#6169).
mod print_appearance_6169_tests;
// A print strength study of bodies printed otherwise (mitcad#5986).
mod print_strength_bodies_tests;
// The filaments' mapping mode as the project's one text (mitcad#6656).
mod filament_map_mode_6656_tests;
// Nozzles assigned to a plate's filaments by hand: read, kept, edited and
// written for Bambu Studio (mitcad#6676).
mod nozzle_assignments_6676_tests;
// A user preset's system preset and own keys in the written project
// (mitcad#6767).
mod user_preset_parent_6767_tests;
// Print Appearance's Threads where a pattern repeats a cosmetic Thread
// feature alone (mitcad#6744).
mod print_placed_threads_6744_tests;
// Print Appearance's Threads where a pattern or mirror repeats a Thread
// feature, modelled or cosmetic, with the feature of its face
// (mitcad#6746).
mod print_repeated_threads_6746_tests;
// Print Appearance's Fillets and Chamfers where a pattern or mirror repeats
// a Fillet or Chamfer feature (mitcad#6749).
mod print_repeated_roundings_6749_tests;
// Print Appearance's Exclude on a face that a feature's own face lies flush
// with (mitcad#6871).
mod print_flush_faces_6871_tests;
// What a design's copy changes from its library item, and its reset to the
// library's values (mitcad#7111).
mod library_changes_7111_tests;
// The values a slicer reads from an object of a project, not from its
// parts (mitcad#7492), and those it keeps for the whole project
// (mitcad#7496).
mod print_object_settings_7492_tests;
// 100 % infill in a pattern that does not work at it: the warning of the
// export and of set_property (mitcad#7719).
mod full_infill_7719_tests;
