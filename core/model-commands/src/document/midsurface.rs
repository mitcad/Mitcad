// SPDX-License-Identifier: MIT
//! A Midsurface's patches with their walls' thicknesses (mitcad#2643), as
//! the feature last computed them: what analysis reads of each patch.

use super::Document;
use crate::ids::FeatureUid;
use crate::kernel::{Kernel, MidsurfacePatch};
use crate::recompute::Recomputed;

/// The patches of `uid`'s result in `result`; none when it failed or is
/// no Midsurface.
fn patches_in<S>(result: &Recomputed<S>, uid: FeatureUid) -> Vec<MidsurfacePatch> {
    result
        .result(uid)
        .filter(|r| r.status.is_ok())
        .and_then(|r| r.output.as_deref())
        .map(|o| o.midsurface.clone())
        .unwrap_or_default()
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait MidsurfaceCommands<K: Kernel> {
    /// Midsurface `uid`'s patches as last computed: each patch's faces,
    /// its wall's faces on either side and the wall's thickness (mean,
    /// least and greatest) and the patch's area.
    fn midsurface_patches(&self, uid: FeatureUid) -> Vec<MidsurfacePatch>;

    /// The previewed Midsurface's patches; none for another feature.
    fn preview_midsurface_patches(&self) -> Vec<MidsurfacePatch>;
}

impl<K: Kernel> MidsurfaceCommands<K> for Document<K> {
    fn midsurface_patches(&self, uid: FeatureUid) -> Vec<MidsurfacePatch> {
        patches_in(&self.result, uid)
    }

    fn preview_midsurface_patches(&self) -> Vec<MidsurfacePatch> {
        self.preview
            .as_ref()
            .map(|preview| patches_in(&preview.result, preview.uid))
            .unwrap_or_default()
    }
}
