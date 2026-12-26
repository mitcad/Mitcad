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
//! refuses it. The mounts of a repeated set (mitcad#4374) are edited as one
//! set, so the whole set is dissolved together.
//!
//! A mount removed (`build_mount_remove`, the timeline cell's Delete): what
//! the mount made goes (its joint, points, holes and hardware, with what
//! depends on them, the profile's holes gone), and the component stays
//! where it is, unmounted. A repeated set's mounts go together, as they
//! dissolve together.

use std::collections::{BTreeMap, BTreeSet};

use crate::connect::apply_remove;
use crate::place::refuse;
use crate::prelude::*;
use crate::{BuildItem, BuildRole};
use mitcad_model::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::kernel::Kernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ModelError};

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

/// A mount dissolved (mitcad#4578).
pub trait MountDissolveBuild<K: Kernel> {
    /// Drops the Build record of the mounted component `component` (and of
    /// the other mounts of its repeated set), keeping its joint, points,
    /// holes and hardware as they are; one undo step `Dissolve the mount of
    /// <name>`. Refused in words for a component that is not mounted.
    fn build_mount_dissolve(
        &mut self,
        component: ComponentUid,
    ) -> Result<MountDissolved, ModelError>;

    /// Removes the mount of the mounted component `component` (and the other
    /// mounts of its repeated set): its joint, linked points, holes and
    /// hardware go, with the features that depend on them; the component
    /// stays where it is, unmounted (no Build record). One undo step
    /// `Remove the mount of <name>`. Refused in words for a component that
    /// is not mounted.
    fn build_mount_remove(&mut self, component: ComponentUid)
    -> Result<MountDissolved, ModelError>;
}

/// What a mount made, for a dissolve or a removal: the mounted components
/// of its set, the features (joints, points, holes, the hardware's derived
/// parts and joints) and the hardware; and the name of the one asked for.
struct MountParts {
    name: String,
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
    // The whole repeated set: its lead and every mount that names it.
    let lead = info.record.set.unwrap_or(component);
    let mut components: Vec<ComponentUid> = vec![component];
    for member in std::iter::once(lead).chain(doc.set_members(lead)) {
        let mounted = doc
            .part_info(member)
            .is_some_and(|i| i.record.role == BuildRole::Mounted);
        if mounted && !components.contains(&member) {
            components.push(member);
        }
    }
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
        name: info.name,
        components,
        features,
        hardware,
    })
}

impl<K: Kernel> MountDissolveBuild<K> for Document<K> {
    fn build_mount_dissolve(
        &mut self,
        component: ComponentUid,
    ) -> Result<MountDissolved, ModelError> {
        let MountParts {
            name,
            components,
            features,
            hardware,
        } = mount_parts(self, component, MountAction::Dissolve)?;
        let label = format!("Dissolve the mount of {name}");
        let dissolved = MountDissolved {
            components: components.clone(),
            features,
            hardware: hardware.clone(),
        };
        self.apply(move |state| {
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
    ) -> Result<MountDissolved, ModelError> {
        let MountParts {
            name,
            components,
            features,
            hardware,
        } = mount_parts(self, component, MountAction::Remove)?;
        // The hardware goes as Build's Remove takes a part (its derived
        // part, its joint, what depends on them).
        let mut plans = Vec::new();
        for h in &hardware {
            if self.part_info(*h).is_some() {
                plans.push(self.plan_remove(*h)?);
            }
        }
        // The mounted components stay where their joints put them.
        let occurrences: Vec<OccurrenceUid> = components
            .iter()
            .flat_map(|c| self.assembly().occurrences_of(*c).map(|o| o.uid))
            .collect();
        let held: BTreeMap<OccurrenceUid, Transform> =
            self.held_placements(occurrences.iter().copied());
        let label = format!("Remove the mount of {name}");
        self.apply_deletion(move |state| {
            state.hold_placements(occurrences.iter().copied(), &held);
            let mut removed: Vec<FeatureUid> = Vec::new();
            for plan in &plans {
                removed.extend(apply_remove(state, plan)?.features);
            }
            let alive: BTreeSet<FeatureUid> = features
                .iter()
                .copied()
                .filter(|f| state.position(*f).is_some())
                .collect();
            if !alive.is_empty() {
                let mut all = alive.clone();
                all.extend(state.dependents(&alive));
                removed.extend(state.remove_features(&all));
            }
            for c in &components {
                if let Some(def) = state.assembly.component_mut(*c) {
                    def.build = None;
                }
            }
            let mut seen = BTreeSet::new();
            removed.retain(|f| seen.insert(*f));
            Ok((
                label,
                MountDissolved {
                    components,
                    features: removed,
                    hardware,
                },
            ))
        })
    }
}
