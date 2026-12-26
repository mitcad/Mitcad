// SPDX-License-Identifier: MIT
//! The command line tool's saves (mitcad#5009): a design without a preview
//! gets one drawn by the model's software renderer before it is written
//! (`mitcad_model::Document::save_file_drawing_preview`), so that file
//! managers show a thumbnail of a design `mitcad-cli` saved first.

use std::path::Path;

use mitcad_model_api::ApiError;

use crate::ffi::PreviewedSave;
use crate::{Document, design_format};

impl Document {
    pub(crate) fn save_design_drawing_preview(
        &mut self,
        path: &str,
        format: &str,
    ) -> Result<PreviewedSave, ApiError> {
        let format = design_format(format)?;
        let saved =
            mitcad_ffi_commands::save_file_drawing_preview(&mut self.0, Path::new(path), format)
                .map_err(|e| ApiError(e.to_string()))?;
        Ok(PreviewedSave {
            text: saved.text,
            warning: saved.warning.unwrap_or_default(),
        })
    }
}
