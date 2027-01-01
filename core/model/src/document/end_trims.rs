// SPDX-License-Identifier: MIT
//! Profiles' ends cut to faces in the document (mitcad#8196,
//! `features/end_trim.rs`): what moves later in the timeline for one, and
//! what stays of one whose face goes.
//!
//! An end cut to a face needs the face before it. Where the face was placed
//! later than the profile, the features that make and place the profile move
//! to after it, with everything that reads them ([`DocState::moved_after`]);
//! what is not among them stays where it is.
//!
//! When the face goes, the end stays where it was last cut: its place along
//! the line becomes the edge frame's own offset, and the cut's angle, lean
//! and long point the derived part's own values. A profile is not deleted
//! with the face it is cut to.

use std::collections::BTreeSet;
use std::sync::Arc;

use super::{DocState, ModelError, invalid};
use crate::build::BuildItem;
use crate::expr::ParamKind;
use crate::features::FeatureDef;
use crate::features::end_trim::TrimMember;
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::parameters::ParamId;

impl DocState {
    /// `of` with every feature that has to come after one of them: those
    /// that name them, those that use what one of them measures and those
    /// that name an occurrence one of them places, also through each other.
    pub fn with_readers(&self, of: &BTreeSet<FeatureUid>) -> BTreeSet<FeatureUid> {
        let mut all = of.clone();
        let mut placed: BTreeSet<OccurrenceUid> = BTreeSet::new();
        let table = self.parameters.table();
        // A feature comes after what it names, so one pass in order finds
        // them all.
        for entry in &self.features {
            if !all.contains(&entry.uid) {
                let names = entry
                    .def
                    .info()
                    .references()
                    .features
                    .iter()
                    .any(|f| all.contains(f));
                let measured = || {
                    let mut seen: BTreeSet<ParamId> = BTreeSet::new();
                    let mut todo = entry.def.params();
                    while let Some(id) = todo.pop() {
                        if !seen.insert(id) {
                            continue;
                        }
                        if self.parameters.is_reference(id)
                            && self.parameters.owner(id).is_some_and(|o| all.contains(&o))
                        {
                            return true;
                        }
                        todo.extend(table.get(id).map(|p| p.dependencies()).unwrap_or_default());
                    }
                    false
                };
                let through = || {
                    crate::joints::referenced_occurrences(&entry.def)
                        .iter()
                        .any(|o| placed.contains(o))
                };
                if !(names || measured() || through()) {
                    continue;
                }
                all.insert(entry.uid);
            }
            if let FeatureDef::Joint(joint) = &entry.def {
                placed.extend(joint.a.occurrence.0.last());
            }
        }
        all
    }

    /// The state with the features of `moving` that are before `after` moved
    /// to right after it, in the order they are in; or why they cannot be:
    /// every feature must still come after the features it refers to.
    pub fn moved_after(
        &self,
        moving: &BTreeSet<FeatureUid>,
        after: FeatureUid,
    ) -> Result<DocState, ModelError> {
        let mut state = self.clone();
        state.settle_timeline_entries();
        let end = state.require(after)?;
        let order: Vec<FeatureUid> = state.features[..end]
            .iter()
            .map(|f| f.uid)
            .filter(|uid| moving.contains(uid))
            .collect();
        let mut last = after;
        for uid in order {
            let from = state.require(uid)?;
            // (Taken out before it, the last one is a place further down.)
            let to = state.require(last)?;
            let entry = state.features.remove(from);
            state.features.insert(to, entry);
            state.move_among_timeline_entries(from, to, None);
            state.leave_group_for_move(uid);
            last = uid;
        }
        state.normalize_groups();
        for (i, entry) in state.features.iter().enumerate() {
            state
                .check_feature(i, entry)
                .map_err(|e| invalid(format!("{}: {e}", entry.name)))?;
        }
        state.check_reference_order()?;
        Ok(state)
    }

    /// The features that measure the ends of the profile `component`: its
    /// bound lengths and its edge frame.
    fn measuring(&self, component: ComponentUid) -> Vec<FeatureUid> {
        let record = self
            .assembly
            .component(component)
            .and_then(|c| c.build.as_ref());
        record
            .into_iter()
            .flat_map(|r| {
                r.bound
                    .iter()
                    .copied()
                    .chain(r.adds.iter().filter_map(|item| match item {
                        BuildItem::Feature(uid) => Some(*uid),
                        BuildItem::Component(_) => None,
                    }))
            })
            .collect()
    }

    /// Changes what the cut ends of the profile `component` keep of it: its
    /// section, or the frame it is placed by. Whether any did.
    pub fn edit_trim_member(
        &mut self,
        component: ComponentUid,
        edit: &dyn Fn(&mut TrimMember),
    ) -> bool {
        let mut changed = false;
        for uid in self.measuring(component) {
            let Some(position) = self.position(uid) else {
                continue;
            };
            let mut def = self.features[position].def.clone();
            match &mut def {
                FeatureDef::BoundLength(bound) => {
                    if let Some(trim) = &mut bound.trim {
                        edit(&mut trim.member);
                    }
                }
                FeatureDef::EdgeFrame(frames) => {
                    for (_, trim) in frames.trims_mut() {
                        edit(&mut trim.cut.member);
                    }
                }
                _ => continue,
            }
            if def != self.features[position].def {
                Arc::make_mut(&mut self.features[position]).def = def;
                changed = true;
            }
        }
        changed
    }

    /// Leaves an edge frame's start or end (`end_b`), cut to a face, where
    /// it is: no longer cut to it.
    pub fn release_edge_trim(&mut self, frames: FeatureUid, end_b: bool) -> Result<(), ModelError> {
        let position = self.require(frames)?;
        let mut def = self.features[position].def.clone();
        let FeatureDef::EdgeFrame(frame) = &mut def else {
            return Ok(());
        };
        let (trim, offset) = if end_b {
            (frame.end_trim.take(), &mut frame.end)
        } else {
            (frame.start_trim.take(), &mut frame.start)
        };
        let Some(trim) = trim else {
            return Ok(());
        };
        *offset = Some(trim.offset);
        Arc::make_mut(&mut self.features[position]).def = def;
        self.parameters.set_kind(trim.offset, ParamKind::Model);
        self.keep_cut(frames, trim.cut.measured());
        self.release_params(frames);
        Ok(())
    }

    /// Before the bound length `bound`, which cuts its part's end to a face,
    /// goes: the cut stays as the part's own.
    pub fn keep_bound_cut(&mut self, bound: FeatureUid) {
        if let Some(FeatureDef::BoundLength(def)) = self.entry(bound).map(|e| &e.def)
            && let Some(trim) = &def.trim
        {
            let measured = trim.measured();
            self.keep_cut(bound, measured);
        }
    }

    /// What the feature `from` measured of a cut goes to the feature that
    /// cuts with it.
    fn keep_cut(&mut self, from: FeatureUid, measured: [ParamId; 3]) {
        for id in measured {
            let user = self
                .features
                .iter()
                .find(|f| f.uid != from && f.def.params().contains(&id))
                .map(|f| f.uid);
            match user {
                Some(user) => self.parameters.set_owner(id, Some(user)),
                None => self.parameters.set_kind(id, ParamKind::Model),
            }
        }
    }

    /// The ends along lines and edges whose face a deletion took stay where
    /// they are.
    pub fn drop_gone_trims(&mut self) {
        let features: BTreeSet<FeatureUid> = self.features.iter().map(|f| f.uid).collect();
        let mut gone = Vec::new();
        for entry in &self.features {
            let FeatureDef::EdgeFrame(frames) = &entry.def else {
                continue;
            };
            for (end_b, trim) in frames.trims() {
                let mut references = crate::features::References::default();
                trim.geometry.add_to(&mut references);
                if references.features.iter().any(|f| !features.contains(f))
                    || trim
                        .occurrence
                        .0
                        .iter()
                        .any(|o| self.assembly.occurrence(*o).is_none())
                {
                    gone.push((entry.uid, end_b));
                }
            }
        }
        for (frames, end_b) in gone {
            // (It is there: just listed.)
            let _ = self.release_edge_trim(frames, end_b);
        }
    }
}
