// SPDX-License-Identifier: MIT
//! Tests of the MitCad model through its JSON api (mitcad#777): The design
//! file: its summary and preview, fields a newer MitCad wrote, hostile
//! sizes, occurrence placements on opening, the design packed for a report,
//! recovered work, import notes and stopped imports.
//!
//! A test crate of its own, so that a test added here recompiles only
//! this crate (core/model-tests/README.md). Import and export, the other
//! exchange formats, and design comparison with the reporters' designs are
//! crates of their own (`files-exchange`, `files-formats`,
//! `files-designs`), so that cargo compiles them in parallel (mitcad#2867).
#![cfg(test)]

// The api's commands for the mock kernel come compiled from the support
// crate instead of being compiled again here (mitcad#2867).
use mitcad_model_tests_support as _;

mod file_tests;
mod import_notes_tests;
mod limits_tests;
// The design's summary and statistics (mitcad#1088).
mod design_properties_tests;
// Top-level fields a newer MitCad wrote (mitcad#1132).
mod unknown_fields_tests;
// Occurrence placements kept rigid and straightened on opening (mitcad#1664).
mod occurrence_placement_tests;
// The preview a design file carries for file managers (mitcad#1539).
mod design_preview_tests;
// The design packed into a zip for a report (mitcad#1795).
mod design_package_tests;
// import_file stopped inside its read by the memory guard or the user's
// cancel, in the import's own words, the design unchanged (mitcad#2032).
mod import_stopped_2032_tests;
// Recovered work keeps what its file has that this build does not read
// (mitcad#2587).
mod recovered_fields_not_read_2587_tests;
// The conversation saved with a single-file design (mitcad#3289).
mod design_conversation_3289_tests;
// Two occurrences of a component saved with one number (mitcad#6555).
mod occurrence_numbers_6555_tests;
