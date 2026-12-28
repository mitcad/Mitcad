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
//!   `freeze_scoped` in `save_component.rs`), also the one a Sweep or a
//!   Loft takes curves or sections of beside its path (mitcad#7081,
//!   `path_links.rs`);
//! - Replace Component: a profile's `link` is the link of its object
//!   (`replace_component/picks.rs`), so its sketch is re-pointed as the
//!   other picks through a replaced occurrence are.
//!
//! A Sweep's regions and a Loft's `profile` sections of another component's
//! sketch given without a `link`, beside a path along the same sketch that
//! `datum_links` links, get that link (mitcad#7083): when the feature is
//! added or edited ([`DocState::link_profiles`]) and when a design saved
//! with one is opened ([`link_saved_profiles`]), so that all of the above
//! keeps them as it keeps picked ones.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use super::copy::copy_def;
use super::save_component::{CutKind, CutReference, note_left_out};
use super::{DocState, Document, ModelError, invalid};
use crate::features::{
    FeatureDef, FeatureEntry, FrameDef, LoftSectionDef, PatternBoundary, ProfileRef, SketchPlane,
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
    /// keep-out profiles, a rectangular pattern's boundary), and a Sheet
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
            FeatureDef::LivingHinge(d) => d.profiles.as_mut_slice(),
            FeatureDef::SheetCut(d) => d.profiles.as_mut_slice(),
            FeatureDef::SheetPerforate(d) => match &mut d.outline {
                Some(outline) => outline.profiles.as_mut_slice(),
                None => Default::default(),
            },
            FeatureDef::Flex(d) => match &mut d.profile {
                Some(profile) => std::slice::from_mut(profile),
                None => Default::default(),
            },
            // The one that keeps its copies inside (mitcad#7076).
            FeatureDef::RectangularPattern(d) => match d.boundary.as_deref_mut() {
                Some(PatternBoundary::Profile { profile }) => std::slice::from_mut(profile),
                _ => Default::default(),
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

    /// Gives each profile reference without a link whose sketch is of
    /// another component than `component`, the feature's, the link the
    /// feature's paths have for that sketch (mitcad#7083), so that the
    /// region is read where the design shows it, as the path is. One of the
    /// feature's own component stays where it is, also where a path runs
    /// along its sketch seen at another occurrence. `home`: the component
    /// of a feature.
    fn link_profiles(
        &mut self,
        component: ComponentUid,
        home: &dyn Fn(FeatureUid) -> Option<ComponentUid>,
    ) {
        let links = match self.path_links() {
            Some(links) if !links.is_empty() => links.clone(),
            _ => return,
        };
        for slot in self.profile_slots_mut() {
            if slot.link.is_none()
                && let Some(link) = links.get(&*slot.sketch)
                && home(*slot.sketch).is_some_and(|c| c != component)
            {
                *slot.link = Some(link.clone());
            }
        }
    }
}

impl DocState {
    /// [`FeatureDef::link_profiles`] of a feature being added or edited.
    pub(super) fn link_profiles(&self, entry: &mut FeatureEntry) {
        let component = entry.component;
        entry.def.link_profiles(component, &|uid| {
            self.entry(uid).map(|sketch| sketch.component)
        });
    }
}

/// [`FeatureDef::link_profiles`] of the features of a design file
/// (mitcad#7083). A loft that would then list one region twice (a section
/// with the link and one without) stays as it was saved, so that the design
/// opens; its evaluation reads both by the link.
pub(crate) fn link_saved_profiles(entries: &mut [Arc<FeatureEntry>]) {
    let along_links = |entry: &FeatureEntry| {
        entry
            .def
            .path_links()
            .is_some_and(|links| !links.is_empty())
    };
    if !entries.iter().any(|entry| along_links(entry)) {
        return;
    }
    let homes: HashMap<FeatureUid, ComponentUid> =
        entries.iter().map(|e| (e.uid, e.component)).collect();
    for entry in entries.iter_mut().filter(|entry| along_links(entry)) {
        let mut def = entry.def.clone();
        def.link_profiles(entry.component, &|uid| homes.get(&uid).copied());
        let repeats = matches!(&def, FeatureDef::Loft(loft)
            if (1..loft.sections.len()).any(|i| loft.sections[..i].contains(&loft.sections[i])));
        if !repeats && def != entry.def {
            Arc::make_mut(entry).def = def;
        }
    }
}

/// Why a sketch outside could not be copied, for the person saving
/// (mitcad#7081).
const NOT_A_SKETCH: &str = "only a 2D sketch can be copied";
const NO_RESULT: &str = "its sketch has no result to freeze";
const ON_CURVED_FACE: &str = "a sketch on a curved face cannot be copied";

/// `def` with its picks in the sketches of `uids` made picks in their
/// copies: its profiles without a link, its curves, points and paths. A
/// profile seen through a link that is not `outside` keeps its sketch and
/// its link.
pub(super) fn picks_in_copies(
    def: &FeatureDef,
    uids: &HashMap<FeatureUid, FeatureUid>,
    outside: &dyn Fn(&OccurrenceLink) -> bool,
) -> Result<FeatureDef, ModelError> {
    let mut before = def.clone();
    let mut renamed = copy_def(def, &HashMap::new(), uids)?;
    for (slot, old) in renamed
        .profile_slots_mut()
        .into_iter()
        .zip(before.profile_slots_mut())
    {
        if !uids.contains_key(&*old.sketch) {
            continue;
        }
        match &*old.link {
            Some(link) if !outside(link) => *slot.sketch = *old.sketch,
            _ => *slot.link = None,
        }
    }
    Ok(renamed)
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
    /// lines), name the copy without a link. The sections of a Loft may be
    /// of one sketch seen at two places: each names the copy at its own
    /// (mitcad#7081). What a Sweep or a Loft picks in the sketch through
    /// another link, its `datum_links`', is [`Self::freeze_paths`]' to
    /// freeze. A sketch on a curved face, a 3D sketch, or one without a
    /// result, cannot be copied so: its profiles stay as they are and are
    /// listed as left out with the reason; Save Component as Design is then
    /// refused with that list (`save_component.rs#unfreezable`).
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
        let mut made: Vec<(FeatureUid, OccurrenceLink, FeatureUid)> = Vec::new();
        for (sketch, link) in cut {
            let copy = self.sketch_copy(state, entry, sketch, &link, copies)?;
            let target = self.state.assembly.path_name(&link.source.0);
            note_left_out(references, entry, CutKind::Profile, target, copy.err());
            if let Ok(copy) = copy {
                made.push((sketch, link, copy));
            }
        }
        // Each profile by its own link, then what else the feature picks in
        // the sketches through the same one.
        for slot in def.profile_slots_mut() {
            let copy = slot.link.as_ref().and_then(|link| {
                made.iter()
                    .find(|(sketch, through, _)| *sketch == *slot.sketch && through == link)
                    .map(|(_, _, copy)| *copy)
            });
            if let Some(copy) = copy {
                *slot.sketch = copy;
                *slot.link = None;
            }
        }
        let mut uids: HashMap<FeatureUid, FeatureUid> = HashMap::new();
        for (sketch, link, copy) in &made {
            let along = def.path_links().and_then(|links| links.get(sketch));
            if along.is_none_or(|along| along == link) {
                uids.entry(*sketch).or_insert(*copy);
            }
        }
        if !uids.is_empty() {
            *def = picks_in_copies(def, &uids, outside)?;
        }
        Ok(())
    }

    /// The frozen copy of `sketch` as `consumer` reads it through `link`:
    /// the one made already for a feature of its component that reads it the
    /// same way, else a new one ([`Self::frozen_sketch`]); why not, in
    /// words, when it cannot be copied.
    pub(super) fn sketch_copy(
        &self,
        state: &mut DocState,
        consumer: &FeatureEntry,
        sketch: FeatureUid,
        link: &OccurrenceLink,
        copies: &mut SketchCopies,
    ) -> Result<Result<FeatureUid, &'static str>, ModelError> {
        let key = (sketch, link.clone(), consumer.component);
        if let Some((_, copy)) = copies.iter().find(|(k, _)| *k == key) {
            return Ok(Ok(*copy));
        }
        let made = self.frozen_sketch(state, consumer, sketch, link)?;
        if let Ok(copy) = made {
            copies.push((key, copy));
        }
        Ok(made)
    }

    /// The frozen copy of `sketch` for the profiles `consumer` reads through
    /// `link`, added to `state` right before `consumer`, in its component;
    /// why not, in words, when the sketch cannot be copied so (see
    /// [`Self::freeze_profiles`]).
    fn frozen_sketch(
        &self,
        state: &mut DocState,
        consumer: &FeatureEntry,
        sketch: FeatureUid,
        link: &OccurrenceLink,
    ) -> Result<Result<FeatureUid, &'static str>, ModelError> {
        let Some(source) = self.state.entry(sketch) else {
            return Ok(Err(NO_RESULT));
        };
        let FeatureDef::Sketch(stored) = &source.def else {
            return Ok(Err(NOT_A_SKETCH));
        };
        let Some(output) = self.sketch_output(sketch) else {
            return Ok(Err(NO_RESULT));
        };
        if output.developed.is_some() {
            return Ok(Err(ON_CURVED_FACE));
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
            &[],
        )?;
        let mut def = copy_def(&original.def, &params.ids, &uids)?;
        params.equation_curves(&mut def);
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
        Ok(Ok(uid))
    }
}
