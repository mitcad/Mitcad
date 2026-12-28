// SPDX-License-Identifier: MIT
//! What a file has only because of something it does not have
//! (mitcad#6524). A version leaves entities and objects out ([`super`]),
//! and a drawing's groups may lack an owner themselves (the drafting
//! crate gives no multileader to a version whose files have none). After
//! everything is written, [`settle`] looks at what the file has:
//!
//! - an object whose owner is not in the file is left out and counted,
//!   with all it owns: an extension dictionary and the dictionaries and
//!   records under it, a table's fields and their children (what a 3D
//!   entity left out owns goes uncounted: the entity is, mitcad#6601);
//! - unless something else in the file names it: as an entry of its
//!   dictionary, as its extension dictionary, as a part of it or by a hard
//!   pointer (the format's references that keep an object; reactors and a
//!   field list's soft pointers do not). Then it stays, with what it owns,
//!   and what names it is its owner: a dictionary first;
//! - a dictionary, a group and a field list are written again without the
//!   objects the file does not have, a dictionary's default as none;
//! - so are the hatches, leaders, viewports, images and fields that name
//!   one in their own data (mitcad#6533): a hatch's boundary objects and a
//!   viewport's frozen layers are counted without it, the others are none
//!   (a field's code names its children and objects by their place in its
//!   lists, so the lists keep their length);
//! - and (mitcad#6535) tables, multileaders and their styles, annotative
//!   context data and multilines, and the materials and plot styles of
//!   layers and of every entity (a block's own, attributes, vertices and
//!   their ends too): none, a multiline the style of its name;
//! - and (mitcad#6548) dimension styles, named coordinate systems, block
//!   records, line types, views, the viewport table's entries and layouts:
//!   none, a dimension style the standard text style, the model's layout
//!   the active viewport table entry, as when none is given (the header
//!   looks at the file's objects itself);
//! - and (mitcad#6551) named page setups, their visual style as none, and
//!   extended records: a handle of their data is none too, in its place, as
//!   an application reads its data in order. DXF 320 to 329 stay as the
//!   drawing has them ([`names_in_groups`]);
//! - every object's reactors and extension dictionary are those the file
//!   has, also of one kept as stored, the rest of its bits as they were;
//!   so are the handles in its extended data (mitcad#6551: DXF 1005, and
//!   1003's layer), none for a missing one, and a run of an application
//!   the file does not have goes.
//!
//! A drawing whose file has everything its objects name is written as it
//! was before.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet, VecDeque};

use crate::bits::{BitReader, BitWriter, modular_char, modular_short};
use crate::classes::Class;
use crate::to_dxf::frame::{self, Obj};
use crate::{DwgError, Version};

use super::proxy::copy;
use super::{
    Block, Cx, Doc, Ent, Rec, Stored, TABLES, context, entities, hex_handle, objects,
    stored_object, tables,
};

/// Why an object without its owner is left out.
pub(super) const WITHOUT_OWNER: &str = "what it belongs to is not in the file";

/// The code of a soft pointer: it does not keep what it names.
const SOFT_POINTER: u8 = 4;

/// What an object's common data names (0 for none).
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Common {
    pub owner: u64,
    pub reactors: Vec<u64>,
    pub xdic: u64,
}

/// Reads an object's common data; its own data and handles are next.
pub(super) fn common_of(o: &mut Obj) -> Result<Common, DwgError> {
    Ok(if o.entity {
        let c = frame::entity_common(o)?;
        Common {
            owner: c.owner,
            reactors: c.reactors,
            xdic: c.xdic.unwrap_or(0),
        }
    } else {
        let c = frame::object_common(o)?;
        Common {
            owner: c.owner,
            reactors: c.reactors,
            xdic: c.xdic.unwrap_or(0),
        }
    })
}

/// Leaves out what only a missing owner had, and takes the names of what
/// the file does not have out of what it has.
pub(super) fn settle(cx: &mut Cx, doc: &Doc) {
    let handles: Vec<u64> = doc
        .objects
        .iter()
        .enumerate()
        .map(|(k, o)| cx.object_handle(o, k))
        .collect();
    // What each object's extended data names: writing it again below names
    // the same.
    let mut extended: HashMap<u64, Vec<u64>> = HashMap::new();
    let commons: BTreeMap<u64, Common> = cx
        .out
        .iter()
        .filter_map(|(h, bytes)| {
            let mut o = frame::read(bytes, 0, cx.v, &cx.classes).ok()?;
            let common = common_of(&mut o).ok()?;
            if !o.eed.is_empty() {
                extended.insert(*h, extended_names(&o.eed, cx.v));
            }
            Some((*h, common))
        })
        .collect();
    let owners = leave_owned(cx, doc, &handles, &commons);
    write_again(cx, doc, &handles);
    let mut changed: Vec<(u64, Vec<u8>)> = Vec::new();
    for (h, c) in &commons {
        let Some(bytes) = cx.out.get(h) else {
            continue;
        };
        let there = |x: u64| x == 0 || cx.out.contains_key(&x);
        let owner = owners.get(h).copied().unwrap_or(c.owner);
        let names = extended.get(h).map_or(&[][..], Vec::as_slice);
        if owner == c.owner && there(c.xdic) && c.reactors.iter().chain(names).all(|r| there(*r)) {
            continue;
        }
        let want = Common {
            owner,
            reactors: c.reactors.iter().copied().filter(|r| there(*r)).collect(),
            xdic: if there(c.xdic) { c.xdic } else { 0 },
        };
        // Its common data was read above, the rest is copied: it reads.
        if let Ok(bytes) = with_common(bytes, cx.v, &cx.classes, &want, there) {
            changed.push((*h, bytes));
        }
    }
    cx.out.extend(changed);
}

/// Leaves out the objects whose owner is not in the file, with all they
/// own, but those something else in the file names; gives the new owners
/// of these.
fn leave_owned(
    cx: &mut Cx,
    doc: &Doc,
    handles: &[u64],
    commons: &BTreeMap<u64, Common>,
) -> HashMap<u64, u64> {
    let mut owned: HashMap<u64, Vec<u64>> = HashMap::new();
    let mut next: Vec<u64> = Vec::new();
    for h in handles {
        let owner = commons.get(h).map_or(0, |c| c.owner);
        if owner == 0 {
            continue;
        }
        owned.entry(owner).or_default().push(*h);
        if !cx.out.contains_key(&owner) {
            next.push(*h);
        }
    }
    let mut without: BTreeSet<u64> = BTreeSet::new();
    while let Some(h) = next.pop() {
        if without.insert(h) {
            next.extend(owned.get(&h).into_iter().flatten());
        }
    }
    if without.is_empty() {
        return HashMap::new();
    }
    // From what stays, each object it names stays too, with what that owns.
    let written = || handles.iter().copied().zip(&doc.objects);
    let records: HashMap<u64, Vec<u64>> = written()
        .filter(|(_, o)| o.kind == "XRECORD")
        .map(|(h, o)| (h, named_in_data(o)))
        .collect();
    let dictionaries: Vec<u64> = written()
        .filter(|(h, o)| is_dictionary(o) && cx.out.contains_key(h))
        .map(|(h, _)| h)
        .collect();
    let first: HashSet<u64> = dictionaries.iter().copied().collect();
    let mut queue: VecDeque<u64> = dictionaries
        .into_iter()
        .chain(cx.out.keys().copied().filter(|h| !first.contains(h)))
        .filter(|h| !without.contains(h))
        .collect();
    let mut named_by: BTreeMap<u64, u64> = BTreeMap::new();
    while let Some(h) = queue.pop_front() {
        let mut names = names_of(cx, h);
        names.extend(records.get(&h).into_iter().flatten());
        for name in names {
            if !without.contains(&name) {
                continue;
            }
            named_by.insert(name, h);
            let mut stays = vec![name];
            while let Some(s) = stays.pop() {
                if without.remove(&s) {
                    queue.push_back(s);
                    stays.extend(owned.get(&s).into_iter().flatten());
                }
            }
        }
    }
    // What a 3D entity left out owns went with it: the entity is counted
    // ([`super::bodies`], mitcad#6601), as the save asks about that alone.
    let mut with_3d: HashSet<u64> = HashSet::new();
    let carried = doc.carried.iter().map(|r| r.handle);
    let mut below: Vec<u64> = carried.filter(|h| !cx.out.contains_key(h)).collect();
    while let Some(h) = below.pop() {
        for x in owned.get(&h).into_iter().flatten() {
            if with_3d.insert(*x) {
                below.push(*x);
            }
        }
    }
    for (h, o) in written() {
        if without.contains(&h) && cx.out.remove(&h).is_some() && !with_3d.contains(&h) {
            cx.leave(&o.kind, WITHOUT_OWNER);
        }
    }
    // Its owner may have stayed after all.
    named_by
        .into_iter()
        .filter(|(h, _)| {
            commons
                .get(h)
                .is_some_and(|c| !cx.out.contains_key(&c.owner))
        })
        .collect()
}

fn is_dictionary(rec: &Rec) -> bool {
    matches!(rec.kind.as_str(), "DICTIONARY" | "ACDBDICTIONARYWDFLT")
}

/// The objects an object of the file keeps: its extension dictionary and
/// its own handles but the soft pointers.
fn names_of(cx: &Cx, handle: u64) -> Vec<u64> {
    let read = || {
        let mut o = frame::read(cx.out.get(&handle)?, 0, cx.v, &cx.classes).ok()?;
        let xdic = common_of(&mut o).ok()?.xdic;
        let own = o.rest_handles().into_iter();
        let mut names: Vec<u64> = own
            .filter(|(code, _)| *code != SOFT_POINTER)
            .map(|(_, h)| h)
            .collect();
        names.push(xdic);
        names.retain(|h| *h != 0);
        Some(names)
    };
    read().unwrap_or_default()
}

/// The objects an extended record keeps: its groups' hard pointers and
/// owners' handles, which are among its data.
fn named_in_data(rec: &Rec) -> Vec<u64> {
    rec.body
        .iter()
        .filter(|(code, _)| matches!(code, 340..=369 | 390..=399 | 480..=481))
        .map(|(_, value)| hex_handle(value))
        .filter(|h| *h != 0)
        .collect()
}

/// Writes the objects, tables' entries and entities again whose own data
/// names an object the file does not have, without it ([`names_in_groups`]).
fn write_again(cx: &mut Cx, doc: &Doc, handles: &[u64]) {
    // What their first writing left out and said stays as it is.
    let said = (cx.left_out.clone(), cx.warnings.clone());
    for (h, rec) in handles.iter().zip(&doc.objects) {
        if rec.stored.is_some() || !cx.out.contains_key(h) {
            continue;
        }
        if let Some(rec) = mended(rec, |x| cx.out.contains_key(&x)) {
            objects::write(cx, &rec, *h);
        }
    }
    // The tables' entries (mitcad#6535, mitcad#6548).
    for (at, (name, _, _)) in TABLES.iter().enumerate() {
        let entries = doc.table(name).map_or(&[][..], |t| t.entries.as_slice());
        for (k, rec) in entries.iter().enumerate() {
            if let Some(rec) = mended(rec, |x| cx.out.contains_key(&x)) {
                let h = cx.handle_of(&rec, (0, at, k));
                tables::again(cx, doc, at, &rec, h);
            }
        }
    }
    // A multiline's style by its name is one the file has too.
    let out = &cx.out;
    let styles = cx.mline_styles.len();
    cx.mline_styles
        .retain(|_, h| *h == 0 || out.contains_key(h));
    let styles_missing = cx.mline_styles.len() < styles;
    // The blocks' own entities, and the entities, each where it was
    // written.
    let mut naming: Vec<(u64, &Ent)> = Vec::new();
    for (k, b) in doc.blocks.iter().enumerate() {
        block_again(cx, b, k);
        for (j, e) in b.entities.iter().enumerate() {
            if names_others(e) {
                naming.push((cx.handle_of(&e.rec, (1, k, j)), e));
            }
        }
    }
    for (j, e) in doc.entities.iter().enumerate() {
        if names_others(e) {
            naming.push((cx.handle_of(&e.rec, (2, 0, j)), e));
        }
    }
    for (h, e) in naming {
        let Some(place) = cx.places.get(&h).copied() else {
            continue;
        };
        let without = entity_mended(e, |x| cx.out.contains_key(&x));
        let by_name = styles_missing && e.rec.kind == "MLINE";
        let Some(e) = without.or_else(|| by_name.then(|| e.clone())) else {
            continue;
        };
        // A region's body in the data storage: its writing takes it.
        if let Some(body) = cx.bodies_out.remove(&h) {
            cx.bodies.insert(h, body);
        }
        entities::write(cx, &e, h, place);
    }
    (cx.left_out, cx.warnings) = said;
}

/// Writes a block's `BLOCK` and `ENDBLK` (the block at `k`) again when one
/// of them names an object the file does not have, without it.
fn block_again(cx: &mut Cx, b: &Block, k: usize) {
    let begin = mended(&b.begin, |x| cx.out.contains_key(&x));
    let end = mended(&b.end, |x| cx.out.contains_key(&x));
    if begin.is_none() && end.is_none() {
        return;
    }
    let record = cx.block_of.iter().find(|(_, i)| **i == k).map(|(r, _)| *r);
    let Some(record) = record else {
        return;
    };
    let b = Block {
        begin: begin.unwrap_or_else(|| b.begin.clone()),
        end: end.unwrap_or_else(|| b.end.clone()),
        entities: Vec::new(),
    };
    entities::block_ends(cx, &b, record, k);
}

/// The records of an entity: its own, those of what follows it (its
/// attributes or vertices) and their end's.
fn records_of(e: &Ent) -> impl Iterator<Item = &Rec> {
    std::iter::once(&e.rec)
        .chain(e.followers.iter())
        .chain(e.seqend.iter())
}

/// Whether an entity, or what follows it, names other objects in its own
/// data, so that it is written again without those the file does not have;
/// one kept as stored is not looked into.
pub(super) fn names_others(e: &Ent) -> bool {
    e.rec.stored.is_none()
        && records_of(e).any(|rec| {
            // A multiline without its style's handle has it by its name.
            rec.kind == "MLINE" || (0..rec.body.len()).any(|k| names_at(rec, k).is_some())
        })
}

/// A record without the names of objects that are not `there`; None when
/// it has no such name.
fn mended(rec: &Rec, there: impl Fn(u64) -> bool) -> Option<Rec> {
    without_missing(rec, there).map(|body| Rec {
        body,
        ..rec.clone()
    })
}

/// An entity with what follows it, without the names of objects that are
/// not `there`; None when it has no such name.
fn entity_mended(e: &Ent, there: impl Fn(u64) -> bool) -> Option<Ent> {
    if !records_of(e).any(|rec| misses(rec, &there)) {
        return None;
    }
    let whole = |rec: &Rec| mended(rec, &there).unwrap_or_else(|| rec.clone());
    Some(Ent {
        rec: whole(&e.rec),
        followers: e.followers.iter().map(whole).collect(),
        seqend: e.seqend.as_ref().map(whole),
    })
}

/// What becomes of a group that names an object the file does not have.
#[derive(Clone, Copy, PartialEq)]
enum Missing {
    /// It goes: an entry of a list whose entries are counted.
    Goes,
    /// It stays and names none (0).
    Zero,
}

/// What becomes of a group of a record's own data when the object it names
/// is missing; None for a group that names none, or that is not looked
/// after here.
fn names_in_groups(kind: &str, code: i32) -> Option<Missing> {
    use Missing::{Goes, Zero};
    if !matches!(code, 330..=369 | 390..=399 | 480 | 481) {
        // No handle's code: most groups of a drawing.
        return None;
    }
    match (kind, code) {
        ("DICTIONARY" | "ACDBDICTIONARYWDFLT", 350 | 360) => Some(Goes),
        // A dictionary's default.
        ("DICTIONARY" | "ACDBDICTIONARYWDFLT", 340) => Some(Zero),
        ("GROUP", 340) | ("FIELDLIST", 330) => Some(Goes),
        // A hatch's boundary objects. The paths' counts of them (97) stay
        // as they were: the writer counts those that follow.
        ("HATCH", 330) => Some(Goes),
        // A leader's annotation.
        ("LEADER", 340) => Some(Zero),
        // A viewport's frozen layers; its clip outline, coordinate
        // systems, background, visual style, shade plot and sun.
        ("VIEWPORT", 331) => Some(Goes),
        ("VIEWPORT", 332 | 333 | 340 | 345 | 346 | 348 | 361) => Some(Zero),
        // An image's definition and its reactor.
        ("IMAGE" | "WIPEOUT", 340 | 360) => Some(Zero),
        // A field's children, its objects and an object as a value.
        ("FIELD", 330 | 331 | 360) => Some(Zero),
        // A table's style and block, a cell's field, block and attribute
        // definitions (each beside its value, so none goes). A cell
        // without its field shows its own text.
        ("ACAD_TABLE", 331 | 340 | 342 | 343 | 344) => Some(Zero),
        // A multileader's style, line types, arrow heads, text styles,
        // blocks and attribute definitions, those of its context data and
        // leader lines too; its style's. The lists of arrow heads (345)
        // and definitions (330) keep their length: each is beside its own
        // values.
        ("MULTILEADER", 330 | 340..=345) => Some(Zero),
        ("MLEADERSTYLE", 340..=343) => Some(Zero),
        // The scale of annotative context data; a multileader's has text
        // styles, blocks, line types and arrow heads after it.
        ("ACDB_MLEADEROBJECTCONTEXTDATA_CLASS", 340 | 341) => Some(Zero),
        (kind, 340) if context::writes(kind) => Some(Zero),
        // A multiline's style: the one of its name then, if the file has
        // it, or the standard one.
        ("MLINE", 340) => Some(Zero),
        // A layer's material and plot style.
        ("LAYER", 347 | 390) => Some(Zero),
        // A dimension style's text style (the standard one then), arrow
        // blocks and line types.
        ("DIMSTYLE", 340..=347) => Some(Zero),
        // A coordinate system's base, a block record's layout, the text
        // and shape styles of a line type's dashes.
        ("UCS", 346) | ("BLOCK_RECORD" | "LTYPE", 340) => Some(Zero),
        // A view's and a viewport table entry's background, live section,
        // coordinate systems, visual style and sun.
        ("VIEW" | "VPORT", 332 | 334 | 345 | 346 | 348 | 361) => Some(Zero),
        // A layout's active viewport and coordinate systems.
        ("LAYOUT", 331 | 345 | 346) => Some(Zero),
        // A named page setup's visual style (mitcad#6551).
        ("PLOTSETTINGS", 333) => Some(Zero),
        // The data of an extended record (mitcad#6551): the codes whose
        // handles the format itself keeps right, soft and hard pointers and
        // owners' handles. Each names none in its place, as an application
        // reads its data in order. Not 320 to 329 (never here, as above):
        // the format takes these as they are and translates them nowhere,
        // so what one means is its application's own, and it need not be
        // an object of this file.
        ("XRECORD", _) => Some(Zero),
        _ => None,
    }
}

/// [`names_in_groups`] of a record's group at `k`; an entity's material
/// (347) and plot style (390) too, among the groups every entity has: by
/// layer without them (mitcad#6535).
fn names_at(rec: &Rec, k: usize) -> Option<Missing> {
    let code = rec.body[k].0;
    let common = || {
        let marker = rec.body[..k].iter().rfind(|g| g.0 == 100);
        marker.is_some_and(|g| g.1.trim().eq_ignore_ascii_case("AcDbEntity"))
    };
    if matches!(code, 347 | 390) && common() {
        return Some(Missing::Zero);
    }
    names_in_groups(&rec.kind, code)
}

/// What becomes of a record's group at `k` when it names an object that is
/// not `there`; None for every other group.
fn missing_at(rec: &Rec, k: usize, there: impl Fn(u64) -> bool) -> Option<Missing> {
    names_at(rec, k).filter(|_| {
        let h = hex_handle(&rec.body[k].1);
        h != 0 && !there(h)
    })
}

/// Whether a record names an object that is not `there`.
fn misses(rec: &Rec, there: impl Fn(u64) -> bool) -> bool {
    (0..rec.body.len()).any(|k| missing_at(rec, k, &there).is_some())
}

/// The groups of a record without the names of objects that are not
/// `there` ([`names_at`]); None when it has no such name.
pub(super) fn without_missing(
    rec: &Rec,
    there: impl Fn(u64) -> bool,
) -> Option<Vec<(i32, String)>> {
    if !misses(rec, &there) {
        return None;
    }
    let mut out: Vec<(i32, String)> = Vec::with_capacity(rec.body.len());
    for (k, g) in rec.body.iter().enumerate() {
        match missing_at(rec, k, &there) {
            None => out.push(g.clone()),
            Some(Missing::Zero) => out.push((g.0, "0".to_string())),
            Some(Missing::Goes) => {
                if is_dictionary(rec) && out.last().is_some_and(|x| x.0 == 3) {
                    // The entry's name.
                    out.pop();
                }
            }
        }
    }
    Some(out)
}

/// The handles among the bytes of an application's run of extended data,
/// each where it starts: a layer's (3) and an object's (5), but those that
/// name none. An item that does not read ends the run, as in
/// [`frame::xdata`].
fn extended_handles(run: &[u8], v: Version) -> Vec<(usize, u64)> {
    let mut out = Vec::new();
    let mut at = 0;
    while let Some(&code) = run.get(at) {
        at += 1;
        let item = run.get(at..).unwrap_or_default();
        let byte = |k: usize| item.get(k).copied().unwrap_or(0);
        let size = match code {
            0 if v >= Version::R2007 => 2 + 2 * usize::from(u16::from_le_bytes([byte(0), byte(1)])),
            // Its length and its code page before it.
            0 => 3 + usize::from(byte(0)),
            2 => 1,
            3 | 5 | 40..=42 => 8,
            4 => 1 + usize::from(byte(0)),
            10..=13 => 24,
            70 => 2,
            71 => 4,
            _ => break,
        };
        if matches!(code, 3 | 5)
            && let Some(b) = item.first_chunk::<8>()
        {
            // An object's most significant byte first, unlike a layer's.
            let h = if code == 3 {
                u64::from_le_bytes(*b)
            } else {
                u64::from_be_bytes(*b)
            };
            if h != 0 {
                out.push((at, h));
            }
        }
        at += size;
    }
    out
}

/// What extended data names: its applications, and the objects and layers
/// among its items.
pub(super) fn extended_names(eed: &[(u64, Vec<u8>)], v: Version) -> Vec<u64> {
    let of = |(app, run): &(u64, Vec<u8>)| {
        let items = extended_handles(run, v).into_iter().map(|(_, h)| h);
        std::iter::once(*app).chain(items).collect::<Vec<u64>>()
    };
    eed.iter().flat_map(of).collect()
}

/// An object's bits from the reader's position (its own handle) to `to`,
/// its extended data without the names of objects that are not `there`:
/// their handles 0, the runs of such an application gone.
fn with_extended(
    r: &mut BitReader,
    to: usize,
    v: Version,
    there: impl Fn(u64) -> bool,
) -> Result<BitWriter, DwgError> {
    let part = |r: &BitReader, from: usize, to: usize| {
        let mut r = r.clone();
        r.set_position(from);
        copy(&mut r, to.saturating_sub(from), v)
    };
    let mut w = BitWriter::new(v);
    let mut from = r.position();
    r.handle(0)?;
    loop {
        let start = r.position();
        let n = usize::from(r.bs()? as u16);
        if n == 0 {
            break;
        }
        let app = r.handle(0)?.handle;
        let data = r.position();
        let mut run = r.bytes(n)?;
        if !there(app) {
            w.append(&part(r, from, start)?);
            from = r.position();
            continue;
        }
        let mut names = extended_handles(&run, v);
        names.retain(|(_, h)| !there(*h));
        if names.is_empty() {
            continue;
        }
        for (at, _) in names {
            run[at..at + 8].fill(0);
        }
        w.append(&part(r, from, data)?).bytes(&run);
        from = r.position();
    }
    w.append(&part(r, from, to)?);
    Ok(w)
}

/// An object's bytes with the owner, reactors and extension dictionary of
/// its common data as `want` has them and its extended data naming only
/// what is `there`, its other bits as they were: its data's size, (R2010
/// on) its handle stream's size and its CRC follow.
fn with_common(
    bytes: &[u8],
    v: Version,
    classes: &[Class],
    want: &Common,
    there: impl Fn(u64) -> bool,
) -> Result<Vec<u8>, DwgError> {
    let mut o = frame::read(bytes, 0, v, classes)?;
    let mut p = 0;
    modular_short(bytes, &mut p)?;
    if v >= Version::R2010 {
        modular_char(bytes, &mut p, false)?;
    }
    let start = p * 8;
    let end = start + o.raw.len() * 8;
    let mut r = BitReader::at(bytes, v, start, end);
    let type_code = r.ot()?;
    let sized = v <= Version::R2007;
    if sized {
        r.rl()?;
    }
    // An entity of a space names no owner before R2004.
    let has_owner = !o.entity || o.data.bb()? == 0;
    let at = o.data.position();
    let reactors = o.data.bl()?.max(0);
    let flagged = v >= Version::R2004;
    let no_xdic = flagged && o.data.bit()?;
    let after = o.data.position();
    let head = with_extended(&mut r, at, v, there)?;
    let mut common = BitWriter::new(v);
    common.bl(want.reactors.len() as i32);
    if flagged {
        common.bit(want.xdic == 0);
    }
    // Its own data, from R2007 on its strings too.
    let mut rest = BitReader::at(bytes, v, after, o.endbit);
    let rest = copy(&mut rest, o.endbit.saturating_sub(after), v)?;
    let mut w = BitWriter::new(v);
    w.ot(type_code);
    let size = if sized { 32 } else { 0 };
    let endbit = w.len + size + head.len + common.len + rest.len;
    if sized {
        w.rl(endbit as u32);
    }
    w.append(&head).append(&common).append(&rest);
    // Its handles: those of the common data, then its own up to the last
    // whole one (the padding after it is less than a byte).
    if has_owner {
        o.h()?;
        w.handle(SOFT_POINTER, want.owner);
    }
    for _ in 0..reactors {
        o.h()?;
    }
    for r in &want.reactors {
        w.handle(SOFT_POINTER, *r);
    }
    if !no_xdic {
        o.h()?;
    }
    if !flagged || want.xdic != 0 {
        w.handle(3, want.xdic);
    }
    let own = o.handles.position();
    let mut stop = own;
    while o.handles.remaining() >= 8 && o.h().is_ok() {
        stop = o.handles.position();
    }
    w.append(&copy(
        &mut BitReader::at(bytes, v, own, end),
        stop - own,
        v,
    )?);
    w.align();
    let stored = Stored {
        version: None,
        type_code,
        handle_bits: (v >= Version::R2010).then_some(w.len - endbit),
        bytes: w.data,
    };
    stored_object(&stored, v, o.handle, None)
}
