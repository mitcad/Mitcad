// SPDX-License-Identifier: MIT
//! Definition-state occurrence allocation for Pattern at Points. Recompute
//! controls availability; edits reuse IDs by source path and target reference.

use std::collections::BTreeSet;

use super::{DocState, ModelError};
use crate::features::component_pattern;
use crate::features::point_pattern::{PatternInstance, PointPatternDef};
use crate::features::{FeatureDef, PatternObjects};
use crate::ids::{ComponentUid, FeatureUid};
use crate::transform::Transform;

impl DocState {
    pub(crate) fn sync_point_pattern(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let entry = self.entry(uid).expect("inserted feature").clone();
        // Rectangular, Circular and Path Pattern and Mirror of components
        // (mitcad#3111).
        if matches!(
            entry.def,
            FeatureDef::RectangularPattern(_)
                | FeatureDef::CircularPattern(_)
                | FeatureDef::PathPattern(_)
                | FeatureDef::Mirror(_)
        ) {
            self.sync_component_pattern(uid);
            return Ok(());
        }
        let FeatureDef::PatternAtPoints(def) = &entry.def else {
            return Ok(());
        };
        let mut desired = Vec::new();
        if let PatternObjects::Components { occurrences } = &def.objects {
            for source in occurrences {
                let Ok(component) =
                    crate::joints::path_component(&self.assembly, ComponentUid::ROOT, &source.0)
                else {
                    continue;
                };
                for target in &def.targets {
                    let key = PatternInstance {
                        feature: uid,
                        source: source.clone(),
                        target: Some(target.clone()),
                        step: None,
                    };
                    let existing = self
                        .assembly
                        .occurrences
                        .iter()
                        .find(|o| o.pattern.as_ref() == Some(&key))
                        .map(|o| o.uid);
                    let instance = existing.unwrap_or_else(|| {
                        self.assembly
                            .place(component, entry.component, Transform::IDENTITY)
                    });
                    let occurrence = self.assembly.occurrence_mut(instance).expect("placed");
                    occurrence.component = component;
                    occurrence.parent = entry.component;
                    occurrence.pattern = Some(key);
                    desired.push(instance);
                }
            }
        }
        self.assembly.occurrences.retain(|o| {
            o.pattern
                .as_ref()
                .is_none_or(|p| p.feature != uid || desired.contains(&o.uid))
        });
        Ok(())
    }

    /// The occurrences Pattern at Points `uid` made keep their keys when
    /// its paths are re-pointed (mitcad#2466: parts it repeats or takes
    /// points on went one level down), so that the same copies stay at
    /// the same points: each instance's source and target become those at
    /// the same places of `after` as they were in `before`.
    pub(crate) fn follow_point_pattern(
        &mut self,
        uid: FeatureUid,
        before: &PointPatternDef,
        after: &PointPatternDef,
    ) {
        let sources = |def: &PointPatternDef| match &def.objects {
            PatternObjects::Components { occurrences } => occurrences.clone(),
            _ => Vec::new(),
        };
        let (old_sources, new_sources) = (sources(before), sources(after));
        if old_sources.len() != new_sources.len() || before.targets.len() != after.targets.len() {
            return;
        }
        for o in &mut self.assembly.occurrences {
            let Some(key) = o.pattern.as_mut().filter(|p| p.feature == uid) else {
                continue;
            };
            if let Some(i) = old_sources.iter().position(|s| *s == key.source) {
                key.source = new_sources[i].clone();
            }
            if let Some(i) = before
                .targets
                .iter()
                .position(|t| key.target.as_ref() == Some(t))
            {
                key.target = Some(after.targets[i].clone());
            }
        }
    }

    /// Allocates the occurrences a Rectangular, Circular or Path Pattern
    /// or a Mirror of components places (mitcad#3111): one per source and
    /// copy step ([`component_pattern::copy_steps`], from the definition
    /// and the parameters' values), reusing those it already has by their
    /// keys, so that a copy keeps its identity; the copies it no longer
    /// makes go. A definition whose copies cannot be numbered now (a
    /// pattern followed that is gone, a quantity that is no whole number)
    /// keeps none: its recompute says why. Returns whether anything
    /// changed.
    pub(crate) fn sync_component_pattern(&mut self, uid: FeatureUid) -> bool {
        let Some(entry) = self.entry(uid).cloned() else {
            return false;
        };
        let steps = {
            let parameters = &self.parameters;
            let feature = |f: FeatureUid| self.entry(f).map(|e| &e.def);
            component_pattern::copy_steps(&entry.def, &feature, &mut |id| {
                parameters
                    .value(id)
                    .ok_or_else(|| "a parameter of the pattern does not exist".to_owned())
            })
            .unwrap_or_default()
        };
        let sources = match crate::features::pattern::repeated(&entry.def) {
            Some((PatternObjects::Components { occurrences }, _)) if !steps.is_empty() => {
                occurrences.clone()
            }
            _ => Vec::new(),
        };
        let mut changed = false;
        let mut desired = Vec::new();
        for source in &sources {
            let Ok(component) =
                crate::joints::path_component(&self.assembly, ComponentUid::ROOT, &source.0)
            else {
                continue;
            };
            for step in &steps {
                let key = component_pattern::instance(uid, source, *step);
                let existing = self
                    .assembly
                    .occurrences
                    .iter()
                    .find(|o| o.pattern.as_ref() == Some(&key))
                    .map(|o| o.uid);
                let instance = match existing {
                    Some(instance) => instance,
                    None => {
                        changed = true;
                        self.assembly
                            .place(component, entry.component, Transform::IDENTITY)
                    }
                };
                let occurrence = self.assembly.occurrence_mut(instance).expect("placed");
                if occurrence.component != component || occurrence.parent != entry.component {
                    changed = true;
                    occurrence.component = component;
                    occurrence.parent = entry.component;
                }
                occurrence.pattern = Some(key);
                desired.push(instance);
            }
        }
        let before = self.assembly.occurrences.len();
        self.assembly.occurrences.retain(|o| {
            o.pattern
                .as_ref()
                .is_none_or(|p| p.feature != uid || desired.contains(&o.uid))
        });
        changed || self.assembly.occurrences.len() != before
    }

    /// [`DocState::sync_component_pattern`] of every pattern and mirror
    /// that repeats components or still owns copies (mitcad#3111), after
    /// an edit: a quantity's parameter, the pattern followed or a source
    /// may have changed. Returns whether anything changed.
    pub(crate) fn sync_component_patterns(&mut self) -> bool {
        let owners: BTreeSet<FeatureUid> = self
            .assembly
            .occurrences
            .iter()
            .filter_map(|o| o.pattern.as_ref().map(|p| p.feature))
            .collect();
        let patterns: Vec<FeatureUid> = self
            .features
            .iter()
            .filter(|f| {
                component_pattern::repeats_components(&f.def)
                    || (owners.contains(&f.uid) && !matches!(f.def, FeatureDef::PatternAtPoints(_)))
            })
            .map(|f| f.uid)
            .collect();
        let mut changed = false;
        for uid in patterns {
            changed |= self.sync_component_pattern(uid);
        }
        changed
    }
}
