// SPDX-License-Identifier: MIT
//! Kerf Cuts features in the document (mitcad/Mitcad#964; `features/kerf_cuts.rs`):
//! the layout their last evaluation found ([`Document::kerf_cuts_output`],
//! the previewed one's [`Document::preview_kerf_cuts`]).

use std::sync::Arc;

use super::Document;
use crate::features::KerfCutsOutput;
use crate::ids::FeatureUid;
use crate::kernel::Kernel;

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait KerfCutsCommands<K: Kernel> {
    /// What the last evaluation of the Kerf Cuts feature `uid` found: its layout
    /// and the board, also when its cut failed. None when it was not
    /// evaluated (suppressed, after the marker) or failed before its
    /// layout.
    fn kerf_cuts_output(&self, uid: FeatureUid) -> Option<Arc<KerfCutsOutput>>;

    /// [`Self::kerf_cuts_output`] of the previewed feature (a previewed
    /// `add_feature` or `edit_feature` of a Kerf Cuts feature): its panel's result
    /// line.
    fn preview_kerf_cuts(&self) -> Option<Arc<KerfCutsOutput>>;
}

impl<K: Kernel> KerfCutsCommands<K> for Document<K> {
    fn kerf_cuts_output(&self, uid: FeatureUid) -> Option<Arc<KerfCutsOutput>> {
        self.feature_result(uid)?
            .output
            .as_deref()?
            .extras
            .kerf_cuts
            .clone()
    }

    fn preview_kerf_cuts(&self) -> Option<Arc<KerfCutsOutput>> {
        let preview = self.preview.as_ref()?;
        preview
            .result
            .result(preview.uid)?
            .output
            .as_deref()?
            .extras
            .kerf_cuts
            .clone()
    }
}
