// SPDX-License-Identifier: MIT
//! Sketch profiles of another component (mitcad#3553) kept through the
//! edits of the design (mitcad#3585). A profile reference with a `link`
//! names the occurrence its region was picked at and the one the feature's
//! component is seen at; the operations that move occurrences, features or
//! components rewrite those paths for every feature that takes profiles,
//! with its other links ([`FeatureDef::links_mut`], mitcad#6459):
//!
//! - a copy of the component (Paste New, Insert Component as a copy), with
//!   the sketch and the region ([`FeatureDef::profile_slots_mut`]):
//!   `CopyReferences::profile_links` in `copy.rs`;
//! - an occurrence moved to another parent: `Rewrite::feature` in
//!   `reparent.rs`;
//! - Move Features into a Component, into a new component or an existing
//!   one: `follow_references` in `move_features.rs` and `relocate_links` in
//!   `move_destination.rs`;
//! - Save Component as Design, and a design edited in place: a sketch
//!   outside the saved component is frozen as a sketch of the feature's
//!   component ([`Document::freeze_profiles`], called by
//!   `freeze_scoped` in `save_component.rs`);
//! - Replace Component: a profile's `link` is the link of its object
//!   (`replace_component/picks.rs`), so its sketch is re-pointed as the
//!   other picks through a replaced occurrence are.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::copy::copy_def;
use super::save_component::{CutKind, CutReference, note};
use super::{DocState, Document, ModelError, invalid};
use crate::features::{
    FeatureDef, FeatureEntry, FrameDef, LoftSectionDef, ProfileRef, SketchPlane,
};
use crate::ids::{ComponentUid, FeatureUid};
use crate::kernel::Kernel;
use crate::links::OccurrenceLink;
use crate::topo::RegionKey;

/// A sketch profile reference of a definition, to change in place
/// (mitcad#3585): its sketch, its region and the link of the occurrence it
/// was picked at (None for a sketch of the feature's own component).
pub(crate) struct ProfileSlot<'a> {
    pub(crate) sketch: &'a mut FeatureUid,
    pub(crate) region: &'a mut RegionKey,
    pub(crate) link: &'a mut Option<OccurrenceLink>,
}

impl FeatureDef {
    /// Every sketch profile reference it holds, in a fixed order: the
    /// references [`FeatureDef::profile_links`] reads (its profiles, a
    /// Loft's profile sections, a Flex item's custom profile, a Cell Grid's
    /// keep-out profiles), and a Sheet
    /// Face's panel slots, which name its profiles to keep each panel's
    /// identity (so they change with them).
    pub(crate) fn profile_slots_mut(&mut self) -> Vec<ProfileSlot<'_>> {
        fn slot(p: &mut ProfileRef) -> ProfileSlot<'_> {
            ProfileSlot {
                sketch: &mut p.sketch,
                region: &mut p.region,
                link: &mut p.link,
            }
        }
        let refs: &mut [ProfileRef] = match self {
            FeatureDef::Extrude(d) => d.profiles.as_mut_slice(),
            FeatureDef::Revolve(d) => d.profiles.as_mut_slice(),
            FeatureDef::Sweep(d) => d.profiles.as_mut_slice(),
            FeatureDef::Patch(d) => d.profiles.as_mut_slice(),
            FeatureDef::Emboss(d) => d.profiles.as_mut_slice(),
            FeatureDef::Helix(d) => d.profiles.as_mut_slice(),
            // And its Keep-Out Profiles (mitcad#4775).
            FeatureDef::CellGrid(d) => {
                return d
                    .profiles
                    .iter_mut()
                    .chain(d.keepouts.iter_mut())
                    .map(slot)
                    .collect();
            }
            FeatureDef::SheetCut(d) => d.profiles.as_mut_slice(),
            FeatureDef::SheetPerforate(d) => match &mut d.outline {
                Some(outline) => outline.profiles.as_mut_slice(),
                None => Default::default(),
            },
            FeatureDef::Flex(d) => match &mut d.profile {
                Some(profile) => std::slice::from_mut(profile),
                None => Default::default(),
            },
            FeatureDef::SheetFace(d) => {
                return d
                    .profiles
                    .iter_mut()
                    .chain(d.panel_slots.iter_mut().map(|s| &mut s.profile))
                    .map(slot)
                    .collect();
            }
            FeatureDef::Loft(d) => {
                return d
                    .sections
                    .iter_mut()
                    .filter_map(|section| match section {
                        LoftSectionDef::Profile {
                            sketch,
                            region,
                            link,
                        } => Some(ProfileSlot {
                            sketch,
                            region,
                            link,
                        }),
                        _ => None,
                    })
                    .collect();
            }
            _ => return Vec::new(),
        };
        refs.iter_mut().map(slot).collect()
    }
}

/// The frozen copies of sketches outside a saved component made so far,
/// each by its sketch, the link it is read through and the reader's
/// component: read the same way again, a sketch takes the same copy.
pub(super) type SketchCopies = Vec<((FeatureUid, OccurrenceLink, ComponentUid), FeatureUid)>;

impl<K: Kernel> Document<K> {
    /// Freezes, in `state`, the profiles `def` (the definition of `entry`,
    /// a feature of a saved component) takes from sketches outside it
    /// (mitcad#3585): each such sketch is copied as a sketch of the
    /// feature's component, right before it, where the link shows the
    /// sketch now (on a fixed frame, its linked projections where their
    /// sources are and then fixed curves, its own dimensions copied as
    /// the copy's), and the feature's references to the sketch, its
    /// profiles and any other pick in it (a Revolve's axis on one of its
    /// lines), name the copy without a link. A sketch on a curved face, or
    /// one without a result, cannot be copied so: its profiles stay as they
    /// are and are listed as left out.
    pub(super) fn freeze_profiles(
        &self,
        state: &mut DocState,
        entry: &FeatureEntry,
        def: &mut FeatureDef,
        outside: &dyn Fn(&OccurrenceLink) -> bool,
        copies: &mut SketchCopies,
        references: &mut Vec<CutReference>,
    ) -> Result<(), ModelError> {
        let mut cut: Vec<(FeatureUid, OccurrenceLink)> = Vec::new();
        for (sketch, link) in def.profile_links() {
            if outside(link) && !cut.iter().any(|(s, l)| *s == sketch && l == link) {
                cut.push((sketch, link.clone()));
            }
        }
        if cut.is_empty() {
            return Ok(());
        }
        let mut uids: HashMap<FeatureUid, FeatureUid> = HashMap::new();
        for (sketch, link) in cut {
            let key = (sketch, link.clone(), entry.component);
            let copy = match copies.iter().find(|(k, _)| *k == key) {
                Some((_, copy)) => Some(*copy),
                None => {
                    let made = self.frozen_sketch(state, entry, sketch, &link)?;
                    if let Some(made) = made {
                        copies.push((key, made));
                    }
                    made
                }
            };
            let target = self.state.assembly.path_name(&link.source.0);
            note(references, entry, CutKind::Profile, target, copy.is_some());
            if let Some(copy) = copy {
                uids.insert(sketch, copy);
            }
        }
        if uids.is_empty() {
            return Ok(());
        }
        let mut renamed = copy_def(def, &HashMap::new(), &uids)?;
        let copied: BTreeSet<FeatureUid> = uids.values().copied().collect();
        for slot in renamed.profile_slots_mut() {
            if copied.contains(&*slot.sketch) {
                *slot.link = None;
            }
        }
        *def = renamed;
        Ok(())
    }

    /// The frozen copy of `sketch` for the profiles `consumer` reads through
    /// `link`, added to `state` right before `consumer`, in its component;
    /// None when the sketch cannot be copied so (see
    /// [`Self::freeze_profiles`]).
    fn frozen_sketch(
        &self,
        state: &mut DocState,
        consumer: &FeatureEntry,
        sketch: FeatureUid,
        link: &OccurrenceLink,
    ) -> Result<Option<FeatureUid>, ModelError> {
        let Some(source) = self.state.entry(sketch) else {
            return Ok(None);
        };
        let FeatureDef::Sketch(stored) = &source.def else {
            return Ok(None);
        };
        let Some(output) = self.sketch_output(sketch) else {
            return Ok(None);
        };
        if output.developed.is_some() {
            return Ok(None);
        }
        let transform = self.frozen_transform(consumer.component, link)?;
        // As it last evaluated (its linked projections where their sources
        // are), then on a fixed frame where the link shows it, with nothing
        // read from its component: its projected curves stay as fixed
        // curves.
        let mut frozen = self
            .followed_sketch(sketch, stored)
            .unwrap_or_else(|| stored.clone());
        frozen.projections.clear();
        frozen.assembly_projections.clear();
        frozen.unlinked_projections.clear();
        frozen.plane = SketchPlane::Xy;
        frozen.plane_link = None;
        frozen.origin = None;
        let base = transform.apply_frame(&output.base);
        frozen.frame = Some(Box::new(FrameDef {
            origin: base.origin,
            x_axis: base.x_axis,
            y_axis: base.y_axis,
        }));
        let original = FeatureEntry {
            def: FeatureDef::Sketch(frozen),
            ..source.clone()
        };
        let uid = state.new_uid();
        let uids = HashMap::from([(sketch, uid)]);
        // Its own parameters copied (new dimension names), the others
        // shared, as a pasted sketch's (mitcad#2904).
        let params = state.copy_parameters(
            &self.state,
            &[&original],
            &uids,
            &BTreeSet::new(),
            &BTreeSet::new(),
            true,
            &HashMap::new(),
        )?;
        let def = copy_def(&original.def, &params.ids, &uids)?;
        let position = state
            .position(consumer.uid)
            .ok_or_else(|| invalid(format!("{} is gone", consumer.name)))?;
        let copy = FeatureEntry {
            uid,
            name: state.default_name(def.base_name()),
            suppressed: false,
            component: consumer.component,
            def,
        };
        state.features.insert(position, Arc::new(copy));
        if position <= state.marker {
            state.marker += 1;
        }
        Ok(Some(uid))
    }
}
