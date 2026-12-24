// SPDX-License-Identifier: MIT
//! The data storage section of R2013 and later (the specification's
//! chapter 24): file segments found through the segment index; the data
//! index points at the data records of the data segments, each with the
//! handle of its object. The B-rep record of a solid or region is such a
//! record (its binary form); a large one is a blob over several pages.
//! [`brep_records`] reads those records, [`write`] writes the section with
//! the regions' bodies (mitcad#4877).

use std::collections::BTreeMap;

use crate::DwgError;

/// The signature of the section's file header: the bytes `jard`, as every
/// data storage section of the format's own R2013 and R2018 drawings in
/// `mitcad_testfiles` starts (mitcad#4877: the writer's `Acsd` was
/// reported as a signature mismatch by a strict reader). The
/// specification names the field without its value.
pub const SIGNATURE: u32 = u32::from_le_bytes(*b"jard");

/// The size of a file segment's header.
pub const SEGMENT_HEADER: usize = 48;
/// The signature of a file segment.
pub const SEGMENT_SIGNATURE: u16 = 0xd5ac;
/// A data record that refers to a blob of pages.
pub const BLOB_REFERENCE: u32 = 0xbb10_6bb1;

fn corrupt(msg: impl Into<String>) -> DwgError {
    DwgError::Corrupt(format!("data storage: {}", msg.into()))
}

fn u32_at(b: &[u8], at: usize) -> Result<u32, DwgError> {
    crate::container::span(b, at, 4)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]))
        .ok_or_else(|| corrupt(format!("ends before byte {}", at.saturating_add(4))))
}

fn u64_at(b: &[u8], at: usize) -> Result<u64, DwgError> {
    Ok(u64::from(u32_at(b, at)?) | u64::from(u32_at(b, at + 4)?) << 32)
}

/// A file segment: where it starts and its name.
#[derive(Clone, Debug)]
struct Segment {
    start: usize,
    name: String,
    size: usize,
    /// Where the object data starts, from the segment's start (the
    /// header's object data alignment offset, in 16 bytes).
    object_data: usize,
}

fn segment(data: &[u8], start: usize) -> Result<Segment, DwgError> {
    let head = crate::container::span(data, start, SEGMENT_HEADER)
        .ok_or_else(|| corrupt(format!("a segment at {start} past the end")))?;
    if u16::from_le_bytes([head[0], head[1]]) != SEGMENT_SIGNATURE {
        return Err(corrupt(format!("no segment signature at {start}")));
    }
    Ok(Segment {
        start,
        name: crate::bits::latin1(&head[2..8]),
        size: u32_at(head, 16)? as usize,
        object_data: (u32_at(head, 36)? as usize) << 4,
    })
}

/// The data records of the section, by object handle: every record whose
/// bytes are the binary B-rep form (the other records hold properties).
pub fn brep_records(data: &[u8]) -> Result<BTreeMap<u64, Vec<u8>>, DwgError> {
    let index_offset = u32_at(data, 24)? as usize;
    let index_count = u32_at(data, 32)? as usize;
    let data_index = u32_at(data, 40)? as usize;
    // The segment index: each segment's offset and size.
    let index = segment(data, index_offset)?;
    if index.name != "segidx" {
        return Err(corrupt(format!(
            "the segment index is named {:?}",
            index.name
        )));
    }
    // Each entry takes 12 bytes of the section: no more than it holds.
    let mut segments = Vec::with_capacity(index_count.min(data.len() / 12));
    for i in 0..index_count {
        let at = index.start + SEGMENT_HEADER + 12 * i;
        let offset = u64_at(data, at)? as usize;
        segments.push(offset);
    }
    let seg = |i: usize| -> Result<Segment, DwgError> {
        let start = *segments
            .get(i)
            .ok_or_else(|| corrupt(format!("segment {i} is not in the index")))?;
        segment(data, start)
    };
    let datidx = seg(data_index)?;
    if datidx.name != "datidx" {
        return Err(corrupt(format!(
            "the data index is named {:?}",
            datidx.name
        )));
    }
    let base = datidx.start + SEGMENT_HEADER;
    let count = u32_at(data, base)? as usize;
    // Each data segment's record headers.
    let mut by_segment: BTreeMap<usize, Vec<usize>> = BTreeMap::new();
    for i in 0..count {
        let at = base + 8 + 12 * i;
        let segment_index = u32_at(data, at)? as usize;
        let local = u32_at(data, at + 4)? as usize;
        if segment_index != 0 {
            by_segment.entry(segment_index).or_default().push(local);
        }
    }
    let mut out = BTreeMap::new();
    for (index, mut locals) in by_segment {
        let s = seg(index)?;
        if s.name != "_data_" {
            continue;
        }
        locals.sort_unstable();
        // The record headers, at their local offsets after the segment's
        // header; the records from the object data's start (drawings put
        // it at the header's alignment offset, a multiple of 16 bytes).
        let mut headers = Vec::new();
        for &local in &locals {
            let at = s.start + SEGMENT_HEADER + local;
            headers.push((u64_at(data, at + 8)?, u32_at(data, at + 16)? as usize));
        }
        let data_start = s.start + s.object_data.max(SEGMENT_HEADER + 20 * locals.len());
        let segment_end = s.start + s.size;
        let mut starts: Vec<usize> = headers.iter().map(|h| data_start + h.1).collect();
        starts.sort_unstable();
        for &(handle, local) in &headers {
            let at = data_start + local;
            let next = starts
                .iter()
                .copied()
                .find(|&p| p > at)
                .unwrap_or(segment_end);
            let max = next.saturating_sub(at);
            let size = u32_at(data, at)?;
            let bytes = if size == BLOB_REFERENCE {
                blob(data, at + 4, &seg)?
            } else if (size as usize) + 4 <= max {
                // The space ends at the next record or the segment's
                // declared end, which may lie past the section's bytes
                // (mitcad#939, a fuzz finding): the record must be in them.
                crate::container::span(data, at + 4, size as usize)
                    .ok_or_else(|| {
                        corrupt(format!("the record of handle {handle:X} lies past the end"))
                    })?
                    .to_vec()
            } else {
                return Err(corrupt(format!(
                    "the record of handle {handle:X} is larger than its space"
                )));
            };
            if crate::solid::is_binary(&bytes) {
                out.insert(handle, bytes);
            }
        }
    }
    Ok(out)
}

/// The bytes of a blob: its pages, each a blob segment.
fn blob(
    data: &[u8],
    at: usize,
    seg: &dyn Fn(usize) -> Result<Segment, DwgError>,
) -> Result<Vec<u8>, DwgError> {
    let total = u64_at(data, at)? as usize;
    let pages = u32_at(data, at + 8)? as usize;
    if total > data.len() {
        return Err(corrupt(format!("a blob of {total} bytes")));
    }
    let mut out = Vec::with_capacity(total);
    for i in 0..pages {
        let index = u32_at(data, at + 32 + 8 * i)? as usize;
        let s = seg(index)?;
        let body = s.start + SEGMENT_HEADER;
        let size = u64_at(data, body + 24)? as usize;
        let bytes = crate::container::span(data, body + 32, size)
            .ok_or_else(|| corrupt("a blob page past the end"))?;
        // At most the blob's total: a page count may repeat one page far
        // beyond it (mitcad#939).
        let take = bytes.len().min(total - out.len());
        out.extend_from_slice(&bytes[..take]);
        if out.len() == total {
            break;
        }
    }
    Ok(out)
}

/// The file header's room, as the format's own files have it.
const FILE_HEADER: usize = 0x80;

fn put32(out: &mut Vec<u8>, values: &[u32]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

fn put64(out: &mut Vec<u8>, values: &[u64]) {
    for v in values {
        out.extend_from_slice(&v.to_le_bytes());
    }
}

/// A file segment's header: its name, its index and `fifth` (the storage's
/// revision that wrote it); its size is filled in by [`pad`].
fn segment_header(name: &str, index: u32, fifth: u32) -> Vec<u8> {
    let mut h = SEGMENT_SIGNATURE.to_le_bytes().to_vec();
    let mut n = name.as_bytes().to_vec();
    n.resize(6, 0);
    h.extend_from_slice(&n);
    put32(&mut h, &[index, 0, 0, 0, fifth, 0, 0, 0]);
    h.extend_from_slice(&[0x55; 8]);
    h
}

/// A segment filled up to a multiple of 0x80 bytes, its size in its header.
fn pad(mut s: Vec<u8>) -> Vec<u8> {
    let size = s.len().div_ceil(0x80) * 0x80;
    s.resize(size, 0x70);
    s[16..20].copy_from_slice(&(size as u32).to_le_bytes());
    s
}

/// A segment's bytes filled with `fill` up to a multiple of 16, and that
/// place, in 16 bytes, written in its header at `field`.
fn aligned(s: &mut Vec<u8>, fill: u8, field: usize) {
    s.resize(s.len().div_ceil(16) * 16, fill);
    let at = (s.len() >> 4) as u32;
    s[field..field + 4].copy_from_slice(&at.to_le_bytes());
}

/// The section's file header: the segment index (its place and how many
/// entries it has) and the schema, data and search indexes' segments; its
/// size last.
fn file_header(segidx_at: usize, segments: u32, schidx: u32, datidx: u32, search: u32) -> Vec<u8> {
    let mut out = Vec::new();
    let at = segidx_at as u32;
    put32(
        &mut out,
        &[
            SIGNATURE,
            FILE_HEADER as u32,
            2,
            2,
            0,
            1,
            at,
            0,
            segments,
            schidx,
            datidx,
            search,
            0,
            0,
        ],
    );
    out.resize(FILE_HEADER, 0);
    out
}

/// The section with its size in its file header.
fn sized(mut out: Vec<u8>) -> Vec<u8> {
    let size = out.len() as u32;
    out[52..56].copy_from_slice(&size.to_le_bytes());
    out
}

/// Writes a data storage section holding `records`, bodies in the binary
/// form by their entities' handles: the file header, the segment index,
/// the data index, the data segment, and what a strict reader needs to
/// find a body (without it, it takes the entity as one without a body):
/// the schema index, the schemas and the search data. Without records, a
/// section of empty indexes.
pub fn write(records: &[(u64, Vec<u8>)]) -> Vec<u8> {
    if records.is_empty() {
        return without_records();
    }
    // The segments by their index; the first entry of the index is empty.
    const SEGIDX: u32 = 1;
    const DATIDX: u32 = 2;
    const DATA: u32 = 3;
    const SCHIDX: u32 = 4;
    const SCHDAT: u32 = 5;
    const SEARCH: u32 = 6;
    let mut data = segment_header("_data_", DATA, 1);
    let mut datidx = segment_header("datidx", DATIDX, 1);
    put32(&mut datidx, &[records.len() as u32, 0]);
    let mut offset = 0u32;
    for (handle, bytes) in records {
        let local = (data.len() - SEGMENT_HEADER) as u32;
        // Of the schema 0, the bodies'.
        put32(&mut datidx, &[DATA, local, 0]);
        // The record header's own size, then a fixed 1.
        put32(&mut data, &[RECORD_HEADER, 1]);
        put64(&mut data, &[*handle]);
        put32(&mut data, &[offset]);
        offset += bytes.len() as u32 + 4;
    }
    // The object data from a multiple of 16 bytes, as drawings have it.
    aligned(&mut data, 0x62, 36);
    for (_, bytes) in records {
        put32(&mut data, &[bytes.len() as u32]);
        data.extend_from_slice(bytes);
    }
    let segments = [
        pad(datidx),
        pad(data),
        pad(schema_index(SCHIDX, SCHDAT)),
        pad(schemas(SCHDAT)),
        pad(search(SEARCH, records)),
    ];
    let segidx_at = FILE_HEADER;
    // Its header and seven entries of 12 bytes.
    let segidx_size = (SEGMENT_HEADER + 12 * 7).div_ceil(0x80) * 0x80;
    let mut segidx = segment_header("segidx", SEGIDX, 1);
    let entry = |s: &mut Vec<u8>, at: usize, size: usize| {
        put64(s, &[at as u64]);
        put32(s, &[size as u32]);
    };
    entry(&mut segidx, 0, 0);
    entry(&mut segidx, segidx_at, segidx_size);
    let mut at = segidx_at + segidx_size;
    for s in &segments {
        entry(&mut segidx, at, s.len());
        at += s.len();
    }
    let mut out = file_header(segidx_at, 7, SCHIDX, DATIDX, SEARCH);
    out.extend(pad(segidx));
    for s in segments {
        out.extend(s);
    }
    sized(out)
}

/// The size of a data record's header.
const RECORD_HEADER: u32 = 20;

/// The names of the schemas, as every data storage section of the format's
/// own drawings lists them: the bodies', the thumbnails' and the four of
/// single properties.
const SCHEMA_NAMES: [&str; 6] = [
    "AcDb3DSolid_ASM_Data",
    "AcDb_Thumbnail_Schema",
    "AcDbDs::TreatedAsObjectDataSchema",
    "AcDbDs::LegacySchema",
    "AcDbDs::IndexedPropertySchema",
    "AcDbDs::HandleAttributeSchema",
];

/// The names of the schemas' properties, by their place.
const PROPERTY_NAMES: [&str; 8] = [
    "AcDbDs::ID",
    "ASM_Data",
    "AcDbDs::ID",
    "Thumbnail_Data",
    "AcDbDs::TreatedAsObjectData",
    "AcDbDs::Legacy",
    "AcDs:Indexable",
    "AcDbDs::HandleAttribute",
];

/// The records of single properties before the schemas, each its size (8)
/// and its value, which the schemas name by their place: the thumbnails'
/// identifier's (0, 1), the bodies' own (2, 3), the thumbnails' own (4, 5),
/// the bodies' identifier's (6, 7).
const PROPERTY_VALUES: [u32; 8] = [1, 0, 1, 1, 1, 1, 1, 0];

/// The schema each of [`PROPERTY_VALUES`] is a value of.
const VALUE_SCHEMAS: [u32; 8] = [4, 5, 2, 3, 2, 3, 4, 5];

/// Each schema's place in the schemas' data: the property values take 0x40
/// bytes, the two schemas of two properties 0x40 each, those of one 0x12.
const SCHEMA_PLACES: [u32; 6] = [0x40, 0x80, 0xc0, 0xd2, 0xe4, 0xf6];

/// Zero-ended names after their count.
fn names(out: &mut Vec<u8>, list: &[&str]) {
    put32(out, &[list.len() as u32]);
    for name in list {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
    }
}

/// The schema index: where each schema and each property value is in the
/// schemas' segment (`data`), then the schemas' names.
fn schema_index(index: u32, data: u32) -> Vec<u8> {
    let mut s = segment_header("schidx", index, 1);
    put32(&mut s, &[SCHEMA_PLACES.len() as u32, 0]);
    for (k, at) in (0u32..).zip(SCHEMA_PLACES) {
        put32(&mut s, &[k, data, at]);
    }
    // The specification's fixed value.
    put64(&mut s, &[0x0a_f10c]);
    put32(&mut s, &[VALUE_SCHEMAS.len() as u32, 0]);
    for (k, schema) in (0u32..).zip(VALUE_SCHEMAS) {
        put32(&mut s, &[data, 8 * k, schema]);
    }
    aligned(&mut s, 0x70, 32);
    names(&mut s, &SCHEMA_NAMES);
    s
}

/// The schemas ([`SCHEMA_NAMES`]) and the property values they name.
fn schemas(index: u32) -> Vec<u8> {
    fn short(out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let mut s = segment_header("schdat", index, 1);
    for value in PROPERTY_VALUES {
        put32(&mut s, &[8, value]);
    }
    // The bodies' and the thumbnails': their own values, then two
    // properties: the identifier (type 10, with two values) and the data
    // (type 15).
    for (own, name, values) in [([2, 3], 0, [6, 7]), ([4, 5], 2, [0, 1])] {
        short(&mut s, 2);
        put64(&mut s, &own);
        short(&mut s, 2);
        put32(&mut s, &[0, name, 10]);
        short(&mut s, 2);
        put64(&mut s, &values);
        put32(&mut s, &[0, name + 1, 15]);
        short(&mut s, 0);
    }
    // Those of one property: a bit (type 1).
    for name in [4, 5, 6] {
        short(&mut s, 0);
        short(&mut s, 1);
        put32(&mut s, &[0, name, 1]);
        short(&mut s, 0);
    }
    // The handle attribute: a byte (type 7) with its flags 8, their value
    // 1, and one value, 0.
    short(&mut s, 0);
    short(&mut s, 1);
    put32(&mut s, &[8, 7, 7, 1]);
    short(&mut s, 1);
    s.push(0);
    aligned(&mut s, 0x73, 32);
    names(&mut s, &PROPERTY_NAMES);
    s
}

/// The search data of the bodies' schema: each record's index, and by each
/// handle its record's index.
fn search(index: u32, records: &[(u64, Vec<u8>)]) -> Vec<u8> {
    let mut s = segment_header("search", index, 1);
    let n = records.len() as u64;
    put32(&mut s, &[1, 0]);
    put64(&mut s, &[n]);
    for k in 0..n {
        put64(&mut s, &[k]);
    }
    put32(&mut s, &[1, 0, n as u32]);
    for (k, (handle, _)) in (0u64..).zip(records) {
        put64(&mut s, &[*handle, 1, k]);
    }
    s
}

/// A section without records: the segment index, the data index and a data
/// segment, all empty.
fn without_records() -> Vec<u8> {
    // Segment 1: the data index; 2: the data; 0: the segment index.
    let mut data = segment_header("_data_", 2, 2);
    aligned(&mut data, 0x62, 36);
    let data = pad(data);
    let mut datidx = segment_header("datidx", 1, 2);
    put32(&mut datidx, &[0, 0]);
    let datidx = pad(datidx);
    let mut segidx = segment_header("segidx", 0, 2);
    let mut at = FILE_HEADER;
    for size in [0x80, datidx.len(), data.len()] {
        put64(&mut segidx, &[at as u64]);
        put32(&mut segidx, &[size as u32]);
        at += size;
    }
    let mut out = file_header(FILE_HEADER, 3, 0, 1, 0);
    out.extend(pad(segidx));
    out.extend(datidx);
    out.extend(data);
    sized(out)
}

#[cfg(test)]
mod header_tests {
    use super::*;

    /// The section starts as the format's own files start it: `jard`, a
    /// file header of 0x80 bytes, the segment index after it; read back
    /// with its records.
    #[test]
    fn the_section_starts_with_its_signature() {
        let data = write(&[(0x2a, b"not a body".to_vec())]);
        assert_eq!(&data[..4], b"jard");
        assert_eq!(u32_at(&data, 4).unwrap(), 0x80);
        assert_eq!(u32_at(&data, 24).unwrap(), 0x80);
        assert_eq!(&data[0x82..0x88], b"segidx");
        assert_eq!(u32_at(&data, 52).unwrap() as usize, data.len());
        assert!(brep_records(&data).unwrap().is_empty());
        let empty = write(&[]);
        assert_eq!(u32_at(&empty, 52).unwrap() as usize, empty.len());
        assert!(brep_records(&empty).unwrap().is_empty());
    }

    /// A section with records has the schemas and the search data a strict
    /// reader finds a body by, at the places the format's own drawings
    /// have them: the schemas' names from 0xF0 of the schema index, the
    /// properties' from 0x140 of the schemas (the headers' own fields say
    /// so), each schema where the index says it is, and in the search data
    /// every record's handle with its index.
    #[test]
    fn the_schemas_and_the_search_data_are_those_of_the_format_s_drawings() {
        let records = vec![(0x2a, vec![1, 2, 3]), (0x115, vec![4; 40])];
        let data = write(&records);
        let segidx = u32_at(&data, 24).unwrap() as usize;
        assert_eq!(u32_at(&data, 32).unwrap(), 7);
        let place = |k: usize| u64_at(&data, segidx + SEGMENT_HEADER + 12 * k).unwrap() as usize;
        for (k, name) in ["segidx", "datidx", "_data_", "schidx", "schdat", "search"]
            .into_iter()
            .enumerate()
        {
            let s = segment(&data, place(k + 1)).unwrap();
            assert_eq!(s.name, name);
            assert_eq!(s.size % 0x80, 0, "{name}");
            assert_eq!(u32_at(&data, s.start + 8).unwrap() as usize, k + 1);
        }
        let (schidx, schdat, search) = (place(4), place(5), place(6));
        assert_eq!(u32_at(&data, 36).unwrap(), 4);
        assert_eq!(u32_at(&data, 40).unwrap(), 2);
        assert_eq!(u32_at(&data, 44).unwrap(), 6);
        assert_eq!(u32_at(&data, schidx + 32).unwrap(), 0xf);
        assert_eq!(u32_at(&data, schidx + 0xf0).unwrap(), 6);
        assert_eq!(
            &data[schidx + 0xf4..schidx + 0x108],
            b"AcDb3DSolid_ASM_Data"
        );
        assert_eq!(u32_at(&data, schdat + 32).unwrap(), 0x14);
        assert_eq!(u32_at(&data, schdat + 0x140).unwrap(), 8);
        // The last schema: flags 8 at its place in the index (0xF6), after
        // its two counts.
        let last = schdat + SEGMENT_HEADER + 0xf6;
        assert_eq!(u32_at(&data, last + 4).unwrap(), 8);
        assert_eq!(&data[last + 20..last + 26], &[1, 0, 0, 0x73, 0x73, 0x73]);
        // The search data: one schema, two records.
        let at = search + SEGMENT_HEADER;
        assert_eq!(u32_at(&data, at).unwrap(), 1);
        assert_eq!(u64_at(&data, at + 8).unwrap(), 2);
        let ids = at + 16 + 16 + 12;
        assert_eq!(u64_at(&data, ids).unwrap(), 0x2a);
        assert_eq!(u64_at(&data, ids + 24).unwrap(), 0x115);
        assert_eq!(u64_at(&data, ids + 40).unwrap(), 1);
    }
}

// The ASM test body needs the feature `solids`.
#[cfg(all(test, feature = "solids"))]
mod tests {
    use super::*;

    #[test]
    fn records_round_trip() {
        let asm = mitcad_asm::testdata::cube_blob();
        let mut older = mitcad_asm::asm::file::OLDER_MAGIC.to_vec();
        older.extend_from_slice(&asm[15..]);
        let records = vec![
            (0x2a, asm.clone()),
            (0x2b, older.clone()),
            (0x2c, b"not a body".to_vec()),
        ];
        let data = write(&records);
        let read = brep_records(&data).unwrap();
        assert_eq!(read.len(), 2);
        assert_eq!(read[&0x2a], asm);
        assert_eq!(read[&0x2b], older);
    }
}
