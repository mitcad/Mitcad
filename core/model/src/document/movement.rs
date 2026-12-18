// SPDX-License-Identifier: MIT
//! Movement levels of components (mitcad#5279, GitHub mitcad/Mitcad#1701;
//! `reference/assemblies.md`, "Movement levels of components").
//!
//! Two limits on kept moves of components, the stricter one deciding:
//!
//! - **The window's level** ([`Document::set_movement_level`]), given by
//!   the application from its Mode button: `play` keeps no move, `joints`
//!   only moves along joints, `free` (Full) as before. Runtime context:
//!   not saved, no undo step.
//! - **The design policy's `movement`** of the component that holds the
//!   moved occurrence (its parent, [`crate::policy::Movement`]).
//!
//! A kept move needs [`Movement::Free`] (Move/Copy of an existing
//! component, new or an edit of its Move; a placement set; Capture
//! Position; a drag that writes the placement of a component no joint
//! holds) or [`Movement::Joints`] (a drag along joints, Drive Joint). An
//! occurrence that did not exist before the step that places it is not
//! moved: one the command itself makes, and one the step just before made
//! (an insertion or a paste followed by its placement, Paste with
//! Move/Copy). Poses (`assembly_poses.rs`) keep nothing and are never
//! refused here. An importer replaying a file
//! ([`Document::without_policy_checks`]) is not limited.

use super::{DocState, Document, ModelError, invalid};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::kernel::Kernel;
use crate::policy::{self, Movement};

impl<K: Kernel> Document<K> {
    /// Sets the movement level of the window the design is open in
    /// (mitcad#5279): kept moves of components beyond it are refused.
    /// Runtime context: not saved, no undo step, the design unchanged.
    pub fn set_movement_level(&mut self, level: Movement) {
        self.movement_level = level;
    }

    /// The window's movement level ([`Document::set_movement_level`]).
    pub fn movement_level(&self) -> Movement {
        self.movement_level
    }

    /// Why a kept move of a component placed in `owner` that needs
    /// `needed` is refused, in words, or None: the window's level first,
    /// then the owner's design policy.
    pub(crate) fn movement_refusal(&self, owner: ComponentUid, needed: Movement) -> Option<String> {
        if self.policy_suspended {
            return None;
        }
        if !self.movement_level.allows(needed) {
            return Some(level_refusal(self.movement_level));
        }
        let movement = self.state.assembly.policy(owner).movement;
        (!movement.allows(needed)).then(|| policy_refusal(owner.is_root(), movement))
    }

    /// [`Document::movement_refusal`] as an error.
    pub(crate) fn check_movement(
        &self,
        owner: ComponentUid,
        needed: Movement,
    ) -> Result<(), ModelError> {
        match self.movement_refusal(owner, needed) {
            None => Ok(()),
            Some(message) => Err(invalid(message)),
        }
    }

    /// Whether an occurrence was placed before the step a command makes
    /// now, and before the step just before it: one an insertion or a
    /// paste just placed is still being placed, not moved.
    pub(crate) fn placed_before(&self, uid: OccurrenceUid) -> bool {
        self.state.assembly.occurrence(uid).is_some()
            && self
                .undo
                .last()
                .is_none_or(|step| step.state.assembly.occurrence(uid).is_some())
    }

    /// Refuses a free move of `uid` (Move/Copy, a placement set, Capture
    /// Position) where the window's level or its holder's policy does not
    /// allow one; an occurrence still being placed
    /// ([`Document::placed_before`]) is not moved.
    pub(crate) fn check_free_move(&self, uid: OccurrenceUid) -> Result<(), ModelError> {
        if !self.placed_before(uid) {
            return Ok(());
        }
        let Some(parent) = self.state.assembly.occurrence(uid).map(|o| o.parent) else {
            return Ok(());
        };
        self.check_movement(parent, Movement::Free)
    }

    /// Refuses a next state that adds a Move of components or a Captured
    /// Position, or changes one, that moves a component placed before
    /// where its movement does not allow it (`check_policy`: every route,
    /// previews too, so the panel says so at once). Not a pose by a Move's
    /// preview, which keeps nothing.
    pub(crate) fn check_movement_of(&self, next: &DocState) -> Result<(), ModelError> {
        if self.policy_suspended || self.movement_exempt || self.all_free(next) {
            return Ok(());
        }
        for entry in &next.features {
            let moved = policy::moved_occurrences(&entry.def);
            // Unchanged: the same definition and the same values of its
            // parameters (an edit of a Move's distance changes its own
            // parameter, not the definition; so does a user parameter its
            // formula uses).
            if moved.is_empty()
                || self.state.entry(entry.uid).is_some_and(|before| {
                    before.def == entry.def
                        && entry
                            .def
                            .params()
                            .into_iter()
                            .all(|id| self.state.parameters.value(id) == next.parameters.value(id))
                })
            {
                continue;
            }
            for uid in moved {
                self.check_free_move(uid)?;
            }
        }
        Ok(())
    }

    /// Whether nothing limits movement: the window's level is Full and
    /// every owner's movement free, now and in `next`.
    fn all_free(&self, next: &DocState) -> bool {
        let free = |state: &DocState| {
            state.assembly.root_policy.movement.is_free()
                && state
                    .assembly
                    .components
                    .iter()
                    .all(|c| c.policy.movement.is_free())
        };
        self.movement_level.is_free() && free(&self.state) && free(next)
    }
}

/// Why the window's level refuses a kept move, naming the Mode.
fn level_refusal(level: Movement) -> String {
    match level {
        Movement::Play => "The Mode is Play, which keeps no change of the design: choose Joints \
                           or Full under Mode to keep moves of components."
            .to_owned(),
        _ => "The Mode is Joints: components move only along their joints, assembly \
              constraints and rigid groups. Choose Full under Mode to move this component \
              freely."
            .to_owned(),
    }
}

/// Why the design policy of the component that holds a moved one refuses
/// the move: `root` when that is the design's root.
fn policy_refusal(root: bool, movement: Movement) -> String {
    match (root, movement) {
        (true, Movement::Play) => "The design's policy keeps no moves of its components: they \
                                   can only be posed for the session. Its Movement setting in \
                                   Design Policy… allows more."
            .to_owned(),
        (false, Movement::Play) => "The policy of the component that holds it keeps no moves \
                                    of its components: they can only be posed for the session. \
                                    Its Movement setting in Design Policy… allows more."
            .to_owned(),
        (true, _) => "The design's policy lets its components move only along their joints, \
                      assembly constraints and rigid groups. Its Movement setting in Design \
                      Policy… allows more."
            .to_owned(),
        (false, _) => "The policy of the component that holds it lets its components move only \
                       along their joints, assembly constraints and rigid groups. Its Movement \
                       setting in Design Policy… allows more."
            .to_owned(),
    }
}
