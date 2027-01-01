// SPDX-License-Identifier: MIT
//! What changes a document of the application or evaluates its features, as
//! plain functions: commands, previews, scripts, exports with a check of
//! their files, designs read from their files (mitcad#6633).
//!
//! They are compiled in the parts of `core/ffi-parts`, for the reason that
//! `mitcad-ffi-queries` gives; the two crates stand side by side. A new
//! function of the api that runs a command, or of the model that evaluates
//! features, gets its line in the part whose code it calls, and is named
//! here.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::Document;
use mitcad_model_api::{ApiError, DocumentApi};

// The tables that the parts call each other through.
use mitcad_ffi_parts as _;

pub use mitcad_ffi_engine::{
    duplicate_file, from_json, from_json_at, from_json_in, load_design, load_version,
    run_rolled_back, save_file_drawing_preview,
};
pub use mitcad_ffi_part_assembly::{
    OutputCheck, begin_edit_in_place, export_urdf_checked, finish_edit_in_place,
    hole_frame_problems, in_place_target,
};
pub use mitcad_ffi_part_drawing::{
    export_drawing_checked, prepare_export_on_save, run_export_on_save,
};
pub use mitcad_ffi_part_model::{
    command_with_print_reader, export_pack_items, run_script, run_script_steps, script_round_trip,
};
pub use mitcad_ffi_part_simulation::{prepare_simulation_range, run_simulation_range};

/// The application's document.
pub type Model = Document<OcctKernel>;

/// [`DocumentApi::command`].
pub fn command(doc: &mut Model, json: &str) -> Result<String, ApiError> {
    doc.command(json)
}

/// [`DocumentApi::preview`].
pub fn preview(doc: &mut Model, json: &str) -> Result<String, ApiError> {
    doc.preview(json)
}
