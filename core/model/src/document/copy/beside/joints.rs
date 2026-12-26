// SPDX-License-Identifier: MIT
//! The values of joints kept beside the joints follow an occurrence made
//! unique (mitcad#6507): a flexible occurrence's own values and the places
//! of its free parts ([`Flex`]), the keys of motion studies and the values
//! of Assembly Positions. All name joints by their uids, and the last two
//! may name a flexible occurrence whose own value it is.
//!
//! The copy has joints of its own. Where a value moved a joint through the
//! occurrence only, it is the copy's joint's now; where it moved it through
//! others as well, the copy's joint gets the same value beside it, so that
//! playing a study or showing a Position moves what it moved.

use super::{Beside, Placed};
use crate::assembly::Flex;
use crate::document::DocState;
use crate::features::OccurrencePath;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};

/// The copy's joint, and the flexible occurrence, a value goes to.
struct Led {
    joint: FeatureUid,
    occurrence: Option<OccurrenceUid>,
    /// The original's joint keeps the value as well.
    beside: bool,
}

/// The joint and the flexible occurrence of a kept value.
type JointAt<T> = fn(&mut T) -> (&mut FeatureUid, &mut Option<OccurrenceUid>);

impl Beside<'_> {
    /// Where a value of `joint` goes that is kept for `occurrence` alone
    /// (None: for the joint in its own component); None when it stays.
    fn joint(&self, joint: FeatureUid, occurrence: Option<OccurrenceUid>) -> Option<Led> {
        let assembly = &self.source.assembly;
        let owner = self.source.entry(joint)?.component;
        let through = |o: &OccurrenceUid| self.reach.through.contains(o);
        let mut copied = occurrence;
        let placed = match occurrence {
            None => self.placed(ComponentUid::ROOT, owner),
            Some(o) if through(&o) => Placed {
                through: true,
                elsewhere: false,
            },
            Some(o) => {
                let flexible = assembly.occurrence(o)?;
                if let Some(copy) = self.copy.occurrences.get(&o) {
                    // One placed inside: the copy has its own.
                    copied = Some(*copy);
                    self.placed(ComponentUid::ROOT, flexible.parent)
                } else {
                    // One outside, which moves the joint through flexible
                    // occurrences nested in it.
                    let mut placed = Placed {
                        through: false,
                        elsewhere: false,
                    };
                    for path in assembly.flexible_paths(flexible.component, owner) {
                        if path.iter().any(through) {
                            placed.through = true;
                        } else {
                            placed.elsewhere = true;
                        }
                    }
                    placed
                }
            }
        };
        let led = Led {
            joint: self.copy.features.get(&joint).copied().unwrap_or(joint),
            occurrence: copied,
            beside: placed.elsewhere,
        };
        let changed = led.joint != joint || led.occurrence != occurrence;
        (placed.through && changed).then_some(led)
    }

    fn joint_values<T: Clone>(&self, items: &mut Vec<T>, at: JointAt<T>) {
        let mut i = 0;
        while i < items.len() {
            let (joint, occurrence) = at(&mut items[i]);
            if let Some(led) = self.joint(*joint, *occurrence) {
                if led.beside {
                    let mut copy = items[i].clone();
                    let (joint, occurrence) = at(&mut copy);
                    (*joint, *occurrence) = (led.joint, led.occurrence);
                    i += 1;
                    items.insert(i, copy);
                } else {
                    (*joint, *occurrence) = (led.joint, led.occurrence);
                }
            }
            i += 1;
        }
    }

    /// The own values of the flexible `occurrence`, which is not placed in
    /// the copied component.
    fn flex(&self, occurrence: OccurrenceUid, flex: &Flex) -> Flex {
        if self.reach.through.contains(&occurrence) {
            // What a component shared with the original has stays as it is.
            return flex.remapped(
                &|joint| Some(self.copy.features.get(&joint).copied().unwrap_or(joint)),
                &|part| Some(self.copy.occurrences.get(&part).copied().unwrap_or(part)),
            );
        }
        let mut flex = flex.clone();
        for values in [&mut flex.position, &mut flex.start] {
            for joint in values.keys().copied().collect::<Vec<_>>() {
                let Some(led) = self.joint(joint, Some(occurrence)) else {
                    continue;
                };
                let motions = if led.beside {
                    values.get(&joint).cloned()
                } else {
                    values.remove(&joint)
                };
                if let Some(motions) = motions {
                    values.insert(led.joint, motions);
                }
            }
        }
        for part in &mut flex.placements {
            let mut path = OccurrencePath(std::mem::take(&mut part.path));
            self.lead(&mut path);
            part.path = path.0;
        }
        flex
    }
}

impl DocState {
    /// After Make Unique: the values of joints move what they moved (the
    /// module documentation).
    pub(super) fn follow_unique_joints(&mut self, beside: &Beside<'_>) {
        for study in &mut self.motion_studies {
            beside.joint_values(&mut study.keys, |key| (&mut key.joint, &mut key.occurrence));
        }
        for position in &mut self.assembly_positions {
            beside.joint_values(&mut position.joints, |value| {
                (&mut value.joint, &mut value.occurrence)
            });
        }
        // (Those placed in the copied component have their copies' joints
        // already, `copy_component_sharing`.)
        for o in &beside.source.assembly.occurrences {
            if beside.copy.occurrences.contains_key(&o.uid) {
                continue;
            }
            if let Some(flex) = &o.flexible
                && let Some(placed) = self.assembly.occurrence_mut(o.uid)
            {
                placed.flexible = Some(beside.flex(o.uid, flex));
            }
        }
    }
}
