// SPDX-License-Identifier: MIT
//! Deleting occurrences and features in a state of the document
//! (mitcad#7845): the edits of [`Document::delete_occurrence`] and of a
//! `delete_feature` for each feature of a selection, on a [`DocState`], so
//! that a set of things of several kinds goes in one edit, and what it takes
//! is read from the same edit run on a copy (`mitcad-model-build`'s
//! `deletion.rs`).

use std::collections::{BTreeMap, BTreeSet};

use super::joined::{Joined, relation_paths};
use super::{DocState, Document, HeldFreePart, ModelError};
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::transform::Transform;

/// Where the parts that the timeline's joints, rigid groups and constraint
/// sets place are now, so that what one of them placed stays there, with
/// what is joined to it, when it goes with something else (mitcad#1811,
/// mitcad#7950): what they join to each other, the occurrences' placements,
/// and the free parts of flexible occurrences (mitcad#2017). The default
/// keeps nothing.
#[derive(Debug, Clone, Default)]
pub struct HeldSides {
    joined: Joined,
    held: BTreeMap<OccurrenceUid, Transform>,
    free: BTreeMap<FeatureUid, Vec<HeldFreePart>>,
}

impl<K: Kernel> Document<K> {
    /// Where the parts that joints, rigid groups and constraint sets place
    /// are now.
    pub fn held_sides(&self) -> HeldSides {
        let joined = Joined::of(self);
        let held = self.held_placements(joined.occurrences());
        let free = joined
            .relations()
            .filter_map(|uid| self.state.entry(uid))
            .map(|f| (f.uid, self.held_free_parts(relation_paths(&f.def))))
            .filter(|(_, h)| !h.is_empty())
            .collect();
        HeldSides { joined, held, free }
    }
}

impl HeldSides {
    /// Whether `feature` is a joint, a rigid group or a constraint set, which
    /// places something.
    pub(super) fn places(&self, feature: FeatureUid) -> bool {
        self.joined.places(feature)
    }

    /// Without the places of `placed`: an edit that takes joints away puts
    /// these occurrences somewhere itself, so they do not stay where they
    /// were, neither as occurrences nor as free parts of a flexible one. What
    /// is joined to others through them is still held.
    pub fn without(mut self, placed: &BTreeSet<OccurrenceUid>) -> Self {
        self.held
            .retain(|occurrence, _| !placed.contains(occurrence));
        for parts in self.free.values_mut() {
            parts.retain(|part| part.path.last().is_none_or(|last| !placed.contains(last)));
        }
        self
    }
}

impl DocState {
    /// Keeps what the joints, rigid groups and constraint sets among
    /// `features` placed where `held` has it, with everything that others
    /// join to it (mitcad#7950, `joined.rs`): they went, or an update leaves
    /// them without the geometry they were on (mitcad#7934), so that they
    /// place nothing. Those of `apart` were deleted themselves: they let what
    /// they placed go back, and nothing is joined through them. Returns
    /// whether it kept anything.
    pub fn hold_sides(
        &mut self,
        features: impl IntoIterator<Item = FeatureUid>,
        apart: &BTreeSet<FeatureUid>,
        held: &HeldSides,
    ) -> bool {
        let (occurrences, relations) = held.joined.reach(features, apart);
        let mut kept = !self.hold_placements(occurrences, &held.held).is_empty();
        for relation in relations {
            if let Some(free) = held.free.get(&relation) {
                kept |= self.hold_free_parts(free) > 0;
            }
        }
        kept
    }

    /// Deletes an occurrence as [`Document::delete_occurrence`] says, with
    /// the parts of the joints that go, and what is joined to them, kept
    /// where `held` has them. Returns its name and the deleted features.
    pub fn delete_occurrence_in(
        &mut self,
        uid: OccurrenceUid,
        held: &HeldSides,
    ) -> Result<(String, Vec<FeatureUid>), ModelError> {
        let occurrence = self.require_occurrence(uid)?;
        // The copy of a Mirror of components that is an occurrence of its
        // mirrored component (mitcad#5590): that component goes and stays
        // gone; the copy is an occurrence of the source again.
        let mirrored = self.mirrored_copy(uid);
        if occurrence.pattern.is_some() && mirrored.is_none() {
            return Err(super::invalid(
                "edit or delete the Pattern at Points feature to remove its copies",
            ));
        }
        self.editable(occurrence.parent)?;
        let name = self.assembly.occurrence_name(uid);
        let mut deleted = if let Some((mirror, component)) = mirrored {
            self.delete_mirrored_component(mirror, component)
        } else {
            self.assembly.occurrences.retain(|o| o.uid != uid);
            let last = self
                .assembly
                .occurrences_of(occurrence.component)
                .next()
                .is_none();
            if last {
                self.delete_components(BTreeSet::from([occurrence.component]))
            } else {
                Vec::new()
            }
        };
        // Joints and rigid groups of the occurrences that went go too
        // (mitcad#55), with what depends on them.
        let mut orphans = crate::joints::orphaned(self);
        if !orphans.is_empty() {
            orphans.extend(self.dependents(&orphans));
            deleted.extend(self.remove_features(&orphans));
        }
        self.hold_sides(deleted.iter().copied(), &BTreeSet::new(), held);
        // Cut scopes no longer leave the occurrence alone (mitcad#1236).
        self.drop_gone_exclusions();
        Ok((name, deleted))
    }

    /// The pattern of components whose copy an occurrence is, which deletes
    /// it; None for one placed by hand, and for the copy of a mirrored
    /// component, which can be deleted (mitcad#5590).
    pub fn pattern_of(&self, uid: OccurrenceUid) -> Option<FeatureUid> {
        let key = self.assembly.occurrence(uid)?.pattern.as_ref()?;
        self.mirrored_copy(uid).is_none().then_some(key.feature)
    }

    /// Deletes features with those that use them, as a `delete_feature` for
    /// each of them from the last one does. Those that are gone already are
    /// left out. Returns the deleted features in timeline order. What the
    /// joints that go with them placed is the caller's to keep in place
    /// ([`DocState::hold_sides`]).
    pub fn delete_features_in(
        &mut self,
        features: &BTreeSet<FeatureUid>,
    ) -> Result<Vec<FeatureUid>, ModelError> {
        let roots: BTreeSet<FeatureUid> = features
            .iter()
            .copied()
            .filter(|f| self.position(*f).is_some())
            .collect();
        if roots.is_empty() {
            return Ok(Vec::new());
        }
        let going = self.going_with(&roots);
        for entry in self.features.iter().filter(|f| going.contains(&f.uid)) {
            self.editable(entry.component)?;
        }
        let deleted = self.remove_features(&going);
        self.drop_gone_exclusions();
        Ok(deleted)
    }

    /// Deletes the parameters of `names` that nothing uses, also those that
    /// only others of them used. Returns the names of the deleted ones.
    pub fn delete_unused_parameters(
        &mut self,
        names: &[String],
    ) -> Result<Vec<String>, ModelError> {
        let mut deleted: Vec<String> = Vec::new();
        loop {
            // Neither linked from a skeleton nor used by anything.
            let free = names.iter().find(|name| {
                self.parameters
                    .find(name)
                    .is_some_and(|id| !self.parameters.is_linked(id))
                    && self.parameter_users(name).is_empty()
            });
            let Some(id) = free.and_then(|name| self.parameters.find(name)) else {
                return Ok(deleted);
            };
            deleted.push(self.parameters.name(id));
            self.parameters.remove(id)?;
            self.parameter_forms.remove(&id);
        }
    }
}
