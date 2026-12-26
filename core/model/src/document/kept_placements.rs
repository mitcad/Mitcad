// SPDX-License-Identifier: MIT
//! Discard History with Flatten: the linked, library, BUILD and sheet metal
//! components that stay placed, directly in the flattened component
//! (mitcad#6654).
//!
//! An occurrence in a sub-assembly is one, however many times the
//! sub-assembly is placed. Each of those placements has an occurrence of its
//! own afterwards ([`StandIns`]): the first the occurrence itself when its
//! sub-assembly goes, the others new ones. A sub-assembly that is placed
//! outside the flattened component too keeps the occurrence it has.
//!
//! What the design keeps by the occurrence alone, not by a path, is about
//! each of those that stand for it: its flags, its Show When condition, its
//! properties, its light bulb in Display States, and its values of its
//! component's joints, also those that a flexible occurrence above it, a
//! motion study or an Assembly Position had for the placement. What is kept
//! by a path follows in `taken_in.rs` and `discard_history.rs`.

use std::collections::{BTreeMap, BTreeSet};

use super::DocState;
use crate::assembly::{Flex, Occurrence};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::joints::Motion;
use crate::properties::PropertyOwner;
use crate::transform::Transform;

/// The occurrence that stands for each placement that stays, by the
/// occurrences that led to it from the flattened component before.
#[doc(hidden)]
pub type StandIns = BTreeMap<Vec<OccurrenceUid>, OccurrenceUid>;

/// A placement in the flattened component that stays.
#[derive(Debug, Clone)]
#[doc(hidden)]
pub struct KeptPlacement {
    /// The occurrences from the component down to it, itself the last.
    pub below: Vec<OccurrenceUid>,
    /// Its place in the component's coordinates.
    pub transform: Transform,
    /// The occurrence itself stands for it; else a new one does.
    pub itself: bool,
}

/// The joint, its motion and the flexible occurrence of a kept value.
type ValueAt<T> = fn(&mut T) -> (FeatureUid, Motion, &mut Option<OccurrenceUid>);

impl DocState {
    /// The placements at `staying`, paths down from `component`, as they
    /// are kept: `transforms` has the place of each. `gone` are the
    /// occurrences placed directly in the component that go. Answers the
    /// components that nothing places afterwards too.
    #[doc(hidden)]
    pub fn kept_placements(
        &self,
        component: ComponentUid,
        inside: &BTreeSet<ComponentUid>,
        gone: &BTreeSet<OccurrenceUid>,
        mut staying: Vec<(Vec<OccurrenceUid>, Transform)>,
    ) -> (Vec<KeptPlacement>, BTreeSet<ComponentUid>) {
        // (In the order the sub-assemblies were placed.)
        staying.sort_by(|(a, _), (b, _)| a.cmp(b));
        let mut after = self.assembly.clone();
        for (below, _) in &staying {
            if below.len() > 1
                && let Some(placed) = below.last().and_then(|o| self.assembly.occurrence(*o))
            {
                after.place_numbered(placed.component, component, Transform::IDENTITY, 0);
            }
        }
        after.occurrences.retain(|o| !gone.contains(&o.uid));
        let mut unplaced = BTreeSet::new();
        loop {
            let orphan: Vec<ComponentUid> = inside
                .iter()
                .copied()
                .filter(|c| {
                    *c != component
                        && after.component(*c).is_some()
                        && after.occurrences_of(*c).next().is_none()
                })
                .collect();
            if orphan.is_empty() {
                break;
            }
            for c in orphan {
                after.remove(c);
                unplaced.insert(c);
            }
        }
        let mut stood = BTreeSet::new();
        let kept = staying
            .into_iter()
            .filter_map(|(below, transform)| {
                let last = *below.last()?;
                let left = self
                    .assembly
                    .occurrence(last)
                    .is_some_and(|o| o.parent == component || unplaced.contains(&o.parent));
                let itself = left && stood.insert(last);
                Some(KeptPlacement {
                    below,
                    transform,
                    itself,
                })
            })
            .collect();
        (kept, unplaced)
    }

    /// The flexible occurrences on the path `below` that move the joints of
    /// the last one's component: how many of its last ones are, one after
    /// another.
    fn flexible_run(&self, below: &[OccurrenceUid]) -> usize {
        let flexible = |o: &&OccurrenceUid| {
            self.assembly
                .occurrence(**o)
                .is_some_and(|o| o.flexible.is_some())
        };
        below.iter().rev().take_while(flexible).count()
    }

    /// Whether a joint is one that a flexible occurrence of `component`
    /// moves for itself alone.
    fn moved_in(&self, component: ComponentUid, joint: FeatureUid) -> bool {
        self.entry(joint).is_some_and(|entry| {
            !self
                .assembly
                .flexible_paths(component, entry.component)
                .is_empty()
        })
    }

    /// The values of its joints a flexible occurrence has at the path
    /// `below`: those of the flexible occurrences it is in over its own.
    fn flex_at(&self, below: &[OccurrenceUid]) -> Option<Flex> {
        let placed = self.assembly.occurrence(*below.last()?)?;
        let mut flex = placed.flexible.clone()?;
        let first = below.len() - self.flexible_run(below);
        for at in (first..below.len() - 1).rev() {
            let Some(outer) = self
                .assembly
                .occurrence(below[at])
                .and_then(|o| o.flexible.as_ref())
            else {
                break;
            };
            for (own, over) in [
                (&mut flex.position, &outer.position),
                (&mut flex.start, &outer.start),
            ] {
                for (joint, motions) in over {
                    if self.moved_in(placed.component, *joint) {
                        own.entry(*joint).or_default().extend(motions);
                    }
                }
            }
            for part in &outer.placements {
                if let Some(path) = part.path.strip_prefix(&below[at + 1..])
                    && !path.is_empty()
                {
                    flex.keep_placement(path.to_vec(), part.transform);
                }
            }
        }
        Some(flex)
    }

    /// Places what stays of the flattened `component` in it. The
    /// occurrences that go are still there, and are the caller's.
    #[doc(hidden)]
    pub fn place_kept(&mut self, component: ComponentUid, kept: &[KeptPlacement]) -> StandIns {
        struct Source {
            was: Occurrence,
            flexible: Option<Flex>,
            /// An occurrence above it is hidden, which hid it.
            hidden: bool,
            condition: Option<String>,
        }
        // (Read before any of them changes: several may be of one.)
        let sources: Vec<(&KeptPlacement, Source)> = kept
            .iter()
            .filter_map(|one| {
                let (last, above) = one.below.split_last()?;
                let was = self.assembly.occurrence(*last)?.clone();
                let hidden = above
                    .iter()
                    .any(|o| self.assembly.occurrence(*o).is_some_and(|o| !o.visible));
                let condition = self.bindings.occurrence_visible_when.get(last).cloned();
                let source = Source {
                    flexible: self.flex_at(&one.below),
                    was,
                    hidden,
                    condition,
                };
                Some((one, source))
            })
            .collect();
        let mut numbers: BTreeMap<ComponentUid, u32> = BTreeMap::new();
        let mut stand_ins = StandIns::new();
        for (one, source) in sources {
            let was = source.was;
            let uid = if one.itself {
                was.uid
            } else {
                let number = numbers
                    .entry(was.component)
                    .or_insert_with(|| self.assembly.next_number(was.component));
                let uid =
                    self.assembly
                        .place_numbered(was.component, component, one.transform, *number);
                *number += 1;
                self.copy_kept_by_occurrence(was.uid, uid);
                uid
            };
            if let Some(o) = self.assembly.occurrence_mut(uid) {
                o.parent = component;
                o.transform = one.transform;
                o.pattern = None;
                o.grounded = was.grounded;
                o.visible = was.visible && !source.hidden;
                o.transparent = was.transparent;
                o.folder = was.folder;
                o.flexible = source.flexible;
            }
            // (Hidden as by its light bulb, which ends a condition.)
            match source.condition.filter(|_| !source.hidden) {
                Some(text) => self.bindings.occurrence_visible_when.insert(uid, text),
                None => self.bindings.occurrence_visible_when.remove(&uid),
            };
            stand_ins.insert(one.below.clone(), uid);
        }
        stand_ins
    }

    /// The properties of an occurrence and its light bulb in the Display
    /// States, for `copy` as well.
    fn copy_kept_by_occurrence(&mut self, of: OccurrenceUid, copy: OccurrenceUid) {
        let owned = self.properties.owners.get(&PropertyOwner::Occurrence(of));
        if let Some(sets) = owned.cloned() {
            self.properties
                .owners
                .insert(PropertyOwner::Occurrence(copy), sets);
        }
        for saved in &mut self.display_states {
            if let Some(shown) = saved.occurrences.get(&of).copied() {
                saved.occurrences.insert(copy, shown);
            }
        }
    }

    /// Which placements that stay a joint's value kept for a flexible
    /// occurrence moves, each with how deep that occurrence was on its path;
    /// for [`DocState::follow_kept_joints`], before anything changes.
    #[doc(hidden)]
    pub fn kept_joints(&self, kept: &[KeptPlacement]) -> KeptJoints {
        let keys = self.motion_studies.iter().flat_map(|s| &s.keys);
        let values = self.assembly_positions.iter().flat_map(|p| &p.joints);
        let named: BTreeSet<(FeatureUid, OccurrenceUid)> = keys
            .filter_map(|key| Some((key.joint, key.occurrence?)))
            .chain(values.filter_map(|value| Some((value.joint, value.occurrence?))))
            .collect();
        let mut out = KeptJoints::new();
        for (joint, occurrence) in named {
            let mut moved = Vec::new();
            for one in kept {
                let first = one.below.len() - self.flexible_run(&one.below);
                let depth = one.below.iter().position(|o| *o == occurrence);
                let placed = one.below.last().and_then(|o| self.assembly.occurrence(*o));
                if let Some(depth) = depth.filter(|depth| *depth >= first)
                    && placed.is_some_and(|o| self.moved_in(o.component, joint))
                {
                    moved.push((one.below.clone(), depth));
                }
            }
            if !moved.is_empty() {
                out.insert((joint, occurrence), moved);
            }
        }
        out
    }

    /// After the change: motion studies and Assembly Positions move the
    /// joints of what stays placed for the occurrences that stand for it.
    #[doc(hidden)]
    pub fn follow_kept_joints(&mut self, joints: &KeptJoints, stand_ins: &StandIns) {
        if joints.is_empty() {
            return;
        }
        let stays = |o: OccurrenceUid| self.assembly.occurrence(o).is_some();
        for study in &mut self.motion_studies {
            lead_values(&mut study.keys, joints, stand_ins, &stays, |key| {
                (key.joint, key.motion, &mut key.occurrence)
            });
        }
        for position in &mut self.assembly_positions {
            lead_values(&mut position.joints, joints, stand_ins, &stays, |value| {
                (value.joint, value.motion, &mut value.occurrence)
            });
        }
    }
}

/// By a joint and the flexible occurrence its value is kept for: the paths
/// of the placements that stay and that it moves, with how deep that
/// occurrence was on each.
#[doc(hidden)]
pub type KeptJoints = BTreeMap<(FeatureUid, OccurrenceUid), Vec<(Vec<OccurrenceUid>, usize)>>;

/// The values of a study or a Position, each for the occurrences that stand
/// for the placements it moved. Of two for one, the outer occurrence's holds,
/// as it did.
fn lead_values<T: Clone>(
    values: &mut Vec<T>,
    joints: &KeptJoints,
    stand_ins: &StandIns,
    stays: &dyn Fn(OccurrenceUid) -> bool,
    at: ValueAt<T>,
) {
    let led =
        |joint: FeatureUid, occurrence: Option<OccurrenceUid>| -> Vec<(OccurrenceUid, usize)> {
            occurrence
                .and_then(|o| joints.get(&(joint, o)))
                .into_iter()
                .flatten()
                .filter_map(|(below, depth)| Some((*stand_ins.get(below)?, *depth)))
                .collect()
        };
    let mut outermost: BTreeMap<(FeatureUid, Motion, OccurrenceUid), usize> = BTreeMap::new();
    for value in values.iter_mut() {
        let (joint, motion, occurrence) = at(value);
        for (stand_in, depth) in led(joint, *occurrence) {
            let known = outermost.entry((joint, motion, stand_in)).or_insert(depth);
            *known = depth.min(*known);
        }
    }
    if outermost.is_empty() {
        return;
    }
    for mut value in std::mem::take(values) {
        let (joint, motion, occurrence) = at(&mut value);
        let was = *occurrence;
        let led = led(joint, was);
        let stands = |o: OccurrenceUid| led.iter().any(|(stand_in, _)| *stand_in == o);
        if led.is_empty() || was.is_some_and(|o| stays(o) && !stands(o)) {
            values.push(value.clone());
        }
        for (stand_in, depth) in &led {
            if outermost.get(&(joint, motion, *stand_in)) == Some(depth) {
                *at(&mut value).2 = Some(*stand_in);
                values.push(value.clone());
            }
        }
    }
}
