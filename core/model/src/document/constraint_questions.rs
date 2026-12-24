// SPDX-License-Identifier: MIT
//! Asking before keeping a change that moves components off assembly
//! constraints (mitcad#5818, GitHub mitcad/Mitcad#1828;
//! `reference/assemblies.md`, "Asking before moving components off
//! assembly constraints").
//!
//! A constraint set places its components where it is in the timeline; a
//! later placement (a Move of components, a Captured Position) may move
//! them off it by design, and the set then warns (mitcad#3727,
//! `recompute/moved_off.rs`). While the application asks
//! ([`Document::set_constraint_questions`], the window's runtime context,
//! never saved), a change whose result moves a row off that holds now is
//! refused before it is kept, and the rows are kept for the application's
//! question ([`Document::asked_constraint_breaks`]). The user's Continue
//! sends the same change again with the question answered
//! ([`Document::with_constraint_breaks_allowed`]): it is then kept as one
//! undo step with the sets' usual warnings.
//!
//! The same check sees every change that is computed and kept
//! (`apply_inner`): Move/Copy, new or edited, a parameter edit a Move's
//! value follows, Capture Position, placements set, nested placements and
//! the members a rigid group takes along. A row is asked about only when it
//! held before the change at the marker, does not hold after it, and a
//! later placement moved it off (`moved_off_by`), its set's definition
//! unchanged: never a row that held no longer before (already moved off or
//! failed), one the change puts back, one of a set the change edits or
//! adds, one moved off by a placement kept before that the change only
//! brings back (the marker rolled forward past it, the feature no longer
//! suppressed), nor for a move along a direction the row leaves free or
//! one of both sides together (those keep the row holding). Previews, poses and
//! copies keep nothing that breaks a row; reopening a design and undo or
//! redo are not changes computed here. The movement level and the design
//! policies are checked first (`check_policy`): the question never lets a
//! move through that they refuse. Drive Joint is motion along a joint and
//! is not asked about.

use super::{DocState, Document, ModelError, invalid};
use crate::features::ConstraintType;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::JointsState;
use crate::kernel::Kernel;
use crate::recompute::Recomputed;

/// A constraint row that a change would move off: it holds now and would
/// no longer hold once the change is kept.
#[derive(Debug, Clone, PartialEq)]
pub struct ConstraintBreak {
    /// The constraint set and its name.
    pub set: FeatureUid,
    pub set_name: String,
    /// The component the set is in.
    pub component: ComponentUid,
    /// The row's number in its set, from 1.
    pub row: usize,
    pub kind: ConstraintType,
    /// The later feature that would move the row off, and its name.
    pub by: FeatureUid,
    pub by_name: String,
    /// The paths (from the set's component) of the occurrences it moves,
    /// and their names as the timeline shows them (`Frame:1/Second:1`).
    pub moved: Vec<Vec<OccurrenceUid>>,
    pub moved_names: Vec<String>,
}

/// The document's runtime state of the questions: not saved, not part of
/// undo.
#[derive(Debug, Clone, Default)]
pub(crate) struct ConstraintQuestions {
    /// The application asks before such a change is kept.
    ask: bool,
    /// The question was answered with Continue for the change running now.
    allowed: bool,
    /// The rows the last change refused was asked about.
    asked: Vec<ConstraintBreak>,
}

impl ConstraintQuestions {
    /// For a fork of the document: whether it asks, nothing asked.
    pub(crate) fn forked(&self) -> Self {
        Self {
            ask: self.ask,
            ..Self::default()
        }
    }
}

impl<K: Kernel> Document<K> {
    /// Whether a change that moves components off assembly constraints
    /// that hold now is refused until it is confirmed (mitcad#5818): the
    /// window's runtime context, as the application asks; off in a new
    /// document, for scripts, the command line and importers. Not saved,
    /// no undo step, the design unchanged.
    pub fn set_constraint_questions(&mut self, ask: bool) {
        self.constraint_questions.ask = ask;
        if !ask {
            self.constraint_questions.asked.clear();
        }
    }

    /// Whether the document asks ([`Document::set_constraint_questions`]).
    pub fn constraint_questions(&self) -> bool {
        self.constraint_questions.ask
    }

    /// The rows the last refused change would have moved off, for the
    /// question; empty when the last change was not refused for them.
    pub fn asked_constraint_breaks(&self) -> &[ConstraintBreak] {
        &self.constraint_questions.asked
    }

    /// Forgets the rows asked about (a new command starts).
    pub fn clear_asked_constraint_breaks(&mut self) {
        self.constraint_questions.asked.clear();
    }

    /// Runs `f` with the question answered: a change it makes is kept even
    /// though it moves components off constraints that hold now. Every
    /// other check stays (the movement level, the design policies).
    pub fn with_constraint_breaks_allowed<T>(&mut self, f: impl FnOnce(&mut Self) -> T) -> T {
        let before = self.constraint_questions.allowed;
        self.constraint_questions.allowed = true;
        let out = f(self);
        self.constraint_questions.allowed = before;
        out
    }

    /// Refuses a change whose result `result` (of the state `next`) moves
    /// rows off that hold now, while the document asks and the question
    /// is not answered; the rows are kept for the question. Called before
    /// the change is kept, so a refusal leaves the design, its results and
    /// undo as they were.
    pub(crate) fn question_constraint_breaks(
        &mut self,
        next: &DocState,
        result: &Recomputed<K::Shape>,
    ) -> Result<(), ModelError> {
        let questions = &self.constraint_questions;
        if !questions.ask || questions.allowed || self.policy_suspended || self.movement_exempt {
            return Ok(());
        }
        let breaks = constraint_breaks(&self.state, &self.result.joints, next, &result.joints);
        if breaks.is_empty() {
            return Ok(());
        }
        let message = breaks_message(breaks.len());
        self.constraint_questions.asked = breaks;
        Err(invalid(message))
    }
}

/// The rows that hold in `before` (the joints' results of the state
/// `then`) and that `after` (those of `now`) has moved off by a later
/// placement, of sets whose definition is the same in both; in timeline
/// order of the sets, each set's rows in order.
fn constraint_breaks(
    then: &DocState,
    before: &JointsState,
    now: &DocState,
    after: &JointsState,
) -> Vec<ConstraintBreak> {
    let mut breaks = Vec::new();
    for entry in &now.features {
        let Some(set) = after.constraints.get(&entry.uid) else {
            continue;
        };
        // A set the change adds or edits is a deliberate constraint edit.
        if then.entry(entry.uid).is_none_or(|old| old.def != entry.def) {
            continue;
        }
        let Some(held) = before.constraints.get(&entry.uid) else {
            continue;
        };
        for (i, row) in set.rows.iter().enumerate() {
            let Some(by) = row.moved_off_by else {
                continue;
            };
            if row.holds || !held.rows.get(i).is_some_and(|r| r.holds) {
                continue;
            }
            // A placement that was not in effect before (after the marker,
            // or suppressed) and that the change only brings back (the
            // marker rolled forward, the feature no longer suppressed)
            // keeps the move it was kept with: not asked again.
            if brought_back(then, by) {
                continue;
            }
            let moved = after
                .moved_off
                .get(&(entry.uid, i))
                .map(|off| off.paths.clone())
                .unwrap_or_default();
            let moved_names = moved
                .iter()
                .map(|path| now.assembly.path_name(path))
                .collect();
            breaks.push(ConstraintBreak {
                set: entry.uid,
                set_name: entry.name.clone(),
                component: entry.component,
                row: i + 1,
                kind: row.kind,
                by,
                by_name: now
                    .entry(by)
                    .map_or_else(|| by.to_string(), |e| e.name.clone()),
                moved,
                moved_names,
            });
        }
    }
    breaks
}

/// Whether the feature `by` was in `then` but not in effect there: after
/// its marker, or suppressed. A feature the change adds, or one in effect
/// before, is not.
fn brought_back(then: &DocState, by: FeatureUid) -> bool {
    then.features
        .iter()
        .position(|e| e.uid == by)
        .is_some_and(|i| i >= then.marker || then.features[i].suppressed)
}

/// The refusal in words, without names: the question names the rows.
fn breaks_message(count: usize) -> String {
    if count == 1 {
        "Keeping this change would move a component off an assembly constraint that holds now: \
         a constraint does not follow the moves after it. Confirm the change to keep it anyway."
            .to_owned()
    } else {
        format!(
            "Keeping this change would move components off {count} rows of assembly constraints \
             that hold now: a constraint does not follow the moves after it. Confirm the change \
             to keep it anyway."
        )
    }
}
