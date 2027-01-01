// SPDX-License-Identifier: MIT
//! Reordering a component's folders in the browser (mitcad#8211): those of
//! the components placed in it, and of its Bodies, Sketches and Construction
//! folders. The design keeps the order (`document/folder_order.rs` of the
//! model). Nothing in a folder changes its place, and nothing is recomputed.

use super::{Document, ModelError, invalid};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;
#[allow(unused_imports)]
use crate::ops::*;
use mitcad_model::{FeatureFolderKind, FolderListKind};

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait FolderOrderCommands<K: Kernel> {
    /// The folders of one of a component's lists, in the browser's order.
    fn browser_folders(&self, component: ComponentUid, kind: FolderListKind) -> Vec<String>;

    /// Moves folders of one list to `index` among the list's folders
    /// (counted without them), in the order given: one undo step (`Reorder
    /// Frame`, `Reorder 2 Folders`) that recomputes nothing, none when the
    /// design keeps that order already. Refused: a folder the list does not
    /// have, an index past the end and, for the folders of its components, a
    /// component linked from another file.
    fn reorder_folders(
        &mut self,
        component: ComponentUid,
        kind: FolderListKind,
        moved: &[String],
        index: usize,
    ) -> Result<(), ModelError>;
}

impl<K: Kernel> FolderOrderCommands<K> for Document<K> {
    fn browser_folders(&self, component: ComponentUid, kind: FolderListKind) -> Vec<String> {
        match kind {
            FolderListKind::Components => self.occurrence_folders(component),
            FolderListKind::Bodies => self.body_folders(component),
            FolderListKind::Sketches => {
                self.feature_folders(component, FeatureFolderKind::Sketches)
            }
            FolderListKind::Construction => {
                self.feature_folders(component, FeatureFolderKind::Construction)
            }
        }
    }

    fn reorder_folders(
        &mut self,
        component: ComponentUid,
        kind: FolderListKind,
        moved: &[String],
        index: usize,
    ) -> Result<(), ModelError> {
        if kind == FolderListKind::Components {
            self.state.editable(component)?;
        }
        let owner = self.state.assembly.name(component);
        let mut order = self.browser_folders(component, kind);
        let count = order.len();
        let mut moving: Vec<String> = Vec::new();
        for folder in moved {
            let folder = folder.trim();
            if !order.iter().any(|f| f == folder) {
                let what = match kind {
                    FolderListKind::Components => "components",
                    FolderListKind::Bodies => "bodies",
                    FolderListKind::Sketches => "sketches",
                    FolderListKind::Construction => "construction geometry",
                };
                return Err(invalid(format!(
                    "{owner} has no folder {folder} among its {what}"
                )));
            }
            if !moving.iter().any(|f| f == folder) {
                moving.push(folder.to_owned());
            }
        }
        let label = match moving.as_slice() {
            [] => return Ok(()),
            [one] => format!("Reorder {one}"),
            several => format!("Reorder {} Folders", several.len()),
        };
        order.retain(|folder| !moving.contains(folder));
        if index > order.len() {
            return Err(invalid(format!(
                "index {index} is out of range: {owner} has {count} folders there, so the index \
                 is from 0 to {}",
                order.len()
            )));
        }
        order.splice(index..index, moving);
        // An order that is only that of the folders' first items is kept
        // too: it then stays when the items change.
        let kept = self.state.kept_folder_order(component, kind);
        if order.iter().eq(kept.iter().filter(|f| order.contains(f))) {
            return Ok(());
        }
        self.apply_with(|state| {
            state.set_folder_order(component, kind, order);
            Ok((label, (), false))
        })
    }
}
