// SPDX-License-Identifier: MIT
//! The order of a component's folders in the browser (mitcad#8211).
//!
//! A folder is only a name on the items in it, and the browser lists the
//! folders of a list in the order of their first items. Once the user
//! reorders them, the design keeps their order here
//! ([`DocState::folder_order`], the design file's `folder_order`), by
//! component and kind of list: the folders it names come first, in that
//! order, then the others in the order of their first items. A design whose
//! folders were never reordered keeps nothing.
//!
//! The command is in `core/model-commands` (`folder_order.rs`).

use std::collections::{BTreeMap, BTreeSet};

use serde::{Deserialize, Serialize};

use super::{DocState, FeatureFolderKind};
use crate::ids::{BodyUid, ComponentUid};

/// Which of a component's lists in the browser a folder is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum FolderListKind {
    /// The components placed in it.
    Components,
    /// Its Bodies folder.
    Bodies,
    /// Its Sketches folder.
    Sketches,
    /// Its Construction folder.
    Construction,
}

impl From<FeatureFolderKind> for FolderListKind {
    fn from(kind: FeatureFolderKind) -> Self {
        match kind {
            FeatureFolderKind::Sketches => Self::Sketches,
            FeatureFolderKind::Construction => Self::Construction,
        }
    }
}

/// The folders in the order given to them, by component and list; only lists
/// that were reordered.
pub type FolderOrder = BTreeMap<ComponentUid, BTreeMap<FolderListKind, Vec<String>>>;

impl DocState {
    /// The order kept for the folders of a list; empty when they were never
    /// reordered. It may name folders the list does not show now (their
    /// items come after the timeline marker).
    pub fn kept_folder_order(&self, component: ComponentUid, kind: FolderListKind) -> &[String] {
        self.folder_order
            .get(&component)
            .and_then(|lists| lists.get(&kind))
            .map_or(&[], Vec::as_slice)
    }

    /// The folders of a list, given in the order of their first items, in
    /// the browser's order.
    pub fn order_folders(
        &self,
        component: ComponentUid,
        kind: FolderListKind,
        found: Vec<String>,
    ) -> Vec<String> {
        let kept = self.kept_folder_order(component, kind);
        if kept.is_empty() {
            return found;
        }
        let mut folders: Vec<String> = kept
            .iter()
            .filter(|folder| found.contains(folder))
            .cloned()
            .collect();
        folders.extend(found.into_iter().filter(|folder| !kept.contains(folder)));
        folders
    }

    /// Keeps `order`, all the folders a list shows, as their order. Folders
    /// kept that the list does not show now stay in their places.
    pub fn set_folder_order(
        &mut self,
        component: ComponentUid,
        kind: FolderListKind,
        order: Vec<String>,
    ) {
        let shown: BTreeSet<String> = order.iter().cloned().collect();
        let mut next = order.into_iter();
        let mut all: Vec<String> = self
            .kept_folder_order(component, kind)
            .iter()
            .filter_map(|folder| {
                if shown.contains(folder) {
                    next.next()
                } else {
                    Some(folder.clone())
                }
            })
            .collect();
        all.extend(next);
        self.folder_order
            .entry(component)
            .or_default()
            .insert(kind, all);
    }

    /// A renamed folder keeps its place.
    pub fn rename_kept_folder(
        &mut self,
        component: ComponentUid,
        kind: FolderListKind,
        old: &str,
        new: &str,
    ) {
        let Some(kept) = self
            .folder_order
            .get_mut(&component)
            .and_then(|lists| lists.get_mut(&kind))
        else {
            return;
        };
        if kept.iter().any(|folder| folder == old) {
            kept.retain(|folder| folder != new);
            for folder in kept.iter_mut().filter(|folder| *folder == old) {
                *folder = new.to_owned();
            }
        }
    }

    /// Takes a folder that lost its last item out of the order, so that a
    /// new one of its name comes last.
    pub(crate) fn drop_kept_folder(
        &mut self,
        component: ComponentUid,
        kind: FolderListKind,
        folder: &str,
    ) {
        if let Some(kept) = self
            .folder_order
            .get_mut(&component)
            .and_then(|lists| lists.get_mut(&kind))
        {
            kept.retain(|f| f != folder);
        }
    }

    /// The order loses the folders nothing is in any more and the deleted
    /// components. `component_of` gives the component of a body at the
    /// timeline marker; a folder that only other bodies name stays.
    pub(crate) fn prune_folder_order(
        &mut self,
        component_of: &dyn Fn(BodyUid) -> Option<ComponentUid>,
    ) {
        if self.folder_order.is_empty() {
            return;
        }
        let mut order = std::mem::take(&mut self.folder_order);
        let mut named: BTreeSet<(ComponentUid, FolderListKind, &str)> = BTreeSet::new();
        for o in &self.assembly.occurrences {
            if let Some(folder) = &o.folder {
                named.insert((o.parent, FolderListKind::Components, folder.as_str()));
            }
        }
        // Bodies that are not at the marker: in any component.
        let mut elsewhere: BTreeSet<&str> = BTreeSet::new();
        for (body, attributes) in &self.body_attributes {
            if let Some(folder) = &attributes.folder {
                match component_of(*body) {
                    Some(component) => {
                        named.insert((component, FolderListKind::Bodies, folder.as_str()));
                    }
                    None => {
                        elsewhere.insert(folder);
                    }
                }
            }
        }
        for (uid, folder) in &self.feature_folders {
            if let Some(entry) = self.entry(*uid)
                && let Some(kind) = FeatureFolderKind::of(&entry.def)
            {
                named.insert((entry.component, kind.into(), folder.as_str()));
            }
        }
        order.retain(|component, lists| {
            lists.retain(|kind, kept| {
                kept.retain(|folder| {
                    named.contains(&(*component, *kind, folder.as_str()))
                        || (*kind == FolderListKind::Bodies && elsewhere.contains(folder.as_str()))
                });
                !kept.is_empty()
            });
            self.assembly.exists(*component) && !lists.is_empty()
        });
        self.folder_order = order;
    }

    /// The order a design file gives: without the components that are gone,
    /// empty names and names given twice.
    pub(crate) fn take_read_folder_order(&mut self, mut order: FolderOrder) {
        order.retain(|component, lists| {
            lists.retain(|_, kept| {
                let mut seen = BTreeSet::new();
                kept.retain(|folder| !folder.trim().is_empty() && seen.insert(folder.clone()));
                !kept.is_empty()
            });
            self.assembly.exists(*component) && !lists.is_empty()
        });
        self.folder_order = order;
    }

    /// The copied components' folders in the order of their sources'. A
    /// linked component takes its design's order; one that has folders of
    /// its own keeps theirs first.
    pub(super) fn copy_folder_order(
        &mut self,
        source: &DocState,
        copied: &BTreeMap<ComponentUid, ComponentUid>,
    ) {
        for (component, copy) in copied {
            let Some(lists) = source.folder_order.get(component) else {
                continue;
            };
            let linked = self.editable(*copy).is_err();
            let own = self.folder_order.entry(*copy).or_default();
            for (kind, order) in lists {
                let kept = own.entry(*kind).or_default();
                if linked {
                    kept.clear();
                }
                for folder in order {
                    if !kept.contains(folder) {
                        kept.push(folder.clone());
                    }
                }
            }
        }
    }
}
