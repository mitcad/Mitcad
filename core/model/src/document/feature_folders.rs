// SPDX-License-Identifier: MIT
//! Folders of a component's Sketches and Construction folders in the
//! browser (mitcad#7754, GitHub mitcad/Mitcad#2070), as its Bodies folder
//! has them (mitcad#1802).
//!
//! A folder is organization only, like a name: a name kept for each sketch
//! or construction feature in it ([`DocState::feature_folders`], saved on
//! the feature's entry as `"folder"`). The sketches of a component with the
//! same folder share it, and so does its construction geometry, each kind
//! by itself; a folder nothing names any more is gone. Folders do not nest.
//! The commands are in `core/model-commands` (`feature_folders.rs`).

use std::collections::HashMap;

use super::DocState;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::FeatureUid;

/// Which of its component's Browser folders lists a feature.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FeatureFolderKind {
    /// Sketches and 3D sketches.
    Sketches,
    /// Construction geometry ([`FeatureDef::construction_feature`]).
    Construction,
}

impl FeatureFolderKind {
    /// The kind of a feature; None for one neither folder lists.
    pub fn of(def: &FeatureDef) -> Option<Self> {
        if matches!(def, FeatureDef::Sketch(_) | FeatureDef::SpatialSketch(_)) {
            Some(Self::Sketches)
        } else if def.construction_feature() {
            Some(Self::Construction)
        } else {
            None
        }
    }
}

impl DocState {
    /// The folder a sketch or construction feature is in; None for one in
    /// none, and for any other feature.
    pub fn feature_folder(&self, entry: &FeatureEntry) -> Option<&str> {
        FeatureFolderKind::of(&entry.def)?;
        self.feature_folders.get(&entry.uid).map(String::as_str)
    }

    /// The folders of the features of a copied component: a copy is in the
    /// folder of its source's name.
    pub(super) fn copy_feature_folders(
        &mut self,
        source: &DocState,
        uids: &HashMap<FeatureUid, FeatureUid>,
    ) {
        let folders: Vec<(FeatureUid, String)> = source
            .feature_folders
            .iter()
            .filter_map(|(uid, folder)| uids.get(uid).map(|copy| (*copy, folder.clone())))
            .collect();
        self.feature_folders.extend(folders);
    }
}
