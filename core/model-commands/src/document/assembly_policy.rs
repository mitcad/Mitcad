// SPDX-License-Identifier: MIT
//! Assemblies' own construction geometry and patterns (mitcad#3657): an
//! owner with the Assembly policy holds construction planes, axes and points
//! and patterns of components (`crate::policy::containment`), so that an
//! assembly lays out its components on datums of its own.
//!
//! - **Release a pattern copy** ([`Document::release_pattern_copy`]): one
//!   copy of a Rectangular, Circular or Path Pattern, a Mirror or a Pattern
//!   at Points of components becomes an ordinary occurrence where it is
//!   now. The pattern lists it in its `released` copies by its key (its
//!   source and step, a Pattern at Points' its source and target), so it no
//!   longer makes it whatever its quantities become; the occurrence's
//!   `pattern` is cleared, and it can be moved, jointed, deleted or made
//!   unique like any other. One undo step; undo gives the copy back to the
//!   pattern.
//! - **Freeze in Place** ([`Document::freeze_datum`]): a construction plane,
//!   axis or point that references other components' geometry (its `links`
//!   and `datum_links`) is fixed where it is now, as Save Component as
//!   Design freezes what a component refers to outside it
//!   (`save_component.rs`), so that it stays when the referenced component
//!   is deleted. One undo step.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::{Document, ModelError, invalid};
use crate::features::component_pattern::{self, ReleasedCopy};
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait AssemblyPolicyCommands<K: Kernel> {
    /// Releases a copy that a pattern or mirror of components, or a Pattern
    /// at Points, made (mitcad#3657): it becomes an ordinary occurrence at
    /// its current placement and the pattern no longer makes it (see the
    /// module documentation). One undo step, `Release <copy> from
    /// <pattern>`. Refused for an occurrence no pattern owns, and for a copy
    /// the pattern does not place now (its pattern failed or is suppressed,
    /// or the timeline marker is before it).
    fn release_pattern_copy(&mut self, uid: OccurrenceUid) -> Result<(), ModelError>;

    /// Freeze in Place (mitcad#3657): a construction plane, axis or point
    /// that references other components' geometry is fixed where it is now
    /// and keeps no reference to them, as Save Component as Design freezes
    /// what a component refers to outside it; it stays when they are
    /// deleted. One undo step, `Freeze <name> in Place`. Refused for other
    /// features, one without such references, one after the timeline
    /// marker and one without a result (it cannot be fixed where it is not).
    fn freeze_datum(&mut self, uid: FeatureUid) -> Result<(), ModelError>;
}

impl<K: Kernel> AssemblyPolicyCommands<K> for Document<K> {
    fn release_pattern_copy(&mut self, uid: OccurrenceUid) -> Result<(), ModelError> {
        let occurrence = self.state.require_occurrence(uid)?;
        self.state.editable(occurrence.parent)?;
        let name = self.state.assembly.occurrence_name(uid);
        let Some(key) = occurrence.pattern.clone() else {
            return Err(invalid(format!(
                "{name} is not a copy made by a pattern; only a pattern's copy is released"
            )));
        };
        let pattern = self
            .state
            .entry(key.feature)
            .map(|e| e.name.clone())
            .ok_or_else(|| invalid(format!("the pattern that made {name} is gone")))?;
        let Some(placement) = self.result.placements.get(&uid).copied() else {
            return Err(invalid(format!(
                "{name} is not placed now: {pattern} has no result here. Fix or unsuppress \
                 {pattern}, or move the timeline marker after it, first"
            )));
        };
        self.apply(|state| {
            let position = state.require(key.feature)?;
            let mut entry = (*state.features[position]).clone();
            let released = component_pattern::released_mut(&mut entry.def)
                .ok_or_else(|| invalid(format!("{pattern} does not make copies of components")))?;
            if !component_pattern::is_released(released, &key) {
                released.push(ReleasedCopy::of(&key));
            }
            state.features[position] = Arc::new(entry);
            let o = state
                .assembly
                .occurrence_mut(uid)
                .expect("the occurrence exists");
            o.pattern = None;
            o.transform = placement;
            Ok((format!("Release {name} from {pattern}"), ()))
        })
    }

    fn freeze_datum(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let entry = self
            .state
            .entry(uid)
            .cloned()
            .ok_or(ModelError::NoSuchFeature(uid))?;
        let name = entry.name.clone();
        if !crate::policy::is_datum(&entry.def) {
            return Err(invalid(format!(
                "{name} is not a construction plane, axis or point; only those are frozen in place"
            )));
        }
        self.state.editable(entry.component)?;
        if crate::policy::feature_links(&entry.def).is_empty() {
            return Err(invalid(format!(
                "{name} references no other component's geometry; it is fixed already"
            )));
        }
        let position = self.state.require(uid)?;
        if position >= self.state.marker {
            return Err(invalid(format!(
                "{name} is after the timeline marker; move the marker after it first"
            )));
        }
        let mut next = self.state_to_edit();
        let mut references = Vec::new();
        let inside = BTreeSet::from([entry.component]);
        self.freeze_features(
            &mut next,
            None,
            &|_: &[OccurrenceUid]| true,
            &inside,
            Some(uid),
            &mut references,
        )?;
        let frozen = next
            .entry(uid)
            .map(|e| e.def.clone())
            .ok_or(ModelError::NoSuchFeature(uid))?;
        if !crate::policy::feature_links(&frozen).is_empty() || references.iter().any(|r| !r.frozen)
        {
            return Err(invalid(format!(
                "{name} has no result here, so it cannot be fixed where it is; fix it first"
            )));
        }
        self.apply(|state| {
            let position = state.require(uid)?;
            let mut entry = (*state.features[position]).clone();
            entry.def = frozen;
            state.features[position] = Arc::new(entry);
            Ok((format!("Freeze {name} in Place"), ()))
        })
    }
}
