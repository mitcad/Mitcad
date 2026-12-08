// SPDX-License-Identifier: MIT
//! The light bulbs of each component's Bodies, Sketches and Construction
//! folders (mitcad#2966). Each folder is one object per component, of a
//! class of its own ([`BLOB_HOLDER`] for the Bodies, [`SKETCH_NAME_ANCHOR`]
//! for the Sketches, [`CONSTRUCTION_FOLDER`] for the Construction folder),
//! all three subclasses of one folder class. After the root part each
//! keeps a part of its own, which holds the folder's light bulb (1 on, 0
//! off), then the part they share: `u8 0 | ref list (the folder's items) |
//! u32 n | n × (ref, u32) | ref component`. Most of them also list their
//! items before the light bulb; where they do, both lists must hold the
//! same items. By class version, the part before `u8 0 | ref list`:
//!
//! - Sketches 3: `u32 | u8 light bulb`;
//! - Sketches 4: `ref list | u32 | u8 light bulb | u8 1 | ref`;
//! - Construction 1: `u32 | u32 | u32 | u8 light bulb`;
//! - Construction 2 and 3: `ref list | 3 (version 2) or 4 (version 3) ×
//!   u32 | u8 light bulb | u8 1 | ref`;
//! - Bodies 4: `u8 0 | u32 | ref list | u8 light bulb | ref or u8 0 | ref
//!   | u8 | ref`.
//!
//! The blob holder objects of the same class as the Bodies folder (which
//! name a body blob, not a folder's items) do not read as folders. A
//! folder whose light bulb is off hides everything in it, whatever the
//! items' own light bulbs say. Settled against the API reference dumps and
//! the corpora (`core/import/docs/f3d-appearances.md`, *Folders' light
//! bulbs*). A folder laid out otherwise gives none, and so does a component
//! with two folders of one kind that disagree.

use std::collections::{BTreeSet, HashMap};

use super::classes::{BLOB_HOLDER, COMPONENT, CONSTRUCTION_FOLDER, SKETCH_NAME_ANCHOR};
use super::sketch::LightBulb;
use super::stream::{Object, Segment, u32_at};

/// A component's folder with a light bulb of its own.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FolderKind {
    Bodies,
    Sketches,
    Construction,
}

impl FolderKind {
    /// The class of the folder's objects.
    pub fn class(self) -> &'static str {
        match self {
            FolderKind::Bodies => BLOB_HOLDER,
            FolderKind::Sketches => SKETCH_NAME_ANCHOR,
            FolderKind::Construction => CONSTRUCTION_FOLDER,
        }
    }
}

/// The light bulb of each component's folder of `kind`, by the component's
/// object id (see the module's documentation). `raw` is the light bulb's
/// byte.
pub fn folder_light_bulbs(seg: &Segment, kind: FolderKind) -> HashMap<u64, LightBulb> {
    let mut out: HashMap<u64, LightBulb> = HashMap::new();
    let mut conflicting = Vec::new();
    for o in seg.objects_of(kind.class()) {
        let Some((component, bulb)) = folder_light_bulb(seg, o, kind) else {
            continue;
        };
        if let Some(seen) = out.get(&component)
            && seen.on != bulb.on
        {
            conflicting.push(component);
        }
        out.insert(component, bulb);
    }
    for component in conflicting {
        out.remove(&component);
    }
    out
}

/// Reads an object's data from a position on.
struct Reader<'a> {
    seg: &'a Segment,
    d: &'a [u8],
    p: usize,
}

impl Reader<'_> {
    fn u8(&mut self) -> Option<u8> {
        let v = *self.d.get(self.p)?;
        self.p += 1;
        Some(v)
    }

    fn expect(&mut self, value: u8) -> Option<()> {
        (self.u8()? == value).then_some(())
    }

    fn u32(&mut self) -> Option<u32> {
        let v = u32_at(self.d, self.p)?;
        self.p += 4;
        Some(v)
    }

    fn reference(&mut self) -> Option<u64> {
        let r = self.seg.ref_at(self.d, self.p)?;
        self.p = r.end;
        Some(r.id)
    }

    /// A reference, or `u8 0` for none.
    fn optional(&mut self) -> Option<Option<u64>> {
        if *self.d.get(self.p)? == 0 {
            self.p += 1;
            return Some(None);
        }
        self.reference().map(Some)
    }

    fn list(&mut self) -> Option<Vec<u64>> {
        let (ids, end) = self.seg.ref_list_at(self.d, self.p)?;
        self.p = end;
        Some(ids)
    }
}

/// One folder's component and light bulb, see [`folder_light_bulbs`].
fn folder_light_bulb(seg: &Segment, o: &Object, kind: FolderKind) -> Option<(u64, LightBulb)> {
    let data = seg.data(o);
    let d = &data[..seg.main_end(o).min(data.len())];
    let version = seg.version(o)?;
    let mut r = Reader {
        seg,
        d,
        p: seg.root_part(d)?.end,
    };
    let (at, first) = match (kind, version) {
        (FolderKind::Sketches, 3) => {
            r.u32()?;
            let at = r.p;
            r.u8()?;
            (at, None)
        }
        (FolderKind::Sketches, 4) => {
            let first = r.list()?;
            r.u32()?;
            let at = r.p;
            r.u8()?;
            r.expect(1)?;
            r.reference()?;
            (at, Some(first))
        }
        (FolderKind::Construction, 1) => {
            for _ in 0..3 {
                r.u32()?;
            }
            let at = r.p;
            r.u8()?;
            (at, None)
        }
        (FolderKind::Construction, 2 | 3) => {
            let first = r.list()?;
            for _ in 0..version + 1 {
                r.u32()?;
            }
            let at = r.p;
            r.u8()?;
            r.expect(1)?;
            r.reference()?;
            (at, Some(first))
        }
        (FolderKind::Bodies, 4) => {
            r.expect(0)?;
            r.u32()?;
            let first = r.list()?;
            let at = r.p;
            r.u8()?;
            r.optional()?;
            r.reference()?;
            r.u8()?;
            r.reference()?;
            (at, Some(first))
        }
        _ => return None,
    };
    r.expect(0)?;
    let items = r.list()?;
    if let Some(first) = first
        && first.iter().collect::<BTreeSet<_>>() != items.iter().collect::<BTreeSet<_>>()
    {
        return None;
    }
    let bulb = d[at];
    if bulb > 1 {
        return None;
    }
    let (_, component) = seg.refs_in(d, r.p, d.len()).into_iter().last()?;
    if seg.guid_of(component.id) != Some(COMPONENT) {
        return None;
    }
    Some((
        component.id,
        LightBulb {
            on: bulb == 1,
            raw: vec![bulb],
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::{BREP_REF, SKETCH, SKETCH_LINE};
    use crate::stream::{ClassRecord, MetaStream};

    fn reference(out: &mut Vec<u8>, id: u64) {
        out.push(1);
        out.extend(id.to_le_bytes());
        out.extend([0, 0]);
    }

    /// An object header `str8 tag | u64 id | str8 name` (empty name).
    fn object_header(out: &mut Vec<u8>, id: u64) {
        out.extend(3u32.to_le_bytes());
        out.extend(b"256");
        out.extend(id.to_le_bytes());
        out.extend(0u32.to_le_bytes());
    }

    /// The items 20 and 21 as a reference list.
    fn items(out: &mut Vec<u8>) {
        out.extend(2u32.to_le_bytes());
        reference(out, 20);
        reference(out, 21);
    }

    /// A segment of one component (id 30) with a folder (id 10) of `kind`
    /// and class `version` holding two items (ids 20, 21) whose light bulb
    /// byte is `bulb`; the folder's last reference goes to `last` (the
    /// component, or another object to break the layout). Id 40 is the
    /// object the folders refer to beside their items.
    fn folder_segment(kind: FolderKind, version: u32, bulb: u8, last: u64) -> Segment {
        let mut bulk = Vec::new();
        object_header(&mut bulk, 10);
        // The root part: no references, one attribute.
        bulk.extend([0, 1]);
        bulk.extend(1u32.to_le_bytes());
        for text in [&b"crv_tag_id_idx"[..], &b"IntrinsicMetaTypeuint64"[..]] {
            bulk.extend((text.len() as u32).to_le_bytes());
            bulk.extend(text);
        }
        bulk.extend(100u64.to_le_bytes());
        match (kind, version) {
            (FolderKind::Sketches, 3) => {
                bulk.extend(2u32.to_le_bytes());
                bulk.push(bulb);
            }
            (FolderKind::Construction, 1) => {
                for n in [0u32, 2, 0] {
                    bulk.extend(n.to_le_bytes());
                }
                bulk.push(bulb);
            }
            (FolderKind::Bodies, _) => {
                bulk.push(0);
                bulk.extend(20u32.to_le_bytes());
                items(&mut bulk);
                bulk.push(bulb);
                bulk.push(0); // no optional reference
                reference(&mut bulk, 40);
                bulk.push(1);
                reference(&mut bulk, 40);
            }
            _ => {
                items(&mut bulk);
                let counts = if kind == FolderKind::Sketches {
                    1
                } else {
                    version + 1
                };
                for _ in 0..counts {
                    bulk.extend(2u32.to_le_bytes());
                }
                bulk.extend([bulb, 1]);
                reference(&mut bulk, 40);
            }
        }
        bulk.push(0);
        items(&mut bulk);
        bulk.extend(2u32.to_le_bytes());
        for item in [20, 21] {
            reference(&mut bulk, item);
            bulk.extend(1u32.to_le_bytes());
        }
        reference(&mut bulk, last);
        let mut index = vec![(10, 0)];
        for id in [20, 21, 30, 40] {
            index.push((id, bulk.len() as u64));
            object_header(&mut bulk, id);
        }
        let class = |guid: &str, version: u32, ids: Vec<u64>| ClassRecord {
            guid: guid.to_owned(),
            parent: String::new(),
            version,
            module: String::new(),
            ids,
        };
        let meta = MetaStream {
            segment: "Design".to_owned(),
            h0: 0,
            guid: String::new(),
            magic: 0x0800_1d0e,
            version: vec![0],
            segment2: String::new(),
            module: String::new(),
            h1: [0, 0],
            classes: vec![
                class(kind.class(), version, vec![10]),
                class(SKETCH, 16, vec![20, 21]),
                class(COMPONENT, 15, vec![30]),
                class(SKETCH_LINE, 1, vec![40]),
            ],
            named_roots: Vec::new(),
            index,
            subchunks: Vec::new(),
            next_id: None,
            external: Vec::new(),
            feature_versions: Vec::new(),
            tail_ok: false,
        };
        Segment::new(meta, bulk)
    }

    const LAYOUTS: [(FolderKind, u32); 6] = [
        (FolderKind::Sketches, 3),
        (FolderKind::Sketches, 4),
        (FolderKind::Construction, 1),
        (FolderKind::Construction, 2),
        (FolderKind::Construction, 3),
        (FolderKind::Bodies, 4),
    ];

    /// Each folder's light bulb in each of its class versions, by its
    /// component (mitcad#2966); anything but 0 or 1, a folder that does not
    /// end with its component, or another class version gives none.
    #[test]
    fn reads_the_light_bulb_of_a_components_folders() {
        for (kind, version) in LAYOUTS {
            for bulb in [0u8, 1] {
                let seg = folder_segment(kind, version, bulb, 30);
                let bulbs = folder_light_bulbs(&seg, kind);
                assert_eq!(bulbs.len(), 1, "{kind:?} {version}");
                let read = &bulbs[&30];
                assert_eq!(read.on, bulb == 1, "{kind:?} {version}");
                assert_eq!(read.raw, [bulb]);
                // Another kind's class names no such folder.
                for other in [
                    FolderKind::Bodies,
                    FolderKind::Sketches,
                    FolderKind::Construction,
                ] {
                    if other != kind {
                        assert!(folder_light_bulbs(&seg, other).is_empty());
                    }
                }
            }
            let seg = folder_segment(kind, version, 2, 30);
            assert!(folder_light_bulbs(&seg, kind).is_empty(), "{kind:?}");
            let seg = folder_segment(kind, version, 0, 40);
            assert!(folder_light_bulbs(&seg, kind).is_empty(), "{kind:?}");
        }
        let seg = folder_segment(FolderKind::Sketches, 5, 0, 30);
        assert!(folder_light_bulbs(&seg, FolderKind::Sketches).is_empty());
    }

    /// A blob holder (the Bodies folder's class naming a body blob, not a
    /// list of items) reads as no folder.
    #[test]
    fn a_blob_holder_is_no_bodies_folder() {
        let mut bulk = Vec::new();
        object_header(&mut bulk, 10);
        bulk.extend([0, 0]);
        bulk.push(0);
        bulk.extend(0u32.to_le_bytes());
        bulk.extend(0u32.to_le_bytes());
        bulk.push(1);
        reference(&mut bulk, 40);
        bulk.extend([1, 0, 0, 0, 0, 0, 0]);
        reference(&mut bulk, 30);
        let index = vec![(10, 0), (30, bulk.len() as u64)];
        object_header(&mut bulk, 30);
        let class = |guid: &str, version: u32, ids: Vec<u64>| ClassRecord {
            guid: guid.to_owned(),
            parent: String::new(),
            version,
            module: String::new(),
            ids,
        };
        let mut index = index;
        index.push((40, bulk.len() as u64));
        object_header(&mut bulk, 40);
        let meta = MetaStream {
            segment: "Design".to_owned(),
            h0: 0,
            guid: String::new(),
            magic: 0x0800_1d0e,
            version: vec![0],
            segment2: String::new(),
            module: String::new(),
            h1: [0, 0],
            classes: vec![
                class(BLOB_HOLDER, 4, vec![10]),
                class(COMPONENT, 15, vec![30]),
                class(BREP_REF, 1, vec![40]),
            ],
            named_roots: Vec::new(),
            index,
            subchunks: Vec::new(),
            next_id: None,
            external: Vec::new(),
            feature_versions: Vec::new(),
            tail_ok: false,
        };
        let seg = Segment::new(meta, bulk);
        assert!(folder_light_bulbs(&seg, FolderKind::Bodies).is_empty());
    }
}
