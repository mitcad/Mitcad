// SPDX-License-Identifier: MIT
//! A mount dissolved (mitcad#4578; `reference/linked-designs.md`, "A mount
//! dissolved or removed"): its Build record dropped, everything it made kept as
//! it is, so that each of its features is edited on its own and Mount
//! Component no longer edits them.
//!
//! The timeline shows a mount as one cell, edited by Mount Component, which
//! writes over its joint, points and holes and makes its screws again. A
//! direct edit of one of them would be lost at the next mount edit, so the
//! application dissolves the mount first (after a warning) and then opens
//! the feature's own panel, as Convert to Features drops a part's record
//! and keeps its features.
//!
//! What stays: the component's occurrence and its joint, the linked
//! points, the holes and the hardware (each screw, washer and nut keeps its
//! own Build record as a fastener, no longer added by the mount). What
//! goes: the component's record (role `mounted`, its `adds` and its
//! `mount`), so that `build_mounts` no longer lists it and `build_mount_edit`
//! refuses it.
//!
//! A mount removed (`build_mount_remove`, the timeline cell's Delete): what
//! the mount made goes (its joint, points, holes and hardware, with what
//! depends on them, the profile's holes gone), and the component stays
//! where it is, unmounted.
//!
//! Which mounts of an operation (mitcad#7328, `mount_sets.rs`) a dissolve or
//! a removal takes, its caller says ([`MountsAsked`]): the whole operation,
//! the mount alone, or, as before it could say, the mounts of its repeated
//! or patterned set (mitcad#4374). The mounts that stay are joined as
//! `mount_sets::leave` leaves them.
//!
//! A mount taken out of its set (`build_mount_take_out`) stays a mount: its
//! place, joint, holes and hardware as they are, edited by Mount Component
//! alone.

use std::collections::{BTreeMap, BTreeSet};

use crate::connect::{RemovePlan, apply_remove};
use crate::mount_sets::{MountOperationKind, leave, mount_operation};
use crate::place::refuse;
use crate::prelude::*;
use crate::{BuildItem, BuildRole};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{DocState, Document, ModelError};

/// What a dissolve kept and changed.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MountDissolved {
    /// The components whose mounts were dissolved: the one asked for, and
    /// the other mounts of its repeated set.
    pub components: Vec<ComponentUid>,
    /// The features the mounts made, kept as they are: the joints, the
    /// points and holes, the hardware's derived parts and joints.
    pub features: Vec<FeatureUid>,
    /// The hardware (screws, washers, nuts) the mounts had added, kept as
    /// fasteners of their own.
    pub hardware: Vec<ComponentUid>,
}

/// Which mounts a dissolve or a removal takes (mitcad#7328; the commands'
/// `set`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MountsAsked {
    /// The mount and the others of its repeated or patterned set, as a
    /// command without `set` always took; one of a series alone.
    Set,
    /// Every mount of its operation.
    Operation,
    /// The mount alone.
    One,
}

/// What a mount taken out of its set left (mitcad#7328).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct MountTakenOut {
    /// The mounts that stay, the first one first.
    pub rest: Vec<ComponentUid>,
    /// What joins them now; None for one left alone.
    pub kind: Option<MountOperationKind>,
}

/// A mount dissolved (mitcad#4578).
pub trait MountDissolveBuild<K: Kernel> {
    /// Drops the Build record of the mounted component `component` (and of
    /// the other mounts `asked` takes), keeping its joint, points, holes and
    /// hardware as they are; one undo step `Dissolve the mount of <name>`
    /// (`Dissolve the <n> mounts of <name>` for an operation). Refused in
    /// words for a component that is not mounted.
    fn build_mount_dissolve(
        &mut self,
        component: ComponentUid,
        asked: MountsAsked,
    ) -> Result<MountDissolved, ModelError>;

    /// Removes the mount of the mounted component `component` (and the other
    /// mounts `asked` takes): its joint, linked points, holes and hardware
    /// go, with the features that depend on them; the component stays where
    /// it is, unmounted (no Build record). One undo step `Remove the mount
    /// of <name>` (`Remove the <n> mounts of <name>` for an operation).
    /// Refused in words for a component that is not mounted.
    fn build_mount_remove(
        &mut self,
        component: ComponentUid,
        asked: MountsAsked,
    ) -> Result<MountDissolved, ModelError>;

    /// Takes the mount of `component` out of its operation (mitcad#7328): a
    /// mount of its own from then on, with its place, joint, holes and
    /// hardware as they are; the others stay joined (`mount_sets.rs`). Only
    /// records change. One undo step `Take <name> out of <n> mounts`.
    /// Refused in words for a component that is not mounted or is mounted
    /// alone.
    fn build_mount_take_out(
        &mut self,
        component: ComponentUid,
    ) -> Result<MountTakenOut, ModelError>;
}

/// What a mount made, for a dissolve or a removal: the mounted components
/// asked for, the features (joints, points, holes, the hardware's derived
/// parts and joints) and the hardware; and the undo step's name.
struct MountParts {
    label: String,
    components: Vec<ComponentUid>,
    features: Vec<FeatureUid>,
    hardware: Vec<ComponentUid>,
}

/// What is asked of a mount, for the refusal of a component that is not
/// mounted: each command refuses with a whole message of its own, so that
/// no English verb is a parameter of a translated template (mitcad#4616).
#[derive(Clone, Copy)]
enum MountAction {
    Dissolve,
    Remove,
}

fn mount_parts<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    asked: MountsAsked,
    action: MountAction,
) -> Result<MountParts, ModelError> {
    let info = doc
        .part_info(component)
        .filter(|i| i.record.role == BuildRole::Mounted)
        .ok_or_else(|| {
            let name = doc.assembly().name(component);
            refuse(match action {
                MountAction::Dissolve => format!(
                    "{name} is not mounted by Mount Component: there is no mount to dissolve"
                ),
                MountAction::Remove => {
                    format!("{name} is not mounted by Mount Component: there is no mount to remove")
                }
            })
        })?;
    let mut components: Vec<ComponentUid> = vec![component];
    match asked {
        MountsAsked::One => {}
        // The whole repeated set: its lead and every mount that names it.
        MountsAsked::Set => {
            let lead = info.record.set.unwrap_or(component);
            for member in std::iter::once(lead).chain(doc.set_members(lead)) {
                let mounted = doc
                    .part_info(member)
                    .is_some_and(|i| i.record.role == BuildRole::Mounted);
                if mounted && !components.contains(&member) {
                    components.push(member);
                }
            }
        }
        MountsAsked::Operation => {
            if let Some(operation) = mount_operation(doc.assembly(), component) {
                components = operation.mounts;
            }
        }
    }
    // An operation is named by its first mount and how many it made, a
    // mount alone by its component; a set asked for as before, as before.
    let label = match (asked, components.len()) {
        (MountsAsked::Operation, n) if n > 1 => {
            let name = doc.assembly().name(components[0]);
            match action {
                MountAction::Dissolve => format!("Dissolve the {n} mounts of {name}"),
                MountAction::Remove => format!("Remove the {n} mounts of {name}"),
            }
        }
        _ => match action {
            MountAction::Dissolve => format!("Dissolve the mount of {}", info.name),
            MountAction::Remove => format!("Remove the mount of {}", info.name),
        },
    };
    let mut features: Vec<FeatureUid> = Vec::new();
    let mut hardware: Vec<ComponentUid> = Vec::new();
    for c in &components {
        let Some(record) = doc.part_info(*c).map(|i| i.record) else {
            continue;
        };
        features.extend(record.joint);
        for item in &record.adds {
            match item {
                BuildItem::Feature(f) => features.push(*f),
                BuildItem::Component(h) => {
                    hardware.push(*h);
                    if let Some(r) = doc.part_info(*h).map(|i| i.record) {
                        features.extend(r.part);
                        features.extend(r.joint);
                    }
                }
            }
        }
    }
    let mut seen = BTreeSet::new();
    features.retain(|f| seen.insert(*f));
    let mut seen = BTreeSet::new();
    hardware.retain(|h| seen.insert(*h));
    Ok(MountParts {
        label,
        components,
        features,
        hardware,
    })
}

/// A mount's or an operation's removal worked out on the document as it is.
pub(crate) struct MountRemoval {
    pub label: String,
    pub components: Vec<ComponentUid>,
    pub features: Vec<FeatureUid>,
    pub hardware: Vec<ComponentUid>,
    plans: Vec<RemovePlan>,
    occurrences: Vec<OccurrenceUid>,
    held: BTreeMap<OccurrenceUid, Transform>,
}

pub(crate) fn plan_mount_removal<K: Kernel>(
    doc: &Document<K>,
    component: ComponentUid,
    asked: MountsAsked,
) -> Result<MountRemoval, ModelError> {
    let MountParts {
        label,
        components,
        features,
        hardware,
    } = mount_parts(doc, component, asked, MountAction::Remove)?;
    // The hardware goes as Build's Remove takes a part (its derived part,
    // its joint, what depends on them).
    let mut plans = Vec::new();
    for h in &hardware {
        if doc.part_info(*h).is_some() {
            plans.push(doc.plan_remove(*h)?);
        }
    }
    // The mounted components stay where their joints put them.
    let occurrences: Vec<OccurrenceUid> = components
        .iter()
        .flat_map(|c| doc.assembly().occurrences_of(*c).map(|o| o.uid))
        .collect();
    let held = doc.held_placements(occurrences.iter().copied());
    Ok(MountRemoval {
        label,
        components,
        features,
        hardware,
        plans,
        occurrences,
        held,
    })
}

impl MountRemoval {
    /// Takes the mounts out of a state; their components stay.
    pub(crate) fn apply(&self, state: &mut DocState) -> Result<MountDissolved, ModelError> {
        leave(
            &mut state.assembly,
            &self.components.iter().copied().collect::<BTreeSet<_>>(),
        );
        state.hold_placements(self.occurrences.iter().copied(), &self.held);
        let mut removed: Vec<FeatureUid> = Vec::new();
        for plan in &self.plans {
            removed.extend(apply_remove(state, plan)?.features);
        }
        let alive: BTreeSet<FeatureUid> = self
            .features
            .iter()
            .copied()
            .filter(|f| state.position(*f).is_some())
            .collect();
        if !alive.is_empty() {
            let mut all = alive.clone();
            all.extend(state.dependents(&alive));
            removed.extend(state.remove_features(&all));
        }
        for c in &self.components {
            if let Some(def) = state.assembly.component_mut(*c) {
                def.build = None;
            }
        }
        let mut seen = BTreeSet::new();
        removed.retain(|f| seen.insert(*f));
        Ok(MountDissolved {
            components: self.components.clone(),
            features: removed,
            hardware: self.hardware.clone(),
        })
    }
}

impl<K: Kernel> MountDissolveBuild<K> for Document<K> {
    fn build_mount_dissolve(
        &mut self,
        component: ComponentUid,
        asked: MountsAsked,
    ) -> Result<MountDissolved, ModelError> {
        let MountParts {
            label,
            components,
            features,
            hardware,
        } = mount_parts(self, component, asked, MountAction::Dissolve)?;
        let dissolved = MountDissolved {
            components: components.clone(),
            features,
            hardware: hardware.clone(),
        };
        self.apply(move |state| {
            leave(
                &mut state.assembly,
                &components.iter().copied().collect::<BTreeSet<_>>(),
            );
            for c in &components {
                if let Some(def) = state.assembly.component_mut(*c) {
                    def.build = None;
                }
            }
            // The hardware stays a fastener of its own, no longer the
            // mount's.
            for h in &hardware {
                if let Some(record) = state
                    .assembly
                    .component_mut(*h)
                    .and_then(|d| d.build.as_mut())
                    .filter(|r| r.added_by.is_some_and(|by| components.contains(&by)))
                {
                    record.added_by = None;
                }
            }
            Ok((label, dissolved))
        })
    }

    fn build_mount_remove(
        &mut self,
        component: ComponentUid,
        asked: MountsAsked,
    ) -> Result<MountDissolved, ModelError> {
        let removal = plan_mount_removal(self, component, asked)?;
        let held = self.held_sides();
        self.apply_deletion(|state| {
            let removed = removal.apply(state)?;
            // What is joined to the component stays with it (mitcad#7950).
            state.hold_sides(removed.features.iter().copied(), &BTreeSet::new(), &held);
            Ok((removal.label.clone(), removed))
        })
    }

    fn build_mount_take_out(
        &mut self,
        component: ComponentUid,
    ) -> Result<MountTakenOut, ModelError> {
        let name = self.assembly().name(component);
        if !self
            .part_info(component)
            .is_some_and(|i| i.record.role == BuildRole::Mounted)
        {
            return Err(refuse(format!(
                "{name} is not mounted by Mount Component: there is no mount to take out"
            )));
        }
        let Some(operation) = mount_operation(self.assembly(), component) else {
            return Err(refuse(format!(
                "{name} is mounted on its own: there is no set to take it out of"
            )));
        };
        let label = format!("Take {name} out of {} mounts", operation.mounts.len());
        self.apply(move |state| {
            leave(&mut state.assembly, &BTreeSet::from([component]));
            Ok((label, ()))
        })?;
        let rest: Vec<ComponentUid> = operation
            .mounts
            .into_iter()
            .filter(|c| *c != component)
            .collect();
        let kind = rest
            .first()
            .and_then(|c| mount_operation(self.assembly(), *c))
            .map(|o| o.kind);
        Ok(MountTakenOut { rest, kind })
    }
}
