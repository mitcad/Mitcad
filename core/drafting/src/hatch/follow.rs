// SPDX-License-Identifier: MIT
//! Associative hatches (mitcad#4746): a hatch whose loops know the
//! entities they came from ([`HatchLoop::sources`]) follows them when
//! they are edited (stretched, moved, their grips dragged).
//!
//! The link both ways is DXF's: each source entity names the hatch among
//! its reactors ([`link_sources`]). After an edit, the entities it changed
//! are found by chunk (a chunk of the same token is not looked into, the
//! scale rule of the 2D drafting), their reactors name the hatches to
//! follow, and each loop of those is found again from its own sources
//! alone ([`follow`]): the bounded face holding the old loop's inside for
//! a loop around a picked point, the outside of the curves for an island
//! or a loop of selected objects. The transforms (Move, Rotate, Scale,
//! Mirror, Align, Stretch and the hot grip's modes) know the entities they
//! changed and call [`follow_edited`] with them, so they compare nothing:
//! a hatch moved together with its boundary is moved by the transform
//! once and not found again. A hatch whose source is erased, or
//! whose sources no longer close its loop, keeps its loops and is no
//! longer associative, as in other drafting programs.

use std::collections::{BTreeSet, HashSet};
use std::sync::Arc;

use mitcad_geom2d::geometry::{P2, polygon_centroid, polygon_contains};

use super::boundary::{Face, Graph, LOOP_DERIVED, LOOP_EXTERNAL, gather};
use crate::entity::{Boundary, Entity, EntityKind, Hatch, HatchLoop};
use crate::handle::Handle;
use crate::outline::{chain_runs, loop_curves};
use crate::rect::Rect;
use crate::space::{Drafting, SpaceId};
use crate::store::{ChunkToken, Store};
use crate::tables::Tables;

/// Names a hatch among the reactors of its loops' source entities.
pub fn link_sources(drafting: &mut Drafting, space: &SpaceId, hatch: Handle) {
    let Some(store) = drafting.space_mut(space) else {
        return;
    };
    let Some(EntityKind::Hatch(h)) = store.get(hatch).map(|e| &e.kind) else {
        return;
    };
    let mut wanted: Vec<Handle> = Vec::new();
    for source in h.loops.iter().flat_map(|l| &l.sources) {
        let unlinked = store
            .get(*source)
            .is_some_and(|e| !e.common.attached.reactors.contains(&hatch));
        if unlinked && !wanted.contains(source) {
            wanted.push(*source);
        }
    }
    store.modify_many(&wanted, |e| e.common.attached.reactors.push(hatch));
}

/// The hatches an edit from `before` to `after` makes follow their
/// sources, each with its space, as they are to be: none when no
/// associative hatch's source changed. A hatch the edit changed itself
/// keeps what the edit made of it (a transform moved it with its
/// boundary, or made it follow already, [`follow_edited`]).
pub fn follow(before: &Drafting, after: &Drafting) -> Vec<(SpaceId, Entity)> {
    let mut spaces = vec![SpaceId::Model];
    spaces.extend(after.papers.keys().map(|k| SpaceId::Paper(k.clone())));
    let mut out = Vec::new();
    for id in spaces {
        let (Some(old), Some(new)) = (before.space(&id), after.space(&id)) else {
            continue;
        };
        for h in touched(old, new) {
            let Some(e) = new.get(h) else {
                continue;
            };
            let EntityKind::Hatch(hatch) = &e.kind else {
                continue;
            };
            if !hatch.associative {
                continue;
            }
            if old
                .get(h)
                .is_some_and(|b| !Arc::ptr_eq(b, e) && b.kind != e.kind)
            {
                continue;
            }
            if let Some(updated) = refit(hatch, new, &after.tables) {
                let mut entity = (**e).clone();
                entity.kind = EntityKind::Hatch(updated);
                out.push((id.clone(), entity));
            }
        }
    }
    out
}

/// Makes the associative hatches whose sources are among `edited` (the
/// entities of `space` an edit has just changed) follow them, but those
/// in `skip`: a hatch the same transform mapped with its boundary keeps
/// what the transform made of it.
pub fn follow_edited(drafting: &mut Drafting, space: &SpaceId, edited: &[Handle], skip: &[Handle]) {
    let Some(store) = drafting.space(space) else {
        return;
    };
    let skip: HashSet<Handle> = skip.iter().copied().collect();
    let mut hatches = BTreeSet::new();
    for h in edited {
        if let Some(e) = store.get(*h) {
            hatches.extend(
                e.common
                    .attached
                    .reactors
                    .iter()
                    .copied()
                    .filter(|r| !skip.contains(r)),
            );
        }
    }
    let mut updates = Vec::new();
    for h in hatches {
        let Some(e) = store.get(h) else {
            continue;
        };
        let EntityKind::Hatch(hatch) = &e.kind else {
            continue;
        };
        if !hatch.associative {
            continue;
        }
        if let Some(updated) = refit(hatch, store, &drafting.tables) {
            let mut entity = (**e).clone();
            entity.kind = EntityKind::Hatch(updated);
            updates.push((space.clone(), entity));
        }
    }
    apply(drafting, updates);
}

/// Puts the hatches [`follow`] gave into the drawing.
pub fn apply(drafting: &mut Drafting, updates: Vec<(SpaceId, Entity)>) {
    for (id, entity) in updates {
        if let Some(store) = drafting.space_mut(&id) {
            store.replace(entity);
        }
    }
}

/// The reactors of the entities whose geometry an edit changed or that it
/// erased, looking only into the chunks it changed.
pub(crate) fn touched(old: &Store<Entity>, new: &Store<Entity>) -> BTreeSet<Handle> {
    let old_tokens: HashSet<ChunkToken> = old.chunk_tokens().into_iter().collect();
    let new_tokens: HashSet<ChunkToken> = new.chunk_tokens().into_iter().collect();
    let mut out = BTreeSet::new();
    for chunk in new.chunks() {
        if old_tokens.contains(&chunk.token()) {
            continue;
        }
        for e in chunk.items() {
            if let Some(b) = old.get(e.handle)
                && !Arc::ptr_eq(b, e)
                && b.kind != e.kind
            {
                out.extend(b.common.attached.reactors.iter().copied());
                out.extend(e.common.attached.reactors.iter().copied());
            }
        }
    }
    for chunk in old.chunks() {
        if new_tokens.contains(&chunk.token()) {
            continue;
        }
        for b in chunk.items() {
            if !new.contains(b.handle) {
                out.extend(b.common.attached.reactors.iter().copied());
            }
        }
    }
    out
}

/// A hatch with its loops found again from their sources; None when
/// nothing changes.
fn refit(hatch: &Hatch, store: &Store<Entity>, tables: &Tables) -> Option<Hatch> {
    let mut out = hatch.clone();
    let mut changed = false;
    let clip = store
        .bounds()
        .map(|b| b.inflate(b.size().max(1.0)))
        .unwrap_or_else(|| Rect::around([0.0, 0.0], 1.0));
    for (i, l) in hatch.loops.iter().enumerate() {
        if l.sources.is_empty() {
            continue;
        }
        if l.sources.iter().any(|h| !store.contains(*h)) {
            out.associative = false;
            return Some(out);
        }
        let curves = gather(store, tables, &l.sources, &clip, false);
        let graph = Graph::new(&curves);
        let faces = graph.faces();
        let around_point = l.flags & LOOP_EXTERNAL != 0 && l.flags & LOOP_DERIVED != 0;
        let pick = if around_point {
            bounded_face(&faces, &graph, l)
        } else {
            outside(&faces)
        };
        let Some(f) = pick else {
            out.associative = false;
            return Some(out);
        };
        let (edges, sources) = graph.edges(&faces[f]);
        let again = HatchLoop {
            flags: l.flags,
            boundary: Boundary::Edges { edges },
            sources,
        };
        if again != *l {
            out.loops[i] = again;
            changed = true;
        }
    }
    changed.then_some(out)
}

/// A loop's points.
fn ring_of_loop(l: &HatchLoop) -> Vec<P2> {
    chain_runs(
        loop_curves(&l.boundary)
            .iter()
            .map(|c| {
                let (t0, t1) = c.domain();
                c.sample(t0, t1)
            })
            .collect(),
    )
}

/// A point inside a ring: its centroid when that is inside.
fn inside_point(ring: &[P2]) -> Option<P2> {
    if ring.len() < 3 {
        return None;
    }
    let c = polygon_centroid(ring);
    polygon_contains(ring, c).then_some(c)
}

/// The bounded face a loop around a picked point is now: of those that
/// use every source of the loop, the one holding the old loop's inside,
/// else the largest.
fn bounded_face(faces: &[Face], graph: &Graph<'_>, l: &HatchLoop) -> Option<usize> {
    let old = inside_point(&ring_of_loop(l));
    let wanted: HashSet<Handle> = l.sources.iter().copied().collect();
    faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.area > 0.0)
        .map(|(i, f)| {
            let used: HashSet<Handle> = graph.edges(f).1.into_iter().collect();
            let all = u8::from(used == wanted);
            let holds = u8::from(old.is_some_and(|p| polygon_contains(&f.ring, p)));
            (i, (all, holds), f.area)
        })
        .max_by(|a, b| a.1.cmp(&b.1).then(a.2.total_cmp(&b.2)))
        .map(|(i, _, _)| i)
}

/// The outside of the curves (the largest, if they fall apart).
fn outside(faces: &[Face]) -> Option<usize> {
    faces
        .iter()
        .enumerate()
        .filter(|(_, f)| f.area < 0.0)
        .max_by(|a, b| a.1.area.abs().total_cmp(&b.1.area.abs()))
        .map(|(i, _)| i)
}
