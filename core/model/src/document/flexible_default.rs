// SPDX-License-Identifier: MIT
//! A new linked subassembly starts Flexible when it can move (mitcad#3608,
//! GitHub mitcad/Mitcad#1220).
//!
//! Insert Component and From an Open Design… with **Linked** (a whole
//! design with its components, configured or not, and another placement
//! of a linked component the design already has in the same options) make
//! the new placement Flexible (`Occurrence::flexible`, mitcad#1793) when
//! the mechanism it keeps has at least one joint with usable motion: a
//! joint or as-built joint of the linked component, or of a flexible
//! placement nested in it (as the design had it), not suppressed (a
//! configuration that suppresses it leaves it out of the link), with a
//! free motion that is not driven and whose limits leave it travel, and
//! that does not join two parts the design holds fixed (grounded, its own
//! bodies, or tied to those or to each other by a rigid group).
//! Rigid-only, fully held and jointless designs, flat links and copies stay
//! rigid. The default is applied in the insertion's own undo step; the
//! Browser's **Flexible** toggle overrides it, and nothing changes it later
//! (reading the file again, reopening, existing placements).
//!
//! The same joints say which parts of a component move apart
//! ([`DocState::parts_move_apart`]): Mount Component takes the holes of one
//! leaf of a hinge, not of both (mitcad#7928).

use std::collections::BTreeSet;

use super::DocState;
use crate::assembly::Flex;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{ComponentUid, OccurrenceUid};

/// A joint's or an as-built joint's two sides in its component: the
/// occurrence placed there that each is on, None for the component's own
/// geometry. None for another feature.
fn joint_sides(def: &FeatureDef) -> Option<[Option<OccurrenceUid>; 2]> {
    match def {
        FeatureDef::Joint(j) => Some([
            j.a.occurrence.0.first().copied(),
            j.b.occurrence.0.first().copied(),
        ]),
        FeatureDef::AsBuiltJoint(j) => Some([j.a.0.first().copied(), j.b.0.first().copied()]),
        _ => None,
    }
}

impl DocState {
    /// The features of `component` in effect at the marker.
    fn active_in(&self, component: ComponentUid) -> impl Iterator<Item = &FeatureEntry> {
        self.features[..self.marker.min(self.features.len())]
            .iter()
            .map(|f| &**f)
            .filter(move |f| f.component == component && !f.suppressed)
    }

    /// Whether a joint has a free motion that is not driven and whose
    /// limits leave it travel; false for another feature.
    fn joint_travels(&self, f: &FeatureEntry) -> bool {
        let (kind, slide, position) = match &f.def {
            FeatureDef::Joint(j) => (j.kind, j.slide_axis, &j.position),
            FeatureDef::AsBuiltJoint(j) => (j.kind, j.slide_axis, &j.position),
            _ => return false,
        };
        let limits = self.joint_limits(f.uid);
        kind.motions(slide).into_iter().any(|motion| {
            !position.contains_key(&motion)
                && match limits.get(&motion) {
                    Some((Some(min), Some(max))) => max - min > 1e-9,
                    _ => true,
                }
        })
    }

    /// Whether the joints of `parent` let its parts `a` and `b` move
    /// against each other (mitcad#7928): they join them, through other parts
    /// too, and neither rigid groups, grounding nor joints without travel
    /// hold them together. A part is an occurrence placed in `parent`, None
    /// its own geometry. Parts that no joint relates do not move apart by
    /// one: false.
    pub(super) fn parts_move_apart(
        &self,
        parent: ComponentUid,
        a: Option<OccurrenceUid>,
        b: Option<OccurrenceUid>,
    ) -> bool {
        if a == b {
            return false;
        }
        // The parts tied to each other, and those a joint moves.
        let mut held: Vec<Vec<Option<OccurrenceUid>>> = Vec::new();
        let mut moved: Vec<Vec<Option<OccurrenceUid>>> = Vec::new();
        // The grounded parts stay with the component's own geometry.
        let mut fixed = vec![None];
        fixed.extend(
            self.assembly
                .children(parent)
                .filter(|o| o.grounded)
                .map(|o| Some(o.uid)),
        );
        held.push(fixed);
        for f in self.active_in(parent) {
            if let FeatureDef::RigidGroup(g) = &f.def {
                held.extend(
                    g.joined_in_component()
                        .map(|members| members.into_iter().map(Some).collect()),
                );
            } else if let Some(sides) = joint_sides(&f.def) {
                if self.joint_travels(f) {
                    moved.push(sides.to_vec());
                } else {
                    held.push(sides.to_vec());
                }
            }
        }
        let reached = |ties: &[&Vec<Option<OccurrenceUid>>]| {
            let mut found = BTreeSet::from([a]);
            let mut grown = true;
            while grown {
                grown = false;
                for tie in ties {
                    if tie.iter().any(|part| found.contains(part)) {
                        for part in tie.iter() {
                            grown |= found.insert(*part);
                        }
                    }
                }
            }
            found.contains(&b)
        };
        let rigid: Vec<_> = held.iter().collect();
        let all: Vec<_> = held.iter().chain(&moved).collect();
        !reached(&rigid) && reached(&all)
    }

    /// Makes the new linked placement `occurrence` Flexible when its
    /// component's mechanism can move ([`DocState::starts_flexible`]),
    /// inside the insertion's undo step (mitcad#3608). A placement that
    /// is flexible already keeps its values.
    pub(super) fn flexible_by_default(&mut self, occurrence: OccurrenceUid) {
        let Some(component) = self.assembly.occurrence(occurrence).map(|o| o.component) else {
            return;
        };
        let linked = self
            .assembly
            .component(component)
            .is_some_and(|c| c.link.is_some() && c.library.is_none());
        if !linked || !self.starts_flexible(component) {
            return;
        }
        if let Some(o) = self.assembly.occurrence_mut(occurrence)
            && o.flexible.is_none()
        {
            o.flexible = Some(Flex::new());
        }
    }

    /// Whether a new placement of `component` starts Flexible
    /// (mitcad#3608): it has components in it, and its joints, or those of
    /// the flexible placements nested in it, have usable motion
    /// ([`DocState::moves_inside`]).
    pub(super) fn starts_flexible(&self, component: ComponentUid) -> bool {
        self.assembly
            .children(component)
            .any(|o| o.pattern.is_none())
            && self.moves_inside(component, &mut BTreeSet::new())
    }

    /// Whether a joint of `component` (or of a flexible placement nested
    /// in it) can move what it joins: see the module documentation.
    fn moves_inside(&self, component: ComponentUid, seen: &mut BTreeSet<ComponentUid>) -> bool {
        if !seen.insert(component) {
            return false;
        }
        let active: Vec<&FeatureEntry> = self.active_in(component).collect();
        // The rigid groups of the component, by their members.
        // Not those of the parts of a Flexible placement (mitcad#4009).
        let groups: Vec<Vec<OccurrenceUid>> = active
            .iter()
            .filter_map(|f| match &f.def {
                FeatureDef::RigidGroup(g) => g.joined_in_component(),
                _ => None,
            })
            .collect();
        // What a rigid group ties to `start`, through groups that share
        // members, `start` included.
        let tied = |start: &[OccurrenceUid]| -> BTreeSet<OccurrenceUid> {
            let mut held: BTreeSet<OccurrenceUid> = start.iter().copied().collect();
            let mut grown = true;
            while grown {
                grown = false;
                for members in &groups {
                    if members.iter().any(|o| held.contains(o)) {
                        for o in members {
                            grown |= held.insert(*o);
                        }
                    }
                }
            }
            held
        };
        let grounded: Vec<OccurrenceUid> = self
            .assembly
            .children(component)
            .filter(|o| o.grounded)
            .map(|o| o.uid)
            .collect();
        let fixed = tied(&grounded);
        for f in &active {
            let Some(sides) = joint_sides(&f.def) else {
                continue;
            };
            // A side on the component's own bodies (an empty path) stays
            // with the placement; so do the parts held fixed.
            let held = |side: &Option<OccurrenceUid>| side.is_none_or(|o| fixed.contains(&o));
            if sides.iter().all(held) {
                continue;
            }
            // Both sides tied to each other by a rigid group.
            if let [Some(a), Some(b)] = sides
                && tied(&[a]).contains(&b)
            {
                continue;
            }
            if self.joint_travels(f) {
                return true;
            }
        }
        // A flexible placement nested in it moves inside it too, as the
        // design has it (mitcad#1805).
        let nested: Vec<ComponentUid> = self
            .assembly
            .children(component)
            .filter(|o| o.pattern.is_none() && o.flexible.is_some())
            .map(|o| o.component)
            .collect();
        nested.into_iter().any(|c| self.moves_inside(c, seen))
    }
}
