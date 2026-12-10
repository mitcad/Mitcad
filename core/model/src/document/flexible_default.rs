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

use std::collections::BTreeSet;

use super::DocState;
use crate::assembly::Flex;
use crate::features::FeatureDef;
use crate::ids::{ComponentUid, OccurrenceUid};

impl DocState {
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
        let active: Vec<_> = self.features[..self.marker.min(self.features.len())]
            .iter()
            .filter(|f| f.component == component && !f.suppressed)
            .collect();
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
            let (kind, slide, position, paths) = match &f.def {
                FeatureDef::Joint(j) => (
                    j.kind,
                    j.slide_axis,
                    &j.position,
                    [j.a.occurrence.0.first(), j.b.occurrence.0.first()],
                ),
                FeatureDef::AsBuiltJoint(j) => (
                    j.kind,
                    j.slide_axis,
                    &j.position,
                    [j.a.0.first(), j.b.0.first()],
                ),
                _ => continue,
            };
            // A side on the component's own bodies (an empty path) stays
            // with the placement; so do the parts held fixed.
            let held = |side: Option<&OccurrenceUid>| side.is_none_or(|o| fixed.contains(o));
            if paths.iter().all(|side| held(*side)) {
                continue;
            }
            // Both sides tied to each other by a rigid group.
            if let [Some(a), Some(b)] = paths
                && tied(&[*a]).contains(b)
            {
                continue;
            }
            let limits = self.joint_limits(f.uid);
            let travel = kind.motions(slide).into_iter().any(|motion| {
                !position.contains_key(&motion)
                    && match limits.get(&motion) {
                        Some((Some(min), Some(max))) => max - min > 1e-9,
                        _ => true,
                    }
            });
            if travel {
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
