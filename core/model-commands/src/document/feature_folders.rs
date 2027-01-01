// SPDX-License-Identifier: MIT
//! Folders of a component's Sketches folder and of its Construction folder
//! in the browser (mitcad#7754, GitHub mitcad/Mitcad#2070), as its Bodies
//! folder has them (`occurrence_folders.rs`).
//!
//! A folder is organization only: a name kept for each sketch or
//! construction feature in it (`document/feature_folders.rs` of the model).
//! A folder command is one undo step that recomputes nothing: no geometry,
//! timeline, drawing or export changes with it. An item in a construction
//! set keeps its folder and is listed in it again once out of the set.

use super::{Document, ModelError, invalid};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;
#[allow(unused_imports)]
use crate::ops::*;
use mitcad_model::FeatureFolderKind;

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait FeatureFoldersCommands<K: Kernel> {
    /// Puts a sketch or 3D sketch into a folder of its component's Sketches
    /// folder, or construction geometry into one of its Construction
    /// folder, or back into that folder itself with None: one undo step
    /// (`Move Sketch1 to Wing`, `Take Sketch1 out of its Folder`) that
    /// recomputes nothing, none when nothing changes. Refused: a feature of
    /// the other kind or of neither, an empty name.
    fn set_feature_folder(
        &mut self,
        uid: FeatureUid,
        kind: FeatureFolderKind,
        folder: Option<&str>,
    ) -> Result<(), ModelError>;

    /// The folders of a component's Sketches or Construction folder, in the
    /// order of their first features in the timeline unless they were
    /// reordered (mitcad#8211).
    fn feature_folders(&self, component: ComponentUid, kind: FeatureFolderKind) -> Vec<String>;

    /// Renames a folder of a component's Sketches or Construction folder:
    /// everything in it takes the new name, one undo step (`Rename Wing to
    /// Left Wing`) that recomputes nothing, none when the name is the same.
    /// Refused: a folder the component does not have there, an empty name,
    /// and a name another folder there has.
    fn rename_feature_folder(
        &mut self,
        component: ComponentUid,
        kind: FeatureFolderKind,
        folder: &str,
        name: &str,
    ) -> Result<(), ModelError>;
}

impl<K: Kernel> FeatureFoldersCommands<K> for Document<K> {
    fn set_feature_folder(
        &mut self,
        uid: FeatureUid,
        kind: FeatureFolderKind,
        folder: Option<&str>,
    ) -> Result<(), ModelError> {
        let folder = match folder.map(str::trim) {
            Some("") => return Err(invalid("the folder name is empty")),
            other => other.map(str::to_owned),
        };
        let position = self.state.require(uid)?;
        let entry = &self.state.features[position];
        if FeatureFolderKind::of(&entry.def) != Some(kind) {
            return Err(invalid(match kind {
                FeatureFolderKind::Sketches => format!("{} is not a sketch", entry.name),
                FeatureFolderKind::Construction => {
                    format!("{} is not construction geometry", entry.name)
                }
            }));
        }
        if self.state.feature_folder(entry) == folder.as_deref() {
            return Ok(());
        }
        let label = match &folder {
            Some(folder) => format!("Move {} to {folder}", entry.name),
            None => format!("Take {} out of its Folder", entry.name),
        };
        self.apply_with(|state| {
            match folder {
                Some(folder) => state.feature_folders.insert(uid, folder),
                None => state.feature_folders.remove(&uid),
            };
            Ok((label, (), false))
        })
    }

    fn feature_folders(&self, component: ComponentUid, kind: FeatureFolderKind) -> Vec<String> {
        let mut folders: Vec<String> = Vec::new();
        for entry in &self.state.features {
            if entry.component == component
                && FeatureFolderKind::of(&entry.def) == Some(kind)
                && let Some(folder) = self.state.feature_folder(entry)
                && !folders.iter().any(|f| f == folder)
            {
                folders.push(folder.to_owned());
            }
        }
        self.state.order_folders(component, kind.into(), folders)
    }

    fn rename_feature_folder(
        &mut self,
        component: ComponentUid,
        kind: FeatureFolderKind,
        folder: &str,
        name: &str,
    ) -> Result<(), ModelError> {
        let name = name.trim();
        if name.is_empty() {
            return Err(invalid("the folder name is empty"));
        }
        let folders = self.feature_folders(component, kind);
        let old = folder.trim();
        let owner = self.state.assembly.name(component);
        if !folders.iter().any(|f| f == old) {
            return Err(invalid(match kind {
                FeatureFolderKind::Sketches => {
                    format!("{owner} has no folder {old} among its sketches")
                }
                FeatureFolderKind::Construction => {
                    format!("{owner} has no folder {old} among its construction geometry")
                }
            }));
        }
        if name == old {
            return Ok(());
        }
        if folders.iter().any(|f| f == name) {
            return Err(invalid(match kind {
                FeatureFolderKind::Sketches => {
                    format!("{owner} already has a folder named {name} among its sketches")
                }
                FeatureFolderKind::Construction => format!(
                    "{owner} already has a folder named {name} among its construction geometry"
                ),
            }));
        }
        let members: Vec<FeatureUid> = self
            .state
            .features
            .iter()
            .filter(|entry| {
                entry.component == component
                    && FeatureFolderKind::of(&entry.def) == Some(kind)
                    && self.state.feature_folder(entry) == Some(old)
            })
            .map(|entry| entry.uid)
            .collect();
        let label = format!("Rename {old} to {name}");
        let name = name.to_owned();
        self.apply_with(|state| {
            for uid in members {
                state.feature_folders.insert(uid, name.clone());
            }
            state.rename_kept_folder(component, kind.into(), old, &name);
            Ok((label, (), false))
        })
    }
}
