// SPDX-License-Identifier: MIT
//! What reads a document of the application and changes nothing, as plain
//! functions: queries, reports, analyses, the preparation of clips, solves
//! and meshes (mitcad#6633).
//!
//! The model and its api are generic over the kernel, so what calls them on
//! a `Document<OcctKernel>` compiles all it reaches. That is done in the
//! parts of `core/ffi-parts`, each once; the crates above call these
//! functions and not the api's generic ones, which an optimised build
//! compiles again wherever they are called.
//!
//! A new function of the api that reads a document gets its line in the
//! part whose code it calls, and is named here.

use mitcad_ffi_kernel::kernel::OcctKernel;
use mitcad_model::Document;
use mitcad_model_api::{ApiError, DocumentApi};

// The tables that the parts call each other through.
use mitcad_ffi_parts as _;

pub use mitcad_ffi_engine::keep_flat_patterns;
pub use mitcad_ffi_part_model::export_script;
pub use mitcad_ffi_part_queries::{
    ModelShape, analysis, analysis_clips, analysis_shape, pack_items, prepare_clips, prepare_query,
    report, run_clips, run_query, tutorial_query,
};
pub use mitcad_ffi_part_simulation::{
    prepare_flight, prepare_simulation_flight, prepare_simulation_mesh,
    prepare_simulation_mesh_estimate, prepare_simulation_solve, run_mesh_estimate,
};

/// The application's document.
pub type Model = Document<OcctKernel>;

/// [`DocumentApi::query`].
pub fn query(doc: &Model, json: &str) -> Result<String, ApiError> {
    doc.query(json)
}
