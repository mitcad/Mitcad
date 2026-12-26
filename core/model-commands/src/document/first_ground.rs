// SPDX-License-Identifier: MIT
//! The first occurrence an interactive insert places in a parent that has
//! none yet, grounded as the base of the assembly work there (mitcad#5831,
//! GitHub mitcad/Mitcad#1831).
//!
//! The application asks for it with `insert_component`'s `ground_first`;
//! scripted inserts, mounts, New Component and the rest place as before
//! ([`crate::assembly::Assembly::place_numbered`] stays neutral). What
//! counts is the parent's own occurrences, hidden ones too: the first
//! insert into an empty Root or subassembly qualifies, also after its last
//! child was removed, and an occurrence the user ungrounded keeps the
//! parent from counting as empty.

use super::Document;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;

/// Where an interactive insert goes, taken before it runs: the active
/// component, which has no occurrences of its own yet, and the undo depth
/// the insert's step starts at ([`Document::first_insert_placement`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FirstPlacement {
    parent: ComponentUid,
    depth: usize,
}

impl FirstPlacement {
    /// The component the insert places in.
    pub fn parent(&self) -> ComponentUid {
        self.parent
    }
}

/// The document's methods of this file, an extension trait: the commands live above the model.
pub trait FirstGroundCommands<K: Kernel> {
    /// Before an insert into the active component: the placement that
    /// would be its first, when the component has no occurrences placed
    /// directly in it (hidden ones count); None when it has some.
    fn first_insert_placement(&self) -> Option<FirstPlacement>;

    /// After the insert that `first` was taken for succeeded: grounds its
    /// occurrence where the insert put it, in the insert's own undo step
    /// (undo takes both back, redo brings both), and returns it. Returned
    /// too when the preference Ground first component has grounded it in
    /// the insert's own edit ([`Document::set_ground_first_component`],
    /// mitcad#6175). Nothing is grounded, and None returned, when the
    /// occurrence is not placed in that component, is grounded for another
    /// reason, or the insert made no step. The source's own occurrences,
    /// their grounding and any other occurrence stay as they are.
    fn ground_first_placement(
        &mut self,
        first: FirstPlacement,
        occurrence: OccurrenceUid,
    ) -> Option<OccurrenceUid>;

    /// Whether `occurrence` is the only one placed directly in its parent:
    /// a new one that was the parent's first ([`Document::first_insert_placement`]
    /// asked after the fact, for a command that adds exactly one).
    fn is_first_placement(&self, occurrence: OccurrenceUid) -> bool;
}

impl<K: Kernel> FirstGroundCommands<K> for Document<K> {
    fn first_insert_placement(&self) -> Option<FirstPlacement> {
        let parent = self.state.assembly.active;
        self.state
            .assembly
            .children(parent)
            .next()
            .is_none()
            .then(|| FirstPlacement {
                parent,
                depth: self.undo_depth(),
            })
    }

    fn ground_first_placement(
        &mut self,
        first: FirstPlacement,
        occurrence: OccurrenceUid,
    ) -> Option<OccurrenceUid> {
        let placed = self.state.assembly.occurrence(occurrence)?;
        if placed.parent != first.parent || self.undo_depth() <= first.depth {
            return None;
        }
        if placed.grounded {
            // The preference's rule holds in the root only.
            let by_preference = self.ground_first_component && first.parent == ComponentUid::ROOT;
            return by_preference.then_some(occurrence);
        }
        // The insert's label names the step, as before.
        let label = self.undo_label()?.to_owned();
        self.set_occurrence_grounded(occurrence, true).ok()?;
        self.merge_undo_with(first.depth, &label, false);
        Some(occurrence)
    }

    fn is_first_placement(&self, occurrence: OccurrenceUid) -> bool {
        let a = &self.state.assembly;
        a.occurrence(occurrence)
            .is_some_and(|placed| a.children(placed.parent).all(|o| o.uid == occurrence))
    }
}
