// SPDX-License-Identifier: MIT
//! A writer of drawings for the tests, without the 3D content's ASM code
//! (so that crates using the reader without the feature `solids`, the
//! drafting crate, can write their own test drawings): one object's
//! streams ([`ObjectWriter`]) and the container of every version
//! ([`container`]), as the specification describes them. The test
//! drawing of the import ([`crate::testfile`]) is written with them too.

use std::collections::BTreeMap;

use crate::Version;
use crate::bits::{BitWriter, write_modular_char, write_modular_short};
use crate::classes::Class;
use crate::container;
use crate::header::{HeaderVars, MAINTENANCE};
use crate::objmap::object_stream;

/// One object's streams while it is written.
pub struct ObjectWriter {
    pub v: Version,
    pub handle: u64,
    pub entity: bool,
    pub type_code: u16,
    pub data: BitWriter,
    pub strings: BitWriter,
    pub handles: BitWriter,
    /// Extended data: each application's handle and its data's bytes.
    pub eed: Vec<(u64, Vec<u8>)>,
    /// An entity's graphics (a proxy entity's proxy graphics).
    pub graphics: Option<Vec<u8>>,
}

impl ObjectWriter {
    pub fn new(v: Version, type_code: u16, handle: u64, entity: bool) -> Self {
        ObjectWriter {
            v,
            handle,
            entity,
            type_code,
            data: BitWriter::new(v),
            strings: BitWriter::new(v),
            handles: BitWriter::new(v),
            eed: Vec::new(),
            graphics: None,
        }
    }

    /// TV: in the data before R2007, in the string stream from then on.
    pub fn text(&mut self, s: &str) {
        if self.v >= Version::R2007 {
            self.strings.text16(s);
        } else {
            self.data.text(s);
        }
    }

    pub fn h(&mut self, code: u8, handle: u64) {
        self.handles.handle(code, handle);
    }

    /// The object's bytes: size, data and CRC (`has_ds` is the data
    /// storage's bit, which the common data writes).
    pub fn finish(self, has_ds: bool) -> Vec<u8> {
        let _ = has_ds;
        let v = self.v;
        let mut head = BitWriter::new(v);
        head.ot(self.type_code);
        let mut after = BitWriter::new(v);
        after.handle(0, self.handle);
        for (app, bytes) in &self.eed {
            after.bs(bytes.len() as i16).handle(5, *app).bytes(bytes);
        }
        after.bs(0);
        if self.entity {
            match &self.graphics {
                Some(g) => {
                    after.bit(true);
                    if v >= Version::R2010 {
                        after.bll(g.len() as u64);
                    } else {
                        after.rl(g.len() as u32);
                    }
                    after.bytes(g);
                }
                None => {
                    after.bit(false);
                }
            }
        }
        let mut rest = self.data;
        if v >= Version::R2007 {
            if self.strings.len > 0 {
                rest.append(&self.strings);
                let size = self.strings.len;
                if size >= 0x8000 {
                    // The long form: the high bits before the low ones.
                    rest.rs((size >> 15) as u16)
                        .rs((size & 0x7fff) as u16 | 0x8000);
                } else {
                    rest.rs(size as u16);
                }
                rest.bit(true);
            } else {
                rest.bit(false);
            }
        }
        let rl = v >= Version::R2000 && v <= Version::R2007 || v <= Version::R14;
        let endbit = head.len + after.len + rest.len + if rl { 32 } else { 0 };
        let mut all = head;
        if v >= Version::R2000 && v <= Version::R2007 {
            all.rl(endbit as u32);
            all.append(&after);
        } else if v <= Version::R14 {
            all.append(&after);
            all.rl(endbit as u32);
        } else {
            all.append(&after);
        }
        all.append(&rest);
        all.append(&self.handles);
        all.align();
        let mut out = Vec::new();
        write_modular_short(&mut out, all.data.len() as u64);
        if v >= Version::R2010 {
            write_modular_char(&mut out, (all.len - endbit) as u64);
        }
        out.extend_from_slice(&all.data);
        let crc = crate::crc::crc16(0xC0C1, &out);
        out.extend_from_slice(&crc.to_le_bytes());
        out
    }
}

/// A drawing of a version: its header variables, classes, objects (each
/// as [`ObjectWriter::finish`] gives it, by handle) and, from R2013 on,
/// the data storage's B-rep records.
pub fn container(
    v: Version,
    header: &HeaderVars,
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
    stored: &[(u64, Vec<u8>)],
) -> Vec<u8> {
    match v {
        Version::R13 | Version::R14 | Version::R2000 => write_r13(header, v, classes, objects),
        Version::R2007 => crate::r2007::write(header, classes, objects),
        _ => write_r2004(header, v, classes, objects, stored),
    }
}

fn write_r13(
    header: &HeaderVars,
    v: Version,
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
) -> Vec<u8> {
    let header = crate::header::write(v, header);
    let classes = crate::classes::write(classes, v);
    // The file header: the version, the locators (header, classes, object
    // map, an empty fourth), their CRC and the sentinel.
    let locators = 4;
    let start = 0x19 + 9 * locators + 2 + 16;
    let header_at = start;
    let classes_at = header_at + header.len();
    let objects_at = classes_at + classes.len();
    let (object_data, map) = object_stream(objects, Vec::new(), objects_at as u64);
    let map_at = objects_at + object_data.len();
    let map_bytes = crate::objmap::write(&map);
    let mut out = Vec::new();
    out.extend_from_slice(v.id().as_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, MAINTENANCE, 1]);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&[0x1b, 0x00]);
    out.extend_from_slice(&30u16.to_le_bytes());
    out.extend_from_slice(&(locators as u32).to_le_bytes());
    for (n, at, size) in [
        (0u8, header_at, header.len()),
        (1, classes_at, classes.len()),
        (2, map_at, map_bytes.len()),
        (3, 0, 0),
    ] {
        out.push(n);
        out.extend_from_slice(&(at as u32).to_le_bytes());
        out.extend_from_slice(&(size as u32).to_le_bytes());
    }
    let crc = crate::crc::crc16(0, &out) ^ 0x8101;
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&container::FILE_HEADER_END_SENTINEL);
    assert_eq!(out.len(), start);
    out.extend(header);
    out.extend(classes);
    out.extend(object_data);
    out.extend(map_bytes);
    out
}

/// One page of an R2004 file.
struct Page {
    number: u32,
    bytes: Vec<u8>,
}

fn pad32(mut b: Vec<u8>) -> Vec<u8> {
    b.resize(b.len().div_ceil(0x20) * 0x20, 0);
    b
}

fn system_page(kind: u32, data: &[u8]) -> Vec<u8> {
    let compressed = crate::lz::compress(data);
    let mut head = Vec::new();
    for v in [kind, data.len() as u32, compressed.len() as u32, 2, 0] {
        head.extend_from_slice(&v.to_le_bytes());
    }
    let sum = crate::crc::page_checksum(crate::crc::page_checksum(0, &head), &compressed);
    head[16..20].copy_from_slice(&sum.to_le_bytes());
    head.extend(compressed);
    pad32(head)
}

fn write_r2004(
    header: &HeaderVars,
    v: Version,
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
    stored: &[(u64, Vec<u8>)],
) -> Vec<u8> {
    let (object_data, map) = object_stream(objects, 0x0dcau32.to_le_bytes().to_vec(), 0);
    let mut sections: Vec<(&str, Vec<u8>, usize)> = vec![
        (container::HEADER, crate::header::write(v, header), 0x7400),
        (
            container::CLASSES,
            crate::classes::write(classes, v),
            0x7400,
        ),
        (container::HANDLES, crate::objmap::write(&map), 0x7400),
        // Small pages, so that the objects take several.
        (container::OBJECTS, object_data, 0x400),
    ];
    if v >= Version::R2013 {
        sections.push((
            container::DATA_STORAGE,
            crate::datastore::write(stored),
            0x7400,
        ));
    }
    // The data pages, from page 1, at 0x100 on.
    let mut pages: Vec<Page> = Vec::new();
    let mut address = 0x100u64;
    let mut described = Vec::new();
    for (id, (name, data, page_size)) in sections.iter().enumerate() {
        let mut list = Vec::new();
        for (k, chunk) in data.chunks(*page_size).enumerate() {
            let number = pages.len() as u32 + 1;
            let compressed = crate::lz::compress(chunk);
            let start = (k * page_size) as u64;
            let mut head = [0u32; 8];
            head[0] = container::DATA_PAGE_TYPE;
            head[1] = id as u32 + 1;
            head[2] = compressed.len() as u32;
            head[3] = (32 + compressed.len()).div_ceil(0x20) as u32 * 0x20;
            head[4] = start as u32;
            head[5] = (start >> 32) as u32;
            head[7] = crate::crc::page_checksum(0, &compressed);
            let mask = 0x4164_536b_u32 ^ address as u32;
            let mut bytes = Vec::new();
            for h in head {
                bytes.extend_from_slice(&(h ^ mask).to_le_bytes());
            }
            bytes.extend(compressed);
            let bytes = pad32(bytes);
            list.push((number, head[2], start));
            address += bytes.len() as u64;
            pages.push(Page { number, bytes });
        }
        described.push((
            name.to_string(),
            data.len() as u64,
            *page_size,
            id as u32 + 1,
            list,
        ));
    }
    // The section map.
    let mut smap = Vec::new();
    for v in [described.len() as u32, 2, 0x7400, 0, described.len() as u32] {
        smap.extend_from_slice(&v.to_le_bytes());
    }
    for (name, size, page_size, id, list) in &described {
        smap.extend_from_slice(&size.to_le_bytes());
        for v in [list.len() as u32, *page_size as u32, 1, 2, *id, 0] {
            smap.extend_from_slice(&v.to_le_bytes());
        }
        let mut n = name.as_bytes().to_vec();
        n.resize(64, 0);
        smap.extend(n);
        for (number, data_size, start) in list {
            smap.extend_from_slice(&number.to_le_bytes());
            smap.extend_from_slice(&data_size.to_le_bytes());
            smap.extend_from_slice(&start.to_le_bytes());
        }
    }
    let section_map_id = pages.len() as u32 + 2;
    let section_map = system_page(container::SECTION_MAP_TYPE, &smap);
    let page_map_id = section_map_id + 1;
    // The page map lists every page with its size, itself too; its size
    // depends on its own length, so it is made twice.
    let page_map = |own: u32| {
        let mut m = Vec::new();
        for p in &pages {
            m.extend_from_slice(&p.number.to_le_bytes());
            m.extend_from_slice(&(p.bytes.len() as u32).to_le_bytes());
        }
        for (n, size) in [
            (section_map_id, section_map.len() as u32),
            (page_map_id, own),
        ] {
            m.extend_from_slice(&n.to_le_bytes());
            m.extend_from_slice(&size.to_le_bytes());
        }
        system_page(container::PAGE_MAP_TYPE, &m)
    };
    let mut pm = page_map(0);
    for _ in 0..3 {
        pm = page_map(pm.len() as u32);
    }
    let section_map_at = address;
    let page_map_at = section_map_at + section_map.len() as u64;
    // The file header.
    let mut out = Vec::new();
    out.extend_from_slice(v.id().as_bytes());
    out.extend_from_slice(&[0, 0, 0, 0, 0, crate::header::maintenance_of(v), 0]);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&[0x1f, 0x00]);
    out.extend_from_slice(&30u16.to_le_bytes());
    out.extend_from_slice(&[0, 0, 0]);
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0u32.to_le_bytes());
    out.extend_from_slice(&0x80u32.to_le_bytes());
    out.resize(0x80, 0);
    let mut h = b"AcFssFcAJMB\0".to_vec();
    let total_pages = pages.len() as u32 + 2;
    let end = page_map_at + pm.len() as u64;
    for v in [0u32, 0x6c, 4, 0, 0, 0, 1, page_map_id] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    h.extend_from_slice(&end.to_le_bytes());
    h.extend_from_slice(&end.to_le_bytes());
    for v in [0u32, total_pages, 0x20, 0x80, 0x40, page_map_id] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    h.extend_from_slice(&(page_map_at - 0x100).to_le_bytes());
    for v in [section_map_id, total_pages, 0, 0] {
        h.extend_from_slice(&v.to_le_bytes());
    }
    assert_eq!(h.len(), 0x6c);
    let crc = crate::crc::crc32(0, &h);
    h[0x68..].copy_from_slice(&crc.to_le_bytes());
    let mask = container::magic_sequence(0x100);
    out.extend(h.iter().zip(&mask).map(|(a, b)| a ^ b));
    out.extend_from_slice(&mask[0x100 - 0x14..]);
    assert_eq!(out.len(), 0x100);
    for p in pages {
        out.extend(p.bytes);
    }
    out.extend(section_map);
    out.extend(pm);
    out
}
