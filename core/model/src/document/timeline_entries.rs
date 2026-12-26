// SPDX-License-Identifier: MIT
//! Timeline entries (mitcad#6671, GitHub mitcad/Mitcad#1791): when a
//! component was made or copied. An operation that no feature of the
//! timeline stands for (New Component, Paste, Paste New, moving features
//! into a new component, a component inserted as a copy or placed again)
//! leaves an entry between the features, one for each occurrence it placed,
//! named after that occurrence as the Browser names it now.
//!
//! An entry is a place in the timeline and nothing more: it evaluates
//! nothing, counts as no feature (the marker's position and a feature's
//! index stay feature counts), and rolling the marker back before it hides
//! nothing. Several entries can lie between the same two features, and the
//! marker between two of them: which of them are before the marker is kept
//! beside its position ([`TimelineEntries::before_marker`]), so that a
//! feature added there goes between them.
//!
//! The entries keep their places whatever changes the features
//! ([`DocState::settle_timeline_entries`], after every command): one before
//! the marker stays right after the feature it was after, one after the
//! marker right before the feature it was before, and a feature that moved
//! or went takes none along. An entry goes with its occurrence. Designs
//! saved before have none, and nothing is made up for them.

use std::collections::HashMap;
use std::sync::Arc;

use serde::{Deserialize, Serialize};

use super::{DocState, Document, ModelError, invalid};
use crate::ids::{ComponentUid, FeatureUid, OccurrenceUid};
use crate::kernel::Kernel;

/// The operation an entry stands for.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimelineEntryKind {
    /// New Component with an empty component.
    NewComponent,
    /// Another placement of a component (Paste of an occurrence).
    Paste,
    /// An independent copy of a component (Paste New).
    PasteNew,
    /// Move Features into a Component.
    MoveFeatures,
    /// Move to Component with a new destination.
    MoveToComponent,
    /// Insert Component as a copy, or placed again.
    InsertComponent,
    /// Insert from Library as a copy, or placed again.
    InsertFromLibrary,
}

/// An operation that placed an occurrence, in the timeline.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct TimelineEntry {
    pub kind: TimelineEntryKind,
    /// The occurrence it placed; an entry is found by it.
    pub occurrence: OccurrenceUid,
    /// The number of features before it.
    pub position: usize,
}

/// The entries of a design, in timeline order.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct TimelineEntries {
    /// Their positions never go down.
    entries: Vec<TimelineEntry>,
    /// How many of them are before the timeline marker: all with a lower
    /// position than the marker, none with a higher one, and as many of
    /// those at its position as the marker is after.
    before_marker: usize,
    /// The features, in the order the positions count them; empty without
    /// entries.
    order: Arc<Vec<FeatureUid>>,
}

/// An entry as the design file keeps it: after which feature it is (none:
/// before them all).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub(crate) struct TimelineEntryFile {
    pub kind: TimelineEntryKind,
    pub occurrence: OccurrenceUid,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub after: Option<FeatureUid>,
}

/// An entry as the timeline shows it.
#[derive(Debug, Clone, PartialEq)]
pub struct TimelineEntryView {
    pub kind: TimelineEntryKind,
    pub occurrence: OccurrenceUid,
    /// The occurrence's name now, as the Browser shows it.
    pub name: String,
    /// The component it places.
    pub component: ComponentUid,
    /// The component it is placed in.
    pub parent: ComponentUid,
    /// The number of features before it.
    pub position: usize,
    /// It is before the timeline marker.
    pub before_marker: bool,
}

/// The side of the entries the marker was on when a command rolled it back
/// (an edit's roll-back names only a position): right before the entry of
/// `before`, after the feature `after`. The marker moved back there without
/// a side of its own takes it again ([`DocState::put_marker`]).
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct MarkerSide {
    after: Option<FeatureUid>,
    before: OccurrenceUid,
}

impl TimelineEntries {
    /// How many entries have fewer than `position` features before them.
    fn below(&self, position: usize) -> usize {
        self.entries.partition_point(|e| e.position < position)
    }

    /// How many entries have at most `position` features before them.
    fn through(&self, position: usize) -> usize {
        self.entries.partition_point(|e| e.position <= position)
    }
}

/// The new place of each feature of `order` that is still there and kept
/// its order among the others; None for one that went or moved. Of
/// features in another order the longest run in order stayed.
fn stayed(order: &[FeatureUid], now: &HashMap<FeatureUid, usize>) -> Vec<Option<usize>> {
    let places: Vec<Option<usize>> = order.iter().map(|uid| now.get(uid).copied()).collect();
    let there: Vec<(usize, usize)> = places
        .iter()
        .enumerate()
        .filter_map(|(old, new)| new.map(|new| (old, new)))
        .collect();
    if there.windows(2).all(|w| w[0].1 < w[1].1) {
        return places;
    }
    // The longest increasing subsequence of the new places.
    let mut ends: Vec<usize> = Vec::new();
    let mut previous: Vec<Option<usize>> = vec![None; there.len()];
    for (k, (_, new)) in there.iter().enumerate() {
        let length = ends.partition_point(|end| there[*end].1 < *new);
        if length > 0 {
            previous[k] = Some(ends[length - 1]);
        }
        if length == ends.len() {
            ends.push(k);
        } else {
            ends[length] = k;
        }
    }
    let mut out = vec![None; order.len()];
    let mut next = ends.last().copied();
    while let Some(k) = next {
        let (old, new) = there[k];
        out[old] = Some(new);
        next = previous[k];
    }
    out
}

impl DocState {
    /// Brings the entries in step with the features, the occurrences and
    /// the marker (see the module comment). Right at any time, and nothing
    /// to do when nothing changed.
    pub(crate) fn settle_timeline_entries(&mut self) {
        if self.timeline_entries.entries.is_empty() {
            return;
        }
        let entries = &mut self.timeline_entries;
        // An entry goes with its occurrence.
        let assembly = &self.assembly;
        let split = entries.before_marker;
        let mut read = 0;
        let mut gone_before = 0;
        entries.entries.retain(|e| {
            let there = assembly.occurrence(e.occurrence).is_some();
            if !there && read < split {
                gone_before += 1;
            }
            read += 1;
            there
        });
        entries.before_marker = split - gone_before;
        if entries.entries.is_empty() {
            *entries = TimelineEntries::default();
            return;
        }
        let same = entries.order.len() == self.features.len()
            && entries
                .order
                .iter()
                .zip(&self.features)
                .all(|(uid, f)| *uid == f.uid);
        if !same {
            let now: HashMap<FeatureUid, usize> = self
                .features
                .iter()
                .enumerate()
                .map(|(i, f)| (f.uid, i))
                .collect();
            let places = stayed(&entries.order, &now);
            // By old position: right after the last feature before it that
            // stayed, and right before the first one after it that did.
            let mut after = vec![0; places.len() + 1];
            for (i, place) in places.iter().enumerate() {
                after[i + 1] = place.map_or(after[i], |p| p + 1);
            }
            let mut before = vec![self.features.len(); places.len() + 1];
            for (i, place) in places.iter().enumerate().rev() {
                before[i] = place.unwrap_or(before[i + 1]);
            }
            let split = entries.before_marker;
            for (k, entry) in entries.entries.iter_mut().enumerate() {
                let old = entry.position.min(places.len());
                entry.position = if k < split { after[old] } else { before[old] };
            }
            entries.order = Arc::new(self.features.iter().map(|f| f.uid).collect());
        }
        let (low, high) = (entries.below(self.marker), entries.through(self.marker));
        entries.before_marker = entries.before_marker.clamp(low, high);
    }

    /// Records the operation that placed `occurrence`, `position` features
    /// into the timeline: at the marker's position (or where it was before
    /// the operation added features there) right before the marker.
    #[doc(hidden)]
    pub fn record_timeline_entry(
        &mut self,
        position: usize,
        kind: TimelineEntryKind,
        occurrence: OccurrenceUid,
    ) {
        self.settle_timeline_entries();
        let marker = self.marker;
        let entries = &mut self.timeline_entries;
        if entries.entries.is_empty() {
            entries.order = Arc::new(self.features.iter().map(|f| f.uid).collect());
        }
        let position = position.min(self.features.len());
        let mut index = entries.through(position);
        if position <= marker {
            index = index.min(entries.before_marker);
            entries.before_marker += 1;
        }
        entries.entries.insert(
            index,
            TimelineEntry {
                kind,
                occurrence,
                position,
            },
        );
    }

    /// Records an operation that placed an occurrence of a component it
    /// copied in, unless a feature of the timeline stands for it already:
    /// the one that made the component or holds a linked design's bodies.
    pub(crate) fn record_inserted_copy(
        &mut self,
        position: usize,
        kind: TimelineEntryKind,
        occurrence: OccurrenceUid,
    ) {
        let marked = self
            .assembly
            .occurrence(occurrence)
            .and_then(|o| self.assembly.component(o.component))
            .is_none_or(|c| c.created_by.is_some() || c.link.is_some());
        if !marked {
            self.record_timeline_entry(position, kind, occurrence);
        }
    }

    /// After the feature `uid` moved from the index `from` to `to` (both in
    /// the timeline with it): the entries stay between the features they
    /// were between, and the feature goes after `entries_before` of those
    /// at its new place, after them all when None.
    pub(crate) fn move_among_timeline_entries(
        &mut self,
        from: usize,
        to: usize,
        entries_before: Option<usize>,
    ) {
        let entries = &mut self.timeline_entries;
        if entries.entries.is_empty() {
            return;
        }
        let mut before = entries_before.unwrap_or(usize::MAX);
        for entry in &mut entries.entries {
            // Its position without the feature, then with it at its place.
            let without = entry.position - usize::from(entry.position > from);
            let first = match without.cmp(&to) {
                std::cmp::Ordering::Less => true,
                std::cmp::Ordering::Greater => false,
                std::cmp::Ordering::Equal if before > 0 => {
                    before -= 1;
                    true
                }
                std::cmp::Ordering::Equal => false,
            };
            entry.position = if first { without } else { without + 1 };
        }
        entries.order = Arc::new(self.features.iter().map(|f| f.uid).collect());
        self.settle_timeline_entries();
    }

    /// Puts the marker after `position` features and, of the entries there,
    /// after the first `entries`; without a number on the side `held` if
    /// that is there, else after them all.
    pub(crate) fn put_marker(
        &mut self,
        position: usize,
        entries: Option<usize>,
        held: Option<&MarkerSide>,
    ) {
        self.settle_timeline_entries();
        self.marker = position;
        let after = position
            .checked_sub(1)
            .and_then(|i| self.features.get(i))
            .map(|f| f.uid);
        let all = &mut self.timeline_entries;
        let (low, high) = (all.below(position), all.through(position));
        let held = held
            .filter(|side| side.after == after)
            .and_then(|side| {
                all.entries[low..high]
                    .iter()
                    .position(|e| e.occurrence == side.before)
            })
            .map(|k| low + k);
        all.before_marker = match entries {
            Some(n) => low + n.min(high - low),
            None => held.unwrap_or(high),
        };
    }

    /// The side the marker is on, when entries at its position are after
    /// it.
    pub(crate) fn marker_side(&self) -> Option<MarkerSide> {
        let entries = &self.timeline_entries;
        let next = entries.entries.get(entries.before_marker)?;
        (next.position == self.marker).then(|| MarkerSide {
            after: self
                .marker
                .checked_sub(1)
                .and_then(|i| self.features.get(i))
                .map(|f| f.uid),
            before: next.occurrence,
        })
    }

    /// How many entries lie at the marker's position, and how many of them
    /// are before it.
    pub(crate) fn entries_at_marker(&self) -> (usize, usize) {
        let entries = &self.timeline_entries;
        let low = entries.below(self.marker);
        (
            entries.through(self.marker) - low,
            entries.before_marker.saturating_sub(low),
        )
    }

    /// The entries as the design file keeps them, and the occurrence of the
    /// entry right after the marker when one is at its position.
    pub(crate) fn timeline_entries_file(&self) -> (Vec<TimelineEntryFile>, Option<OccurrenceUid>) {
        if self.timeline_entries.entries.is_empty() {
            return (Vec::new(), None);
        }
        let mut settled = self.clone();
        settled.settle_timeline_entries();
        let listed = settled
            .timeline_entries
            .entries
            .iter()
            .map(|e| TimelineEntryFile {
                kind: e.kind,
                occurrence: e.occurrence,
                after: e
                    .position
                    .checked_sub(1)
                    .and_then(|i| settled.features.get(i))
                    .map(|f| f.uid),
            })
            .collect();
        (listed, settled.marker_side().map(|side| side.before))
    }

    /// Takes the entries a design file lists, once its features,
    /// occurrences and marker are read. Refuses entries that name a feature
    /// or an occurrence the file does not have, or are out of order.
    pub(crate) fn take_timeline_entries_file(
        &mut self,
        listed: Vec<TimelineEntryFile>,
        marker_before: Option<OccurrenceUid>,
    ) -> Result<(), String> {
        let mut entries: Vec<TimelineEntry> = Vec::with_capacity(listed.len());
        for (i, entry) in listed.into_iter().enumerate() {
            if self.assembly.occurrence(entry.occurrence).is_none() {
                return Err(format!(
                    "timeline_entries[{i}]: there is no occurrence {}",
                    entry.occurrence
                ));
            }
            if entries.iter().any(|e| e.occurrence == entry.occurrence) {
                return Err(format!(
                    "timeline_entries[{i}]: occurrence {} is listed more than once",
                    entry.occurrence
                ));
            }
            let position = match entry.after {
                None => 0,
                Some(uid) => {
                    self.position(uid).ok_or_else(|| {
                        format!("timeline_entries[{i}]: there is no feature {uid}")
                    })? + 1
                }
            };
            if entries.last().is_some_and(|last| last.position > position) {
                return Err(format!(
                    "timeline_entries[{i}]: it is before the entry listed before it"
                ));
            }
            entries.push(TimelineEntry {
                kind: entry.kind,
                occurrence: entry.occurrence,
                position,
            });
        }
        if entries.is_empty() {
            self.timeline_entries = TimelineEntries::default();
            return Ok(());
        }
        self.timeline_entries = TimelineEntries {
            entries,
            before_marker: 0,
            order: Arc::new(self.features.iter().map(|f| f.uid).collect()),
        };
        let entries = &mut self.timeline_entries;
        let (low, high) = (entries.below(self.marker), entries.through(self.marker));
        entries.before_marker = match marker_before {
            None => high,
            Some(uid) => {
                low + entries.entries[low..high]
                    .iter()
                    .position(|e| e.occurrence == uid)
                    .ok_or_else(|| {
                        format!("marker_before_entry: no entry of {uid} is at the marker")
                    })?
            }
        };
        Ok(())
    }
}

impl<K: Kernel> Document<K> {
    /// The timeline's entries (mitcad#6671), in timeline order.
    pub fn timeline_entries(&self) -> Vec<TimelineEntryView> {
        let state = &self.state;
        let entries = &state.timeline_entries;
        entries
            .entries
            .iter()
            .enumerate()
            .filter_map(|(k, e)| {
                let o = state.assembly.occurrence(e.occurrence)?;
                Some(TimelineEntryView {
                    kind: e.kind,
                    occurrence: e.occurrence,
                    name: state.assembly.occurrence_name(e.occurrence),
                    component: o.component,
                    parent: o.parent,
                    position: e.position,
                    before_marker: k < entries.before_marker,
                })
            })
            .collect()
    }

    /// Of the entries at the marker's position, how many are before it.
    pub fn marker_entries(&self) -> usize {
        self.state.entries_at_marker().1
    }

    /// Moves the timeline marker after `position` features and, of the
    /// entries between those and the next feature, after the first
    /// `entries` ([`Document::set_marker`] puts it after them all). Moved
    /// among the entries only, nothing recomputes.
    pub fn set_marker_among_entries(
        &mut self,
        position: usize,
        entries: usize,
    ) -> Result<(), ModelError> {
        let count = self.state.features.len();
        if position > count {
            return Err(invalid(format!(
                "marker position {position} is past the end of the timeline ({count})"
            )));
        }
        let there = self.state.timeline_entries.through(position)
            - self.state.timeline_entries.below(position);
        if entries > there {
            return Err(invalid(format!(
                "only {there} timeline entries are at position {position}, not {entries}"
            )));
        }
        // A side chosen: none is waiting for the marker to come back.
        self.marker_side = None;
        let moved = position != self.state.marker;
        if !moved && self.state.entries_at_marker().1 == entries {
            return Ok(());
        }
        self.apply_with(|state| {
            state.put_marker(position, Some(entries), None);
            Ok(("Move Timeline Marker".to_owned(), (), moved))
        })
    }

    /// Moves a feature to a new timeline index and, of the entries there,
    /// after the first `entries` ([`Document::move_feature`] puts it after
    /// them all).
    pub fn move_feature_among_entries(
        &mut self,
        uid: FeatureUid,
        index: usize,
        entries: Option<usize>,
    ) -> Result<(), ModelError> {
        self.apply(|state| {
            let moved = state.moved_among_entries(uid, index, entries)?;
            let name = state
                .entry(uid)
                .map_or_else(|| uid.to_string(), |f| f.name.clone());
            *state = moved;
            Ok((format!("Move {name}"), ()))
        })
    }

    /// After the marker moved without a side: the side it left (an edit's
    /// roll-back) waits for it to come back; the one it took waits no more.
    pub(super) fn keep_marker_side(&mut self, left: Option<MarkerSide>) {
        if left.is_some() {
            self.marker_side = left;
        } else if self.marker_side == self.state.marker_side() {
            self.marker_side = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn uids(numbers: &[u64]) -> Vec<FeatureUid> {
        numbers.iter().map(|n| FeatureUid(*n)).collect()
    }

    fn places(order: &[u64], now: &[u64]) -> Vec<Option<usize>> {
        let now = uids(now)
            .into_iter()
            .enumerate()
            .map(|(i, uid)| (uid, i))
            .collect();
        stayed(&uids(order), &now)
    }

    #[test]
    fn features_in_order_stay_and_moved_or_deleted_ones_do_not() {
        assert_eq!(
            places(&[1, 2, 3], &[1, 9, 2, 3]),
            [Some(0), Some(2), Some(3)]
        );
        assert_eq!(places(&[1, 2, 3], &[1, 3]), [Some(0), None, Some(1)]);
        // F1 moved to the end: the others stayed.
        assert_eq!(
            places(&[1, 2, 3, 4], &[2, 3, 4, 1]),
            [None, Some(0), Some(1), Some(2)]
        );
        assert!(places(&[], &[1]).is_empty());
    }
}
