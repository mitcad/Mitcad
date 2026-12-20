// SPDX-License-Identifier: MIT
//! Recover of a damaged R2007 drawing (mitcad#5325): [`super::recover`]'s
//! part for R2007's own container (`crate::r2007`, the specification's
//! chapter 5), which has no page headers and keeps where each page belongs
//! in the section map only.
//!
//! - The file header: its first copy (at 0x80), else its copy in the
//!   file's last 0x400 bytes, the one whose CRC holds (or that has none
//!   written) taken.
//! - The page map and the section map: a system page holds its data
//!   repeated, and each map has a copy page after it (the page map's
//!   right after it, a page of the size the file header gives at 0x28;
//!   the section map's by its own page number, at 0xb8); the first
//!   repetition whose CRC holds is read. Without a page map nothing can be
//!   found: the file is refused in words.
//! - With the section map: each page of the header variables, the
//!   classes, the object map and the objects is read as far as it decodes
//!   (`r2007::decompress_partial`), its checksum and CRC judged when the
//!   file writes them; a page the end of the file cuts is read up to it, a
//!   page not in the page map or past the end of the file skipped.
//! - Without it (a file cut short loses it: it comes last), the data
//!   pages the page map lists are decoded one by one and the sections told
//!   apart by their first page's content: the header variables' and the
//!   classes' sentinels, the objects' first word 0x0dca or a whole object
//!   (its size and CRC), the object map's first run (its size, and its CRC
//!   when the run is whole). A section's later pages follow its first one,
//!   each a page size further on: the first page's data rounded up to
//!   0x400, as every page size of the format's own files and of MitCad's
//!   writers (0x400 to 0xf800) is a multiple of it. A page's data ends
//!   where the zeros it is padded with start; a page whose data does not
//!   decode is taken as stored as it is. Without the section map
//!   there are no checksums and no compressed sizes: only a page the file
//!   ends in is counted as read in part.
//!
//! The object map and the objects are then read as for every version.

use std::collections::BTreeMap;

use super::{Damage, base_sections, le32, object_end, read_map};
use crate::container::{
    self, CLASSES, CLASSES_SENTINEL, HANDLES, HEADER, HEADER_SENTINEL, OBJECTS, Sections,
};
use crate::crc::crc16;
use crate::r2007::{
    data_checksum, data_crc, decompress, decompress_partial, file_header_at, header_crc,
};
use crate::{DwgError, Version};

/// Where the pages' offsets count from: after the meta data and the file
/// header's first copy.
const PAGES: usize = 0x480;
/// The file header's page.
const HEADER_PAGE: usize = 0x400;
/// The unit of a section's page size.
const PAGE_UNIT: usize = 0x400;
/// The most a data page decodes to while its size is not known: the
/// format's pages hold at most 0xf800 bytes.
const SCAN_PAGE_LIMIT: usize = 0x20000;

fn le64(b: &[u8], at: usize) -> Option<u64> {
    let s = container::span(b, at, 8)?;
    Some(u64::from_le_bytes(s.try_into().ok()?))
}

fn to_size(x: u64) -> usize {
    usize::try_from(x).unwrap_or(usize::MAX)
}

/// The page map: each page's number, offset from [`PAGES`] and size, in
/// the file's order.
pub(super) type PageList = Vec<(u64, usize, usize)>;

/// A section of the section map.
pub(super) struct Section {
    pub(super) name: String,
    size: usize,
    /// Its page size.
    max: usize,
    encrypted: bool,
    /// Its pages coded (255, 251) and interleaved (encoding 4).
    interleaved: bool,
    /// Its pages: offset, page size, number, size, compressed size,
    /// checksum and CRC.
    pub(super) pages: Vec<[u64; 7]>,
}

/// The sections of a damaged R2007 file, read as far as they can be.
pub(super) fn read(file: &[u8], damage: &mut Damage) -> Result<Sections, DwgError> {
    if le32(file, 0x18).is_some_and(|security| security & 1 != 0) {
        return Err(DwgError::Unsupported(
            "a drawing saved with a password (its data is encrypted)".into(),
        ));
    }
    let header = file_header(file, damage)?;
    let pages = page_map(file, &header, damage)?;
    let end = pages
        .iter()
        .map(|&(_, at, len)| PAGES.saturating_add(at).saturating_add(len))
        .max()
        .unwrap_or(0);
    if end > file.len() {
        damage.cut_short = true;
        damage.note(format!(
            "the pages end at {end}, past the end of the file ({} bytes)",
            file.len()
        ));
    }
    let offsets: BTreeMap<u64, usize> = pages.iter().map(|&(id, at, _)| (id, at)).collect();
    match section_map(file, &header, &offsets, damage) {
        Some(map) => Ok(mapped(file, &map, &offsets, damage)),
        None => {
            damage.pages_scanned = true;
            damage.note(
                "the section map could not be read: the pages were told apart by their content"
                    .to_owned(),
            );
            // The maps' pages and their copies' are no data pages.
            let system: Vec<u64> = [0x30, 0x40, 0xb8, 0xc0]
                .iter()
                .filter_map(|&at| le64(&header, at))
                .filter(|&id| id != 0)
                .collect();
            scanned(file, &pages, &system, damage)
        }
    }
}

/// The file header's data: of the first copy, else of the last (in the
/// file's last 0x400 bytes), the one whose CRC holds; one with no CRC
/// written (zero) and its size field 0x70 next; else one that decodes.
fn file_header(file: &[u8], damage: &mut Damage) -> Result<Vec<u8>, DwgError> {
    let last = file
        .len()
        .checked_sub(HEADER_PAGE)
        .filter(|&at| at >= PAGES);
    let copies: Vec<Option<Vec<u8>>> = [Some(0x80), last]
        .into_iter()
        .map(|at| {
            at.and_then(|at| file_header_at(file, at).ok())
                .filter(|h| h.len() >= 0x110)
        })
        .collect();
    let rank = |h: &[u8]| {
        let crc = le64(h, 0x108).unwrap_or(0);
        if crc != 0 && header_crc(h) == crc {
            0
        } else if crc == 0 && le64(h, 0) == Some(0x70) {
            1
        } else {
            2
        }
    };
    let chosen = (0..copies.len())
        .filter_map(|k| copies[k].as_deref().map(|h| (rank(h), k)))
        .min();
    let Some((rank, k)) = chosen else {
        return Err(DwgError::Corrupt(
            "its file header could not be read".to_owned(),
        ));
    };
    if k > 0 {
        damage.pages_skipped += 1;
        damage.note(
            "the file header at 0x80 is damaged: its copy at the end of the file was read"
                .to_owned(),
        );
    } else if rank == 2 {
        damage.note("the file header's CRC fails: it was read as it is".to_owned());
    }
    Ok(copies[k].clone().unwrap_or_default())
}

/// The data bytes of the code words (255, `k`) of `coded` that are there:
/// interleaved (byte j of word b at j * words + b) or one after another,
/// up to the first byte past the end of `coded` (a page the end of the
/// file cuts).
fn rs_prefix(coded: &[u8], blocks: usize, k: usize, interleaved: bool) -> Vec<u8> {
    let mut out = Vec::new();
    for b in 0..blocks {
        for j in 0..k {
            let at = if interleaved {
                j.saturating_mul(blocks).saturating_add(b)
            } else {
                b.saturating_mul(k).saturating_add(j)
            };
            match coded.get(at) {
                Some(&x) => out.push(x),
                None => return out,
            }
        }
    }
    out
}

/// A system page's data at `at` (from [`PAGES`]): each of its `factor`
/// repetitions decoded, None where one does not.
fn system_copies(
    file: &[u8],
    at: usize,
    compressed: usize,
    uncompressed: usize,
    factor: usize,
) -> Vec<Option<Vec<u8>>> {
    let limit = container::size_limit(file);
    if compressed == 0 || compressed > limit || uncompressed > limit {
        return Vec::new();
    }
    let aligned = compressed.next_multiple_of(8);
    let Some(total) = aligned
        .checked_mul(factor.max(1))
        .filter(|&total| total <= limit)
    else {
        return Vec::new();
    };
    let blocks = total.div_ceil(239);
    let Some(start) = at.checked_add(PAGES).filter(|&s| s < file.len()) else {
        return Vec::new();
    };
    let coded = &file[start
        ..file
            .len()
            .min(start.saturating_add(blocks.saturating_mul(255)))];
    let data = rs_prefix(coded, blocks, 239, true);
    (0..factor.max(1))
        .map(|r| r * aligned)
        .take_while(|&from| from < data.len())
        .map(|from| {
            let unit = data.get(from..from + compressed)?;
            if compressed < uncompressed {
                decompress(unit, uncompressed).ok()
            } else {
                Some(unit[..uncompressed].to_vec())
            }
        })
        .collect()
}

/// Of a system page's copies, the first that reads whose CRC holds (when
/// the file gives one); else the first that reads (a writer that fills the
/// CRC otherwise).
fn choose(copies: &[Option<Vec<u8>>], crc: u64, reads: impl Fn(&[u8]) -> bool) -> Option<usize> {
    let readable: Vec<usize> = (0..copies.len())
        .filter(|&k| copies[k].as_deref().is_some_and(&reads))
        .collect();
    readable
        .iter()
        .copied()
        .find(|&k| crc != 0 && copies[k].as_deref().is_some_and(|d| data_crc(d) == crc))
        .or_else(|| readable.first().copied())
}

fn parse_page_map(data: &[u8]) -> Option<PageList> {
    let mut out = Vec::new();
    let mut offset = 0usize;
    for pair in data.as_chunks::<16>().0 {
        let len = to_size(le64(pair, 0)?);
        let id = (le64(pair, 8)? as i64).unsigned_abs();
        out.push((id, offset, len));
        offset = offset.checked_add(len)?;
    }
    (!out.is_empty()).then_some(out)
}

/// The page map, from the first of its copies that reads.
fn page_map(file: &[u8], header: &[u8], damage: &mut Damage) -> Result<PageList, DwgError> {
    let g = |at: usize| to_size(le64(header, at).unwrap_or(0));
    let (at, compressed, uncompressed, factor) = (g(0x38), g(0x50), g(0x58), g(0x18));
    let mut copies = system_copies(file, at, compressed, uncompressed, factor);
    if g(0x28) > 0 {
        copies.extend(system_copies(
            file,
            at.saturating_add(g(0x28)),
            compressed,
            uncompressed,
            factor,
        ));
    }
    let crc = le64(header, 0x80).unwrap_or(0);
    let pages = choose(&copies, crc, |d| parse_page_map(d).is_some())
        .and_then(|k| Some((k, parse_page_map(copies[k].as_deref()?)?)));
    let Some((k, pages)) = pages else {
        return Err(DwgError::Corrupt(
            "its page map could not be read".to_owned(),
        ));
    };
    if k > 0 {
        damage.pages_skipped += 1;
        damage.note("the page map's first copy is damaged: another copy was read".to_owned());
    }
    Ok(pages)
}

fn parse_section_map(map: &[u8]) -> Option<Vec<Section>> {
    let mut out = Vec::new();
    let mut at = 0;
    while at + 0x40 <= map.len() {
        let field = |k: usize| le64(map, at + 8 * k);
        let (size, max, encrypted) = (field(0)?, field(1)?, field(2)?);
        let (name_length, encoding, count) = (to_size(field(4)?), field(6)?, to_size(field(7)?));
        if name_length > 512 || count > 1 << 20 {
            return None;
        }
        // The name in UTF-16, its length in bytes with the closing zero.
        let name_at = at + 0x40;
        let units: Vec<u16> = map
            .get(name_at..name_at + name_length)?
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| u16::from_le_bytes(*c))
            .take_while(|&u| u != 0)
            .collect();
        let entries = name_at + name_length;
        let end = entries.checked_add(count.checked_mul(56)?)?;
        if end > map.len() {
            return None;
        }
        let pages = (0..count)
            .map(|k| {
                let mut entry = [0u64; 7];
                for (i, x) in entry.iter_mut().enumerate() {
                    *x = le64(map, entries + 56 * k + 8 * i).unwrap_or(0);
                }
                entry
            })
            .collect();
        out.push(Section {
            name: String::from_utf16_lossy(&units),
            size: to_size(size),
            max: to_size(max),
            encrypted: encrypted == 1,
            interleaved: encoding == 4,
            pages,
        });
        at = end;
    }
    (!out.is_empty()).then_some(out)
}

/// The section map, from the first of its copies (the map's page, then its
/// copy's) that reads; None when none does.
fn section_map(
    file: &[u8],
    header: &[u8],
    offsets: &BTreeMap<u64, usize>,
    damage: &mut Damage,
) -> Option<Vec<Section>> {
    let g = |at: usize| to_size(le64(header, at).unwrap_or(0));
    let mut copies = Vec::new();
    for id in [0xc0, 0xb8].iter().filter_map(|&at| le64(header, at)) {
        if let Some(&at) = offsets.get(&id).filter(|_| id != 0) {
            copies.extend(system_copies(file, at, g(0xb0), g(0xc8), g(0xd8)));
        }
    }
    let crc = le64(header, 0xa8).unwrap_or(0);
    let k = choose(&copies, crc, |d| parse_section_map(d).is_some())?;
    let map = parse_section_map(copies[k].as_deref()?)?;
    if k > 0 {
        damage.pages_skipped += 1;
        damage.note("the section map's first copy is damaged: another copy was read".to_owned());
    }
    Some(map)
}

/// The sections through the section map.
fn mapped(
    file: &[u8],
    map: &[Section],
    offsets: &BTreeMap<u64, usize>,
    damage: &mut Damage,
) -> Sections {
    let mut s = base_sections(file);
    for section in map {
        s.listed.insert(section.name.clone(), section.size as u64);
    }
    for (name, target) in [
        (HEADER, &mut s.header),
        (CLASSES, &mut s.classes),
        (HANDLES, &mut s.handles),
        (OBJECTS, &mut s.objects),
    ] {
        match map.iter().find(|section| section.name == name) {
            Some(section) if !section.encrypted => {
                *target = section_data(file, section, offsets, damage);
            }
            _ => {
                if name != HANDLES {
                    damage.sections_missing.push(name.to_owned());
                }
                damage.note(format!("the section map has no readable {name}"));
            }
        }
    }
    s
}

/// A data section's bytes, its pages read as far as they can be.
fn section_data(
    file: &[u8],
    section: &Section,
    offsets: &BTreeMap<u64, usize>,
    damage: &mut Damage,
) -> Vec<u8> {
    let limit = container::size_limit(file);
    let size = section.size.min(limit);
    let mut out = vec![0u8; size];
    for &[offset, _, id, uncompressed, compressed, checksum, crc] in &section.pages {
        let label = format!("{}: page {id}", section.name);
        let (offset, uncompressed, compressed) =
            (to_size(offset), to_size(uncompressed), to_size(compressed));
        if uncompressed > limit || compressed > limit {
            damage.pages_skipped += 1;
            damage.note(format!("{label}: its sizes are out of range"));
            continue;
        }
        let Some(&at) = offsets.get(&id) else {
            damage.pages_skipped += 1;
            damage.note(format!("{label}: not in the page map"));
            continue;
        };
        let Some(start) = PAGES.checked_add(at).filter(|&s| s < file.len()) else {
            damage.pages_skipped += 1;
            damage.cut_short = true;
            damage.note(format!("{label}: past the end of the file"));
            continue;
        };
        let blocks = compressed.next_multiple_of(8).div_ceil(251);
        let coded = &file[start..file.len().min(start.saturating_add(blocks * 255))];
        let raw = rs_prefix(coded, blocks, 251, section.interleaved);
        let cut = raw.len() < compressed;
        let raw = &raw[..compressed.min(raw.len())];
        let (bytes, whole) = if compressed < uncompressed {
            decompress_partial(raw, uncompressed)
        } else {
            (raw.to_vec(), true)
        };
        // The CRC of the data as stored and the checksum of the data, when
        // written (zero: not written).
        let crc_fails = crc != 0 && data_crc(raw) != crc;
        let checksum_fails = checksum != 0 && whole && {
            let mut data = bytes.clone();
            data.resize(uncompressed, 0);
            u64::from(data_checksum(&data)) != checksum
        };
        if !cut && (crc_fails || checksum_fails) {
            damage.checksums_failed += 1;
            damage.note(format!("{label}: its checksum fails"));
        }
        if cut || !whole {
            damage.pages_cut += 1;
            let why = if cut {
                "the file ends inside it"
            } else {
                "its data stops decoding"
            };
            damage.note(format!("{label}: read {} bytes, {why}", bytes.len()));
        }
        if cut {
            damage.cut_short = true;
        }
        if offset < size {
            let n = bytes
                .len()
                .min(size - offset)
                .min(section.max.max(uncompressed));
            out[offset..offset + n].copy_from_slice(&bytes[..n]);
        }
    }
    out
}

/// The sections a scan tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Header,
    Classes,
    Objects,
    Map,
}

/// A section's pages as a scan finds them: each a page size further on.
struct Group {
    kind: Kind,
    bytes: Vec<u8>,
    stride: usize,
    pages: usize,
}

impl Group {
    fn new(kind: Kind, bytes: Vec<u8>) -> Group {
        let stride = bytes.len().next_multiple_of(PAGE_UNIT).max(PAGE_UNIT);
        Group {
            kind,
            bytes,
            stride,
            pages: 1,
        }
    }

    fn push(&mut self, page: &[u8], limit: usize) {
        let at = self.pages.saturating_mul(self.stride);
        self.pages += 1;
        let end = at.saturating_add(page.len());
        if end > limit {
            return;
        }
        if self.bytes.len() < end {
            self.bytes.resize(end, 0);
        }
        self.bytes[at..end].copy_from_slice(page);
    }
}

/// The object map's first run: its size (big-endian) and, when the run is
/// whole, its CRC hold; a run cut short by the end of the page's data
/// (`cut`: the file ends in the page) is taken when its entries decode.
fn map_start(b: &[u8], cut: bool) -> bool {
    let Some(head) = b.get(..2) else {
        return false;
    };
    let size = usize::from(u16::from_be_bytes([head[0], head[1]]));
    if !(3..=2048).contains(&size) {
        return false;
    }
    match b.get(size..size + 2) {
        Some(crc) => u16::from_be_bytes([crc[0], crc[1]]) == crc16(0xC0C1, &b[..size]),
        None => cut && !read_map(b, &mut Damage::default()).is_empty(),
    }
}

/// What section a page starts, by its content.
fn kind_of(b: &[u8], cut: bool) -> Option<Kind> {
    if b.starts_with(&HEADER_SENTINEL) {
        Some(Kind::Header)
    } else if b.starts_with(&CLASSES_SENTINEL) {
        Some(Kind::Classes)
    } else if b.starts_with(&0x0dcau32.to_le_bytes()) {
        Some(Kind::Objects)
    } else if map_start(b, cut) {
        Some(Kind::Map)
    } else {
        // An object whose size and CRC hold, and its next one's (or the
        // page's end).
        let v = Version::R2007;
        object_end(b, 0, v, b.len())
            .is_some_and(|end| end >= b.len() || object_end(b, end, v, b.len()).is_some())
            .then_some(Kind::Objects)
    }
}

/// A data page's bytes while its compressed size is not known: its data
/// ends where the zeros it is padded with start, its own last zeros found
/// by trying up to 32 more (the shortest that decodes whole). Data that
/// does not decode whole is a page stored as it is (a page that does not
/// compress is), or, where the file ends in the page (`cut`), read as far
/// as it decodes.
fn scanned_page(raw: &[u8], cut: bool) -> Vec<u8> {
    let last = raw.iter().rposition(|&b| b != 0).map_or(0, |p| p + 1);
    for len in last..=raw.len().min(last + 32) {
        let (out, whole) = decompress_partial(&raw[..len], SCAN_PAGE_LIMIT);
        if whole {
            return out;
        }
    }
    if cut {
        decompress_partial(&raw[..last], SCAN_PAGE_LIMIT).0
    } else {
        raw[..last].to_vec()
    }
}

/// The sections of a file whose section map cannot be read: the data
/// pages of the page map decoded one by one, the sections told apart by
/// their first page's content (see the module).
fn scanned(
    file: &[u8],
    pages: &PageList,
    system: &[u64],
    damage: &mut Damage,
) -> Result<Sections, DwgError> {
    let limit = container::size_limit(file);
    let mut groups: Vec<Group> = Vec::new();
    for &(id, at, len) in pages {
        if id == 0 || system.contains(&id) {
            continue;
        }
        let label = format!("page {id}");
        let Some(start) = PAGES.checked_add(at).filter(|&s| s < file.len()) else {
            damage.pages_skipped += 1;
            damage.cut_short = true;
            damage.note(format!("{label}: past the end of the file"));
            continue;
        };
        // The data pages of the sections read are coded (255, 251) and
        // interleaved; the page's size is its code words' rounded up to 32.
        let blocks = len / 255;
        if blocks == 0 {
            continue;
        }
        let need = blocks.saturating_mul(255);
        let coded = &file[start..file.len().min(start.saturating_add(need))];
        let cut = coded.len() < need;
        let bytes = scanned_page(&rs_prefix(coded, blocks, 251, true), cut);
        if cut {
            damage.pages_cut += 1;
            damage.cut_short = true;
            damage.note(format!(
                "{label}: the file ends inside it, read {} bytes",
                bytes.len()
            ));
        }
        match (kind_of(&bytes, cut), groups.last_mut()) {
            (Some(kind), Some(group)) if group.kind == kind => group.push(&bytes, limit),
            (Some(kind), _) => groups.push(Group::new(kind, bytes)),
            (None, Some(group)) => group.push(&bytes, limit),
            // A page of a section not read, before the first one read.
            (None, None) => {}
        }
    }
    let mut take = |kind: Kind| -> Vec<u8> {
        groups
            .iter()
            .position(|g| g.kind == kind)
            .map(|k| groups.remove(k).bytes)
            .unwrap_or_default()
    };
    let mut s = base_sections(file);
    s.header = take(Kind::Header);
    s.classes = take(Kind::Classes);
    s.objects = take(Kind::Objects);
    // The object map: the candidate that decodes to the most entries.
    s.handles = groups
        .into_iter()
        .filter(|g| g.kind == Kind::Map)
        .max_by_key(|g| read_map(&g.bytes, &mut Damage::default()).len())
        .map(|g| g.bytes)
        .unwrap_or_default();
    for (name, found) in [
        (HEADER, !s.header.is_empty()),
        (CLASSES, !s.classes.is_empty()),
        (OBJECTS, !s.objects.is_empty()),
    ] {
        if !found {
            damage.sections_missing.push(name.to_owned());
        }
    }
    if s.objects.is_empty() {
        return Err(DwgError::Corrupt(
            "the R2007 drawing's objects could not be found".to_owned(),
        ));
    }
    Ok(s)
}

/// An R2007 file's page map and section map as Recover reads them (the
/// tests: where a page lies, to damage it).
#[cfg(test)]
pub(super) fn layout(file: &[u8]) -> (PageList, Vec<Section>) {
    let mut damage = Damage::default();
    let header = file_header(file, &mut damage).unwrap();
    let pages = page_map(file, &header, &mut damage).unwrap();
    let offsets: BTreeMap<u64, usize> = pages.iter().map(|&(id, at, _)| (id, at)).collect();
    let map = section_map(file, &header, &offsets, &mut damage).unwrap();
    assert!(damage.is_none(), "{damage:?}");
    (pages, map)
}
