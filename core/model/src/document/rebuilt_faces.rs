// SPDX-License-Identifier: MIT
//! What the previewed Rebuild Surface did (mitcad#6976;
//! `features/rebuild_surface.rs`), and how deep the previewed feature's
//! cutter goes (mitcad#7226), for their panels' readouts.

use super::Document;
use crate::kernel::{FaceRebuild, Kernel};

impl<K: Kernel> Document<K> {
    /// What became of each face the previewed Rebuild Surface was asked to
    /// rebuild; none for another feature or when the preview failed.
    pub fn preview_rebuilt_faces(&self) -> Vec<FaceRebuild> {
        let Some(preview) = self.preview.as_ref() else {
            return Vec::new();
        };
        preview
            .result
            .result(preview.uid)
            .and_then(|result| result.output.as_deref())
            .filter(|output| output.result.is_ok())
            .map(|output| output.extras.rebuilt.clone())
            .unwrap_or_default()
    }

    /// How deep the cutter of the previewed Dogbone or Mortise and Tenon
    /// goes, mm; None for another feature or when the preview failed.
    pub fn preview_cut_depth(&self) -> Option<f64> {
        let preview = self.preview.as_ref()?;
        preview
            .result
            .result(preview.uid)
            .and_then(|result| result.output.as_deref())
            .filter(|output| output.result.is_ok())
            .and_then(|output| output.extras.cut_depth)
    }
}
