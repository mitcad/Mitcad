// SPDX-License-Identifier: MIT
//! A body's directions through the features that move it (mitcad#7673): its
//! own grain direction (`body_grain.rs`) and a print orientation given as a
//! direction (`print_bed.rs`) lie along the same edges of the body, and the
//! same side of it down, after a Move/Copy turned it.
//!
//! The attributes hold a direction as the body lay before the first of the
//! features that move it and keep its id: a Move without a copy, an Align
//! and a body transfer into another component ([`moved_bodies`]). What they
//! did up to a point of the timeline is in their results
//! (`Output::moved`), so [`body_turn`] adds it up there, and the direction
//! is given turned by it: at the marker for the document's queries, before
//! a feature for its evaluation (print-shaped holes, a Split for the print
//! bed). A move that is edited, suppressed, deleted or behind the marker so
//! turns it otherwise or not at all, and nothing has to follow it. A
//! direction that is set is turned back the same way, so that it is as set
//! where it was set.
//!
//! Reorient Design rewrites the definitions of what makes the bodies, not
//! only moves them, and turns the kept directions with them
//! (`reorient.rs`); a base feature's bodies get a Move there, which does.
//!
//! Commands that take a body into other coordinates turn its directions with
//! its shape (mitcad#7678): Discard History with Flatten and Save Component
//! as Design give a new body those of the old one, turned as its shape is
//! ([`BodyAttributes::turn_directions`],
//! [`Document::directions_frozen_after`]); Move Features builds the bodies
//! in an existing component's coordinates ([`DocState::rebase_directions`]).
//!
//! **Designs saved before** kept a direction as it was set, whatever moved
//! the body. Read from a file ([`DocState::directions_as_read`]), such a
//! direction of a body that a feature moves is [`PrintDown::as_it_lies`]: it
//! is shown as it was. The first edit after that turns it back by what
//! moves the body then ([`Document::settle_body_directions`]), so it shows
//! the same and follows the body from there. The file lists the directions
//! that are kept the new way in `directions_before_moves`, at its top level,
//! so that a MitCad before this opens the design.

use std::collections::{BTreeMap, BTreeSet};

use super::{BodyAttributes, DocState, Document, PrintDown};
use crate::assembly::inverse;
use crate::features::FeatureDef;
use crate::ids::{BodyUid, FeatureUid};
use crate::kernel::Kernel;
use crate::recompute::{ChangeHead, FeatureResult};
use crate::transform::Transform;

/// The design file's field with the directions kept as the bodies lay
/// before their moves: `{"F2.b0": ["grain", "print_down"]}`.
pub(crate) const FIELD: &str = "directions_before_moves";

/// A body's directions by the names of their fields in the design file.
const GRAIN: &str = "grain";
const PRINT_DOWN: &str = "print_down";

/// The bodies a feature moves as a whole and keeps the ids of.
fn moved_bodies(def: &FeatureDef) -> &[BodyUid] {
    match def {
        FeatureDef::Move(def) if !def.copy => &def.bodies,
        FeatureDef::Align(def) => &def.bodies,
        FeatureDef::BodyTransfer(def) => &def.bodies,
        _ => &[],
    }
}

/// What the features with these results moved `body` by, one after the
/// other: the rigid motions of those that kept its id (a Scale turns
/// nothing). A direction takes the turn of it.
pub(crate) fn body_turn<S>(results: &[FeatureResult<S>], body: BodyUid) -> Transform {
    let mut turn = Transform::IDENTITY;
    for result in results {
        // (A copy is a body of the feature itself, made where it is.)
        if result.uid == body.feature || !result.status.is_ok() {
            continue;
        }
        let Some(output) = result.output.as_deref() else {
            continue;
        };
        let Some(by) = output.moved.filter(Transform::is_rigid) else {
            continue;
        };
        let sets_it = |head: &ChangeHead| matches!(head, ChangeHead::Set(uid, _) if *uid == body);
        if output.changes.heads().iter().any(sets_it) {
            turn = by.after(&turn);
        }
    }
    turn
}

/// A direction turned by a motion, a unit vector. One that is not turned
/// keeps its numbers, and what rounding leaves of a zero is one again (a
/// quarter turn's cosine is 6e-17).
pub(crate) fn turned(direction: [f64; 3], by: &Transform) -> [f64; 3] {
    if by.linear == Transform::IDENTITY.linear {
        return direction;
    }
    let turned = by
        .apply_vector(direction)
        .map(|c| if c.abs() < 1e-14 { 0.0 } else { c });
    PrintDown::of(turned).map_or(direction, |unit| unit.0)
}

impl PrintDown {
    /// The direction on the body as `turn` left it ([`body_turn`]).
    pub(crate) fn shown(self, turn: &Transform) -> [f64; 3] {
        if self.is_as_it_lies() {
            self.0
        } else {
            turned(self.0, turn)
        }
    }

    /// The direction to keep for one that is `shown` on the body as `turn`
    /// left it.
    fn kept_for(shown: [f64; 3], turn: &Transform) -> Option<Self> {
        Self::of(turned(Self::of(shown)?.0, &inverse(turn)))
    }
}

impl BodyAttributes {
    /// The directions kept with the body.
    fn directions_mut(&mut self) -> impl Iterator<Item = &mut PrintDown> {
        [&mut self.grain, &mut self.print_down]
            .into_iter()
            .filter_map(Option::as_mut)
    }

    /// Turns the directions with the body's shape, which a command takes
    /// into other coordinates by `by` (mitcad#7678).
    #[doc(hidden)]
    pub fn turn_directions(&mut self, by: &Transform) {
        for kept in self.directions_mut() {
            kept.0 = turned(kept.0, by);
        }
    }

    /// Those kept as the body lay before its moves, by their names in the
    /// design file.
    fn directions_before_moves(&self) -> Vec<&'static str> {
        [(GRAIN, self.grain), (PRINT_DOWN, self.print_down)]
            .into_iter()
            .filter(|(_, kept)| kept.is_some_and(|kept| !kept.is_as_it_lies()))
            .map(|(name, _)| name)
            .collect()
    }
}

impl DocState {
    /// The bodies a feature of the timeline moves, wherever the marker is
    /// and whether it is suppressed or not, and those a Split for the print
    /// bed cut into pieces that one moves (a piece takes its body's
    /// direction down, `bed_split.rs`).
    fn bodies_moved(&self) -> BTreeSet<BodyUid> {
        let mut moved: BTreeSet<BodyUid> = BTreeSet::new();
        for entry in self.features.iter().rev() {
            moved.extend(moved_bodies(&entry.def));
            if let FeatureDef::SplitForBed(split) = &entry.def
                && moved.iter().any(|body| body.feature == entry.uid)
            {
                moved.insert(split.body);
            }
        }
        moved
    }

    /// What the design file lists in [`FIELD`]: of the bodies a feature
    /// moves, the directions kept as they lay before that. (Of the others
    /// both ways are the same, and an older MitCad needs no warning.)
    pub(crate) fn directions_to_write(&self) -> BTreeMap<BodyUid, Vec<&'static str>> {
        let kept: BTreeMap<BodyUid, Vec<&'static str>> = self
            .body_attributes
            .iter()
            .filter(|(uid, _)| self.body_names.contains_key(*uid))
            .map(|(uid, attributes)| (*uid, attributes.directions_before_moves()))
            .filter(|(_, names)| !names.is_empty())
            .collect();
        if kept.is_empty() {
            return kept;
        }
        let moved = self.bodies_moved();
        kept.into_iter()
            .filter(|(uid, _)| moved.contains(uid))
            .collect()
    }

    /// The directions of a design read from a file that lists `listed` in
    /// [`FIELD`]: another one of a body that a feature moves was saved
    /// before mitcad#7673, as the body lies.
    pub(crate) fn directions_as_read(&mut self, listed: &BTreeMap<BodyUid, BTreeSet<String>>) {
        if self
            .body_attributes
            .values()
            .all(|a| a.grain.is_none() && a.print_down.is_none())
        {
            return;
        }
        let moved = self.bodies_moved();
        for (uid, attributes) in &mut self.body_attributes {
            if !moved.contains(uid) {
                continue;
            }
            let has = |name: &str| listed.get(uid).is_some_and(|names| names.contains(name));
            for (name, kept) in [
                (GRAIN, &mut attributes.grain),
                (PRINT_DOWN, &mut attributes.print_down),
            ] {
                if let Some(kept) = kept.as_mut().filter(|_| !has(name)) {
                    *kept = kept.as_it_lies();
                }
            }
        }
    }

    /// The directions of the bodies that `features` make, now built in the
    /// coordinates of another component, `rebase` taking those they were
    /// built in to these (mitcad#7678). A direction kept as the body lies
    /// (`PrintDown::as_it_lies`) stays when another feature moves the
    /// body: that one takes it on, so it lies where it did.
    #[doc(hidden)]
    pub fn rebase_directions(&mut self, features: &BTreeSet<FeatureUid>, rebase: &Transform) {
        let moved = self.bodies_moved();
        let turns = |body: BodyUid, as_it_lies: bool| {
            features.contains(&body.feature) && !(as_it_lies && moved.contains(&body))
        };
        self.turn_kept_directions(&turns, rebase);
    }

    /// Turns the kept directions of the bodies that `turns` names with what
    /// makes these bodies (Reorient Design): `turns` gives a body and
    /// whether its direction is kept as it lies, and answers whether it
    /// turns.
    pub(super) fn turn_kept_directions(
        &mut self,
        turns: &dyn Fn(BodyUid, bool) -> bool,
        by: &Transform,
    ) {
        for (uid, attributes) in &mut self.body_attributes {
            for kept in attributes.directions_mut() {
                if turns(*uid, kept.is_as_it_lies()) {
                    kept.0 = turned(kept.0, by);
                }
            }
        }
    }
}

impl<K: Kernel> Document<K> {
    /// What the features before the marker moved a body by
    /// ([`body_turn`]).
    pub(super) fn body_turn(&self, uid: BodyUid) -> Transform {
        body_turn(&self.result.results, uid)
    }

    /// The direction to keep for `direction` (any length) set on a body as
    /// it lies at the marker; None without a length. `has`, the one it has,
    /// stays when it is shown the same.
    pub(super) fn direction_to_keep(
        &self,
        uid: BodyUid,
        direction: [f64; 3],
        has: Option<PrintDown>,
    ) -> Option<PrintDown> {
        let turn = self.body_turn(uid);
        let set = PrintDown::of(direction)?;
        let same = |has: &PrintDown| mitcad_vec3::distance(has.shown(&turn), set.0) <= 1e-12;
        has.filter(same)
            .or_else(|| PrintDown::kept_for(set.0, &turn))
    }

    /// The attributes of a body with its directions as they are on it at
    /// the marker, for a body made of its shape there that leaves the moves
    /// behind (a copy frozen into a base feature).
    pub(super) fn directions_made_own(&self, uid: BodyUid, attributes: &mut BodyAttributes) {
        let turn = self.body_turn(uid);
        for kept in attributes.directions_mut() {
            *kept = PrintDown::of(kept.shown(&turn)).unwrap_or(*kept);
        }
    }

    /// Directions that lie on a body as it is at the marker
    /// ([`Self::directions_made_own`]), turned to lie on the body as it is
    /// after the first `count` features and then moved by `by`: for a copy
    /// of that shape, which later moves of the body may still turn.
    pub(super) fn directions_frozen_after(
        &self,
        uid: BodyUid,
        count: usize,
        by: &Transform,
        attributes: &mut BodyAttributes,
    ) {
        let results = &self.result.results;
        let now = self.body_turn(uid);
        let then = body_turn(&results[..count.min(results.len())], uid);
        let turn = if then == now {
            *by
        } else {
            by.after(&then).after(&inverse(&now))
        };
        attributes.turn_directions(&turn);
    }

    /// The attributes of a body as [`Self::body_attributes`], its directions
    /// as they lie on it at the marker, for a body that takes its place with
    /// a history of its own, which may move it too (a derived part made its
    /// features): they are shown the same there, and the next edit settles
    /// them ([`Self::settle_body_directions`]).
    #[doc(hidden)]
    pub fn lay_directions(&self, uid: BodyUid, attributes: &mut BodyAttributes) {
        self.directions_made_own(uid, attributes);
        for kept in attributes.directions_mut() {
            *kept = kept.as_it_lies();
        }
    }

    /// Keeps the directions of a design saved before mitcad#7673 the new
    /// way in a state to be edited (`next`, this design's state): each turned
    /// back by what moves its body now, so that it is shown as it was and
    /// follows the body through the edit. One of a body that is not there,
    /// or that a feature fails to move, is not known to lie so and waits.
    pub(super) fn settle_body_directions(&self, next: &mut DocState) {
        for (uid, attributes) in &mut next.body_attributes {
            if !attributes.directions_mut().any(|d| d.is_as_it_lies())
                || self.body_shape(*uid).is_none()
                || self.move_fails(*uid)
            {
                continue;
            }
            let turn = self.body_turn(*uid);
            for kept in attributes.directions_mut() {
                if kept.is_as_it_lies()
                    && let Some(settled) = PrintDown::kept_for(kept.0, &turn)
                {
                    *kept = settled;
                }
            }
        }
    }

    /// Whether a feature that is to move the body failed.
    fn move_fails(&self, uid: BodyUid) -> bool {
        self.result
            .results
            .iter()
            .filter(|result| result.status.failure().is_some())
            .filter_map(|result| self.state.entry(result.uid))
            .any(|entry| moved_bodies(&entry.def).contains(&uid))
    }
}
