// SPDX-License-Identifier: MIT
//! What a mount's timeline cell holds besides the features the mount made
//! itself (mitcad#4578; `commands.md`, "Mount Component: a mount
//! dissolved"). The timeline shows a mount as one cell, a container for
//! what one Mount did: its joint, its points and holes and its hardware
//! (the record's own, `build_mounts`' `joint`, `adds` and `hardware`), and
//! besides them
//!
//! - the mounted component's **mount setup**: its `mount:<frame>` joint
//!   origins (`build_mount_setup`'s face and hole frames, made before the
//!   mount, or carried by a copy the mount pasted), in the component or a
//!   component placed in it. A component's setup frames are in the cell of
//!   its earliest mount in the timeline only: a setup several mounts share
//!   (a copy pasted as its bodies shares the components placed in it) is
//!   held once. A setup with no mount is in no cell;
//! - for a mount that made its component (a copy, `copied`: Shift+Mount's
//!   `copy`, a repeat's or a pattern's copies), **the copy's own
//!   features**: the run of features of the component (and of those placed
//!   in it, and the feature that makes it) right before the mount's own
//!   first feature in the timeline, which the copy's Paste New put there in
//!   the same step.
//!   Features added to the copy later are not the mount's.
//!
//! Nothing here changes the design: the cell is read from the records and
//! the timeline each time. A mount removed or dissolved leaves these
//! features as they are, in no cell again.

use std::collections::{BTreeMap, BTreeSet};

use crate::{BuildItem, BuildRole};
use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::features::joint::MOUNT_PREFIX;
use mitcad_model::ids::{ComponentUid, FeatureUid};
use mitcad_model::kernel::Kernel;

/// What a mount's cell holds besides the mount's own features.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MountFold {
    /// The mounted component's setup frames this mount holds, in timeline
    /// order.
    pub setup: Vec<FeatureUid>,
    /// A copy's own features (empty unless the mount made its component),
    /// in timeline order, without the setup frames.
    pub component_features: Vec<FeatureUid>,
    /// Whether the mount made its component: a copy it pasted.
    pub copied: bool,
}

/// What each mount's cell holds besides the mount's own features, by
/// mounted component (see the module documentation).
pub fn mount_folds<K: Kernel>(doc: &Document<K>) -> BTreeMap<ComponentUid, MountFold> {
    // A mount: its component, the place of its own first feature, whether
    // it made the component, the components in it and the feature that
    // makes it.
    struct Mount {
        component: ComponentUid,
        first: usize,
        copied: bool,
        inside: BTreeSet<ComponentUid>,
        maker: Option<FeatureUid>,
    }
    let state = doc.state();
    let assembly = &state.assembly;
    let features = &state.features;
    // Every mount's own features, which no cell holds a second time.
    let mut taken: BTreeSet<FeatureUid> = BTreeSet::new();
    let mut mounts: Vec<Mount> = Vec::new();
    for def in &assembly.components {
        let Some(record) = def.build.as_ref().filter(|r| r.role == BuildRole::Mounted) else {
            continue;
        };
        let own: Vec<FeatureUid> = record
            .joint
            .into_iter()
            .chain(record.adds.iter().filter_map(|item| match item {
                BuildItem::Feature(f) => Some(*f),
                BuildItem::Component(_) => None,
            }))
            .collect();
        let first = own
            .iter()
            .filter_map(|f| state.position(*f))
            .min()
            .unwrap_or(usize::MAX);
        taken.extend(own);
        for item in &record.adds {
            if let BuildItem::Component(c) = item
                && let Some(hardware) = assembly.component(*c).and_then(|d| d.build.as_ref())
            {
                taken.extend(hardware.part.into_iter().chain(hardware.joint));
            }
        }
        // The component and every component placed in it.
        let mut inside = BTreeSet::new();
        let mut todo = vec![def.uid];
        while let Some(c) = todo.pop() {
            if inside.insert(c) {
                todo.extend(assembly.children(c).map(|o| o.component));
            }
        }
        mounts.push(Mount {
            component: def.uid,
            first,
            copied: record.copied,
            inside,
            maker: def.created_by,
        });
    }
    // The earliest mount first: a shared setup is its cell's.
    mounts.sort_by_key(|m| (m.first, m.component));
    let mut out = BTreeMap::new();
    for mount in &mounts {
        let mut fold = MountFold {
            copied: mount.copied,
            ..MountFold::default()
        };
        for entry in features.iter() {
            let is_frame = entry.name.starts_with(MOUNT_PREFIX)
                && matches!(&entry.def, FeatureDef::JointOrigin(o) if o.mount.is_some());
            if is_frame && mount.inside.contains(&entry.component) && taken.insert(entry.uid) {
                fold.setup.push(entry.uid);
            }
        }
        if mount.copied && mount.first != usize::MAX {
            // The copy's run right before the mount's own first feature.
            let mut run = Vec::new();
            for entry in features[..mount.first.min(features.len())].iter().rev() {
                let ours =
                    mount.inside.contains(&entry.component) || Some(entry.uid) == mount.maker;
                if !ours {
                    break;
                }
                if fold.setup.contains(&entry.uid) {
                    continue;
                }
                if taken.insert(entry.uid) {
                    run.push(entry.uid);
                }
            }
            run.reverse();
            fold.component_features = run;
        }
        out.insert(mount.component, fold);
    }
    out
}
