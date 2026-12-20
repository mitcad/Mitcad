// SPDX-License-Identifier: MIT
//! How a space's constraint groups stand, kept between views
//! (mitcad#5132), so that a view (each pan, zoom and repaint) reads what
//! its marks need instead of solving the visible groups again.
//!
//! - **What is kept, per space:** each group (its entities and
//!   constraints, the `Arc`s it was found with and the chunk each was
//!   in); its status (its fully constrained entities, its conflicting and
//!   redundant constraints) and whether it holds on its geometry as drawn,
//!   worked out the first time a view looks into it; a spatial index of
//!   the constrained entities, which finds a window's groups; the
//!   annotational dimensional constraints as the dimensions they are
//!   drawn as, in an index of their own, with a number that changes only
//!   when they change (their tile's token).
//! - **Brought up to date by tokens, never per view:** a view compares the
//!   space's and the constraint store's content tokens with those the
//!   cache was last brought up to date with; equal, nothing is looked at
//!   again. Else the chunks whose tokens went ([`ChunkToken`]) name the
//!   kept entities and constraints that may have changed, each compared
//!   with the one kept (the same `Arc`: the kept one is shared, so an edit
//!   always copies it), and the new chunks name those not kept yet. Only
//!   the groups that changed, and those they now join, are found again,
//!   and solved again when a view looks into them: an edit solves only its
//!   own groups.
//! - **The first view** finds the space's groups from its constraints
//!   (never by walking its entities); a group is solved only when a view
//!   looks into it, so a window away from every constraint solves none.
//! - **Shared by a drawing's copies** (an undo snapshot, an edit's working
//!   copy): it is checked by tokens, so whichever copy is viewed is brought
//!   up to date from the one viewed last.
//!
//! [`counts`] counts the solves and the groups looked into, for the tests.

use std::collections::hash_map::DefaultHasher;
use std::collections::{BTreeSet, HashMap, HashSet};
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use super::marks::{dimension_entity, holds_as_drawn};
use super::{Constraint, Form, Group, GroupStatus, groups_of, of_space};
use crate::entity::Entity;
use crate::handle::Handle;
use crate::index::ChunkIndex;
use crate::rect::{Extent, Rect};
use crate::space::{Drafting, SpaceId};
use crate::store::{ChunkToken, Store, StoreItem};

/// How many places of removed groups the entity index may hold before it
/// is loaded again (and then only when they are half of it).
const DEAD_SLOTS: usize = 256;

/// A number no annotational constraints' tile has had: one count for the
/// process.
fn next_number() -> u64 {
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

/// How much work the marks took: the groups solved to find how they stand
/// and the groups views looked into, since the drawing (and the copies
/// sharing its cache) was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StandingCounts {
    /// Groups solved.
    pub solves: u64,
    /// Groups found in a view's window.
    pub looked: u64,
}

/// The kept standing of a drawing's constraint groups, shared by its
/// copies. No part of the drawing's content: two drawings compare equal
/// whatever their caches hold.
#[derive(Clone, Default)]
pub struct StandingCache(Arc<Mutex<Standing>>);

impl fmt::Debug for StandingCache {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("StandingCache")
    }
}

impl PartialEq for StandingCache {
    fn eq(&self, _: &StandingCache) -> bool {
        true
    }
}

impl StandingCache {
    /// Runs `f` on the space's standing, brought up to date with the
    /// drawing first.
    pub(crate) fn with<R>(
        &self,
        drafting: &Drafting,
        space: &SpaceId,
        f: impl FnOnce(&mut SpaceStanding, &mut StandingCounts) -> R,
    ) -> R {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let standing = &mut *guard;
        let kept = standing.spaces.entry(space.clone()).or_default();
        kept.update(drafting, space);
        f(kept, &mut standing.counts)
    }
}

/// The solves and the groups looked into so far ([`StandingCounts`]).
pub fn counts(drafting: &Drafting) -> StandingCounts {
    drafting
        .standing
        .0
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .counts
}

#[derive(Default)]
struct Standing {
    spaces: HashMap<SpaceId, SpaceStanding>,
    counts: StandingCounts,
}

/// A kept group.
pub(crate) struct KeptGroup {
    pub(crate) group: Group,
    /// Its entities as they were found, ascending by handle, each with the
    /// token of the chunk it was in.
    entities: Vec<(Handle, Arc<Entity>, ChunkToken)>,
    /// Its constraints likewise.
    constraints: Vec<(Handle, Arc<Constraint>, ChunkToken)>,
    /// Its status and whether it holds on its geometry as drawn; None
    /// until a view looks into it.
    pub(crate) standing: Option<(GroupStatus, bool)>,
    /// Its entities' places in the entity index.
    slots: Vec<u32>,
    /// Its annotational dimensional constraints as dimensions.
    dimensions: Vec<Entity>,
}

impl KeptGroup {
    fn entity_at(&self, h: Handle) -> Option<usize> {
        self.entities.binary_search_by_key(&h, |(k, ..)| *k).ok()
    }

    fn constraint_at(&self, h: Handle) -> Option<usize> {
        self.constraints.binary_search_by_key(&h, |(k, ..)| *k).ok()
    }

    /// One of its entities, as it is in the drawing now.
    pub(crate) fn entity(&self, h: Handle) -> Option<&Entity> {
        self.entity_at(h).map(|i| &*self.entities[i].1)
    }

    /// Its constraints, ascending by handle.
    pub(crate) fn constraints(&self) -> impl Iterator<Item = &Constraint> + '_ {
        self.constraints.iter().map(|(_, c, _)| &**c)
    }
}

fn is_annotational(c: &Constraint) -> bool {
    c.dimensional
        .as_ref()
        .is_some_and(|d| d.form == Form::Annotational)
}

/// The annotational ones of the constraints as the dimensions they are
/// drawn as.
fn dimensions_of(
    drafting: &Drafting,
    space: &SpaceId,
    constraints: &[(Handle, Arc<Constraint>, ChunkToken)],
) -> Vec<Entity> {
    constraints
        .iter()
        .filter(|(_, c, _)| is_annotational(c))
        .filter_map(|(_, c, _)| dimension_entity(drafting, space, c))
        .collect()
}

/// What the annotational constraints' dimensions take from the tables: the
/// current dimension style, layer 0 and the dimension styles' sizes.
fn dimensions_key(drafting: &Drafting) -> u64 {
    let mut h = DefaultHasher::new();
    let tables = &drafting.tables;
    tables.current_dim_style.hash(&mut h);
    tables.layers.by_name("0").map(|l| l.handle).hash(&mut h);
    for s in tables.dim_styles.iter() {
        s.handle.hash(&mut h);
        s.scale.to_bits().hash(&mut h);
        s.text_height.to_bits().hash(&mut h);
    }
    h.finish()
}

/// The token of the chunk an item of a store is in.
fn chunk_token<E: StoreItem>(store: &Store<E>, h: Handle) -> Option<ChunkToken> {
    let at = store.position(h)?;
    store.chunk(at.chunk as usize).map(|c| c.token())
}

/// The kept standing of one space's groups.
#[derive(Default)]
pub(crate) struct SpaceStanding {
    /// The space's and the constraint store's content tokens it is up to
    /// date with; None before the first view.
    tokens: Option<(u64, u64)>,
    /// The space's chunk tokens then.
    entity_chunks: HashSet<ChunkToken>,
    /// The constraint store's chunk tokens then.
    constraint_chunks: HashSet<ChunkToken>,
    /// The kept entities by the token of the chunk they were in.
    by_entity_chunk: HashMap<ChunkToken, HashSet<Handle>>,
    /// The kept constraints likewise.
    by_constraint_chunk: HashMap<ChunkToken, HashSet<Handle>>,
    /// The groups by number; None for a number free again.
    groups: Vec<Option<KeptGroup>>,
    free: Vec<usize>,
    entity_group: HashMap<Handle, usize>,
    constraint_group: HashMap<Handle, usize>,
    /// The constrained entities' extents; each place's group, None for a
    /// removed group's.
    index: ChunkIndex,
    slot_group: Vec<Option<usize>>,
    dead: usize,
    /// The tables' part of the dimensions ([`dimensions_key`]) they were
    /// made with.
    dims_key: Option<u64>,
    /// The annotational constraints' tile's number.
    dims_token: u64,
    /// The dimensions' extents in handle order; each place's group and
    /// place among its dimensions.
    dims_index: ChunkIndex,
    dims_slots: Vec<(usize, usize)>,
    /// The dimensions of the groups removed in this update, by handle,
    /// to compare with those found again.
    dropped_dims: HashMap<Handle, Entity>,
    /// A group with dimensions was removed or kept: the index again.
    dims_moved: bool,
    /// A dimension changed: a new number.
    dims_changed: bool,
}

impl SpaceStanding {
    /// Brings it up to date with the drawing.
    fn update(&mut self, drafting: &Drafting, space: &SpaceId) {
        let Some(store) = drafting.space(space) else {
            *self = SpaceStanding::default();
            return;
        };
        let tokens = (store.content_token(), drafting.constraints.content_token());
        if self.tokens != Some(tokens) {
            self.follow(drafting, space);
            self.tokens = Some(tokens);
        }
        self.update_dimensions(drafting, space);
    }

    /// Whether the space has a group.
    pub(crate) fn has_groups(&self) -> bool {
        !self.constraint_group.is_empty()
    }

    pub(crate) fn group(&self, g: usize) -> Option<&KeptGroup> {
        self.groups.get(g).and_then(Option::as_ref)
    }

    /// Finds again the groups that changed since the last update.
    fn follow(&mut self, drafting: &Drafting, space: &SpaceId) {
        let Some(store) = drafting.space(space) else {
            return;
        };
        let constraints = &drafting.constraints;
        let entity_chunks: HashSet<ChunkToken> = store.chunk_tokens().into_iter().collect();
        let constraint_chunks: HashSet<ChunkToken> =
            constraints.chunk_tokens().into_iter().collect();
        let mut seeds: Vec<Handle> = Vec::new();
        // Where the kept ones met in the new chunks are now.
        let mut entity_now: HashMap<Handle, ChunkToken> = HashMap::new();
        let mut constraint_now: HashMap<Handle, ChunkToken> = HashMap::new();
        if self.tokens.is_none() {
            // Every group, from the space's constraints.
            let mut seen = HashSet::new();
            for c in of_space(drafting, space) {
                for h in c.entities() {
                    if seen.insert(h) {
                        seeds.push(h);
                    }
                }
            }
        } else {
            // The new chunks: the constrained entities and the space's
            // constraints not kept yet.
            for chunk in store.chunks() {
                let token = chunk.token();
                if self.entity_chunks.contains(&token) {
                    continue;
                }
                for e in chunk.items() {
                    let kept = self.entity_group.contains_key(&e.handle);
                    if kept || !e.constrained_by.is_empty() {
                        entity_now.insert(e.handle, token);
                    }
                    if !kept && !e.constrained_by.is_empty() {
                        seeds.push(e.handle);
                    }
                }
            }
            for chunk in constraints.chunks() {
                let token = chunk.token();
                if self.constraint_chunks.contains(&token) {
                    continue;
                }
                for c in chunk.items() {
                    let kept = self.constraint_group.contains_key(&c.handle);
                    if kept || c.is_in(space) {
                        constraint_now.insert(c.handle, token);
                    }
                    if !kept && c.is_in(space) {
                        seeds.extend(c.entities());
                    }
                }
            }
            // The chunks gone: each kept one in them changed (another `Arc`
            // or none), or only moved.
            let mut changed: BTreeSet<usize> = BTreeSet::new();
            let mut moved_entities: Vec<(usize, Handle)> = Vec::new();
            let mut moved_constraints: Vec<(usize, Handle)> = Vec::new();
            let gone: Vec<ChunkToken> = self
                .by_entity_chunk
                .keys()
                .filter(|t| !entity_chunks.contains(*t))
                .copied()
                .collect();
            for t in gone {
                for h in self.by_entity_chunk.remove(&t).unwrap_or_default() {
                    let Some(&g) = self.entity_group.get(&h) else {
                        continue;
                    };
                    let Some(kept) = self.group(g) else {
                        continue;
                    };
                    let Some(i) = kept.entity_at(h) else {
                        continue;
                    };
                    let kept_one = &kept.entities[i].1;
                    if store.get(h).is_some_and(|now| Arc::ptr_eq(now, kept_one)) {
                        moved_entities.push((g, h));
                    } else {
                        changed.insert(g);
                    }
                }
            }
            let gone: Vec<ChunkToken> = self
                .by_constraint_chunk
                .keys()
                .filter(|t| !constraint_chunks.contains(*t))
                .copied()
                .collect();
            for t in gone {
                for h in self.by_constraint_chunk.remove(&t).unwrap_or_default() {
                    let Some(&g) = self.constraint_group.get(&h) else {
                        continue;
                    };
                    let Some(kept) = self.group(g) else {
                        continue;
                    };
                    let Some(i) = kept.constraint_at(h) else {
                        continue;
                    };
                    let kept_one = &kept.constraints[i].1;
                    if constraints
                        .get(h)
                        .is_some_and(|now| Arc::ptr_eq(now, kept_one))
                    {
                        moved_constraints.push((g, h));
                    } else {
                        changed.insert(g);
                    }
                }
            }
            for g in changed {
                seeds.extend(self.drop_group(g));
            }
            // The ones that only moved, under their chunks now.
            for (g, h) in moved_entities {
                let Some(kept) = self.groups.get_mut(g).and_then(Option::as_mut) else {
                    continue;
                };
                let Some(i) = kept.entity_at(h) else {
                    continue;
                };
                let Some(t) = entity_now
                    .get(&h)
                    .copied()
                    .or_else(|| chunk_token(store, h))
                else {
                    continue;
                };
                kept.entities[i].2 = t;
                self.by_entity_chunk.entry(t).or_default().insert(h);
            }
            for (g, h) in moved_constraints {
                let Some(kept) = self.groups.get_mut(g).and_then(Option::as_mut) else {
                    continue;
                };
                let Some(i) = kept.constraint_at(h) else {
                    continue;
                };
                let Some(t) = constraint_now
                    .get(&h)
                    .copied()
                    .or_else(|| chunk_token(constraints, h))
                else {
                    continue;
                };
                kept.constraints[i].2 = t;
                self.by_constraint_chunk.entry(t).or_default().insert(h);
            }
        }
        // The groups of the seeds; a kept group one of them now joins is
        // found again with it.
        let found = loop {
            let found = groups_of(drafting, space, &seeds);
            let mut joined: BTreeSet<usize> = BTreeSet::new();
            for group in &found {
                for h in &group.entities {
                    if let Some(g) = self.entity_group.get(h) {
                        joined.insert(*g);
                    }
                }
                for h in &group.constraints {
                    if let Some(g) = self.constraint_group.get(h) {
                        joined.insert(*g);
                    }
                }
            }
            if joined.is_empty() {
                break found;
            }
            for g in joined {
                seeds.extend(self.drop_group(g));
            }
        };
        for group in found {
            self.keep(drafting, space, group, &entity_now, &constraint_now);
        }
        // Dimensions of removed groups not found again.
        if !self.dropped_dims.is_empty() {
            self.dropped_dims.clear();
            self.dims_changed = true;
        }
        if self.dead > DEAD_SLOTS && self.dead * 2 > self.slot_group.len() {
            self.reindex();
        }
        self.entity_chunks = entity_chunks;
        self.constraint_chunks = constraint_chunks;
    }

    /// Removes a kept group; its entities, to find their groups again.
    fn drop_group(&mut self, g: usize) -> Vec<Handle> {
        let Some(kept) = self.groups.get_mut(g).and_then(Option::take) else {
            return Vec::new();
        };
        for (h, _, t) in &kept.entities {
            self.entity_group.remove(h);
            let empty = self.by_entity_chunk.get_mut(t).is_some_and(|set| {
                set.remove(h);
                set.is_empty()
            });
            if empty {
                self.by_entity_chunk.remove(t);
            }
        }
        for (h, _, t) in &kept.constraints {
            self.constraint_group.remove(h);
            let empty = self.by_constraint_chunk.get_mut(t).is_some_and(|set| {
                set.remove(h);
                set.is_empty()
            });
            if empty {
                self.by_constraint_chunk.remove(t);
            }
        }
        for slot in &kept.slots {
            if let Some(place) = self.slot_group.get_mut(*slot as usize)
                && place.take().is_some()
            {
                self.dead += 1;
            }
        }
        if !kept.dimensions.is_empty() {
            self.dims_moved = true;
        }
        for d in kept.dimensions {
            self.dropped_dims.insert(d.handle, d);
        }
        self.free.push(g);
        kept.group.entities
    }

    /// Keeps a group found: its entities, constraints and dimensions, its
    /// standing left for the first view that looks into it.
    fn keep(
        &mut self,
        drafting: &Drafting,
        space: &SpaceId,
        group: Group,
        entity_now: &HashMap<Handle, ChunkToken>,
        constraint_now: &HashMap<Handle, ChunkToken>,
    ) {
        let Some(store) = drafting.space(space) else {
            return;
        };
        let constraints = &drafting.constraints;
        let entities: Vec<(Handle, Arc<Entity>, ChunkToken)> = group
            .entities
            .iter()
            .filter_map(|h| {
                let e = store.get(*h)?;
                let t = entity_now
                    .get(h)
                    .copied()
                    .or_else(|| chunk_token(store, *h))?;
                Some((*h, Arc::clone(e), t))
            })
            .collect();
        let kept_constraints: Vec<(Handle, Arc<Constraint>, ChunkToken)> = group
            .constraints
            .iter()
            .filter_map(|h| {
                let c = constraints.get(*h)?;
                let t = constraint_now
                    .get(h)
                    .copied()
                    .or_else(|| chunk_token(constraints, *h))?;
                Some((*h, Arc::clone(c), t))
            })
            .collect();
        let dimensions = dimensions_of(drafting, space, &kept_constraints);
        if !dimensions.is_empty() {
            self.dims_moved = true;
        }
        for d in &dimensions {
            match self.dropped_dims.remove(&d.handle) {
                Some(old) if old == *d => {}
                _ => self.dims_changed = true,
            }
        }
        let g = self.free.pop().unwrap_or_else(|| {
            self.groups.push(None);
            self.groups.len() - 1
        });
        let mut slots = Vec::with_capacity(entities.len());
        for (h, e, t) in &entities {
            self.entity_group.insert(*h, g);
            self.by_entity_chunk.entry(*t).or_default().insert(*h);
            slots.push(self.slot_group.len() as u32);
            self.slot_group.push(Some(g));
            self.index.push(e.extent());
        }
        for (h, _, t) in &kept_constraints {
            self.constraint_group.insert(*h, g);
            self.by_constraint_chunk.entry(*t).or_default().insert(*h);
        }
        if let Some(place) = self.groups.get_mut(g) {
            *place = Some(KeptGroup {
                group,
                entities,
                constraints: kept_constraints,
                standing: None,
                slots,
                dimensions,
            });
        }
    }

    /// Loads the entity index again without the removed groups' places.
    fn reindex(&mut self) {
        let mut extents = Vec::new();
        let mut slot_group = Vec::new();
        for (g, kept) in self.groups.iter_mut().enumerate() {
            let Some(kept) = kept else {
                continue;
            };
            kept.slots.clear();
            for (_, e, _) in &kept.entities {
                kept.slots.push(slot_group.len() as u32);
                slot_group.push(Some(g));
                extents.push(e.extent());
            }
        }
        self.index = ChunkIndex::build(extents);
        self.slot_group = slot_group;
        self.dead = 0;
    }

    /// The dimensions made again when the tables they take changed; their
    /// index loaded again and a new number when they changed.
    fn update_dimensions(&mut self, drafting: &Drafting, space: &SpaceId) {
        let key = dimensions_key(drafting);
        if self.dims_key != Some(key) {
            if self.dims_key.is_some() {
                for kept in self.groups.iter_mut().flatten() {
                    if !kept.constraints.iter().any(|(_, c, _)| is_annotational(c)) {
                        continue;
                    }
                    let now = dimensions_of(drafting, space, &kept.constraints);
                    if now != kept.dimensions {
                        kept.dimensions = now;
                        self.dims_changed = true;
                        self.dims_moved = true;
                    }
                }
            }
            self.dims_key = Some(key);
        }
        if self.dims_moved || self.dims_changed {
            self.dims_moved = false;
            let mut all: Vec<(Handle, usize, usize)> = Vec::new();
            for (g, kept) in self.groups.iter().enumerate() {
                if let Some(kept) = kept {
                    for (i, d) in kept.dimensions.iter().enumerate() {
                        all.push((d.handle, g, i));
                    }
                }
            }
            all.sort_unstable();
            let extents: Vec<Extent> = all
                .iter()
                .map(|(_, g, i)| {
                    self.group(*g)
                        .and_then(|k| k.dimensions.get(*i))
                        .map_or(Extent::Empty, |d| d.extent())
                })
                .collect();
            self.dims_index = ChunkIndex::build(extents);
            self.dims_slots = all.into_iter().map(|(_, g, i)| (g, i)).collect();
        }
        if self.dims_changed {
            self.dims_changed = false;
            self.dims_token = next_number();
        }
    }

    /// The groups with an object in the window, each solved the first time
    /// a view looks into it, ascending by their first constraint.
    pub(crate) fn look_into(
        &mut self,
        drafting: &Drafting,
        space: &SpaceId,
        window: &Rect,
        counts: &mut StandingCounts,
    ) -> Vec<usize> {
        let mut found: BTreeSet<usize> = BTreeSet::new();
        for slot in self.index.candidates(window) {
            if let Some(Some(g)) = self.slot_group.get(slot as usize) {
                found.insert(*g);
            }
        }
        counts.looked += found.len() as u64;
        let mut out = Vec::with_capacity(found.len());
        for g in found {
            let Some(kept) = self.groups.get_mut(g).and_then(Option::as_mut) else {
                continue;
            };
            if kept.standing.is_none() {
                counts.solves += 1;
                kept.standing = Some(holds_as_drawn(drafting, space, &kept.group));
            }
            out.push(g);
        }
        out.sort_by_key(|g| {
            self.group(*g)
                .and_then(|k| k.group.constraints.first().copied())
        });
        out
    }

    /// The annotational constraints' tile's number and their dimensions in
    /// the window, ascending by handle.
    pub(crate) fn dimensions_in(&self, window: &Rect) -> (u64, Vec<Entity>) {
        let dimensions = self
            .dims_index
            .candidates(window)
            .into_iter()
            .filter_map(|slot| self.dims_slots.get(slot as usize))
            .filter_map(|(g, i)| self.group(*g)?.dimensions.get(*i))
            .cloned()
            .collect();
        (self.dims_token, dimensions)
    }
}

#[cfg(test)]
#[path = "standing_tests.rs"]
mod tests;
