// SPDX-License-Identifier: MIT
//! Remove Component (mitcad#8216; the feature in
//! `features/remove_component.rs`): the command that ends one placement of
//! a component at the timeline marker, and the assembly without the
//! placements ended there, which what shows, counts and picks the placed
//! components goes through.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet};

use super::{Added, BodyView, DocState, Document, ModelError, invalid};
use crate::assembly::Assembly;
use crate::ended_placements::EndedPlacements;
use crate::features::{FeatureDef, OccurrencePath, RemoveComponentDef, ValueInput};
use crate::ids::{BodyUid, ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::kernel::Kernel;
use crate::transform::Transform;

impl DocState {
    /// The placements ended at the timeline marker.
    pub fn ended_placements(&self) -> EndedPlacements {
        EndedPlacements::after(&self.features[..self.marker.min(self.features.len())])
    }

    /// The assembly without the placements ended at the marker: the one to
    /// list, count and offer placements from. What evaluates through a
    /// placement takes the state's own.
    pub fn live_assembly(&self) -> Cow<'_, Assembly> {
        let ended = self.ended_placements();
        if ended.is_empty() {
            Cow::Borrowed(&self.assembly)
        } else {
            Cow::Owned(self.assembly.clone().without(ended))
        }
    }

    /// The assembly as a recompute at the marker places it: without the
    /// pattern copies not made there and the placements ended there.
    pub fn placed_assembly(&self, placements: &BTreeMap<OccurrenceUid, Transform>) -> Assembly {
        self.assembly
            .at_placements(placements)
            .without(self.ended_placements())
    }

    /// Whether every placement of `component` is ended at the marker. Not
    /// so for one that is placed nowhere.
    pub fn is_removed(&self, component: ComponentUid) -> bool {
        let ended = self.ended_placements();
        !ended.is_empty() && self.all_ended(&ended, component)
    }

    fn all_ended(&self, ended: &EndedPlacements, component: ComponentUid) -> bool {
        !component.is_root() && {
            let paths = self.assembly.paths_to(component);
            !paths.is_empty() && paths.iter().all(|path| ended.ends(path))
        }
    }

    /// The components of [`DocState::is_removed`].
    pub(crate) fn removed_components(&self) -> Vec<ComponentUid> {
        let ended = self.ended_placements();
        if ended.is_empty() {
            return Vec::new();
        }
        self.assembly
            .components
            .iter()
            .map(|c| c.uid)
            .filter(|c| self.all_ended(&ended, *c))
            .collect()
    }

    /// The root becomes active in place of a component whose placements
    /// the marker's move or a new step ended: new features would go into
    /// what the design no longer shows.
    pub(crate) fn leave_removed_component(&mut self) {
        if self.is_removed(self.assembly.active) {
            self.assembly.active = ComponentUid::ROOT;
        }
    }
}

impl<K: Kernel> Document<K> {
    /// The assembly without the placements ended at the marker
    /// ([`DocState::live_assembly`]).
    pub fn live_assembly(&self) -> Cow<'_, Assembly> {
        self.state.live_assembly()
    }

    /// The bodies at the marker of the components whose every placement is
    /// ended there ([`DocState::is_removed`]): the design places them
    /// nowhere, so what counts or writes the whole design leaves them out
    /// instead of taking them at their component's own coordinates.
    pub fn removed_bodies(&self) -> BTreeSet<BodyUid> {
        self.state
            .removed_components()
            .into_iter()
            .flat_map(|component| self.component_bodies(component))
            .collect()
    }

    /// [`Document::bodies`] without the [`Document::removed_bodies`]: what
    /// "all bodies" means where none are named.
    pub fn live_bodies(&self) -> Vec<BodyView<'_, K::Shape>> {
        let removed = self.removed_bodies();
        let mut bodies = self.bodies();
        bodies.retain(|body| !removed.contains(&body.uid));
        bodies
    }

    /// Ends the placement at `path`, with all that is placed below it, by a
    /// Remove Component step at the timeline marker (one undo step `Remove
    /// Plate:1`). The component, its features and its other placements
    /// stay. Refused for a pattern's copy, which its pattern makes, and in
    /// a component that cannot be changed.
    pub fn remove_component(&mut self, path: &[OccurrenceUid]) -> Result<Added, ModelError> {
        let a = &self.state.assembly;
        path_component(a, ComponentUid::ROOT, path).map_err(invalid)?;
        let Some(occurrence) = path.last().and_then(|uid| a.occurrence(*uid)) else {
            return Err(invalid(format!(
                "{} is the design itself; it cannot be removed",
                a.root_name
            )));
        };
        let name = a.occurrence_name(occurrence.uid);
        self.state.editable(occurrence.parent)?;
        if let Some(pattern) = self.state.pattern_of(occurrence.uid) {
            let pattern = self
                .state
                .entry(pattern)
                .map_or_else(|| pattern.to_string(), |f| f.name.clone());
            return Err(invalid(format!(
                "{name} is a copy that {pattern} makes; suppress the copy in the pattern, or \
                 release it from the pattern first"
            )));
        }
        if self.state.ended_placements().ends(path) {
            return Err(invalid(format!("{name} is removed already")));
        }
        let def = FeatureDef::<ValueInput>::RemoveComponent(RemoveComponentDef::new(
            OccurrencePath(path.to_vec()),
        ));
        self.apply(|state| {
            let added = state.add_feature_in(&def, None, ComponentUid::ROOT)?;
            Ok((format!("Remove {name}"), added))
        })
    }
}
