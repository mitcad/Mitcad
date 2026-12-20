// SPDX-License-Identifier: MIT
//! Recover (mitcad#5229): a damaged drawing read as far as it can be.
//! [`recover`] reads what [`crate::to_dxf::convert`] would refuse:
//!
//! - R13 to R2000: a section that lies past the end of the file is read up
//!   to the end, one that starts past it is missing;
//! - R2004 on: a page whose data checksum fails, or whose data ends early
//!   or stops decoding, is read as far as it decodes; a page not in the
//!   page map, or not a data page, is skipped; when the page map or the
//!   section map cannot be read (a file cut short loses them, they come
//!   last), the data pages are found by a scan of the file and the
//!   sections told apart by their content;
//! - the object map: a run that does not decode is read up to its fault,
//!   its entries after it skipped and counted; objects whose own CRC fails
//!   are left out and counted;
//! - when anything was damaged, the objects' bytes are walked object by
//!   object (each one's size and CRC), so that objects the map no longer
//!   gives are found.
//!
//! - R2007 (mitcad#5325, `recover_r2007.rs`): the file header and the
//!   maps from the first of their copies that holds; a page whose checksum
//!   or CRC fails, or whose data ends early or stops decoding, is read as
//!   far as it decodes; a page not in the page map, or past the end of the
//!   file, is skipped; when the section map cannot be read (a file cut
//!   short loses it, it comes last) the data pages of the page map are
//!   decoded one by one and the sections told apart by their content.
//!
//! What was damaged is counted in [`Damage`]; its `details` say where, for
//! the log and the agents' answer only.

use std::collections::{BTreeMap, BTreeSet};
use std::panic::{AssertUnwindSafe, catch_unwind};

use crate::bits::{modular_char, modular_short};
use crate::classes::Class;
use crate::container::{
    self, CLASSES, CLASSES_SENTINEL, DATA_PAGE_TYPE, HANDLES, HEADER, HEADER_SENTINEL,
    MAX_PAGE_SIZE, OBJECTS, PAGE_MAP_TYPE, SECTION_MAP_TYPE, SectionInfo, Sections,
};
use crate::crc::{crc16, page_checksum};
use crate::to_dxf::{Converted, convert_sections, frame};
use crate::{DwgError, Version, lz};

/// What Recover found damaged in a file, counted by kind.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Damage {
    /// Pages (R2004 on) that could not be read at all.
    pub pages_skipped: usize,
    /// Pages read only in part: their data ends early or stops decoding.
    pub pages_cut: usize,
    /// Pages whose data checksum fails, read as far as they decode.
    pub checksums_failed: usize,
    /// Sections cut short by the end of the file, read up to it.
    pub sections_cut: usize,
    /// Sections the file should have that could not be found, by name.
    pub sections_missing: Vec<String>,
    /// The page map or the section map could not be read: the data pages
    /// were found by a scan of the file.
    pub pages_scanned: bool,
    /// Runs of the object map that do not decode whole or whose CRC fails.
    pub map_runs_damaged: usize,
    /// Entries of the object map skipped: those after a run's fault.
    pub map_entries_skipped: usize,
    /// Objects whose own CRC fails, left out.
    pub objects_damaged: usize,
    /// Objects the map did not give, found by walking the objects' bytes.
    pub objects_found: usize,
    /// The file ends before its data does.
    pub cut_short: bool,
    /// Where each fault is (sections, pages, offsets): for the log and the
    /// agents' answer, never for a person's message.
    pub details: Vec<String>,
}

impl Damage {
    /// Nothing was found damaged.
    pub fn is_none(&self) -> bool {
        let mut bare = self.clone();
        bare.details.clear();
        bare == Damage::default()
    }

    fn note(&mut self, text: String) {
        // Bounded: a file of garbage gives a line for each page.
        if self.details.len() < 200 {
            self.details.push(text);
        }
    }
}

/// A damaged drawing's content as far as it could be read.
#[derive(Debug)]
pub struct Recovered {
    pub converted: Converted,
    pub damage: Damage,
}

/// Reads a damaged drawing as far as it can be read; refused (with the
/// reason in words) when it is not a drawing, is of a kind the reader does
/// not read, or nothing of it can be found.
pub fn recover(bytes: &[u8]) -> Result<Recovered, DwgError> {
    match catch_unwind(AssertUnwindSafe(|| recover_inner(bytes))) {
        Ok(result) => result,
        Err(_) => Err(DwgError::Corrupt(
            "its data could not be read past its damage".to_owned(),
        )),
    }
}

fn recover_inner(bytes: &[u8]) -> Result<Recovered, DwgError> {
    let v = container::version_of(bytes)?;
    let mut damage = Damage::default();
    let sections = match v {
        Version::R13 | Version::R14 | Version::R2000 => read_r13(bytes, &mut damage)?,
        Version::R2007 => r2007_pages::read(bytes, &mut damage)?,
        _ => read_r2004(bytes, v, &mut damage)?,
    };
    let classes =
        crate::classes::read(&sections.classes, v, sections.maintenance).unwrap_or_default();
    let mut map = read_map(&sections.handles, &mut damage);
    if sections.handles.is_empty() {
        damage.sections_missing.push(HANDLES.to_owned());
    }
    drop_damaged_objects(&sections.objects, v, &mut map, &mut damage);
    if !damage.is_none() || map.is_empty() {
        let from = objects_start(&sections, v, &map);
        walk(&sections.objects, from, v, &classes, &mut map, &mut damage);
    }
    if map.is_empty() {
        return Err(DwgError::Corrupt(
            "none of the drawing's objects could be found".to_owned(),
        ));
    }
    let converted = convert_sections(v, &sections, &map);
    Ok(Recovered { converted, damage })
}

fn le32(b: &[u8], at: usize) -> Option<u32> {
    let s = b.get(at..at.checked_add(4)?)?;
    Some(u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
}

fn base_sections(file: &[u8]) -> Sections {
    Sections {
        maintenance: *file.get(11).unwrap_or(&0),
        codepage: u16::from_le_bytes([
            *file.get(0x13).unwrap_or(&0),
            *file.get(0x14).unwrap_or(&0),
        ]),
        ..Default::default()
    }
}

/// R13 to R2000: the section locators, each section read up to the end of
/// the file.
fn read_r13(file: &[u8], damage: &mut Damage) -> Result<Sections, DwgError> {
    let mut s = base_sections(file);
    let Some(count) = le32(file, 0x15) else {
        return Err(DwgError::Corrupt(
            "the file ends inside its file header".to_owned(),
        ));
    };
    let count = count as usize;
    if count > 16 {
        return Err(DwgError::Corrupt(format!(
            "the file header lists {count} sections"
        )));
    }
    for i in 0..count {
        let at = 0x19 + i * 9;
        let (Some(&number), Some(seeker), Some(size)) =
            (file.get(at), le32(file, at + 1), le32(file, at + 5))
        else {
            damage.cut_short = true;
            damage.note(format!("the section locators end at {at}"));
            break;
        };
        let (seeker, size) = (seeker as usize, size as usize);
        let name = match number {
            0 => HEADER,
            1 => CLASSES,
            2 => HANDLES,
            _ => continue,
        };
        s.listed.insert(format!("{name} ({number})"), size as u64);
        let bytes = if seeker >= file.len() {
            damage.cut_short = true;
            if name != HANDLES {
                damage.sections_missing.push(name.to_owned());
            }
            damage.note(format!(
                "{name} starts at {seeker}, past the end of the file ({} bytes)",
                file.len()
            ));
            Vec::new()
        } else if seeker.saturating_add(size) > file.len() {
            damage.cut_short = true;
            damage.sections_cut += 1;
            damage.note(format!(
                "{name} at {seeker} of {size} bytes is cut short by the end of the file at {}",
                file.len()
            ));
            file[seeker..].to_vec()
        } else {
            file[seeker..seeker + size].to_vec()
        };
        match number {
            0 => s.header = bytes,
            1 => s.classes = bytes,
            _ => s.handles = bytes,
        }
    }
    s.objects = file.to_vec();
    Ok(s)
}

/// One data page as found in the file.
struct DataPage {
    section: u32,
    start: u64,
    data: Vec<u8>,
    cut: bool,
    checksum_ok: bool,
    /// The page's bytes in the file, its header included.
    length: usize,
}

/// The data page at `address`: None when the file has no data page there.
fn data_page(file: &[u8], address: usize) -> Option<DataPage> {
    let raw = file.get(address..address.checked_add(32)?)?;
    let mask = 0x4164_536b_u32 ^ address as u32;
    let mut head = [0u32; 8];
    for (i, h) in head.iter_mut().enumerate() {
        *h =
            u32::from_le_bytes([raw[4 * i], raw[4 * i + 1], raw[4 * i + 2], raw[4 * i + 3]]) ^ mask;
    }
    if head[0] != DATA_PAGE_TYPE {
        return None;
    }
    let data_size = head[2] as usize;
    // A page holds at most a page's data compressed (which can grow it a
    // little): more is a damaged size field.
    if data_size > MAX_PAGE_SIZE * 2 {
        return None;
    }
    let from = address + 32;
    let to = from.saturating_add(data_size).min(file.len());
    let data = file.get(from..to).unwrap_or_default().to_vec();
    let cut = data.len() < data_size;
    let checksum_ok = !cut && page_checksum(0, &data) == head[7];
    Some(DataPage {
        section: head[1],
        start: u64::from(head[4]) | u64::from(head[5]) << 32,
        data,
        cut,
        checksum_ok,
        length: (32 + data_size).div_ceil(0x20) * 0x20,
    })
}

/// A page's data decompressed as far as it decodes, its faults counted.
fn page_bytes(page: &DataPage, size: usize, label: &str, damage: &mut Damage) -> Vec<u8> {
    let (bytes, whole) = lz::decompress_partial(&page.data, size);
    if !page.checksum_ok && !page.cut {
        damage.checksums_failed += 1;
        damage.note(format!("{label}: the data checksum fails"));
    }
    if page.cut || !whole {
        damage.pages_cut += 1;
        let why = if page.cut {
            "its data ends early"
        } else {
            "its data stops decoding"
        };
        damage.note(format!("{label}: read {} bytes, {why}", bytes.len()));
    }
    if page.cut {
        damage.cut_short = true;
    }
    bytes
}

/// R2004 on: the sections through the page and section maps, or found by a
/// scan of the pages when the maps cannot be read.
fn read_r2004(file: &[u8], v: Version, damage: &mut Damage) -> Result<Sections, DwgError> {
    if le32(file, 0x18).is_some_and(|security| security & 1 != 0) {
        return Err(DwgError::Unsupported(
            "a drawing saved with a password (its data is encrypted)".into(),
        ));
    }
    match mapped_sections(file) {
        Ok((addresses, infos)) => {
            let mut s = base_sections(file);
            for info in &infos {
                s.listed.insert(info.name.clone(), info.size);
            }
            for (name, target) in [
                (HEADER, &mut s.header),
                (CLASSES, &mut s.classes),
                (HANDLES, &mut s.handles),
                (OBJECTS, &mut s.objects),
            ] {
                match infos.iter().find(|i| i.name == name) {
                    Some(info) if info.encrypted != 1 => {
                        *target = section_data(file, info, &addresses, damage);
                    }
                    _ => {
                        if name != HANDLES {
                            damage.sections_missing.push(name.to_owned());
                        }
                        damage.note(format!("the section map has no readable {name}"));
                    }
                }
            }
            Ok(s)
        }
        Err(e) => {
            damage.pages_scanned = true;
            damage.note(format!(
                "the page or section map could not be read ({e}): the pages were found by a scan"
            ));
            scanned_sections(file, v, damage)
        }
    }
}

type Addresses = BTreeMap<u32, (u64, u32)>;

/// The page map's addresses and the section map's entries.
fn mapped_sections(file: &[u8]) -> Result<(Addresses, Vec<SectionInfo>), DwgError> {
    let header = container::r2004_header(file)?;
    let map = container::system_page(file, header.page_map_address as usize, PAGE_MAP_TYPE)?;
    let mut addresses: Addresses = BTreeMap::new();
    let mut address = 0x100u64;
    let mut at = 0;
    while at + 8 <= map.len() {
        let number = le32(&map, at).unwrap_or_default() as i32;
        let size = le32(&map, at + 4).unwrap_or_default();
        at += 8;
        if number < 0 {
            at += 16;
        } else if number > 0 {
            addresses.insert(number as u32, (address, size));
        }
        address = address.saturating_add(u64::from(size));
    }
    let (map_address, _) = addresses
        .get(&header.section_map_id)
        .copied()
        .ok_or_else(|| DwgError::Corrupt("the page map has no section map page".into()))?;
    let page = container::system_page(file, map_address as usize, SECTION_MAP_TYPE)?;
    let infos = container::section_map(&page)?;
    Ok((addresses, infos))
}

/// A data section's bytes, its pages read as far as they can be.
fn section_data(
    file: &[u8],
    info: &SectionInfo,
    addresses: &Addresses,
    damage: &mut Damage,
) -> Vec<u8> {
    let size = usize::try_from(info.size)
        .unwrap_or(usize::MAX)
        .min(container::size_limit(file));
    let mut out = vec![0u8; size];
    let page_size = (info.page_size as usize).clamp(1, MAX_PAGE_SIZE);
    for &(number, _, start) in &info.pages {
        let label = format!("{}: page {number}", info.name);
        let page = addresses
            .get(&number)
            .and_then(|&(address, _)| data_page(file, usize::try_from(address).ok()?));
        let Some(page) = page else {
            damage.pages_skipped += 1;
            if addresses
                .get(&number)
                .is_some_and(|&(address, _)| address >= file.len() as u64)
            {
                damage.cut_short = true;
            }
            damage.note(format!("{label}: not found as a data page"));
            continue;
        };
        let Ok(start) = usize::try_from(start) else {
            continue;
        };
        if start >= size {
            continue;
        }
        let want = page_size.min(size - start);
        let bytes = if info.compressed {
            page_bytes(&page, page_size.max(want), &label, damage)
        } else {
            page.data.clone()
        };
        let n = want.min(bytes.len());
        out[start..start + n].copy_from_slice(&bytes[..n]);
    }
    out
}

/// The sections of a file whose maps cannot be read: every data page found
/// by a scan, the sections told apart by their content (the header
/// variables' and classes' sentinels, the objects' first word 0x0dca, the
/// object map the one that decodes as one).
fn scanned_sections(file: &[u8], v: Version, damage: &mut Damage) -> Result<Sections, DwgError> {
    let mut pages: BTreeMap<u32, Vec<DataPage>> = BTreeMap::new();
    let mut address = 0x100usize;
    while address + 32 <= file.len() {
        match data_page(file, address) {
            Some(page) if (1..=64).contains(&page.section) => {
                address += page.length;
                pages.entry(page.section).or_default().push(page);
            }
            _ => address += 0x20,
        }
    }
    if pages.is_empty() {
        return Err(DwgError::Corrupt(
            "none of the drawing's data pages could be found".to_owned(),
        ));
    }
    let mut bytes: BTreeMap<u32, Vec<u8>> = BTreeMap::new();
    for (&id, list) in &pages {
        let mut out: Vec<u8> = Vec::new();
        for page in list {
            let label = format!("section {id}: the page at offset {}", page.start);
            let data = page_bytes(page, MAX_PAGE_SIZE, &label, damage);
            let Ok(start) = usize::try_from(page.start) else {
                continue;
            };
            let end = start.saturating_add(data.len());
            if end > container::size_limit(file) {
                continue;
            }
            if out.len() < end {
                out.resize(end, 0);
            }
            out[start..end].copy_from_slice(&data);
        }
        bytes.insert(id, out);
    }
    let mut s = base_sections(file);
    let mut take = |test: &dyn Fn(&[u8]) -> bool| -> Option<Vec<u8>> {
        let id = *bytes.iter().find(|(_, b)| test(b))?.0;
        bytes.remove(&id)
    };
    s.header = take(&|b| b.starts_with(&HEADER_SENTINEL)).unwrap_or_default();
    s.classes = take(&|b| b.starts_with(&CLASSES_SENTINEL)).unwrap_or_default();
    s.objects = take(&|b| b.starts_with(&0x0dcau32.to_le_bytes())).unwrap_or_default();
    // The object map: the rest's section that decodes to the most entries.
    let mut best: Option<(u32, usize)> = None;
    for (&id, b) in &bytes {
        let n = read_map(b, &mut Damage::default()).len();
        if n > 0 && best.is_none_or(|(_, m)| n > m) {
            best = Some((id, n));
        }
    }
    if let Some((id, _)) = best {
        s.handles = bytes.remove(&id).unwrap_or_default();
    }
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
        return Err(DwgError::Corrupt(format!(
            "the {} drawing's objects could not be found",
            v.name()
        )));
    }
    Ok(s)
}

/// The object map read up to each run's fault: entries after it skipped.
fn read_map(data: &[u8], damage: &mut Damage) -> BTreeMap<u64, u64> {
    let mut map = BTreeMap::new();
    let mut at = 0;
    while let (Some(&hi), Some(&lo)) = (data.get(at), data.get(at + 1)) {
        let size = usize::from(u16::from_be_bytes([hi, lo]));
        if size <= 2 {
            break;
        }
        let whole = at + size <= data.len();
        let end = (at + size).min(data.len());
        let stored = data
            .get(end..end + 2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]));
        let crc_ok = whole && stored == Some(crc16(0xC0C1, &data[at..end]));
        let run = &data[..end];
        let mut p = at + 2;
        let mut handle: i64 = 0;
        let mut location: i64 = 0;
        let mut fault = None;
        while p < end {
            let h = modular_char(run, &mut p, false);
            let l = modular_char(run, &mut p, true);
            let (Ok(h), Ok(l)) = (h, l) else {
                fault = Some("an entry does not decode");
                break;
            };
            handle = handle.saturating_add(h);
            location = location.saturating_add(l);
            if handle < 0 || location < 0 {
                fault = Some("an entry is negative");
                break;
            }
            map.insert(handle as u64, location as u64);
        }
        if fault.is_some() {
            // Each entry takes two bytes at least.
            damage.map_entries_skipped += (end.saturating_sub(p) / 2).max(1);
        }
        let why = match fault {
            Some(why) => why,
            None if !whole => "it is cut short",
            None => "its CRC fails",
        };
        if fault.is_some() || !crc_ok {
            damage.map_runs_damaged += 1;
            damage.note(format!("the object map's run at {at}: {why}"));
        }
        if !whole {
            break;
        }
        at = end + 2;
    }
    map
}

/// The end (after its CRC) of the object at `at` when its size and CRC hold.
fn object_end(objects: &[u8], at: usize, v: Version, max_size: usize) -> Option<usize> {
    let mut p = at;
    let size = usize::try_from(modular_short(objects, &mut p).ok()?).ok()?;
    if size == 0 || size > max_size {
        return None;
    }
    if v >= Version::R2010 {
        modular_char(objects, &mut p, false).ok()?;
    }
    let end = p.checked_add(size)?;
    let crc = objects.get(end..end.checked_add(2)?)?;
    let stored = u16::from_le_bytes([crc[0], crc[1]]);
    (stored == crc16(0xC0C1, &objects[at..end])).then_some(end + 2)
}

/// Leaves out the map's objects whose own CRC fails (their data was
/// changed), unless none passes (a file of a writer that fills the CRC
/// otherwise: then none is judged by it).
fn drop_damaged_objects(
    objects: &[u8],
    v: Version,
    map: &mut BTreeMap<u64, u64>,
    damage: &mut Damage,
) {
    let failing: Vec<u64> = map
        .iter()
        .filter(|&(_, &offset)| {
            usize::try_from(offset)
                .ok()
                .and_then(|at| object_end(objects, at, v, usize::MAX))
                .is_none()
        })
        .map(|(&handle, _)| handle)
        .collect();
    if failing.len() == map.len() {
        return;
    }
    for handle in failing {
        if let Some(offset) = map.remove(&handle) {
            damage.objects_damaged += 1;
            damage.note(format!(
                "the object {handle:X} at {offset}: its CRC fails or it is cut short"
            ));
            if usize::try_from(offset)
                .ok()
                .is_none_or(|at| at >= objects.len())
            {
                damage.cut_short = true;
            }
        }
    }
}

/// Where the objects start: the map's first object, else after the
/// sections before them (R13 to R2000), else after the objects section's
/// first word 0x0dca (at its start when it has none: the R2007 test
/// writer's).
fn objects_start(sections: &Sections, v: Version, map: &BTreeMap<u64, u64>) -> usize {
    if let Some(first) = map.values().min() {
        return usize::try_from(*first).unwrap_or(usize::MAX);
    }
    if v > Version::R2000 {
        let word = sections.objects.starts_with(&0x0dcau32.to_le_bytes());
        return if word { 4 } else { 0 };
    }
    // The R13 file's sections lie before the objects: after the header
    // and the classes, wherever their bytes are found.
    let after = |bytes: &[u8]| {
        if bytes.len() < 16 {
            return None;
        }
        let needle = &bytes[..16];
        sections
            .objects
            .windows(16)
            .position(|w| w == needle)
            .map(|at| at + bytes.len())
    };
    after(&sections.classes)
        .or_else(|| after(&sections.header))
        .unwrap_or(0)
}

/// Walks the objects' bytes object by object from `from`, adding the
/// objects the map does not give; past a fault it looks for the next
/// object whose size and CRC hold (and whose next one does too).
fn walk(
    objects: &[u8],
    from: usize,
    v: Version,
    classes: &[Class],
    map: &mut BTreeMap<u64, u64>,
    damage: &mut Damage,
) {
    let known: BTreeSet<u64> = map.values().copied().collect();
    let mut at = from;
    while at < objects.len() {
        let next = match object_end(objects, at, v, usize::MAX) {
            Some(end) => Some((at, end)),
            None => resync(objects, at + 1, v),
        };
        let Some((start, end)) = next else {
            break;
        };
        if !known.contains(&(start as u64))
            && let Ok(o) = frame::read(objects, start, v, classes)
            && !map.contains_key(&o.handle)
        {
            map.insert(o.handle, start as u64);
            damage.objects_found += 1;
        }
        at = end;
    }
}

/// The next object from `from` on (within 16 KiB) whose size and CRC
/// hold, and whose next one's do too: where a walk goes on past a fault.
fn resync(objects: &[u8], from: usize, v: Version) -> Option<(usize, usize)> {
    const SEARCH: usize = 0x4000;
    const SEARCH_SIZE: usize = 0x8000;
    for p in from..objects.len().min(from.saturating_add(SEARCH)) {
        let Some(end) = object_end(objects, p, v, SEARCH_SIZE) else {
            continue;
        };
        if end >= objects.len() || object_end(objects, end, v, SEARCH_SIZE).is_some() {
            return Some((p, end));
        }
    }
    None
}

#[path = "recover_r2007.rs"]
mod r2007_pages;

#[cfg(test)]
#[path = "recover_tests.rs"]
mod tests;
