// SPDX-License-Identifier: MIT
//! Export Drawing Pack (mitcad#3493) for the application and `mitcad-cli
//! pack`: what a design read without a window offers a pack, its items
//! written by their single exports' commands, and the files' names
//! (`mitcad_model_api::pack_items` and the others; `reference/import-export.md`, "Export
//! Drawing Pack").

use mitcad_model_api::ApiError;

use crate::Document;

impl Document {
    pub fn pack_items(&self, request: &str) -> Result<String, ApiError> {
        mitcad_ffi_queries::pack_items(&self.0, request)
    }

    pub fn export_pack_items(&mut self, request: &str) -> Result<String, ApiError> {
        mitcad_ffi_commands::export_pack_items(&mut self.0, request)
    }
}

pub fn pack_file_names(request: &str) -> Result<String, ApiError> {
    mitcad_model_api::pack_file_names(request)
}
