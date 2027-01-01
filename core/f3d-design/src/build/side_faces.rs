// SPDX-License-Identifier: MIT
//! The names an extrusion or revolution gives its side faces, and the
//! history operations of the timeline's items (mitcad#3998) *(read from a
//! design of the private corpora that keeps no history: its revolution's
//! seven side faces against the profile curves its fillets' stored edge
//! curves lie between, and the operations its fillets' faces name against
//! the items that made those faces)*.
//!
//! The names in the body blobs and in the inputs' recipes give a face by
//! the tag its operation chose and that operation's number (`tag 6, ops
//! [301]`, [`mitcad_f3d_names`]). Where no history state holds the body (a
//! design kept without ASM history), these two records tell which face of
//! which item the name is.
//!
//! An item's health object ([`HEALTH`], the last one its main part refers
//! to) lists, after its root part, the names its operation gave:
//!
//! ```text
//! u32 n | n × (ref entry | u64 tag) | u64 next tag
//! ```
//!
//! An extrusion's or revolution's side face is an entry of class
//! [`SIDE_FACE_ENTRY`] whose reference of class [`SIDE_FACE_KEY`] names the
//! profile curve the face was swept from; after that object's root part:
//!
//! ```text
//! u32 1 | u32 0 | u32 1 | u32 tag (2 or 3) | u64 crv_primary_id | u64 crv_secondary_id | ...
//! ```
//!
//! the ids a profile loop's record names the curve with
//! ([`super::profiles`]); the curves at the face's ends follow. (A face
//! swept from several curves has another value than 1 in the third word;
//! it is left out.)
//!
//! An extrusion of a body's face has no sketch to name a curve of (W-301).
//! Its list gives each edge of the face a tag first, by an entry that refers
//! to an edge's recipe ([`recipe`]: the names of the faces along it), and a
//! side face's key names the edge by that tag, the secondary id 0. After the
//! ids follow the edges at the face's ends:
//!
//! ```text
//! u32 1 | u32 1 | u32 1 | u64 0 | 2 × (u32 1 | u64 tag)
//! ```
//!
//! Two faces can be swept from pieces of one edge (a recipe names the faces
//! along it, which meet twice): the edges at their ends tell which is which.
//!
//! The faces at an extrusion's ends have no entry: 1 is the one where it
//! starts, 2 the one where it ends; with two sides or a symmetric extent 1 is
//! where side two ends and 2 where side one does (the importer's `end_role`
//! has where that was checked).
//!
//! A feature manager's operation table ([`OPERATION_TABLE`]) numbers the
//! operations of the items of its component as those names give them:
//!
//! ```text
//! u32 n | n × (u64 item | u32 k | k × u64 operation)
//!       | u32 m | m × (u64 operation | u64 item)
//! ```
//!
//! the second list the first one's pairs again, by operation (an
//! extrusion can have two operations; a deleted item's numbers are not
//! used again).

use std::collections::HashMap;

use serde_json::{Value, json};

use super::super::classes::*;
use super::super::ir::EntityName;
use super::super::recipe;
use super::super::stream::{Segment, u32_at, u64_at};
use super::{Builder, inputs_of, source_sketch};

/// A face name entry of a health object for a side face.
pub(crate) const SIDE_FACE_ENTRY: &str = "335CC7BD-BBE5-40AA-9E8C-5EC99D427A3A";
/// The profile curve of a side face ([`SIDE_FACE_ENTRY`]).
pub(crate) const SIDE_FACE_KEY: &str = "2DEE34BE-FA70-4D54-979C-164D86FDA786";
/// A feature manager's table of its items' operations.
pub(crate) const OPERATION_TABLE: &str = "5D89B935-3F04-4CAB-81F5-E7B309E7E13F";

/// The most entries read per list (far above the corpora's).
const MAX_ENTRIES: u32 = 100_000;
/// The most operations of one item.
const MAX_OPERATIONS: u32 = 1000;

/// The operations of each item an operation table's data `d[start..end]`
/// lists (by the item's object id); `None` unless both lists read and the
/// second gives the first one's pairs, each once.
pub(crate) fn parse_operation_table(
    d: &[u8],
    start: usize,
    end: usize,
) -> Option<Vec<(u64, Vec<i64>)>> {
    let end = end.min(d.len());
    let mut p = start;
    let mut word = |width: usize| -> Option<u64> {
        if p + width > end {
            return None;
        }
        let v = match width {
            4 => u64::from(u32_at(d, p)?),
            _ => u64_at(d, p)?,
        };
        p += width;
        Some(v)
    };
    let n = word(4).filter(|&n| n <= u64::from(MAX_ENTRIES))?;
    let mut items: Vec<(u64, Vec<i64>)> = Vec::new();
    for _ in 0..n {
        let item = word(8)?;
        let k = word(4).filter(|&k| k <= u64::from(MAX_OPERATIONS))?;
        let ops = (0..k)
            .map(|_| word(8).and_then(|op| i64::try_from(op).ok()))
            .collect::<Option<Vec<i64>>>()?;
        items.push((item, ops));
    }
    let m = word(4).filter(|&m| m <= u64::from(MAX_ENTRIES))?;
    let pairs: usize = items.iter().map(|(_, ops)| ops.len()).sum();
    if m as usize != pairs {
        return None;
    }
    let mut seen: Vec<i64> = Vec::with_capacity(pairs);
    for _ in 0..m {
        let op = i64::try_from(word(8)?).ok()?;
        let item = word(8)?;
        if seen.contains(&op) || !items.iter().any(|(i, ops)| *i == item && ops.contains(&op)) {
            return None;
        }
        seen.push(op);
    }
    Some(items)
}

/// The profile curve's ids of a side face's key object, from its data
/// `d` after its root part (`start`): the record's tag and the curve's
/// primary and secondary ids. `None` for another layout or a face of
/// several curves.
pub(crate) fn parse_side_face_key(d: &[u8], start: usize) -> Option<(u32, u64, u64)> {
    if u32_at(d, start)? != 1 || u32_at(d, start + 4)? != 0 || u32_at(d, start + 8)? != 1 {
        return None;
    }
    let tag = u32_at(d, start + 12).filter(|t| matches!(t, 2 | 3))?;
    Some((tag, u64_at(d, start + 16)?, u64_at(d, start + 24)?))
}

/// The curves at the two ends of a side face's profile curve, from its key
/// object's data after its root part (`start`), as the names of an
/// extrusion of a body's face give them: the tags of two of the face's
/// edges. `None` for another layout.
fn parse_side_face_ends(d: &[u8], start: usize) -> Option<[u64; 2]> {
    let p = start + 32;
    let ones = [p, p + 4, p + 8, p + 20, p + 32];
    if ones.iter().any(|&at| u32_at(d, at) != Some(1)) || u64_at(d, p + 12)? != 0 {
        return None;
    }
    Some([u64_at(d, p + 24)?, u64_at(d, p + 36)?])
}

/// The two faces along the edge a recipe names, each by its names: its
/// first two entities, after the edge itself where that comes first (a
/// negative tag, [`recipe`]).
fn faces_along(entities: Vec<Vec<EntityName>>) -> Option<[Vec<EntityName>; 2]> {
    let mut faces = entities
        .into_iter()
        .skip_while(|names| names.first().is_some_and(|n| n.tag.starts_with('-')));
    Some([faces.next()?, faces.next()?])
}

/// The entries of a health object: each entry's object and the tag it
/// names (`None` unless the list reads).
fn health_entries(seg: &Segment, health: u64) -> Option<Vec<(u64, u64)>> {
    let o = seg.object(health)?;
    let d = seg.data(o);
    let end = seg.main_end(o).min(d.len());
    let mut p = seg.root_part(d)?.end;
    let n = u32_at(d, p).filter(|&n| n <= MAX_ENTRIES)?;
    p += 4;
    let mut out = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let r = seg.ref_at(d, p)?;
        let tag = u64_at(d, r.end)?;
        p = r.end + 8;
        if p > end {
            return None;
        }
        out.push((r.id, tag));
    }
    Some(out)
}

/// The operations of every item that an operation table lists, by the
/// item's object id. An item that two tables list differently is left
/// out.
pub(crate) fn operations(seg: &Segment) -> HashMap<u64, Vec<i64>> {
    let mut out: HashMap<u64, Option<Vec<i64>>> = HashMap::new();
    for o in seg.objects_of(OPERATION_TABLE) {
        let d = seg.data(o);
        let Some(root) = seg.root_part(d) else {
            continue;
        };
        let Some(items) = parse_operation_table(d, root.end, seg.main_end(o)) else {
            continue;
        };
        for (item, ops) in items {
            match out.get(&item) {
                Some(Some(known)) if *known != ops => {
                    out.insert(item, None);
                }
                Some(_) => {}
                None => {
                    out.insert(item, Some(ops));
                }
            }
        }
    }
    out.into_iter()
        .filter_map(|(item, ops)| Some((item, ops?)))
        .collect()
}

impl Builder<'_> {
    /// The side faces an extrusion's or revolution's operation named
    /// (`_f3d_side_faces`): each face's `tag` (as the names give it) and
    /// the sketch-local `id` of the profile curve it was swept from, with
    /// its sketch's `sketch_timeline_index`; without a profile sketch, the
    /// edge of a body's face it was swept from
    /// ([`Builder::sides_of_faces`]). Faces whose curve is not in exactly
    /// one of the item's profile sketches are left out; `None` when no face
    /// is left.
    pub(super) fn side_faces(&self, fid: u64) -> Option<Value> {
        let seg = self.seg;
        let o = seg.object(fid)?;
        let health = seg
            .refs_in(seg.data(o), 0, seg.main_end(o))
            .into_iter()
            .rev()
            .find(|(_, r)| seg.guid_of(r.id) == Some(HEALTH))
            .map(|(_, r)| r.id)?;
        let entries = health_entries(seg, health)?;
        let mut sketches: Vec<u64> = Vec::new();
        for src in inputs_of(seg, fid, PROFILE_SOURCE) {
            if let Some(s) = source_sketch(seg, src)
                && !sketches.contains(&s)
            {
                sketches.push(s);
            }
        }
        if sketches.is_empty() {
            return self.sides_of_faces(&entries);
        }
        let mut out = Vec::new();
        for (entry, tag) in entries {
            let Some((_, primary, secondary)) = self
                .side_face_key(entry)
                .and_then(|(kd, start)| parse_side_face_key(kd, start))
            else {
                continue;
            };
            let found: Vec<(u64, &str)> = sketches
                .iter()
                .filter_map(|&s| {
                    let entity = self.tags.curve(s, primary, secondary)?;
                    let (_, id) = self.local_ids.get(&entity)?;
                    Some((s, id.as_str()))
                })
                .collect();
            let [(sketch, id)] = found[..] else {
                continue;
            };
            let f = self.feat_of_sk.get(&sketch).copied();
            out.push(json!({"tag": tag.to_string(), "id": id,
                            "sketch_timeline_index": self.pos(f)}));
        }
        (!out.is_empty()).then_some(Value::Array(out))
    }

    /// The side faces an extrusion of bodies' faces named (W-301), from its
    /// health object's `entries`: each face's `tag`, the `edge` of the
    /// profile's face it was swept from (the names of the two faces along
    /// it) and, where the record gives them, the edges at that edge's `ends`
    /// in the same way, which tell pieces of one edge apart. An entry whose
    /// recipe is an edge's gives that edge a tag, and a side face's key names
    /// the edge by it in place of a sketch curve's id.
    fn sides_of_faces(&self, entries: &[(u64, u64)]) -> Option<Value> {
        let seg = self.seg;
        let edges: HashMap<u64, [Vec<EntityName>; 2]> = entries
            .iter()
            .filter_map(|&(entry, tag)| {
                let recipe = recipe::of_input(seg, entry).filter(|r| r.kind == "edge")?;
                Some((tag, faces_along(recipe.entities)?))
            })
            .collect();
        let mut out = Vec::new();
        for &(entry, tag) in entries {
            let Some((kd, start)) = self.side_face_key(entry) else {
                continue;
            };
            let Some((_, edge, 0)) = parse_side_face_key(kd, start) else {
                continue;
            };
            let Some(edge) = edges.get(&edge) else {
                continue;
            };
            let mut side = json!({"tag": tag.to_string(), "edge": edge});
            if let Some([a, b]) = parse_side_face_ends(kd, start)
                && let (Some(a), Some(b)) = (edges.get(&a), edges.get(&b))
            {
                side["ends"] = json!([a, b]);
            }
            out.push(side);
        }
        (!out.is_empty()).then_some(Value::Array(out))
    }

    /// The key object's data of a health object's entry for a side face, and
    /// where they go on after the root part.
    fn side_face_key(&self, entry: u64) -> Option<(&[u8], usize)> {
        let seg = self.seg;
        if seg.guid_of(entry) != Some(SIDE_FACE_ENTRY) {
            return None;
        }
        let key = inputs_of(seg, entry, SIDE_FACE_KEY).first().copied()?;
        let kd = seg.data(seg.object(key)?);
        Some((kd, seg.root_part(kd)?.end))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u32s(v: u32) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    fn u64s(v: u64) -> Vec<u8> {
        v.to_le_bytes().to_vec()
    }

    /// A table of three items: a sketch (one operation), a revolution
    /// (one) and an extrusion (two), then the pairs again by operation.
    fn table(second: &[(u64, u64)]) -> Vec<u8> {
        let mut d = vec![0xAA, 0xBB];
        d.extend(u32s(3));
        for (item, ops) in [
            (205u64, vec![300u64]),
            (472, vec![301]),
            (743, vec![307, 308]),
        ] {
            d.extend(u64s(item));
            d.extend(u32s(ops.len() as u32));
            for op in ops {
                d.extend(u64s(op));
            }
        }
        d.extend(u32s(second.len() as u32));
        for (op, item) in second {
            d.extend(u64s(*op));
            d.extend(u64s(*item));
        }
        d
    }

    #[test]
    fn an_operation_table_gives_each_items_operations() {
        let pairs = [(300, 205), (301, 472), (307, 743), (308, 743)];
        let d = table(&pairs);
        assert_eq!(
            parse_operation_table(&d, 2, d.len()),
            Some(vec![
                (205, vec![300]),
                (472, vec![301]),
                (743, vec![307, 308])
            ])
        );
        // The second list in another order reads the same.
        let d = table(&[(308, 743), (300, 205), (307, 743), (301, 472)]);
        assert!(parse_operation_table(&d, 2, d.len()).is_some());
    }

    #[test]
    fn an_operation_table_whose_lists_disagree_is_not_read() {
        // A pair the first list does not have, one missing, one twice,
        // and a table cut short.
        for pairs in [
            vec![(300, 205), (301, 743), (307, 743), (308, 743)],
            vec![(300, 205), (301, 472), (307, 743)],
            vec![(300, 205), (301, 472), (307, 743), (307, 743)],
        ] {
            let d = table(&pairs);
            assert_eq!(parse_operation_table(&d, 2, d.len()), None, "{pairs:?}");
        }
        let d = table(&[(300, 205), (301, 472), (307, 743), (308, 743)]);
        assert_eq!(parse_operation_table(&d, 2, d.len() - 1), None);
    }

    #[test]
    fn a_side_face_key_names_its_profile_curve() {
        let key = |kind: u32, tag: u32| {
            let mut d = vec![0u8; 5];
            for w in [1, 0, kind, tag] {
                d.extend(u32s(w));
            }
            d.extend(u64s(109));
            d.extend(u64s(0));
            // (The curves at the face's ends follow.)
            d.extend(u32s(1));
            d
        };
        assert_eq!(parse_side_face_key(&key(1, 3), 5), Some((3, 109, 0)));
        assert_eq!(parse_side_face_key(&key(1, 2), 5), Some((2, 109, 0)));
        // A face of several curves, another record tag, too short.
        assert_eq!(parse_side_face_key(&key(3, 3), 5), None);
        assert_eq!(parse_side_face_key(&key(1, 7), 5), None);
        assert_eq!(parse_side_face_key(&key(1, 3)[..30], 5), None);
    }

    /// An extrusion of a body's face (W-301): two of its sides are swept
    /// from pieces of one edge, which only the edges at their ends tell
    /// apart.
    #[test]
    fn a_side_face_key_names_the_edges_at_its_ends() {
        let mut d = vec![0u8; 5];
        for w in [1, 0, 1, 3] {
            d.extend(u32s(w));
        }
        d.extend(u64s(5));
        d.extend(u64s(0));
        for w in [1, 1, 1] {
            d.extend(u32s(w));
        }
        d.extend(u64s(0));
        for end in [9, 8] {
            d.extend(u32s(1));
            d.extend(u64s(end));
        }
        assert_eq!(parse_side_face_key(&d, 5), Some((3, 5, 0)));
        assert_eq!(parse_side_face_ends(&d, 5), Some([9, 8]));
        // Cut short, and with two curves at an end.
        assert_eq!(parse_side_face_ends(&d[..d.len() - 1], 5), None);
        d[5 + 32 + 20] = 2;
        assert_eq!(parse_side_face_ends(&d, 5), None);
    }

    #[test]
    fn an_edges_faces_follow_the_edge_itself() {
        let names = |tag: &str| {
            vec![EntityName {
                tag: tag.to_owned(),
                kind: 0,
                ops: vec![317],
            }]
        };
        let faces = Some([names("2"), names("4")]);
        assert_eq!(faces_along(vec![names("2"), names("4"), names("9")]), faces);
        assert_eq!(
            faces_along(vec![names("-376"), names("2"), names("4")]),
            faces
        );
        assert_eq!(faces_along(vec![names("-376"), names("2")]), None);
    }
}
