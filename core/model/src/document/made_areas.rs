// SPDX-License-Identifier: MIT
//! The components a feature makes, and the numbers of the areas New Bodies
//! and New Components make a body or a component of each
//! ([`crate::features::areas`], mitcad#7513).
//!
//! **Components.** A feature with New Component has one component
//! (`ComponentDef::created_by`), one with New Components one for each of its
//! areas, by the area's number (`created_for`). An edit makes those that are
//! missing first ([`DocState::make_components`]), then takes the later
//! features along (`operation_follow.rs`), then takes away those that are no
//! longer wanted ([`DocState::drop_components`]); one that still holds
//! something refuses the edit. New Component edited to New Components, and
//! back, keeps the component there is, for the first area.
//!
//! **Numbers.** A definition in a command names regions, curves and edges,
//! seldom numbers. The state gives a profile the number it had before the
//! edit when its region has the same name ([`AreaDef::number_areas`]).
//! [`Document::with_area_numbers`] also knows the geometry: a profile that
//! names the same region by another name after a sketch change keeps its
//! number, picked curves and edges are numbered by the chains and regions
//! they make, and the areas of a New Body edited to New Bodies are numbered
//! so that every body keeps the id it has.

use std::borrow::Cow;
use std::collections::{BTreeMap, BTreeSet, HashSet};
use std::sync::Arc;

use super::{DocState, Document, ModelError, invalid};
use crate::features::areas::{AreaMark, area_among, area_of, face_names};
use crate::features::extrude::ProfileRef;
use crate::features::{AreaDef, FeatureDef, FeatureEntry, Pick, ValueInput};
use crate::ids::{BodyUid, ComponentUid, EntityUid, FeatureUid};
use crate::kernel::Kernel;
use crate::profile::ProfileRegion;
use crate::properties::PropertyOwner;
use crate::recompute::Recomputed;
use crate::topo::EdgeName;
use crate::transform::Transform;

/// What a New Bodies or New Components feature made of one of its areas
/// ([`Document::made_areas`]).
#[derive(Debug, Clone, PartialEq)]
pub struct MadeArea {
    /// Its number.
    pub area: u32,
    /// The profiles it is of; or the picked curves or edges.
    pub profiles: Vec<ProfileRef>,
    pub curves: Vec<(FeatureUid, EntityUid)>,
    pub edges: Vec<(BodyUid, EdgeName)>,
    /// Its bodies: none where the sketch has it no more.
    pub bodies: Vec<BodyUid>,
    /// New Components' component of it.
    pub component: Option<ComponentUid>,
}

/// The components a definition makes: one for each entry, for all its
/// bodies (None) or for those of the area with that number.
fn wanted_components(def: &FeatureDef) -> Vec<Option<u32>> {
    match def.info().component_areas() {
        Some(areas) => areas.into_iter().map(Some).collect(),
        None if def.info().new_component() => vec![None],
        None => Vec::new(),
    }
}

impl DocState {
    /// Makes the components the definition of `uid` wants and that are not
    /// there yet, placed in the feature's own component; returns them.
    pub(crate) fn make_components(&mut self, uid: FeatureUid) -> Vec<ComponentUid> {
        let Some(entry) = self.entry(uid).cloned() else {
            return Vec::new();
        };
        let wanted = wanted_components(&entry.def);
        let made: BTreeSet<Option<u32>> = self
            .assembly
            .components
            .iter()
            .filter(|c| c.created_by == Some(uid))
            .map(|c| c.created_for)
            .collect();
        let mut missing: Vec<Option<u32>> = wanted
            .iter()
            .filter(|w| !made.contains(*w))
            .copied()
            .collect();
        // New Component and New Components edited into each other: the
        // component there is stays, for the first area.
        let other_kind = |c: &crate::assembly::ComponentDef| {
            c.created_by == Some(uid)
                && !wanted.contains(&c.created_for)
                && missing
                    .first()
                    .is_some_and(|m| m.is_some() != c.created_for.is_some())
        };
        let kept = self
            .assembly
            .components
            .iter()
            .find(|c| other_kind(c))
            .map(|c| c.uid);
        if let Some(kept) = kept.and_then(|c| self.assembly.component_mut(c)) {
            kept.created_for = missing.remove(0);
        }
        // Part of the copy the feature is in, if it is (mitcad#7119).
        let tolerance = self.join_tolerance_in(entry.component);
        let mut new = Vec::with_capacity(missing.len());
        for area in missing {
            // Named after what it makes where the feature says (mitcad#577).
            let name = self.made_component_name(&entry.def);
            let made = self.assembly.create(name.as_deref(), Some(uid));
            if let Some(def) = self.assembly.component_mut(made) {
                def.created_for = area;
            }
            self.assembly
                .place(made, entry.component, Transform::IDENTITY);
            self.keep_join_tolerance(made, tolerance);
            new.push(made);
        }
        new
    }

    /// Takes away the components `uid` made that its definition no longer
    /// wants; refused, naming it, when one has features, occurrences or
    /// drawings of its own.
    pub(crate) fn drop_components(&mut self, uid: FeatureUid) -> Result<(), ModelError> {
        let Some(entry) = self.entry(uid) else {
            return Ok(());
        };
        let wanted = wanted_components(&entry.def);
        let keep = if entry.def.info().component_areas().is_some() {
            "its profile"
        } else {
            "the new-component operation"
        };
        let gone: Vec<ComponentUid> = self
            .assembly
            .components
            .iter()
            .filter(|c| c.created_by == Some(uid) && !wanted.contains(&c.created_for))
            .map(|c| c.uid)
            .collect();
        for made in gone {
            if self.features.iter().any(|f| f.component == made)
                || self.assembly.children(made).next().is_some()
            {
                return Err(invalid(format!(
                    "{} has features or occurrences of its own; delete them first, or keep {keep}",
                    self.assembly.name(made)
                )));
            }
            if self.has_drawings(made) {
                return Err(invalid(format!(
                    "{} has drawings in its Drawings folder; delete them first, or keep {keep}",
                    self.assembly.name(made)
                )));
            }
            self.assembly.remove(made);
        }
        Ok(())
    }

    /// What the design keeps of the bodies `edited` made, after an edit of
    /// its operation: a body numbered anew keeps its name, looks, material,
    /// properties and places in sets and views, and the parts of one body
    /// look as it did and are of its material.
    pub(crate) fn keep_followed_bodies(
        &mut self,
        edited: FeatureUid,
        plan: &super::OperationFollow,
    ) {
        for (old, new) in &plan.renumbered {
            // (A body that others are fused with keeps what is its own.)
            if new.feature != edited || plan.renumbered.contains_key(new) {
                continue;
            }
            self.replace_kept_body(*old, *new);
        }
        for (new, old) in &plan.parted {
            let old = plan.renumbered.get(old).unwrap_or(old);
            if new.feature == edited
                && !self.body_attributes.contains_key(new)
                && let Some(attributes) = self.body_attributes.get(old).cloned()
            {
                self.body_attributes.insert(*new, attributes);
            }
        }
    }

    /// Gives what the design keeps of the body `old` beside the timeline to
    /// the body `new`, which it is from now on.
    fn replace_kept_body(&mut self, old: BodyUid, new: BodyUid) {
        if let Some(name) = self.body_names.remove(&old) {
            self.body_names.insert(new, name);
        }
        if let Some(formula) = self.name_formulas.bodies.remove(&old) {
            self.name_formulas.bodies.insert(new, formula);
        }
        if let Some(attributes) = self.body_attributes.remove(&old) {
            self.body_attributes.insert(new, attributes);
        }
        if let Some(sets) = self.properties.owners.remove(&PropertyOwner::Body(old)) {
            self.properties
                .owners
                .insert(PropertyOwner::Body(new), sets);
        }
        self.replace_mass_body(old, new);
        self.replace_set_body(old, new);
        self.replace_display_body(old, new);
        self.replace_construction_body(old, new);
        self.display.replace_body(old, new);
        self.replace_explode_body(old, new);
    }

    /// The component the bodies `edited` makes are in: `body`'s, one of its
    /// own or one it changes.
    pub(crate) fn component_made_for(&self, edited: FeatureUid, body: BodyUid) -> ComponentUid {
        let Some(entry) = self.entry(edited) else {
            return self.assembly.active;
        };
        if entry.def.info().new_component()
            && let Some(made) = self.assembly.created_for_body(edited, body)
        {
            return made;
        }
        entry.component
    }

    /// The features that name a body `maker` made of its area `area`.
    pub(crate) fn users_of_area(&self, maker: FeatureUid, area: u32) -> BTreeSet<FeatureUid> {
        self.features
            .iter()
            .filter(|f| f.def.info().references().features.contains(&maker))
            .filter(|f| {
                let mut uses = false;
                if let Ok((value, _)) = crate::def_json::to_json(&f.def) {
                    crate::def_json::read_references(&value, &mut |text| {
                        uses |= text
                            .parse::<BodyUid>()
                            .is_ok_and(|b| b.feature == maker && area_of(b) == area);
                    });
                }
                uses
            })
            .map(|f| f.uid)
            .collect()
    }

    /// Takes the area `area` out of the definition of the feature `maker`,
    /// and the component made for it is made by no feature any more; the
    /// feature itself goes (false) when it has no other area.
    #[doc(hidden)]
    pub fn take_area_out(&mut self, maker: FeatureUid, area: u32) -> bool {
        let Some(position) = self.position(maker) else {
            return false;
        };
        let Some(def) = self.features[position].def.without_area(area) else {
            return false;
        };
        Arc::make_mut(&mut self.features[position]).def = def;
        for c in &mut self.assembly.components {
            if c.created_by == Some(maker) && c.created_for == Some(area) {
                c.created_by = None;
                c.created_for = None;
            }
        }
        // (The angles of taper edges only that area had.)
        self.release_params(maker);
        true
    }
}

/// What the feature `uid` of `state` made of each of its areas in `result`,
/// in the order it lists them; none for any other feature.
fn made_areas<S>(state: &DocState, result: &Recomputed<S>, uid: FeatureUid) -> Vec<MadeArea> {
    let Some(entry) = state.entry(uid) else {
        return Vec::new();
    };
    let Some(def) = entry.def.area_def() else {
        return Vec::new();
    };
    if !def.area_operation().per_area() {
        return Vec::new();
    }
    let mut made: BTreeMap<u32, Vec<BodyUid>> = BTreeMap::new();
    for body in super::operation_follow::set_bodies(result.result(uid)) {
        made.entry(area_of(body)).or_default().push(body);
    }
    let picks: Vec<(Pick<'_>, u32)> = def
        .picks()
        .into_iter()
        .zip(def.area_store().0.iter().copied())
        .collect();
    let components: BTreeMap<u32, ComponentUid> = state
        .assembly
        .components
        .iter()
        .filter(|c| c.created_by == Some(uid))
        .filter_map(|c| Some((c.created_for?, c.uid)))
        .collect();
    let mut areas: Vec<MadeArea> = def
        .area_numbers()
        .into_iter()
        .map(|area| MadeArea {
            area,
            profiles: Vec::new(),
            curves: Vec::new(),
            edges: Vec::new(),
            bodies: made.remove(&area).unwrap_or_default(),
            component: components.get(&area).copied(),
        })
        .collect();
    let at: BTreeMap<u32, usize> = areas.iter().map(|a| a.area).zip(0..).collect();
    for profile in def.area_profiles() {
        if let Some(i) = profile.area.and_then(|area| at.get(&area)) {
            areas[*i].profiles.push(profile.clone());
        }
    }
    for (pick, area) in picks {
        let Some(i) = at.get(&area) else {
            continue;
        };
        match pick {
            Pick::Curve { sketch, curve } => areas[*i].curves.push((sketch, curve)),
            Pick::Edge { body, edge } => areas[*i].edges.push((body, edge.clone())),
        }
    }
    areas
}

impl<K: Kernel> Document<K> {
    /// What a New Bodies or New Components feature made of each area; none
    /// for any other feature.
    pub fn made_areas(&self, uid: FeatureUid) -> Vec<MadeArea> {
        made_areas(&self.state, &self.result, uid)
    }

    /// The same of the previewed feature.
    pub fn previewed_areas(&self) -> Vec<MadeArea> {
        self.preview.as_ref().map_or_else(Vec::new, |preview| {
            made_areas(&preview.state, &preview.result, preview.uid)
        })
    }

    /// `def` with the numbers of its areas, as an edit of `edited` or a new
    /// feature of `component` (see the module comment): as it is for a
    /// feature that makes no body or component of each area.
    #[doc(hidden)]
    pub fn with_area_numbers<'d>(
        &mut self,
        def: &'d FeatureDef<ValueInput>,
        edited: Option<FeatureUid>,
        component: ComponentUid,
    ) -> Cow<'d, FeatureDef<ValueInput>> {
        let Some(areas) = def.area_def() else {
            return Cow::Borrowed(def);
        };
        let old = edited.and_then(|uid| self.state.entry(uid)).cloned();
        let per_area = areas.area_operation().per_area();
        let numbered_before = old
            .as_ref()
            .and_then(|old| old.def.area_def())
            .is_some_and(|old| old.first_free() > 0);
        if !per_area && !numbered_before {
            return Cow::Borrowed(def);
        }
        let before = old.as_ref().map(|old| self.numbered_as_made(old));
        let before = before.as_ref().and_then(FeatureDef::area_def);
        // The areas the picks make, which only their geometry tells.
        let labels = if areas.picks().is_empty() || areas.picks_are_numbered() {
            None
        } else {
            self.pick_labels(def, edited, component)
        };
        let mut numbered = def.clone();
        let Some(areas) = numbered.area_def_mut() else {
            return Cow::Borrowed(def);
        };
        if let Some(before) = before {
            self.number_renamed(areas, before);
        }
        if let Some(labels) = labels {
            let on_bodies = match &old {
                Some(old) if !numbered_before => self.picks_on_bodies(old, areas),
                _ => Vec::new(),
            };
            number_picks(areas, before, &labels, &on_bodies);
        }
        // (Too many of them: the command itself says so.)
        let _ = areas.number_areas(before);
        Cow::Owned(numbered)
    }

    /// The definition of the feature `old` with the numbers its areas have,
    /// or for New Body and New Component of profiles that never had any,
    /// those that give each of its bodies the id it has: the first profile
    /// in a body has the body's number.
    fn numbered_as_made(&self, old: &FeatureEntry) -> FeatureDef {
        let mut def = old.def.clone();
        let Some(areas) = def.area_def_mut() else {
            return def;
        };
        let Some(sketch) = areas
            .area_profiles()
            .first()
            .and_then(|p| self.result.sketches.get(&p.sketch))
        else {
            return def;
        };
        if areas.first_free() > 0 || !areas.area_operation().makes_bodies() {
            return def;
        }
        let mut marks: Vec<AreaMark> = (0..)
            .zip(areas.area_profiles())
            .map(|(i, p)| AreaMark::of_profile(p, i, &sketch.value))
            .collect();
        let bodies = super::operation_follow::set_bodies(self.feature_result(old.uid));
        let mut next = 0;
        for body in bodies {
            next = next.max(body.index.saturating_add(1));
            let Some(shape) = self.body_after(old.uid, body) else {
                continue;
            };
            let faces = face_names(&self.kernel, shape);
            if let Some(profile) = area_among(&marks, old.uid, &faces) {
                areas.area_profiles_mut()[profile as usize].area = Some(body.index);
                marks.retain(|m| m.area != profile);
            }
        }
        for profile in areas.area_profiles_mut() {
            if profile.area.is_none() {
                profile.area = Some(next);
                next += 1;
            }
        }
        def
    }

    /// Gives the profiles of `areas` that name a region of `before` by
    /// another name, as a sketch change left it, that one's number.
    fn number_renamed(&self, areas: &mut dyn AreaDef, before: &dyn AreaDef) {
        let same = |a: &ProfileRef, b: &ProfileRef| a.sketch == b.sketch && a.region == b.region;
        let mut left: Vec<_> = before
            .area_profiles()
            .iter()
            .filter(|old| !areas.area_profiles().iter().any(|p| same(p, old)))
            .collect();
        if left.is_empty() {
            return;
        }
        let regions = |p: &ProfileRef| -> Vec<ProfileRegion> {
            self.result
                .sketches
                .get(&p.sketch)
                .and_then(|sketch| sketch.value.found(&p.region))
                .map(|found| found.profiles(&p.region))
                .unwrap_or_default()
        };
        for profile in areas.area_profiles_mut() {
            if profile.area.is_some() || before.area_profiles().iter().any(|p| same(p, profile)) {
                continue;
            }
            let now = regions(profile);
            let at = left.iter().position(|old| {
                old.sketch == profile.sketch
                    && regions(old)
                        .iter()
                        .any(|r| now.iter().any(|n| n.loops == r.loops))
            });
            if let Some(at) = at {
                profile.area = left.remove(at).area;
            }
        }
    }

    /// The areas the picks of `def` make: a number from 0 for each pick,
    /// from an evaluation of the feature alone; None when it does not build.
    fn pick_labels(
        &mut self,
        def: &FeatureDef<ValueInput>,
        edited: Option<FeatureUid>,
        component: ComponentUid,
    ) -> Option<Vec<u32>> {
        let mut trial = self.state_to_edit();
        let position = match edited {
            Some(uid) => {
                let position = trial.position(uid)?;
                let old = trial.features[position].clone();
                let (def, _, _) = trial.resolve(def, uid, &old.name, Some(&old.def)).ok()?;
                let mut entry = FeatureEntry {
                    def,
                    ..(*old).clone()
                };
                trial.link_profiles(&mut entry);
                trial.features[position] = Arc::new(entry);
                trial.marker = position + 1;
                position
            }
            None => {
                let position = trial.marker;
                trial.add_feature_in(def, None, component).ok()?;
                position
            }
        };
        let entry = Arc::make_mut(&mut trial.features[position]);
        let areas = entry.def.area_def_mut()?;
        let picks = areas.picks().len();
        areas.area_store_mut().0.clear();
        let result = self.compute_after(&trial).ok()?;
        let output = result.results.get(position)?.output.as_ref()?;
        let labels = output.extras.pick_areas.clone();
        (labels.len() == picks).then_some(labels)
    }

    /// The bodies the feature `old` has made, each with the picks of
    /// `areas`, by their places in the list, that bound it; none when the
    /// edit picks others.
    fn picks_on_bodies(&self, old: &FeatureEntry, areas: &dyn AreaDef) -> Vec<(u32, Vec<usize>)> {
        let same = old.def.area_def().is_some_and(|before| {
            before.area_operation().makes_bodies() && before.picks() == areas.picks()
        });
        if !same {
            return Vec::new();
        }
        let marks: Vec<AreaMark> = (0..)
            .zip(areas.pick_names())
            .map(|(i, name)| AreaMark::of_picks(i, HashSet::from([name])))
            .collect();
        let bodies = super::operation_follow::set_bodies(self.feature_result(old.uid));
        bodies
            .into_iter()
            .filter_map(|body| {
                let faces = face_names(&self.kernel, self.body_after(old.uid, body)?);
                let on = marks
                    .iter()
                    .filter(|m| area_among(std::slice::from_ref(*m), old.uid, &faces).is_some())
                    .map(|m| m.area as usize)
                    .collect();
                Some((body.index, on))
            })
            .collect()
    }
}

/// Numbers the picks of `areas` by the areas they make (`labels`): an area
/// gets the number of the first of its picks that `before` numbers, else
/// that of the first body it is in (`on_bodies`), else a new one; none
/// twice.
fn number_picks(
    areas: &mut dyn AreaDef,
    before: Option<&dyn AreaDef>,
    labels: &[u32],
    on_bodies: &[(u32, Vec<usize>)],
) {
    let known: Vec<(Pick<'_>, u32)> = match before {
        Some(before) if before.picks_are_numbered() => before
            .picks()
            .into_iter()
            .zip(before.area_store().0.iter().copied())
            .collect(),
        _ => Vec::new(),
    };
    let mut next = areas
        .first_free()
        .max(before.map_or(0, |before| before.first_free()))
        .max(
            on_bodies
                .iter()
                .map(|(body, _)| body + 1)
                .max()
                .unwrap_or(0),
        );
    let mut numbers: BTreeMap<u32, u32> = BTreeMap::new();
    let mut taken: BTreeSet<u32> = BTreeSet::new();
    let picks = areas.picks();
    for label in labels {
        if numbers.contains_key(label) {
            continue;
        }
        let mine = |i: &usize| labels.get(*i) == Some(label);
        let kept = picks
            .iter()
            .enumerate()
            .filter(|(i, _)| mine(i))
            .find_map(|(_, pick)| {
                let (_, number) = known
                    .iter()
                    .find(|(p, n)| p == pick && !taken.contains(n))?;
                Some(*number)
            });
        let made = || {
            on_bodies
                .iter()
                .find(|(body, on)| !taken.contains(body) && on.iter().any(&mine))
                .map(|(body, _)| *body)
        };
        let number = kept.or_else(made).unwrap_or_else(|| {
            next += 1;
            next - 1
        });
        taken.insert(number);
        numbers.insert(*label, number);
    }
    let numbers = labels.iter().map(|label| numbers[label]).collect();
    *areas.area_store_mut().0 = numbers;
}
