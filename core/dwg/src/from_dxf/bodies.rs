// SPDX-License-Identifier: MIT
//! The 3D entities of the file a drawing came from, back in it as they
//! were stored ([`crate::bodies`], mitcad#6601): each one's bytes under its
//! handle, in its block's list at its place, its body in the data storage
//! from R2013 on. Only its frame may change, as every stored object's does:
//! the entities R2000 links it to, and the names of reactors that are gone
//! ([`super::belongings`]).
//!
//! What cannot go back so is left out, counted and said: an entity in a
//! file of another version, one whose body was not in the data storage,
//! one whose block the drawing no longer has, one whose bytes or class do
//! not read, and one that needs an object the file does not have (its
//! layer, its material). A mesh goes with its vertices or not at all, and
//! what an entity left out owns (its extension dictionary) goes with it.

use std::collections::{BTreeMap, HashMap, HashSet};

use crate::bodies::{Bodies, Body};

use super::{Cx, Doc, DwgError, Place, Rec, Stored};

/// Why a 3D entity is left out.
const ANOTHER_VERSION: &str = "a 3D entity goes back only into a file of the version it is of";
const NOT_READ: &str = "it could not be read from the file";
const WITHOUT_BODY: &str = "its body is not in the file's data storage";
const WITHOUT_BLOCK: &str = "the block it is in is not in the drawing";
const WITHOUT_CLASS: &str = "its class is not in the drawing";
const WITHOUT_NEEDS: &str = "an object it needs is not in the file";

/// A 3D entity to write, or a mesh's vertex or end: its handle and, for an
/// entity of a block, its place there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Placed {
    handle: u64,
    place: Option<Place>,
}

/// Counts what is left out, with why (said once per kind).
fn leave(cx: &mut Cx, kind: &str, n: usize, why: &str) {
    *cx.bodies_left_out.entry(kind.to_string()).or_default() += n;
    let said = format!("{kind} left out: {why}");
    if !cx.warnings.contains(&said) {
        cx.warnings.push(said);
    }
}

/// An entity's bytes for the file, linked to those around it at `place`.
fn bytes_of(cx: &Cx, body: &Body, handle: u64, place: Option<Place>) -> Result<Vec<u8>, DwgError> {
    let rec = Rec {
        kind: body.kind.clone(),
        handle,
        ..Rec::default()
    };
    let stored = Stored {
        version: Some(cx.v),
        type_code: body.type_code,
        handle_bits: body.handle_bits,
        bytes: body.bytes.clone(),
    };
    cx.stored_bytes(&rec, &stored, handle, place)
}

/// Why an entity, or a part of a mesh, cannot go back unchanged; None when
/// it can.
fn hindrance(cx: &Cx, body: &Body, handle: u64) -> Option<&'static str> {
    if !body.whole {
        return Some(WITHOUT_BODY);
    }
    if body.type_code >= 500 && cx.type_code(&body.kind).is_none() {
        return Some(WITHOUT_CLASS);
    }
    let place = body.part_of.is_none().then(Place::default);
    bytes_of(cx, body, handle, place).err().map(|_| NOT_READ)
}

/// Puts the 3D entities that go back into their blocks' lists, each after
/// the one it was after, and says which they are; the others are left out,
/// those of `without` for want of an object they need.
pub(super) fn plan(cx: &mut Cx, doc: &Doc, bodies: &Bodies, without: &HashSet<u64>) -> Vec<Placed> {
    for (kind, n) in &bodies.unreadable {
        leave(cx, kind, *n, NOT_READ);
    }
    let owners: HashMap<u64, u64> = doc.carried.iter().map(|r| (r.handle, r.owner)).collect();
    // A record without its bytes.
    for rec in &doc.carried {
        if !bodies.entities.contains_key(&rec.handle) {
            leave(cx, rec.g().text(1).trim(), 1, NOT_READ);
        }
    }
    let mut parts: HashMap<u64, Vec<u64>> = HashMap::new();
    for (h, body) in &bodies.entities {
        if let Some(mesh) = body.part_of {
            parts.entry(mesh).or_default().push(*h);
        }
    }
    let mut goes: BTreeMap<u64, u64> = BTreeMap::new();
    for (h, body) in &bodies.entities {
        if body.part_of.is_some() {
            continue;
        }
        let owner = owners.get(h).filter(|o| cx.block_of.contains_key(*o));
        let part_hindrance = || {
            let of_it = parts.get(h).into_iter().flatten();
            of_it
                .filter_map(|p| Some((p, bodies.entities.get(p)?)))
                .find_map(|(p, part)| hindrance(cx, part, *p))
        };
        let why = if bodies.version != Some(cx.v) {
            Some(ANOTHER_VERSION)
        } else if owner.is_none() {
            Some(WITHOUT_BLOCK)
        } else if without.contains(h) {
            Some(WITHOUT_NEEDS)
        } else {
            hindrance(cx, body, *h).or_else(part_hindrance)
        };
        match (why, owner) {
            (None, Some(owner)) => {
                goes.insert(*h, *owner);
            }
            (why, _) => leave(cx, body.counted_as(), 1, why.unwrap_or(WITHOUT_BLOCK)),
        }
    }
    // Each block's entities with its 3D ones among them.
    let mut of_block: BTreeMap<u64, Vec<(u64, u64)>> = BTreeMap::new();
    for (h, owner) in &goes {
        // After the nearest entity before it that is in the file.
        let mut after = bodies.entities[h].after;
        while !goes.contains_key(&after)
            && let Some(left_out) = bodies.entities.get(&after)
        {
            after = left_out.after;
        }
        of_block.entry(*owner).or_default().push((*h, after));
    }
    let mut out = Vec::new();
    for (owner, added) in of_block {
        let list = cx.owned.entry(owner).or_default();
        *list = with_added(list, &added);
        let at: HashMap<u64, usize> = list.iter().enumerate().map(|(k, h)| (*h, k)).collect();
        for (h, _) in &added {
            let k = at[h];
            let place = Place {
                mode: 0,
                owner,
                prev: k.checked_sub(1).map_or(0, |k| list[k]),
                next: list.get(k + 1).copied().unwrap_or(0),
            };
            out.push(Placed {
                handle: *h,
                place: Some(place),
            });
            out.extend(parts.get(h).into_iter().flatten().map(|p| Placed {
                handle: *p,
                place: None,
            }));
        }
    }
    out
}

/// A block's list with entities added, each (its handle, the one it was
/// after: 0 for none) there again; those whose neighbour is gone at the
/// end.
fn with_added(list: &[u64], added: &[(u64, u64)]) -> Vec<u64> {
    let mut following: HashMap<u64, Vec<u64>> = HashMap::new();
    for (h, after) in added {
        following.entry(*after).or_default().push(*h);
    }
    let mut out = Vec::with_capacity(list.len() + added.len());
    let mut take = |from: u64, out: &mut Vec<u64>| {
        let mut next = following.remove(&from).unwrap_or_default();
        next.reverse();
        while let Some(h) = next.pop() {
            out.push(h);
            let mut after = following.remove(&h).unwrap_or_default();
            after.reverse();
            next.extend(after);
        }
    };
    take(0, &mut out);
    for h in list {
        out.push(*h);
        take(*h, &mut out);
    }
    // A neighbour that is gone: at the end, with what came after it.
    let there: HashSet<u64> = added.iter().map(|(h, _)| *h).collect();
    for (_, after) in added {
        if !there.contains(after) {
            take(*after, &mut out);
        }
    }
    out
}

/// Writes the 3D entities [`plan`] placed: their bytes, and their bodies
/// into the data storage.
pub(super) fn write(cx: &mut Cx, bodies: &Bodies, placed: &[Placed]) {
    for p in placed {
        let Some(body) = bodies.entities.get(&p.handle) else {
            continue;
        };
        // They read: the plan has only such.
        if let Ok(bytes) = bytes_of(cx, body, p.handle, p.place) {
            cx.out.insert(p.handle, bytes);
            if let Some(storage) = &body.storage {
                cx.bodies_out.insert(p.handle, storage.clone());
            }
        }
    }
}

/// The 3D entities written that need an object the file does not have (a
/// mesh when a part of it does).
pub(super) fn unfounded(cx: &Cx, bodies: &Bodies, placed: &[Placed]) -> Vec<u64> {
    placed
        .iter()
        .filter_map(|p| Some((p.handle, bodies.entities.get(&p.handle)?)))
        .filter(|(_, body)| body.needs.iter().any(|h| !cx.out.contains_key(h)))
        .map(|(h, body)| body.part_of.unwrap_or(h))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Each entity comes back after the one it was after, a run of them in
    /// its order, the first of the block first; those whose neighbour is
    /// gone come last.
    #[test]
    fn the_added_entities_keep_their_places() {
        let added = [(10, 0), (20, 2), (21, 20), (30, 99), (31, 30)];
        assert_eq!(
            with_added(&[1, 2, 3], &added),
            [10, 1, 2, 20, 21, 3, 30, 31]
        );
        assert_eq!(with_added(&[], &[(7, 5)]), [7]);
        assert_eq!(with_added(&[1, 2], &[]), [1, 2]);
    }
}
