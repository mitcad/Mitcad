// SPDX-License-Identifier: MIT
//! Where a recompute with joints can go on from (mitcad#7018).
//!
//! A joint is applied after its evaluation, on what the whole walk holds,
//! so a timeline with joints has no [`super::ResumePoint`]. Its recompute
//! keeps the walk itself instead, at a few places of the timeline: before
//! the first joint, at intervals from there on, where the last edit began
//! and at the marker, each before the joints' last pass over the results.
//! A later recompute goes on from the last of them that nothing before it
//! changed for, so an edit goes through the features from there on, not
//! through the whole timeline; a preview does so too.
//!
//! The walk at a place follows from the features before it (the same
//! entries), the assembly, the parameters and the other reads of those
//! features, which [`super::reads_hold`] judges, and from what the joints
//! read past those reads: the values of their own parameters where they
//! are, the connection points of the design and the later features that
//! place occurrences again, which their warnings name. An automatic cut
//! reads what every joint of the design lets move, wherever the joint is
//! in the timeline ([`super::moves_alike`]). All of it is
//! compared, by identity or bit for bit. Nothing is kept past a feature
//! that every recompute evaluates anew (patterns and mirrors of
//! components).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use super::{
    BodyState, Output, PositionStates, Recomputed, Walk, moves_alike, never_cached, reads_hold,
    reads_joint_motion,
};
use crate::assembly::Assembly;
use crate::document::DocState;
use crate::features::{FeatureDef, FeatureEntry};
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::parameters::{ParamId, Parameters};

/// The fewest features between two of the places kept.
const APART: usize = 16;

/// The most places kept at intervals.
const PLACES: usize = 8;

/// The walk before the feature at `at`.
pub(crate) struct Stop<S> {
    at: usize,
    /// The results so far, before the joints' last pass
    /// (`joints::finish`).
    done: Recomputed<S>,
    components: BTreeMap<ComponentUid, Arc<BodyState<S>>>,
    pending: BTreeMap<BodyUid, Arc<Output<S>>>,
    /// The parameters driven dimensions and bound lengths measured so far,
    /// and their values (bits) there.
    measured_ids: Vec<ParamId>,
    measured: Vec<Option<u64>>,
    /// The values the joints so far read.
    joint_values: JointValues,
    /// Whether a joint is before it: later features count then too.
    joined: bool,
}

/// The places one recompute's walk is kept at, in timeline order, with the
/// timeline and the assembly it went through.
pub(crate) struct Stops<S> {
    features: Vec<Arc<FeatureEntry>>,
    assembly: Arc<Assembly>,
    list: Vec<Arc<Stop<S>>>,
}

/// The entries joints read wherever they are in the timeline: those that
/// place occurrences again, connection points and the features these take
/// their threads from.
fn read_anywhere(features: &[Arc<FeatureEntry>]) -> impl Iterator<Item = &Arc<FeatureEntry>> {
    let threads: BTreeSet<FeatureUid> = features
        .iter()
        .filter(|f| matches!(f.def, FeatureDef::JointOrigin(_)))
        .flat_map(|f| f.def.info().references().features)
        .collect();
    features.iter().filter(move |f| {
        matches!(
            f.def,
            FeatureDef::MoveOccurrence(_)
                | FeatureDef::CapturePosition(_)
                | FeatureDef::JointOrigin(_)
        ) || threads.contains(&f.uid)
    })
}

impl<S: Clone> Stops<S> {
    /// The last place a recompute of `state` can go on from. For a preview
    /// of the feature `previewed`, one before it: what the preview shows
    /// of it is made as the walk meets it.
    pub(super) fn last_for(
        &self,
        state: &DocState,
        positions: &PositionStates<S>,
        previewed: Option<FeatureUid>,
    ) -> Option<&Arc<Stop<S>>> {
        let same = self.same(state);
        let before = match previewed {
            Some(uid) => state.features.iter().position(|f| f.uid == uid)?,
            None => state.features.len(),
        };
        let last = same.min(before).min(state.marker);
        if self.list.first()?.at > last || !self.assembly.walks_as(&state.assembly) {
            return None;
        }
        let later = (same == self.features.len() && same == state.features.len())
            || read_anywhere(&self.features)
                .map(Arc::as_ptr)
                .eq(read_anywhere(&state.features).map(Arc::as_ptr));
        // An automatic cut leaves alone what moves against it through any
        // joint of the design, also one after the cut and the place kept.
        let changed = same < self.features.len().max(state.features.len());
        let mut alike = (!changed).then_some(true);
        self.list.iter().rev().find(|stop| {
            stop.at <= last
                && (later || !stop.joined)
                && stop.values_hold(&state.parameters)
                && reads_hold(&stop.done, state, Some(positions))
                && (!reads_joint_motion(&stop.done)
                    || *alike
                        .get_or_insert_with(|| moves_alike(&self.features, &self.assembly, state)))
        })
    }

    /// `state` with the entries of the timeline gone through in place of
    /// those equal to them, so that a definition made anew for each
    /// recompute (a saved Position's) is known by its entries too.
    pub(super) fn share_entries(&self, state: &mut DocState) {
        for (entry, known) in state.features.iter_mut().zip(&self.features) {
            if !Arc::ptr_eq(entry, known) && *entry == *known {
                *entry = Arc::clone(known);
            }
        }
    }

    /// The places up to `stop`, which a recompute went on from.
    fn up_to(&self, stop: &Arc<Stop<S>>) -> Vec<Arc<Stop<S>>> {
        self.list
            .iter()
            .filter(|s| s.at <= stop.at)
            .cloned()
            .collect()
    }

    /// How many features `state`'s timeline begins with as the one gone
    /// through does.
    fn same(&self, state: &DocState) -> usize {
        self.features
            .iter()
            .zip(&state.features)
            .take_while(|(a, b)| Arc::ptr_eq(a, b))
            .count()
    }

    /// Where `state`'s timeline first differs from the one gone through.
    fn edited(&self, state: &DocState) -> Option<usize> {
        let same = self.same(state);
        (same < self.features.len().max(state.features.len())).then_some(same)
    }
}

impl<S: Clone> Stop<S> {
    /// Whether what was measured and what the joints read has the same
    /// values in `params`.
    fn values_hold(&self, params: &Parameters) -> bool {
        self.measured_ids
            .iter()
            .zip(&self.measured)
            .map(|(id, bits)| (*id, *bits))
            .chain(self.joint_values.read.iter().copied())
            .all(|(id, bits)| params.read_bits(id) == bits)
    }

    pub(super) fn at(&self) -> usize {
        self.at
    }

    /// The results a walk goes on from: without what the recompute itself
    /// did.
    pub(super) fn done(&self) -> Recomputed<S> {
        let mut done = self.done.fork();
        done.measured = Vec::new();
        done
    }

    pub(super) fn components(&self) -> BTreeMap<ComponentUid, Arc<BodyState<S>>> {
        self.components.clone()
    }

    pub(super) fn pending(&self) -> BTreeMap<BodyUid, Arc<Output<S>>> {
        self.pending.clone()
    }

    pub(super) fn joint_values(&self) -> JointValues {
        self.joint_values.clone()
    }

    pub(super) fn measured_ids(&self) -> Vec<ParamId> {
        self.measured_ids.clone()
    }
}

/// The values of parameters joints read, as the walk meets the joints.
#[derive(Clone, Default)]
pub(super) struct JointValues {
    read: Vec<(ParamId, Option<u64>)>,
    /// How many values the walk had measured when the connection points'
    /// parameters were last read: they change with a measured value only.
    points_at: Option<usize>,
}

impl JointValues {
    /// Notes what the joint `entry` reads where it is.
    fn note(
        &mut self,
        state: &DocState,
        entry: &FeatureEntry,
        params: &Parameters,
        measured: usize,
    ) {
        let mut ids = entry.def.params();
        if self.points_at != Some(measured) {
            self.points_at = Some(measured);
            for point in read_anywhere(&state.features) {
                ids.extend(point.def.params());
            }
        }
        self.read
            .extend(ids.into_iter().map(|id| (id, params.read_bits(id))));
    }

    fn settle(&mut self) {
        self.read.sort_unstable();
        self.read.dedup();
    }
}

/// Keeps the walk of one recompute at the places a later one may go on
/// from.
pub(super) struct Keeper<S> {
    /// None when nothing (more) is kept.
    list: Option<Vec<Arc<Stop<S>>>>,
    assembly: Option<Arc<Assembly>>,
    /// The first joint before the marker.
    first_joint: usize,
    apart: usize,
    edited: Option<usize>,
    /// The marker, in features.
    total: usize,
}

impl<S: Clone> Keeper<S> {
    /// For a recompute of `state` that goes on from `resumed` (one of
    /// `before`'s places) or starts at the timeline's beginning; `keep`:
    /// whether a later recompute may go on from this one.
    pub(super) fn new(
        state: &DocState,
        before: Option<&Stops<S>>,
        resumed: Option<&Arc<Stop<S>>>,
        keep: bool,
    ) -> Self {
        let total = state.marker.min(state.features.len());
        let first_joint = state.features[..total]
            .iter()
            .position(|f| !f.suppressed && crate::joints::applies(&f.def));
        let (list, assembly) = match (before, resumed) {
            (Some(before), Some(stop)) => (before.up_to(stop), Some(Arc::clone(&before.assembly))),
            _ => (Vec::new(), None),
        };
        Self {
            list: (keep && first_joint.is_some()).then_some(list),
            assembly,
            first_joint: first_joint.unwrap_or(total),
            apart: APART.max(total / PLACES),
            edited: before.and_then(|b| b.edited(state)),
            total,
        }
    }

    /// Keeps the walk before the feature at `at`, where this is one of the
    /// places.
    pub(super) fn before(&mut self, walk: &mut Walk<'_, S>, at: usize) {
        let Some(list) = &mut self.list else {
            return;
        };
        if walk.evaluates_anew {
            // What is before that feature stays good.
            return;
        }
        if at == 0 || at > self.total || at < self.first_joint {
            return;
        }
        let last = list.last().map(|s| s.at);
        let due = match last {
            None => true,
            Some(last) => {
                last < at
                    && (at == self.total || self.edited == Some(at) || at - last >= self.apart)
            }
        };
        if !due {
            return;
        }
        walk.joint_values.settle();
        walk.measured_ids.sort_unstable();
        walk.measured_ids.dedup();
        let measured = walk
            .measured_ids
            .iter()
            .map(|id| walk.params.read_bits(*id))
            .collect();
        list.push(Arc::new(Stop {
            at,
            done: walk.done.fork(),
            components: walk.components.clone(),
            pending: walk.pending.clone(),
            measured_ids: walk.measured_ids.clone(),
            measured,
            joint_values: walk.joint_values.clone(),
            joined: at > self.first_joint,
        }));
    }

    /// The places kept for the results: those at intervals, the one where
    /// the edit began and the last.
    pub(super) fn finish(self, state: &DocState) -> Option<Arc<Stops<S>>> {
        let list = self.list?;
        let last = list.last()?.at;
        let mut kept: Vec<Arc<Stop<S>>> = Vec::new();
        let mut at = None;
        for stop in list {
            let apart = at.is_none_or(|at| stop.at - at >= self.apart);
            if apart {
                at = Some(stop.at);
            }
            if apart || stop.at == last || self.edited == Some(stop.at) {
                kept.push(stop);
            }
        }
        Some(Arc::new(Stops {
            features: state.features.clone(),
            assembly: self
                .assembly
                .unwrap_or_else(|| Arc::new(state.assembly.clone())),
            list: kept,
        }))
    }
}

impl<S> Walk<'_, S> {
    /// Notes what a later recompute has to compare to go on past the
    /// feature `entry`, which the walk is about to go through.
    pub(super) fn note_for_stops(&mut self, state: &DocState, entry: &FeatureEntry) {
        if never_cached(&entry.def) {
            self.evaluates_anew = true;
        }
        if crate::joints::applies(&entry.def) {
            let measured = self.done.measured.len();
            self.joint_values.note(state, entry, &self.params, measured);
        }
    }
}
