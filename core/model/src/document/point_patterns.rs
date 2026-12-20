// SPDX-License-Identifier: MIT
//! Definition-state occurrence allocation for Pattern at Points. Recompute
//! controls availability; edits reuse IDs by source path and target reference.
//! A copy released from its pattern (mitcad#3657, the pattern's `released`)
//! is not made again: it is an ordinary occurrence.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};

use super::{DocState, ModelError};
use crate::features::component_pattern;
use crate::features::point_pattern::{PatternInstance, PointMap, PointPatternDef};
use crate::features::{FeatureDef, PatternObjects};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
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
        // The copies it has, by their sources and targets, and the copies
        // wanted, found before any is placed: a search of every occurrence
        // per target grew with the square of the copies (mitcad#3760, as
        // the component pattern's sync, mitcad#3721).
        let mut wanted = Vec::new();
        if let PatternObjects::Components { occurrences } = &def.objects {
            let copies = self.assembly.point_copies(uid);
            let mut seen = PointMap::default();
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
                    // Released (mitcad#3657): an ordinary occurrence now.
                    if component_pattern::is_released(&def.released, &key) {
                        continue;
                    }
                    // (A copy wanted twice is placed once.)
                    if !seen.insert(source.0.as_slice(), target, ()) {
                        continue;
                    }
                    let existing = copies.get(&source.0, target).copied();
                    wanted.push((component, key, existing));
                }
            }
        }
        let mut desired = HashSet::new();
        // The copies it has first, so that the numbers of the new copies'
        // names count on from those of every copy of their components.
        for (component, key, existing) in &wanted {
            let Some(instance) = *existing else {
                continue;
            };
            let occurrence = self.assembly.occurrence_mut(instance).expect("placed");
            occurrence.component = *component;
            occurrence.parent = entry.component;
            occurrence.pattern = Some(key.clone());
            desired.insert(instance);
        }
        let mut numbers: BTreeMap<ComponentUid, u32> = BTreeMap::new();
        for (component, key, existing) in wanted {
            if existing.is_some() {
                continue;
            }
            let number = match numbers.get(&component) {
                Some(number) => *number,
                None => self.assembly.next_number(component),
            };
            numbers.insert(component, number + 1);
            let instance = self.assembly.place_numbered(
                component,
                entry.component,
                Transform::IDENTITY,
                number,
            );
            let occurrence = self.assembly.occurrence_mut(instance).expect("placed");
            occurrence.pattern = Some(key);
            desired.insert(instance);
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
        // The places of the sources and targets of `before` (the first of
        // equal ones), found once: a search of them per copy grew with the
        // square of the copies (mitcad#3760).
        let mut source_at: HashMap<&[OccurrenceUid], usize> = HashMap::new();
        for (i, source) in old_sources.iter().enumerate() {
            source_at.entry(source.0.as_slice()).or_insert(i);
        }
        let mut target_at = PointMap::default();
        for (i, target) in before.targets.iter().enumerate() {
            target_at.insert(&[], target, i);
        }
        for o in &mut self.assembly.occurrences {
            let Some(key) = o.pattern.as_mut().filter(|p| p.feature == uid) else {
                continue;
            };
            if let Some(i) = source_at.get(key.source.0.as_slice()) {
                key.source = new_sources[*i].clone();
            }
            if let Some(i) = key.target.as_ref().and_then(|t| target_at.get(&[], t)) {
                key.target = Some(after.targets[*i].clone());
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
        // The copies it has, by their sources and steps, and the copies
        // wanted, found before any is placed: a search of every occurrence
        // per copy grew with the square of the copies (mitcad#3721).
        let mut wanted = Vec::new();
        {
            let copies = self.assembly.pattern_copies(uid);
            let mut seen = HashSet::new();
            for source in &sources {
                let Ok(component) =
                    crate::joints::path_component(&self.assembly, ComponentUid::ROOT, &source.0)
                else {
                    continue;
                };
                // A mirrored copy of a source with a mirrored component of
                // its own is an occurrence of that (mitcad#5521).
                let component = component_pattern::mirrored_of(
                    &self.assembly,
                    component_pattern::mirrored(&entry.def),
                    source,
                )
                .map_or(component, |m| m.component);
                for step in &steps {
                    let key = component_pattern::instance(uid, source, *step);
                    // Released (mitcad#3657): an ordinary occurrence now.
                    if component_pattern::is_released(component_pattern::released(&entry.def), &key)
                    {
                        continue;
                    }
                    // (A copy wanted twice is placed once.)
                    if !seen.insert((source.0.as_slice(), *step)) {
                        continue;
                    }
                    let existing = copies.get(&(source.0.as_slice(), *step)).copied();
                    wanted.push((component, key, existing));
                }
            }
        }
        let mut changed = false;
        let mut desired = BTreeSet::new();
        // The numbers of the new copies' names, counted on from each
        // component's next.
        let mut numbers: BTreeMap<ComponentUid, u32> = BTreeMap::new();
        for (component, key, existing) in wanted {
            let instance = match existing {
                Some(instance) => instance,
                None => {
                    changed = true;
                    let number = match numbers.get(&component) {
                        Some(number) => *number,
                        None => self.assembly.next_number(component),
                    };
                    numbers.insert(component, number + 1);
                    self.assembly.place_numbered(
                        component,
                        entry.component,
                        Transform::IDENTITY,
                        number,
                    )
                }
            };
            let occurrence = self.assembly.occurrence_mut(instance).expect("placed");
            if occurrence.component != component || occurrence.parent != entry.component {
                changed = true;
                occurrence.component = component;
                occurrence.parent = entry.component;
            }
            occurrence.pattern = Some(key);
            desired.insert(instance);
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
