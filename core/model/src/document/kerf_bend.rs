// SPDX-License-Identifier: MIT
//! Kerf Bends in the document (mitcad/Mitcad#964; `features/kerf_bend.rs`):
//! the layout their last evaluation found ([`Document::kerf_bend_output`],
//! the previewed one's [`Document::preview_kerf_bend`]).

use std::sync::Arc;

use super::Document;
use crate::features::KerfBendOutput;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// What the last evaluation of the Kerf Bend `uid` found: its layout
    /// and the board, also when its cut failed. None when it was not
    /// evaluated (suppressed, after the marker) or failed before its
    /// layout.
    pub fn kerf_bend_output(&self, uid: FeatureUid) -> Option<Arc<KerfBendOutput>> {
        self.feature_result(uid)?
            .output
            .as_deref()?
            .kerf_bend
            .clone()
    }

    /// [`Self::kerf_bend_output`] of the previewed feature (a previewed
    /// `add_feature` or `edit_feature` of a Kerf Bend): its panel's result
    /// line.
    pub fn preview_kerf_bend(&self) -> Option<Arc<KerfBendOutput>> {
        let preview = self.preview.as_ref()?;
        preview
            .result
            .result(preview.uid)?
            .output
            .as_deref()?
            .kerf_bend
            .clone()
    }
}
