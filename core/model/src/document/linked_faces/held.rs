// SPDX-License-Identifier: MIT
//! What the joints that an update leaves broken placed stays where it is
//! (mitcad#7934; linked design files, mitcad#7945).
//!
//! A joint whose face is gone places nothing, so what it placed, and what is
//! joined to that, takes the place it is at as its own
//! ([`Document::hold_left`]; why, and what is joined, in `joined.rs`).
//!
//! Where they are is read from the last results. A design that opens reads its
//! links before anything is evaluated, so it is evaluated as its file has it
//! first ([`Document::evaluate_as_read`]), only when a joint is left broken or
//! the faces of a component with options are to be compared.

use std::collections::BTreeSet;

use super::Followed;
use crate::document::{DocState, Document, ModelError};
use crate::ids::FeatureUid;
use crate::joints;
use crate::kernel::Kernel;

impl<K: Kernel> Document<K> {
    /// [`Document::follow_linked_faces_reported`] on the document's state,
    /// with what the joints it leaves broken placed kept where it is, for a
    /// design that may not be evaluated yet (it opens, or takes an edit made
    /// in place on the way to the design that shows it).
    pub(in crate::document) fn follow_linked_faces_holding(
        &mut self,
        after: &mut DocState,
    ) -> Result<Followed, ModelError> {
        let followed = self.follow_linked_faces_reported(&self.state, after)?;
        let placing = followed.left.iter().any(|uid| {
            self.state
                .entry(*uid)
                .is_some_and(|entry| joints::applies(&entry.def))
        });
        if placing {
            self.evaluate_as_read()?;
            self.hold_left(after, &followed.left);
        }
        Ok(followed)
    }

    /// Evaluates the design as it is when nothing of it is evaluated yet, so
    /// that an update can tell where its joints placed the occurrences and
    /// what its components were. The definition stays as it is.
    pub(in crate::document) fn evaluate_as_read(&mut self) -> Result<(), ModelError> {
        if self.recomputes > 0 {
            return Ok(());
        }
        let mut state = self.state.clone();
        let mut result = self.compute(&state)?;
        // Where the design shows its occurrences (mitcad#3494).
        crate::document::assembly_poses::settle_poses(&mut state.assembly, &mut result);
        self.result = result;
        Ok(())
    }

    /// What the joints among `left`, the features an update leaves broken,
    /// placed stays in `after` where it is now, with what is joined to it
    /// ([`DocState::hold_sides`]). Returns whether it kept anything.
    pub(in crate::document) fn hold_left(&self, after: &mut DocState, left: &[FeatureUid]) -> bool {
        !left.is_empty()
            && after.hold_sides(left.iter().copied(), &BTreeSet::new(), &self.held_sides())
    }
}
