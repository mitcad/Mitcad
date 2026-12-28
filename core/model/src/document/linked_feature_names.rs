// SPDX-License-Identifier: MIT
//! The names of a linked design's relationships (mitcad#7367).
//!
//! The joints, as-built joints, rigid groups, constraint sets and motion
//! links of a design linked with its components (`link_tree.rs`) come in
//! under their names there and follow them: whatever reads the design
//! again gives each its name of now together with its definition, found by
//! its uid in the design, so that names may be shared or swapped there.
//! [`LinkedFeature::name`] records the name the design gave. A feature
//! called otherwise was renamed in this design: it keeps that name, and
//! the record still follows the design, so that giving it the design's
//! name again makes it follow again.
//!
//! A link saved before the record has none, so a name of its own cannot be
//! told from one the design has left behind. The first successful reading
//! gives the design's names, with a line for each that differed. An
//! unchanged file is read for that once, its definition only: nothing of
//! it is evaluated. A feature renamed here before that reading records the
//! name it had, and so keeps the new one.

use std::sync::Arc;

use super::{DocState, Document, ModelError};
use crate::assembly::{ExternalLink, LinkedFeature};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;

/// The names the relationships of linked components take from their
/// unchanged designs: by component, each feature made here with its name.
pub(super) type LinkedFeatureNames = Vec<GivenNames>;
type GivenNames = (ComponentUid, Vec<(FeatureUid, String)>);

/// What [`DocState::follow_feature_name`] did.
pub(super) struct FollowedName {
    /// What [`LinkedFeature::name`] records now.
    pub given: String,
    /// The name that went, of a link without a record: it may have been
    /// given in this design.
    pub replaced: Option<String>,
}

impl DocState {
    /// The feature `feature` takes the name `source` that the design gives
    /// the relationship `row` stands for, unless that was renamed here.
    /// `feature` is the row's own, or the one made in its place. An empty
    /// name is not taken.
    pub(super) fn follow_feature_name(
        &mut self,
        row: &LinkedFeature,
        feature: FeatureUid,
        source: &str,
    ) -> Result<FollowedName, ModelError> {
        let here = self.features[self.require(row.feature)?].name.clone();
        let (name, given) = if self.check_feature_name(source).is_err() {
            let given = row.name.clone().unwrap_or_else(|| here.clone());
            (here.clone(), given)
        } else if row.name.as_ref().is_some_and(|given| *given != here) {
            (here.clone(), source.to_owned())
        } else {
            (source.to_owned(), source.to_owned())
        };
        let replaced = (row.name.is_none() && name != here).then_some(here);
        let position = self.require(feature)?;
        self.name_feature_at(position, &name);
        Ok(FollowedName { given, replaced })
    }

    fn name_feature_at(&mut self, position: usize, name: &str) {
        if self.features[position].name != name {
            Arc::make_mut(&mut self.features[position]).name = name.to_owned();
        }
    }

    /// The line of a feature of the linked component `component` whose name
    /// `old` went for the name `new` it has in `file`, when nothing says
    /// whether `old` was given in this design.
    pub(super) fn replaced_name_line(
        &self,
        component: ComponentUid,
        old: &str,
        new: &str,
        file: &str,
    ) -> String {
        let name = self.assembly.name(component);
        format!(
            "{name}: {old} is now called {new}, as in {file}; if you chose the old name in this \
             design, rename it again"
        )
    }

    /// Whether relationships of `link` have no record of the name their
    /// design gave them: a link saved before mitcad#7367.
    pub(super) fn feature_names_wanted(&self, link: &ExternalLink) -> bool {
        link.board.is_none()
            && link.tree.as_ref().is_some_and(|tree| {
                tree.features
                    .iter()
                    .any(|row| row.name.is_none() && self.position(row.feature).is_some())
            })
    }

    /// The names the unchanged design `source` (from `file`) gives the
    /// relationships of `link` that record none, into `names`, with a line
    /// for each that is called otherwise here.
    pub(super) fn unrecorded_feature_names(
        &self,
        component: ComponentUid,
        link: &ExternalLink,
        source: &DocState,
        file: &str,
        names: &mut LinkedFeatureNames,
        messages: &mut Vec<String>,
    ) {
        let mut given = Vec::new();
        for row in link.tree.iter().flat_map(|tree| &tree.features) {
            let Some(position) = self.position(row.feature).filter(|_| row.name.is_none()) else {
                continue;
            };
            let here = &self.features[position].name;
            let there = source
                .position(row.source)
                .map(|at| &source.features[at].name)
                .filter(|name| self.check_feature_name(name).is_ok())
                .unwrap_or(here);
            if there != here {
                messages.push(self.replaced_name_line(component, here, there, file));
            }
            given.push((row.feature, there.clone()));
        }
        if !given.is_empty() {
            names.push((component, given));
        }
    }

    /// The linked components whose relationships `names` calls otherwise
    /// than they are called now; the others only record their names.
    pub(super) fn feature_names_changing(&self, names: &[GivenNames]) -> Vec<ComponentUid> {
        names
            .iter()
            .filter(|(_, given)| {
                given.iter().any(|(feature, name)| {
                    self.position(*feature)
                        .is_some_and(|at| self.features[at].name != *name)
                })
            })
            .map(|(component, _)| *component)
            .collect()
    }

    /// The relationships take `names` and record them.
    pub(super) fn take_linked_feature_names(&mut self, names: LinkedFeatureNames) {
        for (component, given) in names {
            for (feature, name) in &given {
                if let Some(position) = self.position(*feature) {
                    self.name_feature_at(position, name);
                }
            }
            let Some(tree) = self
                .assembly
                .component_mut(component)
                .and_then(|c| c.link.as_mut())
                .and_then(|link| link.tree.as_mut())
            else {
                continue;
            };
            for row in &mut tree.features {
                if let Some((_, name)) = given.iter().find(|(feature, _)| *feature == row.feature) {
                    row.name = Some(name.clone());
                }
            }
        }
    }

    /// Before the feature `uid` is renamed to `name` in this design: when
    /// it is a linked design's and nothing records the name that design
    /// gave it, the name it has now is recorded, which tells the new one
    /// from it.
    pub(super) fn keep_own_feature_name(&mut self, uid: FeatureUid, name: &str) {
        let Some(position) = self.position(uid) else {
            return;
        };
        let old = self.features[position].name.clone();
        if old == name {
            return;
        }
        let row = self
            .assembly
            .components
            .iter_mut()
            .filter_map(|c| c.link.as_mut()?.tree.as_mut())
            .flat_map(|tree| tree.features.iter_mut())
            .find(|row| row.feature == uid && row.name.is_none());
        if let Some(row) = row {
            row.name = Some(old);
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Library parts linked with their components and options before their
    /// relationships recorded their names (part of `update_links`): each
    /// takes those of the source the design keeps for it. The other library
    /// parts are read from their libraries (`library_link_updates`).
    pub(super) fn options_library_feature_names(
        &self,
        messages: &mut Vec<String>,
    ) -> LinkedFeatureNames {
        let mut names = Vec::new();
        for c in &self.state.assembly.components {
            let (Some(link), Some(library)) = (&c.link, &c.library) else {
                continue;
            };
            let options = link.tree.as_ref().and_then(|tree| tree.options.as_ref());
            let Some(options) = options.filter(|_| self.state.feature_names_wanted(link)) else {
                continue;
            };
            let Some(design) = self
                .state
                .library_sources
                .get(options.source)
                .and_then(|source| source.state().ok())
            else {
                continue;
            };
            let from = format!("{} {}", library.library, library.version_text());
            self.state
                .unrecorded_feature_names(c.uid, link, &design, &from, &mut names, messages);
        }
        names
    }
}
