// SPDX-License-Identifier: MIT
//! The origins of components from a library (mitcad#7679).
//!
//! A component's origin and joint origins (a library component's mount
//! frames) are shown or hidden by its Origins folder's eye
//! ([`HiddenFolders::origins`]). Without a choice of the user's they are
//! shown, but those of a component from a library are hidden: a missing
//! entry never brings a part's mount frames into the view.
//!
//! From a library are a component with a library's record (linked or
//! copied), the components of a library part linked with them, and those a
//! linked design has from a library ([`LinkedComponent::library`]). One
//! inside another follows that one's choice until it has one of its own, so
//! that Show Origins on a library assembly shows its parts' frames. A copy
//! has no such record of the components inside it: what makes it writes
//! their entries.
//!
//! [`HiddenFolders::origins`]: super::HiddenFolders::origins
//! [`LinkedComponent::library`]: crate::assembly::LinkedComponent::library

use std::collections::{BTreeMap, BTreeSet};

use super::display::{HiddenFolders, change_folders};
use super::{DocState, Document};
use crate::assembly::{Assembly, ExternalLink};
use crate::ids::ComponentUid;
use crate::kernel::Kernel;

/// The folders' eyes by component, the display's or a Display State's.
type Folders = BTreeMap<ComponentUid, HiddenFolders>;

/// The components from libraries, each with the one whose choice it follows.
struct LibraryParts {
    /// None: it follows no other.
    follows: BTreeMap<ComponentUid, Option<ComponentUid>>,
}

impl LibraryParts {
    fn of(a: &Assembly) -> Self {
        let mut follows = BTreeMap::new();
        // Those a linked design that is no library part has from a library:
        // the ones inside another of them follow it.
        let mut linked = BTreeSet::new();
        for c in &a.components {
            if c.library.is_some() {
                follows.insert(c.uid, None);
            }
            let tree = c.link.as_ref().and_then(|link| link.tree.as_ref());
            for made in tree.into_iter().flat_map(|tree| &tree.components) {
                if c.library.is_some() {
                    follows.insert(made.component, Some(c.uid));
                } else if made.library == Some(true) {
                    follows.insert(made.component, None);
                    linked.insert(made.component);
                }
            }
        }
        if !linked.is_empty() {
            for o in &a.occurrences {
                if linked.contains(&o.component) && linked.contains(&o.parent) {
                    follows.insert(o.component, Some(o.parent));
                }
            }
        }
        Self { follows }
    }

    /// Whether `folders` hide the origins of `component`.
    fn hide(&self, folders: &Folders, component: ComponentUid) -> bool {
        let mut at = component;
        // As many steps as there are components: a damaged assembly may
        // go round.
        for _ in 0..=self.follows.len() {
            if let Some(hidden) = folders.get(&at).and_then(|f| f.origins) {
                return hidden;
            }
            match self.follows.get(&at) {
                None => return false,
                Some(None) => return true,
                Some(Some(over)) => at = *over,
            }
        }
        true
    }
}

impl DocState {
    /// The components from libraries (see the module docs).
    pub(super) fn library_components(&self) -> BTreeSet<ComponentUid> {
        LibraryParts::of(&self.assembly)
            .follows
            .into_keys()
            .collect()
    }

    /// Whether `folders`, the display's or a Display State's, hide the
    /// origins of a component: as the user chose, else as a library's.
    pub(super) fn origins_hidden(&self, folders: &Folders, component: ComponentUid) -> bool {
        LibraryParts::of(&self.assembly).hide(folders, component)
    }

    /// `folders` hide or show the origins of a component from now on: an
    /// entry only where they would not without one.
    pub(super) fn choose_origins(
        &self,
        folders: &mut Folders,
        component: ComponentUid,
        hidden: bool,
    ) {
        change_folders(folders, component, |kept| kept.origins = None);
        if self.origins_hidden(folders, component) != hidden {
            change_folders(folders, component, |kept| kept.origins = Some(hidden));
        }
    }

    /// [`DocState::choose_origins`] in the display.
    pub(super) fn show_origins(&mut self, component: ComponentUid, shown: bool) {
        let mut folders = std::mem::take(&mut self.display.folders);
        self.choose_origins(&mut folders, component, !shown);
        self.display.folders = folders;
    }

    /// The components `copied` of `source`, each with its copy here, have
    /// their origins hidden or shown as there. A design's root gives none:
    /// what inserts the design decides.
    pub(super) fn copy_origins(
        &mut self,
        source: &DocState,
        copied: &BTreeMap<ComponentUid, ComponentUid>,
    ) {
        let parts = LibraryParts::of(&source.assembly);
        let folders = &source.display.folders;
        for (component, copy) in copied {
            if component.is_root() {
                continue;
            }
            let hidden = parts.hide(folders, *component);
            let chosen = folders.get(component).and_then(|f| f.origins).is_some();
            if hidden || chosen {
                // Written out: the copy may have no library's record, or
                // take it later.
                change_folders(&mut self.display.folders, *copy, |kept| {
                    kept.origins.get_or_insert(hidden);
                });
            }
        }
    }

    /// The Display States hide the origins of the components `copied`
    /// (Make Unique, mitcad#6508), each with its copy, as those of what
    /// they were made from. After [`super::SavedDisplay::keep_for_copy`],
    /// which writes the copies' entries: a choice among them stays.
    pub(super) fn copy_saved_origins(&mut self, copied: &BTreeMap<ComponentUid, ComponentUid>) {
        let parts = LibraryParts::of(&self.assembly);
        for saved in &mut self.display_states {
            for (component, copy) in copied {
                if parts.hide(&saved.folders, *component) {
                    change_folders(&mut saved.folders, *copy, |kept| {
                        kept.origins.get_or_insert(true);
                    });
                }
            }
        }
    }

    /// Whether a linked design was read before its link recorded which of
    /// its components are from libraries: a link saved before mitcad#7679.
    pub(super) fn library_parts_wanted(&self, link: &ExternalLink) -> bool {
        link.board.is_none()
            && link
                .tree
                .as_ref()
                .is_some_and(|tree| tree.components.iter().any(|made| made.library.is_none()))
    }

    /// The components made for those of `link`'s unchanged design `source`
    /// whose record is missing, each with whether it is from a library.
    pub(super) fn unrecorded_library_parts(
        &self,
        link: &ExternalLink,
        source: &DocState,
    ) -> Vec<(ComponentUid, bool)> {
        let parts = LibraryParts::of(&source.assembly);
        link.tree
            .iter()
            .flat_map(|tree| &tree.components)
            .filter(|made| made.library.is_none())
            .map(|made| (made.component, parts.follows.contains_key(&made.source)))
            .collect()
    }
}

impl<K: Kernel> Document<K> {
    /// The components whose origins the display hides, by the user's choice
    /// or as a library's ([`Document::folder_shown`] tells of one).
    pub fn components_without_origins(&self) -> BTreeSet<ComponentUid> {
        let folders = &self.state.display.folders;
        let parts = LibraryParts::of(&self.state.assembly);
        folders
            .keys()
            .chain(parts.follows.keys())
            .copied()
            .filter(|component| parts.hide(folders, *component))
            .collect()
    }

    /// The origins of components an insert just made hidden or shown
    /// (mitcad#3997), as part of the insert's own undo step: the state is
    /// changed in place, no step of its own. A library component's are
    /// hidden unless asked for; see [`super::InsertOptions::show_origins`].
    /// One that Replace Component inserts takes the setting of the component
    /// it replaces (mitcad#7602). The components inside a copied library
    /// component go with it.
    pub(crate) fn set_inserted_origins(&mut self, components: &[ComponentUid], shown: bool) {
        for component in components {
            self.state.show_origins(*component, shown);
            let copied = self
                .state
                .assembly
                .component(*component)
                .is_some_and(|c| c.library.is_some() && c.link.is_none());
            if !copied {
                continue;
            }
            for inside in super::save_component::subtree(&self.state.assembly, *component) {
                if inside != *component {
                    self.state.show_origins(inside, shown);
                }
            }
        }
    }
}
