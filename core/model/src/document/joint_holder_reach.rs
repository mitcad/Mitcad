// SPDX-License-Identifier: MIT
//! What the component that holds a joint's picks allows (mitcad#4005,
//! GitHub mitcad/Mitcad#1365), beside where it is ([`JointHolder`],
//! mitcad#1856): whether a feature can be made there from this design (a
//! linked design and the components inside it change only with their own
//! file), and, with the active component above the holder, whether making
//! the placements between them Flexible lets a feature of the active
//! component itself move the picks ([`FlexRoute`]): a part that the
//! holder's own joints, rigid groups and grounding do not place is free in
//! a Flexible placement, placed by the parent's joints alone (mitcad#2016).
//!
//! The holder question (`app/browser/JointHolderQuestion.cpp`) never offers
//! a holder this design cannot change: it offers Flexible where Flexible
//! frees the picks, else it says why in words and offers Edit in Place.
//! With the placements Flexible already and the picks free, nothing is
//! asked: the feature stays in the active component.

use std::collections::BTreeSet;

use super::Document;
use crate::assembly::Assembly;
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::joints::{
    HolderRelation, JointHolder, JointKind, JointsState, group_of, joined_in, listed,
    stays_in_solve,
};
use crate::kernel::Kernel;

/// What the component that holds a joint's picks allows (mitcad#4005).
#[derive(Debug, Clone, PartialEq)]
pub struct HolderReach {
    /// Whether a feature can be made in the holder from this design.
    pub editable: bool,
    /// The linked design the holder is, or is part of: it changes only
    /// with its own file (Edit in Place edits it there). None for a holder
    /// this design can change.
    pub linked: Option<ComponentUid>,
    /// With the active component above the holder
    /// ([`HolderRelation::Above`]): how a feature of the active component
    /// reaches the picks through Flexible placements. None otherwise, and
    /// when every pick is on one occurrence.
    pub flexible: Option<FlexRoute>,
}

/// The placements from the active component down to the holder of a
/// joint's picks, as Flexible would have them (mitcad#4005).
#[derive(Debug, Clone, PartialEq)]
pub struct FlexRoute {
    /// The occurrences from the active component down to the holder,
    /// outermost first: the first is placed in the active component, the
    /// last places the holder.
    pub chain: Vec<OccurrenceUid>,
    /// Those of the chain that are not Flexible yet, outermost first:
    /// Flexible makes them so (`set_occurrence_flexible`). Empty when the
    /// whole chain is Flexible already.
    pub make: Vec<OccurrenceUid>,
    /// Why a feature of the active component still could not move the
    /// picks with the chain Flexible, in words with component names only;
    /// None when it could.
    pub held: Option<String>,
}

impl FlexRoute {
    /// The chain is Flexible and the picks move in it: a feature of the
    /// active component joins them as they are.
    pub fn free(&self) -> bool {
        self.make.is_empty() && self.held.is_none()
    }
}

/// The linked design `component` is, or is part of (a design linked with
/// its components, mitcad#2209); None for a component of this design.
pub fn linked_owner(assembly: &Assembly, component: ComponentUid) -> Option<ComponentUid> {
    if assembly
        .component(component)
        .is_some_and(|c| c.link.is_some())
    {
        return Some(component);
    }
    assembly.linked_in(component)
}

/// What moves as one with the end of `path` (from `component`) in a
/// solve of `component`: the path down through the Flexible placements it
/// starts with, to the occurrence placed in the last of them (the
/// occurrence placed in `component` when it starts with a rigid one,
/// which moves whole), as a rigid group's member from a pick is
/// (`joints::rigid_group_members`).
fn moving_unit(assembly: &Assembly, path: &[OccurrenceUid]) -> Vec<OccurrenceUid> {
    let depth = path
        .iter()
        .take(path.len().saturating_sub(1))
        .take_while(|o| {
            assembly
                .occurrence(**o)
                .is_some_and(|o| o.flexible.is_some())
        })
        .count();
    path.iter().take(depth + 1).copied().collect()
}

/// What `component`'s rigid groups and rigid joints in effect (its own
/// ones, not those brought in through a flexible occurrence) hold
/// together with the pick `pick` (a path from `component`), each as its
/// [`moving_unit`]: the occurrences placed in the component, and the
/// parts of its Flexible placements by their paths. A rigid relation is
/// counted by each side's whole path (mitcad#4036): the relation a group
/// across levels holds a part of a Flexible placement by (mitcad#4012)
/// holds that part, not the whole placement, so another part of it stays
/// free.
fn held_together(
    assembly: &Assembly,
    joints: &JointsState,
    component: ComponentUid,
    pick: &[OccurrenceUid],
) -> BTreeSet<Vec<OccurrenceUid>> {
    // A unit and those its component's own rigid groups join to it there.
    let grouped = |unit: Vec<OccurrenceUid>| -> Vec<Vec<OccurrenceUid>> {
        match unit.as_slice() {
            [top] => group_of(&joints.groups, component, *top)
                .into_iter()
                .map(|o| vec![o])
                .collect(),
            _ => vec![unit],
        }
    };
    let mut set: BTreeSet<Vec<OccurrenceUid>> =
        grouped(moving_unit(assembly, pick)).into_iter().collect();
    loop {
        let before = set.len();
        for joint in &joints.active {
            if joint.component != component
                || !joint.under.is_empty()
                || joint.row.is_some()
                || joint.kind != JointKind::Rigid
                || joint.a.is_empty()
                || joint.b.is_empty()
            {
                continue;
            }
            let x = moving_unit(assembly, &joint.a);
            let y = moving_unit(assembly, &joint.b);
            if set.contains(&x) != set.contains(&y) {
                let other = if set.contains(&x) { y } else { x };
                set.extend(grouped(other));
            }
        }
        if set.len() == before {
            return set;
        }
    }
}

impl<K: Kernel> Document<K> {
    /// What the holder of a joint's picks allows (mitcad#4005): `holder`
    /// as [`crate::joints::joint_holder`] found it for `active`.
    pub fn joint_holder_reach(&self, holder: &JointHolder, active: ComponentUid) -> HolderReach {
        let a = &self.state.assembly;
        let flexible = if holder.relation == HolderRelation::Above && holder.error.is_none() {
            self.flex_route(holder, active)
        } else {
            None
        };
        HolderReach {
            editable: self.state.editable(holder.component).is_ok(),
            linked: linked_owner(a, holder.component),
            flexible,
        }
    }

    /// The placements between `active` and the holder, and whether with
    /// them Flexible a feature of `active` moves the picks: at least one
    /// pick's part moves in the last of them (a free part, or one its
    /// component's joints move), and the holder's own rigid groups and
    /// rigid joints do not hold all the picks together.
    fn flex_route(&self, holder: &JointHolder, active: ComponentUid) -> Option<FlexRoute> {
        let a = &self.state.assembly;
        let joints = self.joints_state();
        let start = if active == ComponentUid::ROOT {
            0
        } else {
            holder
                .path
                .iter()
                .position(|o| a.occurrence(*o).is_some_and(|o| o.component == active))?
                + 1
        };
        let chain = holder.path.get(start..)?.to_vec();
        let last = a.occurrence(*chain.last()?)?;
        let inside = last.component;
        let inside_name = a.name(inside);
        let last_name = a.occurrence_name(last.uid);
        let mut make = Vec::new();
        let mut held = None;
        for o in &chain {
            let placed = a.occurrence(*o)?;
            if placed.flexible.is_some() {
                continue;
            }
            // A placement inside a linked design is Flexible as the design
            // has it (mitcad#2209).
            if held.is_none() && self.state.editable(placed.parent).is_err() {
                held = Some(format!(
                    "{} is rigid in {}, which changes only in its own design",
                    a.occurrence_name(*o),
                    a.name(placed.parent)
                ));
            }
            make.push(*o);
        }
        // A new Flexible placement frees its parts (`Flex::new`); one made
        // Flexible by MitCad 0.63.0 or earlier does not.
        let free_parts = last.flexible.as_ref().is_none_or(|f| f.free_parts);
        let mut sets: Vec<BTreeSet<Vec<OccurrenceUid>>> = Vec::new();
        let mut fixed = Vec::new();
        let mut names = Vec::new();
        for pick in &holder.picks {
            let Some(top) = pick.first().copied() else {
                fixed.push(format!(
                    "{inside_name}'s own geometry moves only with {last_name}"
                ));
                continue;
            };
            let name = a.occurrence_name(top);
            // Named by what moves as one with it: a part of a Flexible
            // placement by its own name (mitcad#4036).
            let moving = moving_unit(a, pick);
            let held_name = moving
                .last()
                .map_or_else(|| name.clone(), |o| a.occurrence_name(*o));
            if !names.contains(&held_name) {
                names.push(held_name);
            }
            let unit = group_of(&joints.groups, inside, top);
            if let Some(stays) = unit
                .iter()
                .find_map(|m| a.occurrence(*m).filter(|o| stays_in_solve(o)))
            {
                fixed.push(if stays.grounded {
                    format!(
                        "{} is grounded in {inside_name}",
                        a.occurrence_name(stays.uid)
                    )
                } else {
                    format!(
                        "a pattern of {inside_name} places {}",
                        a.occurrence_name(stays.uid)
                    )
                });
            } else if !free_parts && !joined_in(joints, inside, &unit) {
                fixed.push(format!(
                    "{last_name} was made Flexible by an earlier version: make it rigid and \
                     Flexible again to free {name}"
                ));
            }
            sets.push(held_together(a, joints, inside, pick));
        }
        if held.is_none() && fixed.len() == holder.picks.len() {
            fixed.dedup();
            held = Some(listed(&fixed));
        }
        if held.is_none() && sets.len() >= 2 && sets.iter().all(|s| *s == sets[0]) {
            held = Some(format!(
                "a rigid group or a rigid joint of {inside_name} holds {} together",
                listed(&names)
            ));
        }
        Some(FlexRoute { chain, make, held })
    }

    /// What lets the parts of a linked design move in this one, for a
    /// refusal to change `uid`, an occurrence inside a linked design
    /// (mitcad#4005: Pose Component on its part): the placement of that
    /// design to make Flexible, by its name, or, when it is Flexible
    /// already, that its parts move through joints and constraints. None
    /// when `uid` is not inside a linked design or that design is placed
    /// other than once in a component this design can change.
    pub(crate) fn linked_flexible_pointer(&self, uid: OccurrenceUid) -> Option<String> {
        let a = &self.state.assembly;
        let parent = a.occurrence(uid)?.parent;
        let owner = linked_owner(a, parent)?;
        let mut placements = a
            .occurrences
            .iter()
            .filter(|o| o.component == owner && self.state.editable(o.parent).is_ok());
        let placement = placements.next()?;
        if placements.next().is_some() {
            return None;
        }
        let name = a.occurrence_name(placement.uid);
        Some(if placement.flexible.is_some() {
            format!(
                "{name} is Flexible: drag its free parts, or place them with joints and \
                 constraints of this design"
            )
        } else {
            format!(
                "To move its parts in this design, select Flexible on {name}'s row in the \
                 Browser and place them with joints and constraints"
            )
        })
    }
}
