// SPDX-License-Identifier: MIT
//! The spatial index of one chunk of the store (mitcad#4732): an `rstar`
//! R-tree of its bounded entities' rectangles by their places in the
//! chunk, the places of its unbounded ones, and the chunk's bounds.
//!
//! An index belongs to its chunk and is copied with it on write, so an
//! edit copies and changes one chunk's index only and an undo snapshot
//! shares the rest. A chunk holds at most a few thousand entities, so an
//! edit that moves places (an insertion or a removal inside the chunk)
//! or changes a rectangle loads the chunk's tree again in bulk instead of
//! removing entries from it: `rstar` 0.13 was seen to panic when inserting
//! into a bulk-loaded tree after removals. Appending at the chunk's end,
//! the common edit, inserts into the tree.

use std::fmt;

use rstar::{AABB, RTree, RTreeObject};

use crate::rect::{Extent, Rect};

/// One bounded entity in the tree: its place in the chunk and its
/// rectangle.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Entry {
    slot: u32,
    min: [f64; 2],
    max: [f64; 2],
}

impl Entry {
    fn new(slot: usize, r: &Rect) -> Entry {
        Entry {
            slot: slot as u32,
            min: r.min,
            max: r.max,
        }
    }
}

impl RTreeObject for Entry {
    type Envelope = AABB<[f64; 2]>;

    fn envelope(&self) -> Self::Envelope {
        AABB::from_corners(self.min, self.max)
    }
}

/// The spatial index of one chunk.
#[derive(Clone)]
pub(crate) struct ChunkIndex {
    /// Each entity's extent by its place in the chunk.
    extents: Vec<Extent>,
    /// The bounded entities.
    tree: RTree<Entry>,
    /// The places of the unbounded entities, ascending.
    unbounded: Vec<u32>,
    /// The rectangle of the bounded entities.
    bounds: Option<Rect>,
}

impl Default for ChunkIndex {
    fn default() -> Self {
        ChunkIndex {
            extents: Vec::new(),
            tree: RTree::new(),
            unbounded: Vec::new(),
            bounds: None,
        }
    }
}

impl fmt::Debug for ChunkIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ChunkIndex")
            .field("len", &self.extents.len())
            .field("unbounded", &self.unbounded.len())
            .field("bounds", &self.bounds)
            .finish()
    }
}

/// A rectangle the tree may hold: finite coordinates only.
fn indexed(extent: &Extent) -> Option<Rect> {
    match extent {
        Extent::Rect(r) if r.is_finite() => Some(*r),
        _ => None,
    }
}

impl ChunkIndex {
    /// The index of a chunk whose entities have these extents, in order.
    pub(crate) fn build(extents: Vec<Extent>) -> ChunkIndex {
        let mut index = ChunkIndex {
            extents,
            ..ChunkIndex::default()
        };
        index.reload();
        index
    }

    /// Loads the tree again from the extents.
    fn reload(&mut self) {
        let mut entries = Vec::with_capacity(self.extents.len());
        let mut unbounded = Vec::new();
        let mut bounds: Option<Rect> = None;
        for (slot, extent) in self.extents.iter().enumerate() {
            match indexed(extent) {
                Some(r) => {
                    entries.push(Entry::new(slot, &r));
                    bounds = Some(bounds.map_or(r, |b| b.union(&r)));
                }
                None if matches!(extent, Extent::Empty) => {}
                None => unbounded.push(slot as u32),
            }
        }
        self.tree = RTree::bulk_load(entries);
        self.unbounded = unbounded;
        self.bounds = bounds;
    }

    /// An entity appended at the chunk's end.
    pub(crate) fn push(&mut self, extent: Extent) {
        let slot = self.extents.len();
        match indexed(&extent) {
            Some(r) => {
                self.tree.insert(Entry::new(slot, &r));
                self.bounds = Some(self.bounds.map_or(r, |b| b.union(&r)));
            }
            None if matches!(extent, Extent::Empty) => {}
            None => self.unbounded.push(slot as u32),
        }
        self.extents.push(extent);
    }

    /// An entity inserted at `slot`, the later ones one place further.
    pub(crate) fn insert(&mut self, slot: usize, extent: Extent) {
        let slot = slot.min(self.extents.len());
        self.extents.insert(slot, extent);
        self.reload();
    }

    /// The entity at `slot` removed, the later ones one place nearer.
    pub(crate) fn remove(&mut self, slot: usize) {
        if slot < self.extents.len() {
            self.extents.remove(slot);
            self.reload();
        }
    }

    /// The entities at these places removed (any order, each once).
    pub(crate) fn remove_slots(&mut self, slots: &[usize]) {
        let mut slots = slots.to_vec();
        slots.sort_unstable();
        slots.dedup();
        for slot in slots.into_iter().rev() {
            if slot < self.extents.len() {
                self.extents.remove(slot);
            }
        }
        self.reload();
    }

    /// The entity at `slot` has a new extent; the tree is loaded again only
    /// when it differs.
    pub(crate) fn set(&mut self, slot: usize, extent: Extent) {
        self.set_many([(slot, extent)]);
    }

    /// Several entities have new extents: one reload at most.
    pub(crate) fn set_many(&mut self, changes: impl IntoIterator<Item = (usize, Extent)>) {
        let mut changed = false;
        for (slot, extent) in changes {
            if let Some(old) = self.extents.get_mut(slot)
                && *old != extent
            {
                *old = extent;
                changed = true;
            }
        }
        if changed {
            self.reload();
        }
    }

    /// Splits the index at `at`: this one keeps the places before it, the
    /// one returned holds the rest from place 0.
    pub(crate) fn split_off(&mut self, at: usize) -> ChunkIndex {
        let tail = self.extents.split_off(at.min(self.extents.len()));
        self.reload();
        ChunkIndex::build(tail)
    }

    /// The extent of the entity at `slot`.
    pub(crate) fn extent(&self, slot: usize) -> Extent {
        self.extents.get(slot).copied().unwrap_or(Extent::Empty)
    }

    /// The rectangle of the chunk's bounded entities.
    pub(crate) fn bounds(&self) -> Option<Rect> {
        self.bounds
    }

    pub(crate) fn has_unbounded(&self) -> bool {
        !self.unbounded.is_empty()
    }

    /// The places, ascending, of the entities that may meet `r`: the
    /// bounded ones whose rectangle meets it and every unbounded one.
    pub(crate) fn candidates(&self, r: &Rect) -> Vec<u32> {
        let mut out: Vec<u32> = Vec::new();
        if self.bounds.is_some_and(|b| b.intersects(r)) && r.is_finite() {
            let envelope = AABB::from_corners(r.min, r.max);
            out.extend(
                self.tree
                    .locate_in_envelope_intersecting(envelope)
                    .map(|e| e.slot),
            );
        } else if self.bounds.is_some() && !r.is_finite() {
            // A window without end (a query of everything): every bounded
            // entity.
            out.extend(self.tree.iter().map(|e| e.slot));
        }
        out.extend(self.unbounded.iter().copied());
        out.sort_unstable();
        out
    }
}
