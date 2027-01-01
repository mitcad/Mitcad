// SPDX-License-Identifier: MIT
//! The placements that Remove Component steps have ended at a point of the
//! timeline (mitcad#8216, `features/remove_component.rs`).
//!
//! A step ends one occurrence path, with all that is placed below it. The
//! occurrence itself stays saved: earlier features, links, joints and body
//! transfers evaluate through it as before. What shows, counts or picks the
//! placed components leaves the ended paths out. They follow from the
//! timeline alone, the steps before the point that are not suppressed, so
//! rolling back, suppressing or deleting a step brings the placement back
//! as it was.

use std::collections::BTreeSet;
use std::sync::Arc;

use crate::assembly::Assembly;
use crate::features::{FeatureDef, FeatureEntry};
use crate::fingerprint::Fingerprint;
use crate::ids::{ComponentUid, OccurrenceUid};

/// The occurrence paths ended at a point of the timeline.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct EndedPlacements(BTreeSet<Vec<OccurrenceUid>>);

impl EndedPlacements {
    /// What the steps of `features`, those before the point, have ended.
    pub fn after(features: &[Arc<FeatureEntry>]) -> Self {
        Self(
            features
                .iter()
                .filter(|f| !f.suppressed)
                .filter_map(|f| match &f.def {
                    FeatureDef::RemoveComponent(def) => Some(def.occurrence.0.clone()),
                    _ => None,
                })
                .filter(|path| !path.is_empty())
                .collect(),
        )
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    /// Whether the placement at `path` is ended, itself or with one it is
    /// placed below. A step's path begins at the component the step is in:
    /// an occurrence has one parent, so the path is found wherever it
    /// stands in `path` (a copied component brings its steps along).
    pub fn ends(&self, path: &[OccurrenceUid]) -> bool {
        !self.0.is_empty() && (1..=path.len()).any(|to| self.ends_at(&path[..to]))
    }

    /// [`Self::ends`] for a path whose placements above are not ended.
    pub(crate) fn ends_at(&self, path: &[OccurrenceUid]) -> bool {
        !self.0.is_empty() && (0..path.len()).any(|from| self.0.contains(&path[from..]))
    }

    /// The occurrences ended wherever their component is placed: a step in
    /// the component they are placed in names them alone.
    pub(crate) fn whole(&self) -> BTreeSet<OccurrenceUid> {
        self.0
            .iter()
            .filter(|path| path.len() == 1)
            .map(|path| path[0])
            .collect()
    }

    /// Writes the ended paths to a cache key; nothing when none is.
    pub(crate) fn fingerprint(&self, key: &mut Fingerprint) {
        if self.0.is_empty() {
            return;
        }
        key.str("ended").u64(self.0.len() as u64);
        for path in &self.0 {
            key.u64(path.len() as u64);
            for uid in path {
                key.u32(uid.0);
            }
        }
    }
}

/// The paths ended below one placement of a component, from that component:
/// what a walk that goes by component instead of by path carries along.
#[derive(Debug, Clone, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct EndedBelow(Vec<Vec<OccurrenceUid>>);

impl EndedBelow {
    /// What is ended below `component` wherever it is placed.
    pub fn of(assembly: &Assembly, component: ComponentUid) -> Self {
        Self::default().with(assembly, component)
    }

    fn with(mut self, assembly: &Assembly, component: ComponentUid) -> Self {
        self.0.extend(assembly.ended.0.iter().filter_map(|path| {
            let first = assembly.occurrence(*path.first()?)?;
            (first.parent == component).then(|| path.clone())
        }));
        self.0.sort_unstable();
        self.0.dedup();
        self
    }

    /// What is ended below the occurrence `uid` of the component, which
    /// places `component`; None when that occurrence is ended itself.
    pub fn through(
        &self,
        assembly: &Assembly,
        uid: OccurrenceUid,
        component: ComponentUid,
    ) -> Option<Self> {
        let mut below = Vec::new();
        for path in &self.0 {
            match path.split_first() {
                Some((first, [])) if *first == uid => return None,
                Some((first, rest)) if *first == uid => below.push(rest.to_vec()),
                _ => {}
            }
        }
        Some(Self(below).with(assembly, component))
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
}
