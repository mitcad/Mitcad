// SPDX-License-Identifier: MIT
//! Patterns and mirrors of components in a copied component
//! (mitcad#6459): a Rectangular, Circular or Path Pattern, a Mirror and a
//! Pattern at Points name what they repeat by paths from the root, and own
//! the occurrences they made ([`PatternInstance`]). The copy's paths lead
//! through the copy, and the copied occurrences are the copied feature's
//! own, so that it places those and makes no second set.

use super::elsewhere::Elsewhere;
use super::{CopyReferences, DocState, ModelError, invalid};
use crate::features::component_pattern::{self, FollowPattern};
use crate::features::pattern::PatternDirection;
use crate::features::point_pattern::PatternInstance;
use crate::features::{FeatureDef, FeatureEntry, OccurrencePath, RectangularPatternDef};
use crate::ids::{ComponentUid, OccurrenceUid};
use crate::joints::path_component;
use crate::links::first_path;
use std::sync::Arc;

/// A path from the root in the source, and what stands for it in the copy.
type Placement = (Vec<OccurrenceUid>, Vec<OccurrenceUid>);

/// Whether the feature's occurrence paths run from the root through the
/// placement of its component that it was made in.
pub(super) fn is_placed_pattern(def: &FeatureDef) -> bool {
    matches!(def, FeatureDef::PatternAtPoints(_)) || component_pattern::repeats_components(def)
}

/// The occurrence that places the pattern's component, as stored.
fn context_mut(def: &mut FeatureDef) -> Option<&mut Option<OccurrencePath>> {
    match def {
        FeatureDef::RectangularPattern(d) => Some(&mut d.context),
        FeatureDef::CircularPattern(d) => Some(&mut d.context),
        FeatureDef::PathPattern(d) => Some(&mut d.context),
        FeatureDef::Mirror(d) => Some(&mut d.context),
        FeatureDef::PatternAtPoints(d) => Some(&mut d.context),
        _ => None,
    }
}

fn context(def: &FeatureDef) -> Option<&OccurrencePath> {
    match def {
        FeatureDef::RectangularPattern(d) => d.context.as_ref(),
        FeatureDef::CircularPattern(d) => d.context.as_ref(),
        FeatureDef::PathPattern(d) => d.context.as_ref(),
        FeatureDef::Mirror(d) => d.context.as_ref(),
        FeatureDef::PatternAtPoints(d) => d.context.as_ref(),
        _ => None,
    }
}

/// Every occurrence path the pattern names, to change.
fn paths_mut(def: &mut FeatureDef) -> Vec<&mut OccurrencePath> {
    match def {
        FeatureDef::PatternAtPoints(d) => d.paths_mut(),
        _ => component_pattern::paths_mut(def),
    }
}

fn directions(def: &RectangularPatternDef) -> impl Iterator<Item = &PatternDirection> {
    std::iter::once(&def.direction1)
        .chain(&def.direction2)
        .chain(&def.direction3)
}

fn directions_mut(def: &mut RectangularPatternDef) -> impl Iterator<Item = &mut PatternDirection> {
    std::iter::once(&mut def.direction1)
        .chain(def.direction2.iter_mut())
        .chain(def.direction3.iter_mut())
}

impl CopyReferences<'_> {
    /// Maps the occurrence paths of the pattern or mirror `original` in
    /// `copy`, its copy in `component`, and gives the copied occurrences it
    /// made with their keys in the copy.
    ///
    /// The paths lead through the placement the pattern was made in, which
    /// is another than the copied one when the component is placed more
    /// than once: they follow the copy from there too. What lies outside
    /// the copied component stays as it was picked.
    pub(super) fn patterns(
        &self,
        copy: &mut FeatureDef,
        original: &FeatureEntry,
        component: ComponentUid,
    ) -> Result<Vec<(OccurrenceUid, PatternInstance)>, ModelError> {
        let a = self.source;
        // The placement it was made in, and what stands for it in the copy.
        let own = match context(&original.def) {
            Some(path) => Some(path.0.clone()),
            None => first_path(a, original.component, None).ok(),
        };
        let mut places: Vec<Placement> = Vec::new();
        if let Some(own) = &own
            && !own.starts_with(self.source_path)
        {
            let from = path_component(a, ComponentUid::ROOT, self.source_path).map_err(invalid)?;
            let through = (0..=own.len()).find(|n| {
                path_component(a, ComponentUid::ROOT, &own[..*n]).is_ok_and(|c| c == from)
            });
            if let Some(n) = through {
                places.push((own[..n].to_vec(), self.prefix.to_vec()));
            }
        }
        places.push((self.source_path.to_vec(), self.prefix.to_vec()));
        let mapped = |path: &[OccurrenceUid], places: &[Placement]| {
            places
                .iter()
                .find_map(|(from, to)| self.rebased(path, from, to))
        };
        let preferred = own.as_ref().and_then(|own| mapped(own, &places));
        let placed = first_path(
            self.destination,
            component,
            preferred.as_ref().map(|p| p.0.as_slice()),
        )
        .map_err(invalid)?;
        // A placement of a component inside the copied one that does not
        // lead through the copied one at all.
        if let Some(own) = &own
            && preferred.is_none()
        {
            places.push((own.clone(), placed.clone()));
        }
        let mapped = |path: &OccurrencePath| mapped(&path.0, &places);
        let outside = |path: Option<&OccurrencePath>| path.is_some_and(|p| mapped(p).is_none());

        // Geometry picked on an occurrence outside the copy is the
        // original's, also when its component is copied here.
        let follow = |to: &mut Option<FollowPattern>, from: &Option<FollowPattern>| {
            if let (Some(to), Some(from)) = (to, from)
                && outside(from.occurrence.as_ref())
            {
                to.feature = from.feature;
            }
        };
        match (&mut *copy, &original.def) {
            (FeatureDef::RectangularPattern(to), FeatureDef::RectangularPattern(from)) => {
                for (to, from) in directions_mut(to).zip(directions(from)) {
                    if outside(from.occurrence.as_deref()) {
                        to.axis = from.axis.clone();
                    }
                    // What a pattern to an object measures between
                    // (mitcad#6559).
                    if outside(from.from_occurrence.as_deref()) {
                        to.from = from.from.clone();
                    }
                    if outside(from.to_occurrence.as_deref()) {
                        to.to = from.to.clone();
                    }
                }
                follow(&mut to.follow, &from.follow);
            }
            (FeatureDef::CircularPattern(to), FeatureDef::CircularPattern(from)) => {
                if outside(from.axis_occurrence.as_ref()) {
                    to.axis = from.axis.clone();
                }
                if let (Some(to), Some(from)) = (&mut to.axis2, &from.axis2)
                    && outside(from.occurrence.as_ref())
                {
                    to.axis = from.axis.clone();
                }
                follow(&mut to.follow, &from.follow);
            }
            (FeatureDef::PathPattern(to), FeatureDef::PathPattern(from)) => {
                if outside(from.path_occurrence.as_ref()) {
                    to.path = from.path.clone();
                }
                follow(&mut to.follow, &from.follow);
            }
            (FeatureDef::Mirror(to), FeatureDef::Mirror(from)) => {
                if outside(from.plane_occurrence.as_ref()) {
                    to.plane = from.plane.clone();
                }
                // The mirrored components it made (mitcad#5521): their
                // copies, with the occurrences placed in them. One of
                // another design that was not copied is made anew.
                to.mirrored.retain_mut(|m| {
                    if let Some(copied) = self.components.get(&m.component) {
                        m.component = *copied;
                        return true;
                    }
                    self.same_document || m.deleted
                });
                for inner in to.mirrored.iter_mut().flat_map(|m| m.inner.iter_mut()) {
                    for o in [&mut inner.source, &mut inner.image] {
                        *o = self.occurrences.get(&*o).copied().unwrap_or(*o);
                    }
                }
            }
            (FeatureDef::PatternAtPoints(to), FeatureDef::PatternAtPoints(from)) => {
                let released = to.released.iter_mut().filter_map(|r| r.target.as_mut());
                for (to, from) in to
                    .targets
                    .iter_mut()
                    .chain(to.anchor.iter_mut())
                    .chain(released)
                    .zip(
                        from.targets
                            .iter()
                            .chain(from.anchor.iter())
                            .chain(from.released.iter().filter_map(|r| r.target.as_ref())),
                    )
                {
                    if outside(from.occurrence.as_ref()) {
                        *to = from.clone();
                    }
                }
            }
            _ => return Ok(Vec::new()),
        }
        for path in paths_mut(copy) {
            if let Some(path_in_copy) = mapped(path) {
                *path = path_in_copy;
            }
        }
        // Said where it was said, or where the first placement of the
        // copy's component is another.
        let said = context(&original.def).is_some()
            || matches!(copy, FeatureDef::PatternAtPoints(_))
            || first_path(self.destination, component, None).map_err(invalid)? != placed;
        if let Some(context) = context_mut(copy) {
            *context = said.then_some(OccurrencePath(placed));
        }

        // The occurrences it made are the copy's own.
        let uid = self.uids[&original.uid];
        let mut instances = Vec::new();
        for o in &a.occurrences {
            let Some(key) = o.pattern.as_ref().filter(|p| p.feature == original.uid) else {
                continue;
            };
            let Some(copied) = self.occurrences.get(&o.uid) else {
                continue;
            };
            let target = match (&key.target, &original.def, &*copy) {
                (
                    Some(target),
                    FeatureDef::PatternAtPoints(from),
                    FeatureDef::PatternAtPoints(to),
                ) => {
                    let of = from.targets.iter().position(|t| t == target);
                    let target = of.and_then(|i| to.targets.get(i)).ok_or_else(|| {
                        invalid("a copy of the pattern stands at a point it does not have")
                    })?;
                    Some(target.clone())
                }
                _ => None,
            };
            instances.push((
                *copied,
                PatternInstance {
                    feature: uid,
                    source: mapped(&key.source).unwrap_or_else(|| key.source.clone()),
                    target,
                    step: key.step,
                },
            ));
        }
        Ok(instances)
    }
}

impl DocState {
    /// After Make Unique gave an occurrence a component of its own: the
    /// patterns and mirrors of the component it placed before (and of those
    /// placed in it) that were made through that occurrence belong to the
    /// component's other placements, so their paths and the keys of the
    /// occurrences they made lead through the first of those from now on
    /// ([`Elsewhere`]). A component placed nowhere else keeps its patterns
    /// as they are.
    pub(super) fn keep_patterns_placed(&mut self, elsewhere: &Elsewhere<'_>) {
        for i in 0..self.features.len() {
            let entry = &self.features[i];
            let (uid, component) = (entry.uid, entry.component);
            if !elsewhere.concerns(component) || !is_placed_pattern(&entry.def) {
                continue;
            }
            let moved = |path: &OccurrencePath| elsewhere.moved(path, component);
            let own = match context(&entry.def) {
                Some(path) => Some(path.clone()),
                None => first_path(elsewhere.source, component, None)
                    .ok()
                    .map(OccurrencePath),
            };
            let Some(own) = own.as_ref().and_then(moved) else {
                continue;
            };
            let mut def = entry.def.clone();
            for path in paths_mut(&mut def) {
                if let Some(path_now) = moved(path) {
                    *path = path_now;
                }
            }
            let first = first_path(&self.assembly, component, None).ok();
            if let Some(context) = context_mut(&mut def)
                && context.is_none()
                && first.as_ref() != Some(&own.0)
            {
                *context = Some(own);
            }
            Arc::make_mut(&mut self.features[i]).def = def;
            for key in self
                .assembly
                .occurrences
                .iter_mut()
                .filter_map(|o| o.pattern.as_mut())
                .filter(|p| p.feature == uid)
            {
                if let Some(source) = moved(&key.source) {
                    key.source = source;
                }
                if let Some(occurrence) = key.target.as_mut().and_then(|t| t.occurrence.as_mut())
                    && let Some(occurrence_now) = moved(occurrence)
                {
                    *occurrence = occurrence_now;
                }
            }
        }
    }
}
