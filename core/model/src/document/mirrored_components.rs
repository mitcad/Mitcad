// SPDX-License-Identifier: MIT
//! Mirrored components of Mirror of components (mitcad#5521, GitHub
//! mitcad/Mitcad#1760): a mirrored copy is an occurrence of the same
//! component, so it is the source's exact mirror image only where the
//! source is symmetric about one of its own planes (mitcad#5446). For a
//! source symmetric about none of them, a mirror added or edited since
//! (`MirrorDef::mirror_images`) makes a new component, `<source> Mirrored`,
//! in the same undo step as the command whose recompute found it:
//!
//! - its bodies are the source's bodies copied in the source's own
//!   coordinates (a `derive` with `from_component`, so that the image follows
//!   when they change), reflected in its origin plane most nearly parallel
//!   to the mirror plane (a `mirror` of bodies about `yz`, `xz` or `xy`;
//!   a source placed square to the mirror plane gets a mirrored component
//!   placed without a turn) and the copies taken out (a `remove_body`);
//!   the three features go right after the mirror in the timeline, so they
//!   see the source's bodies as the mirror does;
//! - a source with occurrences of its own is mirrored as an assembly: each
//!   component placed in it gets a mirrored component of its own (once,
//!   however often it is placed), placed in the new component where the
//!   source's occurrence is reflected (`S₀ ∘ p ∘ S₁`, two reflections in
//!   origin planes, so a rigid placement), as the `.f3d` import's component
//!   mirrors pair a mirrored assembly's occurrences (mitcad#4256). The
//!   mirror lists each of these occurrences with its source
//!   ([`MirroredOccurrence`]), and the recompute after each edit places
//!   them where their sources' images are now
//!   ([`DocState::follow_mirrored_placements`], mitcad#5590): a move inside
//!   the source is followed;
//! - the mirror lists it ([`MirroredComponent`]), and its copy of the
//!   source becomes an occurrence of it (the same occurrence, so joints on
//!   it keep it), which the mirror places `R ∘ P ∘ S₀`: the exact mirror
//!   image.
//!
//! A mirrored component goes with its mirror: deleting the mirror, an edit
//! that no longer mirrors its source, or one that turns `mirror_images` off
//! deletes it with its features and the components only it holds
//! ([`DocState::settle_mirrored_components`]). A released copy
//! (mitcad#3657) keeps its component as an ordinary one.
//!
//! A mirrored component deleted by hand (mitcad#5590: Delete on its copy,
//! [`DocState::delete_mirrored_component`], or any other edit that leaves
//! it out of the design while its mirror still mirrors the source) stays
//! deleted: the mirror keeps its entry marked `deleted`, its copy is an
//! occurrence of the source again, turned as before mitcad#5521, and the
//! mirror's Messages say why. Undo brings it back.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use serde_json::json;

use super::{DocState, ModelError, invalid};
use crate::features::component_pattern::{self, MirroredComponent, MirroredOccurrence, Unmirrored};
use crate::features::{FeatureDef, PatternObjects, ValueInput};
use crate::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use crate::recompute::Recomputed;
use crate::transform::Transform;

/// The origin plane across a component's own axis `k` (0 X, 1 Y, 2 Z).
fn origin_plane(k: u8) -> &'static str {
    match k {
        0 => "yz",
        1 => "xz",
        _ => "xy",
    }
}

/// The unit vector of a component's own axis `k`.
fn unit_axis(k: u8) -> [f64; 3] {
    std::array::from_fn(|r| f64::from(u8::from(r == usize::from(k))))
}

/// The reflection in the origin plane across axis `k`.
fn reflection(k: u8) -> Transform {
    Transform::mirror([0.0; 3], unit_axis(k)).expect("a unit axis")
}

/// The mirrored components the mirrors of a state list (not those deleted
/// by hand).
fn listed(state: &DocState) -> BTreeSet<ComponentUid> {
    state
        .features
        .iter()
        .flat_map(|f| component_pattern::mirrored(&f.def))
        .filter(|m| !m.deleted)
        .map(|m| m.component)
        .collect()
}

/// Whether two placements are the same to well below the import's
/// geometric tolerance.
fn same_placement(a: &Transform, b: &Transform) -> bool {
    const EPS: f64 = 1e-9;
    (0..3).all(|r| {
        (a.translation[r] - b.translation[r]).abs() <= EPS
            && (0..3).all(|c| (a.linear[r][c] - b.linear[r][c]).abs() <= EPS)
    })
}

/// What making mirrored components needs from the recompute that found
/// their sources: each component's bodies and each occurrence's placement
/// at the marker.
struct Found<'r> {
    bodies: &'r dyn Fn(ComponentUid) -> Vec<BodyUid>,
    placements: &'r BTreeMap<OccurrenceUid, Transform>,
}

/// What making a mirrored component has made so far: for each component
/// placed in the source, its mirrored component and the axis that one
/// reflects across, and the occurrences placed in the mirrored components
/// with their sources (mitcad#5590).
struct Made<'m> {
    memo: &'m mut BTreeMap<ComponentUid, (ComponentUid, u8)>,
    inner: &'m mut Vec<MirroredOccurrence>,
}

/// The placement of the image of an occurrence placed `placed` in a
/// component whose mirrored component reflects across axis `across`, its
/// own mirrored component across `axis`: `S₀ ∘ p ∘ S₁`, two reflections in
/// origin planes, so a rigid placement.
fn image_placement(placed: &Transform, across: u8, axis: u8) -> Transform {
    reflection(across).after(placed).after(&reflection(axis))
}

/// Where the features of mirrored components go: the next timeline
/// position after the mirror.
struct Insert {
    mirror: FeatureUid,
    at: usize,
}

impl DocState {
    /// After an edit, before its recompute: the entries of mirrors that no
    /// longer make mirror images and of sources no longer mirrored are
    /// dropped (their copies are occurrences of their sources again); an
    /// entry whose component the edit deleted (by hand, mitcad#5590) is
    /// marked `deleted`, so that the mirror makes no new one for its
    /// source. Then the mirrored components that `before` listed and no
    /// mirror lists now (the mirror deleted too) are deleted with their
    /// features and the components only they hold, unless an ordinary
    /// occurrence still places one (a released copy, mitcad#3657). Returns
    /// whether anything changed.
    pub(crate) fn settle_mirrored_components(&mut self, before: &DocState) -> bool {
        let mut changed = false;
        for position in 0..self.features.len() {
            let FeatureDef::Mirror(def) = &self.features[position].def else {
                continue;
            };
            if def.mirrored.is_empty() {
                continue;
            }
            let sources: &[_] = match &def.objects {
                PatternObjects::Components { occurrences } => occurrences,
                _ => &[],
            };
            let keep: Vec<MirroredComponent> = def
                .mirrored
                .iter()
                .filter(|m| def.makes_mirror_images() && sources.contains(&m.source))
                .map(|m| {
                    if m.deleted || self.assembly.exists(m.component) {
                        m.clone()
                    } else {
                        // Deleted by hand: it stays deleted.
                        MirroredComponent {
                            inner: Vec::new(),
                            deleted: true,
                            ..m.clone()
                        }
                    }
                })
                .collect();
            if keep == def.mirrored {
                continue;
            }
            if let FeatureDef::Mirror(def) = &mut Arc::make_mut(&mut self.features[position]).def {
                def.mirrored = keep;
            }
            changed = true;
        }
        if changed {
            self.sync_component_patterns();
        }
        let now = listed(self);
        let gone: BTreeSet<ComponentUid> = listed(before)
            .difference(&now)
            .copied()
            .filter(|c| self.assembly.exists(*c))
            // Placed as an ordinary occurrence (a released copy): it stays.
            .filter(|c| {
                self.assembly
                    .occurrences_of(*c)
                    .all(|o| o.pattern.is_some())
            })
            .collect();
        if gone.is_empty() {
            return changed;
        }
        self.delete_mirrored_components(gone);
        true
    }

    /// Deletes mirrored components with the components placed only in
    /// them, their features and what depends on those.
    fn delete_mirrored_components(
        &mut self,
        components: BTreeSet<ComponentUid>,
    ) -> Vec<FeatureUid> {
        let mut gone = components;
        let mut all = BTreeSet::new();
        while !gone.is_empty() {
            let inside: BTreeSet<ComponentUid> = self
                .assembly
                .occurrences
                .iter()
                .filter(|o| gone.contains(&o.parent))
                .map(|o| o.component)
                .collect();
            for c in &gone {
                self.assembly.remove(*c);
                all.insert(*c);
            }
            // The components placed in them that nothing else places now.
            gone = inside
                .into_iter()
                .filter(|c| {
                    !all.contains(c)
                        && self.assembly.exists(*c)
                        && self.assembly.occurrences_of(*c).next().is_none()
                })
                .collect();
        }
        self.drop_orphan_drawings();
        let mut removed: BTreeSet<FeatureUid> = self
            .features
            .iter()
            .filter(|f| all.contains(&f.component))
            .map(|f| f.uid)
            .collect();
        removed.extend(self.dependents(&removed));
        let order = self.remove_features(&removed);
        self.drop_gone_exclusions();
        order
    }

    /// After a recompute: gives each source of a Mirror of components
    /// whose copy came out turned (its evaluation's `unmirrored`) a
    /// mirrored component of its own (see the module), and makes the copy
    /// an occurrence of it. Returns whether anything changed: the caller
    /// recomputes then.
    pub(crate) fn take_mirrored_components<S>(
        &mut self,
        result: &Recomputed<S>,
    ) -> Result<bool, ModelError> {
        let wanted: Vec<(FeatureUid, Vec<Unmirrored>)> = result
            .results
            .iter()
            .filter_map(|r| {
                let output = r.output.as_ref()?;
                (!output.extras.unmirrored.is_empty())
                    .then(|| (r.uid, output.extras.unmirrored.clone()))
            })
            .collect();
        if wanted.is_empty() {
            return Ok(false);
        }
        let bodies = |c: ComponentUid| result.bodies_of(c);
        let found = Found {
            bodies: &bodies,
            placements: &result.placements,
        };
        let mut changed = false;
        for (uid, sources) in wanted {
            let Some(entry) = self.entry(uid).cloned() else {
                continue;
            };
            let FeatureDef::Mirror(def) = &entry.def else {
                continue;
            };
            if entry.suppressed || !def.makes_mirror_images() {
                continue;
            }
            let Some(position) = self.position(uid) else {
                continue;
            };
            let mut insert = Insert {
                mirror: uid,
                at: position + 1,
            };
            let mut made = Vec::new();
            for source in sources {
                if component_pattern::mirrored_of(&self.assembly, &def.mirrored, &source.source)
                    .is_some()
                    || component_pattern::declined_mirrored(&def.mirrored, &source.source)
                {
                    continue;
                }
                let Ok(component) = crate::joints::path_component(
                    &self.assembly,
                    ComponentUid::ROOT,
                    &source.source.0,
                ) else {
                    continue;
                };
                let mut memo = BTreeMap::new();
                let mut inner = Vec::new();
                let new = self
                    .make_mirrored_component(
                        &mut insert,
                        component,
                        source.axis,
                        &found,
                        &mut Made {
                            memo: &mut memo,
                            inner: &mut inner,
                        },
                        0,
                    )
                    .map_err(|e| {
                        invalid(format!(
                            "the mirror image of {} could not be made: {e}",
                            self.assembly.name(component)
                        ))
                    })?;
                made.push(MirroredComponent {
                    source: source.source,
                    component: new,
                    axis: source.axis,
                    inner,
                    deleted: false,
                    undecided: source.undecided,
                });
            }
            if made.is_empty() {
                continue;
            }
            let position = self.position(uid).ok_or(ModelError::NoSuchFeature(uid))?;
            if let FeatureDef::Mirror(def) = &mut Arc::make_mut(&mut self.features[position]).def {
                def.mirrored
                    .retain(|m| !made.iter().any(|n| n.source == m.source));
                def.mirrored.extend(made.iter().cloned());
            }
            // Its copies become occurrences of the new components, the
            // first of each (`<source> Mirrored:1`).
            self.sync_component_pattern(uid);
            let new: BTreeSet<ComponentUid> = made.iter().map(|m| m.component).collect();
            for o in &mut self.assembly.occurrences {
                if new.contains(&o.component)
                    && o.pattern.as_ref().is_some_and(|p| p.feature == uid)
                {
                    o.number = 1;
                }
            }
            changed = true;
        }
        Ok(changed)
    }

    /// Makes the mirrored component of `source` (see the module),
    /// reflected across its own axis `axis`. `made` holds the mirrored
    /// components made so far for the components placed in it, with the
    /// axes they reflect across, and the occurrences placed in them with
    /// their sources.
    fn make_mirrored_component(
        &mut self,
        insert: &mut Insert,
        source: ComponentUid,
        axis: u8,
        found: &Found<'_>,
        made: &mut Made<'_>,
        depth: usize,
    ) -> Result<ComponentUid, String> {
        if depth >= 64 {
            return Err("its occurrences are nested too deeply".to_owned());
        }
        let name = self.free_component_name(&format!("{} Mirrored", self.assembly.name(source)));
        let new = self.assembly.create(Some(&name), None);
        made.memo.insert(source, (new, axis));
        let position = self
            .position(insert.mirror)
            .ok_or_else(|| "the mirror is no longer in the design".to_owned())?;
        // Its bodies that the features before the mirror made.
        let bodies: Vec<BodyUid> = (found.bodies)(source)
            .into_iter()
            .filter(|b| self.position(b.feature).is_some_and(|p| p < position))
            .collect();
        if !bodies.is_empty() {
            self.add_mirrored_bodies(insert, source, new, axis, &bodies)
                .map_err(|e| e.to_string())?;
        }
        // The occurrences placed in it, each as its image (mitcad#4256).
        let children: Vec<(OccurrenceUid, ComponentUid, Transform, bool)> = self
            .assembly
            .children(source)
            .filter(|o| o.pattern.is_none() || found.placements.contains_key(&o.uid))
            .map(|o| (o.uid, o.component, o.transform, o.visible))
            .collect();
        for (uid, component, transform, visible) in children {
            let placed = found.placements.get(&uid).copied().unwrap_or(transform);
            let (image, its_axis) = match made.memo.get(&component) {
                Some(image) => *image,
                None => {
                    // Its own axis most nearly along the normal of the plane it
                    // is reflected in.
                    let along = component_pattern::along_axis(&placed, unit_axis(axis));
                    let its_axis = u8::try_from(along).unwrap_or(0);
                    let image = self.make_mirrored_component(
                        insert,
                        component,
                        its_axis,
                        found,
                        made,
                        depth + 1,
                    )?;
                    (image, its_axis)
                }
            };
            let at = image_placement(&placed, axis, its_axis);
            let occurrence = self.assembly.place(image, new, at);
            if let Some(o) = self.assembly.occurrence_mut(occurrence) {
                o.visible = visible;
            }
            // Listed with its source, so that it follows (mitcad#5590).
            made.inner.push(MirroredOccurrence {
                source: uid,
                image: occurrence,
                across: axis,
                axis: its_axis,
            });
        }
        Ok(new)
    }

    /// After a recompute (mitcad#5590): places each occurrence of a
    /// mirrored assembly where its source's image is now, `S₀ ∘ p ∘ S₁`
    /// with `p` the source's placement at the marker in `placements`, so
    /// that a move inside the source is followed. Returns whether anything
    /// moved: the caller recomputes then.
    pub(crate) fn follow_mirrored_placements(
        &mut self,
        placements: &BTreeMap<OccurrenceUid, Transform>,
    ) -> bool {
        let wanted: Vec<(OccurrenceUid, Transform)> = self
            .features
            .iter()
            .filter_map(|f| match &f.def {
                FeatureDef::Mirror(def) if def.makes_mirror_images() => Some(&def.mirrored),
                _ => None,
            })
            .flatten()
            .filter(|m| !m.deleted && self.assembly.exists(m.component))
            .flat_map(|m| m.inner.iter())
            .filter_map(|inner| {
                let source = self.assembly.occurrence(inner.source)?;
                // A copy of a pattern inside the source that is not placed
                // now has no placement to follow.
                let placed = match placements.get(&inner.source) {
                    Some(placed) => *placed,
                    None if source.pattern.is_none() => source.transform,
                    None => return None,
                };
                let at = image_placement(&placed, inner.across, inner.axis);
                let image = self.assembly.occurrence(inner.image)?;
                (!same_placement(&image.transform, &at)).then_some((inner.image, at))
            })
            .collect();
        for (uid, at) in &wanted {
            if let Some(o) = self.assembly.occurrence_mut(*uid) {
                o.transform = *at;
            }
        }
        !wanted.is_empty()
    }

    /// The Mirror of components and the mirrored component (mitcad#5521)
    /// whose copy `occurrence` is, while that component is in the design.
    pub(crate) fn mirrored_copy(
        &self,
        occurrence: OccurrenceUid,
    ) -> Option<(FeatureUid, ComponentUid)> {
        let o = self.assembly.occurrence(occurrence)?;
        let key = o.pattern.as_ref()?;
        let entry = self.entry(key.feature)?;
        component_pattern::mirrored(&entry.def)
            .iter()
            .find(|m| m.component == o.component && !m.deleted)
            .filter(|m| self.assembly.exists(m.component))
            .map(|m| (key.feature, m.component))
    }

    /// Deletes the mirrored `component` of `mirror` by hand (mitcad#5590):
    /// the mirror's entry is marked `deleted`, its copy becomes an
    /// occurrence of the source again (the same occurrence, so that joints
    /// on it keep it, numbered on from the source's), and the component
    /// goes with its features, the components only it holds and what
    /// depends on them. Returns the deleted features in timeline order.
    pub(crate) fn delete_mirrored_component(
        &mut self,
        mirror: FeatureUid,
        component: ComponentUid,
    ) -> Vec<FeatureUid> {
        let Some(position) = self.position(mirror) else {
            return Vec::new();
        };
        let source = match &self.features[position].def {
            FeatureDef::Mirror(def) => def
                .mirrored
                .iter()
                .find(|m| m.component == component)
                .and_then(|m| {
                    crate::joints::path_component(&self.assembly, ComponentUid::ROOT, &m.source.0)
                        .ok()
                }),
            _ => None,
        };
        // Its copies, numbered on from the source's occurrences once they
        // are occurrences of the source again.
        let copies: Vec<OccurrenceUid> = self
            .assembly
            .occurrences
            .iter()
            .filter(|o| {
                o.component == component && o.pattern.as_ref().is_some_and(|p| p.feature == mirror)
            })
            .map(|o| o.uid)
            .collect();
        let mut number = source.map(|s| self.assembly.next_number(s));
        if let FeatureDef::Mirror(def) = &mut Arc::make_mut(&mut self.features[position]).def {
            for m in &mut def.mirrored {
                if m.component == component {
                    m.deleted = true;
                    m.inner.clear();
                }
            }
        }
        self.sync_component_pattern(mirror);
        for uid in copies {
            if let (Some(n), Some(o)) = (number.as_mut(), self.assembly.occurrence_mut(uid))
                && Some(o.component) == source
            {
                o.number = *n;
                *n += 1;
            }
        }
        self.delete_mirrored_components(BTreeSet::from([component]))
    }

    /// The three features of a mirrored component with bodies (see the
    /// module).
    fn add_mirrored_bodies(
        &mut self,
        insert: &mut Insert,
        source: ComponentUid,
        new: ComponentUid,
        axis: u8,
        bodies: &[BodyUid],
    ) -> Result<(), ModelError> {
        let names: Vec<String> = bodies.iter().map(ToString::to_string).collect();
        let derive = self.add_mirrored_feature(
            insert,
            &json!({"type": "derive", "bodies": names, "from_component": source.to_string()}),
            new,
        )?;
        let copies: Vec<String> = (0..bodies.len())
            .map(|j| BodyUid::new(derive, u32::try_from(j).unwrap_or(u32::MAX)).to_string())
            .collect();
        self.add_mirrored_feature(
            insert,
            &json!({"type": "mirror", "objects": {"type": "bodies", "bodies": copies},
                    "plane": origin_plane(axis)}),
            new,
        )?;
        self.add_mirrored_feature(
            insert,
            &json!({"type": "remove_body", "bodies": copies}),
            new,
        )?;
        Ok(())
    }

    /// Adds a feature to `component` at the insert's position, which moves
    /// on; the marker stays after the feature it was after.
    fn add_mirrored_feature(
        &mut self,
        insert: &mut Insert,
        value: &serde_json::Value,
        component: ComponentUid,
    ) -> Result<FeatureUid, ModelError> {
        let def: FeatureDef<ValueInput> =
            serde_json::from_value(value.clone()).map_err(|e| invalid(e.to_string()))?;
        let marker = self.marker;
        let at = insert.at.min(self.features.len());
        self.marker = at;
        let added = self.add_feature_in(&def, None, component);
        self.marker = match &added {
            Ok(_) if at <= marker => marker + 1,
            _ => marker,
        };
        let added = added?;
        insert.at = at + 1;
        Ok(added.uid)
    }
}
