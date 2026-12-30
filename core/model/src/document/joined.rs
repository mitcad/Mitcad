// SPDX-License-Identifier: MIT
//! What the joints, rigid groups, constraint sets and motion links of a
//! design join to each other (mitcad#7945, mitcad#7950), so that what one of
//! them placed stays where it is when it goes with something else or is left
//! broken ([`HeldSides`](super::HeldSides)).
//!
//! An occurrence's own transform is only where it was before its joints
//! placed it. So the occurrences of such a joint take the place they are at
//! as their own, and with them every occurrence that other joints, rigid
//! groups, constraint sets and motion links join to them. With the joint gone
//! from the solve nothing may be fixed any longer, and a joint between two
//! free sides moves its first side: the occurrence would go to its
//! neighbour's old place, or leave its rigid group behind. Where they all
//! are, every relation that is left holds and moves nothing. What is grounded
//! and what a pattern places stays by itself and joins nothing; a part of a
//! flexible occurrence that the joints of the assembly around it move joins
//! by itself, also when the flexible occurrence is grounded.

use std::collections::{BTreeMap, BTreeSet};

use super::Document;
use super::components::joint_paths;
use crate::features::FeatureDef;
use crate::ids::{FeatureUid, OccurrenceUid};
use crate::joints;
use crate::kernel::Kernel;

/// The paths from its own component of the occurrences that a joint, a rigid
/// group or a constraint set is on. None for others.
pub(super) fn relation_paths(def: &FeatureDef) -> Vec<&[OccurrenceUid]> {
    match def {
        FeatureDef::RigidGroup(group) => group
            .occurrences
            .iter()
            .map(|path| path.0.as_slice())
            .collect(),
        FeatureDef::ConstraintSet(set) => set
            .rows
            .iter()
            .flat_map(|row| row.origins())
            .map(|(_, origin)| origin.occurrence.0.as_slice())
            .collect(),
        _ => joint_paths(def),
    }
}

/// What a relation moves: an occurrence of its component (its uid alone), or
/// a part of a flexible one (the path to it).
type Moved = Vec<OccurrenceUid>;

/// The relations of a design that are in effect and what each can move.
#[derive(Debug, Clone, Default)]
pub(super) struct Joined {
    /// What each joint, rigid group and constraint set moves.
    moves: BTreeMap<FeatureUid, BTreeSet<Moved>>,
    /// Those that move each.
    joining: BTreeMap<Moved, Vec<FeatureUid>>,
    /// The two joints that each motion link couples.
    links: BTreeMap<FeatureUid, [FeatureUid; 2]>,
    /// The motion links of each joint.
    linking: BTreeMap<FeatureUid, Vec<FeatureUid>>,
}

impl Joined {
    /// The relations of `doc` as it is evaluated. Only those in effect: one
    /// that failed, is suppressed or comes after the timeline marker places
    /// nothing. Those inside a linked design are left out, as its file has
    /// their places.
    pub(super) fn of<K: Kernel>(doc: &Document<K>) -> Self {
        let in_effect: BTreeSet<FeatureUid> = doc
            .result
            .results
            .iter()
            .filter(|result| result.status.is_ok())
            .map(|result| result.uid)
            .collect();
        let entries = doc
            .state
            .features
            .iter()
            .filter(|entry| joints::applies(&entry.def) && in_effect.contains(&entry.uid))
            .filter(|entry| doc.state.editable(entry.component).is_ok());
        let mut joined = Self::default();
        for entry in entries {
            if let FeatureDef::MotionLink(link) = &entry.def {
                let coupled = [link.a.joint, link.b.joint];
                for joint in coupled {
                    joined.linking.entry(joint).or_default().push(entry.uid);
                }
                joined.links.insert(entry.uid, coupled);
                continue;
            }
            let mut moves = BTreeSet::new();
            for path in relation_paths(&entry.def) {
                moves.extend(moved_on(doc, path));
            }
            for moved in &moves {
                joined
                    .joining
                    .entry(moved.clone())
                    .or_default()
                    .push(entry.uid);
            }
            joined.moves.insert(entry.uid, moves);
        }
        joined
    }

    /// Every occurrence that a relation moves in its own component.
    pub(super) fn occurrences(&self) -> impl Iterator<Item = OccurrenceUid> + '_ {
        self.joining.keys().filter_map(|moved| alone(moved))
    }

    /// The joints, rigid groups and constraint sets in effect.
    pub(super) fn relations(&self) -> impl Iterator<Item = FeatureUid> + '_ {
        self.moves.keys().copied()
    }

    /// Whether `feature` is a joint, a rigid group or a constraint set in
    /// effect.
    pub(super) fn places(&self, feature: FeatureUid) -> bool {
        self.moves.contains_key(&feature)
    }

    /// The occurrences that the relations among `gone` can move with those
    /// that others join to them, and all those relations. Nothing is reached
    /// through one of `apart`. A motion link that goes keeps nothing by
    /// itself: it goes with a joint it couples, which tells whether what it
    /// placed stays.
    pub(super) fn reach(
        &self,
        gone: impl IntoIterator<Item = FeatureUid>,
        apart: &BTreeSet<FeatureUid>,
    ) -> (BTreeSet<OccurrenceUid>, BTreeSet<FeatureUid>) {
        let mut reached: BTreeSet<&Moved> = BTreeSet::new();
        let mut relations = BTreeSet::new();
        let mut open: Vec<FeatureUid> = gone.into_iter().filter(|uid| self.places(*uid)).collect();
        while let Some(uid) = open.pop() {
            if apart.contains(&uid) || !relations.insert(uid) {
                continue;
            }
            open.extend(self.links.get(&uid).into_iter().flatten());
            open.extend(self.linking.get(&uid).into_iter().flatten());
            for moved in self.moves.get(&uid).into_iter().flatten() {
                if reached.insert(moved) {
                    open.extend(self.joining.get(moved).into_iter().flatten());
                }
            }
        }
        let occurrences = reached
            .into_iter()
            .filter_map(|moved| alone(moved))
            .collect();
        (occurrences, relations)
    }
}

/// The occurrence that is moved itself, not a part of a flexible one.
fn alone(moved: &[OccurrenceUid]) -> Option<OccurrenceUid> {
    match moved {
        [occurrence] => Some(*occurrence),
        _ => None,
    }
}

/// What a relation on `path` can move: the first occurrence of the path when
/// nothing holds it, and the deepest part of a flexible occurrence on it that
/// the solve moves by itself, with what rigid groups join to that part.
fn moved_on<K: Kernel>(doc: &Document<K>, path: &[OccurrenceUid]) -> Vec<Moved> {
    let assembly = &doc.state.assembly;
    let mut moves = Vec::new();
    if let Some(first) = path.first()
        && assembly
            .occurrence(*first)
            .is_some_and(|occurrence| !joints::stays_in_solve(occurrence))
    {
        moves.push(vec![*first]);
    }
    let unit = (1..path.len())
        .rev()
        .find_map(|k| joints::flex_unit(assembly, &doc.result.joints, &path[..k], path[k]));
    if let Some(unit) = unit {
        for member in unit.members {
            let mut part = unit.under.clone();
            part.push(member);
            moves.push(part);
        }
    }
    moves
}
