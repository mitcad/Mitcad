// SPDX-License-Identifier: MIT OR Apache-2.0
// Copyright (c) 2026 ArtCraft Team and the CADCraft contributors
//
// Adapted from CADCraft (https://github.com/storytold/cadcraft, commit
// 8273ef22d6170d81c2aeec8bcf5d53d9f8c02ff0, unchanged at f4a74503):
// `crates/doc/src/store.rs`, its copy-on-write chunks in draw order with a
// sharded handle index, its draw order moves and its neighbours. Used
// under MIT. MitCad's changes (mitcad#4732, third_party/cadcraft/README.md):
// generic over the entity (`StoreItem`) instead of CADCraft's `Entity`; a
// content token per chunk beside the store's own; equality by pointers and
// tokens before content; each chunk carries its spatial index
// (`crate::index`, MitCad's own); edits of many entities grouped by
// chunk; a store built from chunks as they were saved; 256 shards.

//! The entity store of a drafting space (mitcad#4732): entities in draw
//! order in copy-on-write chunks.
//!
//! Entities live in chunks (`Arc<Chunk>`, each a list of `Arc<E>`) in draw
//! order, and a sharded handle index maps each handle to the stable id of
//! its chunk. Cloning a store (an undo snapshot) copies only the chunk and
//! shard pointers; an edit copies one chunk and one shard and gives that
//! chunk a new content token ([`ChunkToken`]), so whatever is derived from
//! a chunk (a view's tile, a saved chunk's digest) is kept under its token
//! and only the chunks an edit touched are worked again. Each chunk holds
//! the spatial index of its entities ([`crate::index`]), copied with it.

use std::collections::{BTreeMap, HashMap};
use std::fmt;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

use crate::handle::Handle;
use crate::index::ChunkIndex;
use crate::rect::{Extent, Rect};

/// The entities a chunk takes before a new chunk is started at the top of
/// the draw order. A chunk can grow to twice this by moves in the draw
/// order before it is split.
pub const CHUNK_MAX: usize = 1024;
const SHARDS: usize = 256;

/// A number no chunk or store has had: one count for the process (a `u64`
/// does not run out).
fn next_token() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// What the store keeps: an entity with a handle and an extent. Cloning
/// one is needed only to edit an entity that an undo snapshot shares.
pub trait StoreItem: Clone {
    /// The entity's handle, unique in the store. An edit never changes it.
    fn handle(&self) -> Handle;
    /// Where the entity lies, for the spatial index.
    fn extent(&self) -> Extent;
}

/// The content token of one chunk: the same for as long as the chunk's
/// entities do not change (shared by clones of the store), new after every
/// edit of the chunk. Two chunks with one token hold the same entities.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ChunkToken(u64);

impl ChunkToken {
    pub fn value(self) -> u64 {
        self.0
    }
}

/// Where an entity is in the draw order: its chunk's place among the
/// chunks and its place in the chunk. Later is drawn above.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct DrawPos {
    pub chunk: u32,
    pub slot: u32,
}

struct Chunk<E> {
    id: u32,
    token: ChunkToken,
    items: Vec<Arc<E>>,
    index: ChunkIndex,
}

impl<E> Clone for Chunk<E> {
    fn clone(&self) -> Self {
        Chunk {
            id: self.id,
            token: self.token,
            items: self.items.clone(),
            index: self.index.clone(),
        }
    }
}

impl<E: StoreItem> Chunk<E> {
    fn new(id: u32) -> Self {
        Chunk {
            id,
            token: ChunkToken(next_token()),
            items: Vec::with_capacity(64),
            index: ChunkIndex::default(),
        }
    }

    fn with_items(id: u32, items: Vec<Arc<E>>) -> Self {
        let index = ChunkIndex::build(items.iter().map(|e| e.extent()).collect());
        Chunk {
            id,
            token: ChunkToken(next_token()),
            items,
            index,
        }
    }

    fn slot_of(&self, h: Handle) -> Option<usize> {
        self.items.iter().position(|e| e.handle() == h)
    }
}

/// The chunk of `c` to edit: copied when an undo snapshot shares it, and
/// given a new content token.
fn edit<E>(c: &mut Arc<Chunk<E>>) -> &mut Chunk<E> {
    let chunk = Arc::make_mut(c);
    chunk.token = ChunkToken(next_token());
    chunk
}

/// The entities of a drafting space in draw order, in copy-on-write
/// chunks, each with its spatial index.
pub struct Store<E> {
    chunks: Vec<Arc<Chunk<E>>>,
    shards: Vec<Arc<HashMap<Handle, u32>>>,
    len: usize,
    next_chunk: u32,
    /// This state of the entities ([`Store::content_token`]).
    token: u64,
}

impl<E> Clone for Store<E> {
    fn clone(&self) -> Self {
        Store {
            chunks: self.chunks.clone(),
            shards: self.shards.clone(),
            len: self.len,
            next_chunk: self.next_chunk,
            token: self.token,
        }
    }
}

impl<E> fmt::Debug for Store<E> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Store")
            .field("len", &self.len)
            .field("chunks", &self.chunks.len())
            .field("token", &self.token)
            .finish()
    }
}

impl<E: StoreItem> Default for Store<E> {
    fn default() -> Self {
        Store::new()
    }
}

/// Equal stores hold equal entities in the same order. Compared by
/// pointers and tokens first: an undo snapshot and the store after an edit
/// compare the edited chunk's entities only, never the whole store.
impl<E: StoreItem + PartialEq> PartialEq for Store<E> {
    fn eq(&self, other: &Self) -> bool {
        if self.token == other.token {
            return true;
        }
        if self.len != other.len {
            return false;
        }
        let same_entity = |a: &Arc<E>, b: &Arc<E>| Arc::ptr_eq(a, b) || **a == **b;
        let same_layout = self.chunks.len() == other.chunks.len()
            && self
                .chunks
                .iter()
                .zip(&other.chunks)
                .all(|(a, b)| a.items.len() == b.items.len());
        if same_layout {
            self.chunks.iter().zip(&other.chunks).all(|(a, b)| {
                Arc::ptr_eq(a, b)
                    || a.token == b.token
                    || a.items.iter().zip(&b.items).all(|(x, y)| same_entity(x, y))
            })
        } else {
            self.iter()
                .zip(other.iter())
                .all(|(x, y)| same_entity(x, y))
        }
    }
}

fn shard_of(h: Handle) -> usize {
    // Fibonacci hashing spreads sequential handles across shards.
    ((h.0.wrapping_mul(0x9E37_79B9_7F4A_7C15) >> 56) as usize) % SHARDS
}

/// One chunk of a store, read-only: its entities, its token and what its
/// spatial index knows.
pub struct ChunkView<'a, E> {
    chunk: &'a Chunk<E>,
    pos: usize,
}

impl<E> Clone for ChunkView<'_, E> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<E> Copy for ChunkView<'_, E> {}

impl<'a, E: StoreItem> ChunkView<'a, E> {
    /// The chunk's place among the store's chunks (draw order).
    pub fn position(&self) -> usize {
        self.pos
    }

    /// The chunk's content token.
    pub fn token(&self) -> ChunkToken {
        self.chunk.token
    }

    pub fn len(&self) -> usize {
        self.chunk.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chunk.items.is_empty()
    }

    /// The chunk's entities in draw order.
    pub fn items(&self) -> &'a [Arc<E>] {
        &self.chunk.items
    }

    /// The rectangle of the chunk's bounded entities.
    pub fn bounds(&self) -> Option<Rect> {
        self.chunk.index.bounds()
    }

    /// Whether the chunk holds an unbounded entity (a construction line or
    /// a ray).
    pub fn has_unbounded(&self) -> bool {
        self.chunk.index.has_unbounded()
    }

    /// The extent of the entity at `slot`, as the index keeps it.
    pub fn extent(&self, slot: usize) -> Extent {
        self.chunk.index.extent(slot)
    }

    /// The places, ascending, of the entities that may meet `r`: those
    /// whose rectangle meets it and every unbounded one.
    pub fn candidates(&self, r: &Rect) -> Vec<u32> {
        self.chunk.index.candidates(r)
    }

    /// Whether both are the same chunk in memory (shared by a clone).
    pub fn same_chunk(&self, other: &ChunkView<'_, E>) -> bool {
        std::ptr::eq(self.chunk, other.chunk)
    }
}

impl<E: StoreItem> Store<E> {
    pub fn new() -> Self {
        Store {
            chunks: Vec::new(),
            shards: (0..SHARDS).map(|_| Arc::new(HashMap::new())).collect(),
            len: 0,
            next_chunk: 0,
            token: next_token(),
        }
    }

    /// A store of these entities in this order, in chunks of
    /// [`CHUNK_MAX`]; the first handle met twice is refused.
    pub fn from_items(items: impl IntoIterator<Item = E>) -> Result<Self, Handle> {
        let mut chunks: Vec<Vec<Arc<E>>> = Vec::new();
        let mut current: Vec<Arc<E>> = Vec::with_capacity(CHUNK_MAX);
        for e in items {
            current.push(Arc::new(e));
            if current.len() >= CHUNK_MAX {
                chunks.push(std::mem::replace(
                    &mut current,
                    Vec::with_capacity(CHUNK_MAX),
                ));
            }
        }
        if !current.is_empty() {
            chunks.push(current);
        }
        Self::build(chunks)
    }

    /// A store with these chunks, in order, as a saved space lists them, so
    /// that saving it again gives the same chunks. Empty chunks are left
    /// out and a chunk of more than twice [`CHUNK_MAX`] is split; the first
    /// handle met twice is refused.
    pub fn from_chunks(chunks: impl IntoIterator<Item = Vec<E>>) -> Result<Self, Handle> {
        let mut out: Vec<Vec<Arc<E>>> = Vec::new();
        for chunk in chunks {
            let mut chunk: Vec<Arc<E>> = chunk.into_iter().map(Arc::new).collect();
            while chunk.len() > 2 * CHUNK_MAX {
                let rest = chunk.split_off(CHUNK_MAX);
                out.push(chunk);
                chunk = rest;
            }
            if !chunk.is_empty() {
                out.push(chunk);
            }
        }
        Self::build(out)
    }

    fn build(chunks: Vec<Vec<Arc<E>>>) -> Result<Self, Handle> {
        let mut store = Store::new();
        let mut shards: Vec<HashMap<Handle, u32>> = (0..SHARDS).map(|_| HashMap::new()).collect();
        for items in chunks {
            let id = store.next_chunk;
            store.next_chunk = store.next_chunk.wrapping_add(1);
            for e in &items {
                let h = e.handle();
                if shards[shard_of(h)].insert(h, id).is_some() {
                    return Err(h);
                }
            }
            store.len += items.len();
            store.chunks.push(Arc::new(Chunk::with_items(id, items)));
        }
        store.shards = shards.into_iter().map(Arc::new).collect();
        Ok(store)
    }

    /// A number for this state of the entities: a clone has it too, and
    /// every edit gives the store a number no store has had, so two stores
    /// with one token hold the same entities in the same order. Equal
    /// stores can have different tokens.
    pub fn content_token(&self) -> u64 {
        self.token
    }

    /// The entities are about to change: a new token.
    fn edited(&mut self) {
        self.token = next_token();
    }

    pub fn len(&self) -> usize {
        self.len
    }

    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Iterate in draw order.
    pub fn iter(&self) -> impl Iterator<Item = &Arc<E>> + '_ {
        self.chunks.iter().flat_map(|c| c.items.iter())
    }

    /// Iterate from the top of the draw order down.
    pub fn iter_rev(&self) -> impl Iterator<Item = &Arc<E>> + '_ {
        self.chunks.iter().rev().flat_map(|c| c.items.iter().rev())
    }

    pub fn handles(&self) -> Vec<Handle> {
        self.iter().map(|e| e.handle()).collect()
    }

    pub fn contains(&self, h: Handle) -> bool {
        self.chunk_id(h).is_some()
    }

    fn chunk_id(&self, h: Handle) -> Option<u32> {
        self.shards
            .get(shard_of(h))
            .and_then(|s| s.get(&h).copied())
    }

    fn chunk_pos(&self, id: u32) -> Option<usize> {
        self.chunks.iter().position(|c| c.id == id)
    }

    /// The chunk's place and the entity's place in it.
    fn locate(&self, h: Handle) -> Option<(usize, usize)> {
        let pos = self.chunk_pos(self.chunk_id(h)?)?;
        let slot = self.chunks.get(pos)?.slot_of(h)?;
        Some((pos, slot))
    }

    pub fn get(&self, h: Handle) -> Option<&Arc<E>> {
        let (pos, slot) = self.locate(h)?;
        self.chunks.get(pos)?.items.get(slot)
    }

    /// Where `h` is in the draw order.
    pub fn position(&self, h: Handle) -> Option<DrawPos> {
        let (pos, slot) = self.locate(h)?;
        Some(DrawPos {
            chunk: pos as u32,
            slot: slot as u32,
        })
    }

    /// How many chunks the store has.
    pub fn chunk_count(&self) -> usize {
        self.chunks.len()
    }

    /// The chunks in draw order.
    pub fn chunks(&self) -> impl DoubleEndedIterator<Item = ChunkView<'_, E>> + ExactSizeIterator {
        self.chunks.iter().enumerate().map(|(pos, c)| ChunkView {
            chunk: c.as_ref(),
            pos,
        })
    }

    /// The chunk at a place among the chunks.
    pub fn chunk(&self, pos: usize) -> Option<ChunkView<'_, E>> {
        self.chunks.get(pos).map(|c| ChunkView {
            chunk: c.as_ref(),
            pos,
        })
    }

    /// The chunks' content tokens in draw order.
    pub fn chunk_tokens(&self) -> Vec<ChunkToken> {
        self.chunks.iter().map(|c| c.token).collect()
    }

    /// The rectangle of every bounded entity, from the chunks' bounds.
    pub fn bounds(&self) -> Option<Rect> {
        self.chunks
            .iter()
            .filter_map(|c| c.index.bounds())
            .reduce(|a, b| a.union(&b))
    }

    fn set_index(&mut self, h: Handle, chunk: Option<u32>) {
        if let Some(shard) = self.shards.get_mut(shard_of(h)) {
            let m = Arc::make_mut(shard);
            match chunk {
                Some(c) => {
                    m.insert(h, c);
                }
                None => {
                    m.remove(&h);
                }
            }
        }
    }

    fn new_chunk(&mut self) -> Chunk<E> {
        let id = self.next_chunk;
        self.next_chunk = self.next_chunk.wrapping_add(1);
        Chunk::new(id)
    }

    /// Append on top of the draw order. Replaces an entity with the same
    /// handle in place.
    pub fn push(&mut self, e: E) {
        if self.contains(e.handle()) {
            self.replace(e);
            return;
        }
        self.edited();
        if self
            .chunks
            .last()
            .is_none_or(|c| c.items.len() >= CHUNK_MAX)
        {
            let c = self.new_chunk();
            self.chunks.push(Arc::new(c));
        }
        let h = e.handle();
        let Some(last) = self.chunks.last_mut() else {
            return;
        };
        let chunk = edit(last);
        let extent = e.extent();
        chunk.items.push(Arc::new(e));
        chunk.index.push(extent);
        let id = chunk.id;
        self.set_index(h, Some(id));
        self.len += 1;
    }

    /// Append several on top of the draw order, in their order.
    pub fn extend(&mut self, items: impl IntoIterator<Item = E>) {
        for e in items {
            self.push(e);
        }
    }

    /// Insert at the bottom of the draw order. Replaces an entity with the
    /// same handle in place.
    pub fn push_front(&mut self, e: E) {
        if self.contains(e.handle()) {
            self.replace(e);
            return;
        }
        self.edited();
        if self
            .chunks
            .first()
            .is_none_or(|c| c.items.len() >= CHUNK_MAX)
        {
            let c = self.new_chunk();
            self.chunks.insert(0, Arc::new(c));
        }
        let h = e.handle();
        let Some(first) = self.chunks.first_mut() else {
            return;
        };
        let chunk = edit(first);
        let extent = e.extent();
        chunk.items.insert(0, Arc::new(e));
        chunk.index.insert(0, extent);
        let id = chunk.id;
        self.set_index(h, Some(id));
        self.len += 1;
    }

    /// Replace the entity with the same handle, keeping its draw position.
    /// False if absent.
    pub fn replace(&mut self, e: E) -> bool {
        let Some((pos, slot)) = self.locate(e.handle()) else {
            return false;
        };
        self.edited();
        let chunk = edit(&mut self.chunks[pos]);
        let extent = e.extent();
        chunk.items[slot] = Arc::new(e);
        chunk.index.set(slot, extent);
        true
    }

    pub fn remove(&mut self, h: Handle) -> Option<Arc<E>> {
        let (pos, slot) = self.locate(h)?;
        self.edited();
        let chunk = edit(&mut self.chunks[pos]);
        let e = chunk.items.remove(slot);
        chunk.index.remove(slot);
        let empty = chunk.items.is_empty();
        if empty {
            self.chunks.remove(pos);
        }
        self.set_index(h, None);
        self.len = self.len.saturating_sub(1);
        Some(e)
    }

    /// Remove several; each chunk is edited once. Returns the entities
    /// removed, in draw order; handles not here are passed over.
    pub fn remove_many(&mut self, handles: &[Handle]) -> Vec<Arc<E>> {
        let mut by_chunk: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for h in handles {
            if let Some((pos, slot)) = self.locate(*h) {
                by_chunk.entry(pos).or_default().push(slot);
            }
        }
        if by_chunk.is_empty() {
            return Vec::new();
        }
        self.edited();
        let mut removed: Vec<(usize, Arc<E>)> = Vec::new();
        let mut emptied: Vec<usize> = Vec::new();
        for (pos, mut slots) in by_chunk {
            slots.sort_unstable();
            slots.dedup();
            let chunk = edit(&mut self.chunks[pos]);
            for slot in slots.iter().rev() {
                removed.push((pos, chunk.items.remove(*slot)));
            }
            chunk.index.remove_slots(&slots);
            if chunk.items.is_empty() {
                emptied.push(pos);
            }
        }
        for pos in emptied.into_iter().rev() {
            self.chunks.remove(pos);
        }
        // Chunk by chunk ascending, each chunk's from its top down: put
        // them in draw order.
        removed.reverse();
        removed.sort_by_key(|(pos, _)| *pos);
        let removed: Vec<Arc<E>> = removed.into_iter().map(|(_, e)| e).collect();
        for e in &removed {
            self.set_index(e.handle(), None);
        }
        self.len = self.len.saturating_sub(removed.len());
        removed
    }

    /// Modify an entity in place through a closure (copy-on-write). The
    /// closure must not change the handle.
    pub fn modify<F: FnOnce(&mut E)>(&mut self, h: Handle, f: F) -> bool {
        let Some((pos, slot)) = self.locate(h) else {
            return false;
        };
        self.edited();
        let chunk = edit(&mut self.chunks[pos]);
        let item = Arc::make_mut(&mut chunk.items[slot]);
        f(item);
        debug_assert_eq!(item.handle(), h, "an edit changed an entity's handle");
        let extent = item.extent();
        chunk.index.set(slot, extent);
        true
    }

    /// Modify several through one closure; each chunk is edited once and
    /// its index loaded again once at most. Returns how many were here.
    pub fn modify_many<F: FnMut(&mut E)>(&mut self, handles: &[Handle], mut f: F) -> usize {
        let mut by_chunk: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
        for h in handles {
            if let Some((pos, slot)) = self.locate(*h) {
                by_chunk.entry(pos).or_default().push(slot);
            }
        }
        if by_chunk.is_empty() {
            return 0;
        }
        self.edited();
        let mut count = 0;
        for (pos, mut slots) in by_chunk {
            slots.sort_unstable();
            slots.dedup();
            let chunk = edit(&mut self.chunks[pos]);
            let mut extents = Vec::with_capacity(slots.len());
            for slot in slots {
                let item = Arc::make_mut(&mut chunk.items[slot]);
                let h = item.handle();
                f(item);
                debug_assert_eq!(item.handle(), h, "an edit changed an entity's handle");
                extents.push((slot, item.extent()));
                count += 1;
            }
            chunk.index.set_many(extents);
        }
        count
    }

    pub fn bring_to_front(&mut self, h: Handle) -> bool {
        match self.remove(h) {
            Some(e) => {
                self.push(Arc::unwrap_or_clone(e));
                true
            }
            None => false,
        }
    }

    pub fn send_to_back(&mut self, h: Handle) -> bool {
        match self.remove(h) {
            Some(e) => {
                self.push_front(Arc::unwrap_or_clone(e));
                true
            }
            None => false,
        }
    }

    /// The entities directly under and above `h` in the draw order (None at
    /// the bottom or the top), when `h` is here.
    pub fn neighbours(&self, h: Handle) -> Option<(Option<Handle>, Option<Handle>)> {
        let (pos, i) = self.locate(h)?;
        let items = &self.chunks.get(pos)?.items;
        let below = match i.checked_sub(1) {
            Some(j) => items.get(j),
            None => pos
                .checked_sub(1)
                .and_then(|p| self.chunks.get(p))
                .and_then(|c| c.items.last()),
        };
        let above = items
            .get(i + 1)
            .or_else(|| self.chunks.get(pos + 1).and_then(|c| c.items.first()));
        Some((below.map(|e| e.handle()), above.map(|e| e.handle())))
    }

    /// Move `h` directly above (`above`) or under `anchor` in the draw
    /// order. False (and nothing moves) when either is absent or they are
    /// the same entity.
    pub fn move_next_to(&mut self, h: Handle, anchor: Handle, above: bool) -> bool {
        if h == anchor || !self.contains(anchor) {
            return false;
        }
        let Some(e) = self.remove(h) else {
            return false;
        };
        let Some((pos, i)) = self.locate(anchor) else {
            // Unreachable in practice (the anchor was present); keep the
            // entity on top.
            self.push(Arc::unwrap_or_clone(e));
            return false;
        };
        self.edited();
        let chunk = edit(&mut self.chunks[pos]);
        let at = if above {
            (i + 1).min(chunk.items.len())
        } else {
            i
        };
        let extent = e.extent();
        chunk.items.insert(at, e);
        chunk.index.insert(at, extent);
        let id = chunk.id;
        let split = chunk.items.len() > 2 * CHUNK_MAX;
        self.set_index(h, Some(id));
        self.len += 1;
        if split {
            self.split_chunk(pos);
        }
        true
    }

    /// Split an oversized chunk in two, keeping the order.
    fn split_chunk(&mut self, pos: usize) {
        let mut fresh = self.new_chunk();
        let chunk = edit(&mut self.chunks[pos]);
        let at = chunk.items.len() / 2;
        fresh.items = chunk.items.split_off(at);
        fresh.index = chunk.index.split_off(at);
        let id = fresh.id;
        let moved: Vec<Handle> = fresh.items.iter().map(|e| e.handle()).collect();
        self.chunks.insert(pos + 1, Arc::new(fresh));
        for h in moved {
            self.set_index(h, Some(id));
        }
    }

    /// Reorder the whole store by a key (stable: equal keys keep their
    /// order). Every chunk is new.
    pub fn sort_by_key<K: Ord>(&mut self, mut key: impl FnMut(&E) -> K) {
        let mut items: Vec<Arc<E>> = self.iter().cloned().collect();
        items.sort_by_cached_key(|e| key(e));
        let chunks: Vec<Vec<Arc<E>>> = items.chunks(CHUNK_MAX).map(|c| c.to_vec()).collect();
        // The handles were unique before, so they are now.
        if let Ok(store) = Self::build(chunks) {
            *self = store;
        }
    }

    /// True when `other` shares every chunk with `self` (same draw order,
    /// same entities). Holding a clone of a store makes this exact: any
    /// edit to the original copies the touched chunk.
    pub fn same_as(&self, other: &Store<E>) -> bool {
        self.len == other.len
            && self.chunks.len() == other.chunks.len()
            && self
                .chunks
                .iter()
                .zip(&other.chunks)
                .all(|(a, b)| Arc::ptr_eq(a, b))
    }

    /// The last entity in draw order (the one drawn last).
    pub fn last(&self) -> Option<&Arc<E>> {
        self.chunks.last().and_then(|c| c.items.last())
    }
}
