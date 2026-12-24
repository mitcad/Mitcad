// SPDX-License-Identifier: MIT
//! The classes (the specification's chapter 10 and 5.8): the object types
//! from 500 on, each named by its DXF name (`MESH`, `PLANESURFACE`, ...).
//!
//! The layout around the records differs between the versions and the
//! specification's chapters do not agree on every width; the reader tries
//! the layouts it describes and takes the one whose records number the
//! classes from 500 on, each producing entities or objects.

use std::collections::BTreeMap;

use crate::bits::{BitReader, BitWriter, modular_char, modular_short};
use crate::container::CLASSES_SENTINEL;
use crate::objects::fixed_type_name;
use crate::{DwgError, Version};

/// A class.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Class {
    /// The object type of its objects (500 on).
    pub number: u16,
    /// What a program without the class may do with its objects (DXF 90).
    pub flags: u16,
    pub app_name: String,
    pub cpp_name: String,
    pub dxf_name: String,
    /// It produces entities (0x1F2), not objects (0x1F3).
    pub entity: bool,
}

/// One layout of the records.
#[derive(Clone, Copy, Debug)]
struct Layout {
    /// The extra fields of R2004 on are BL, BS, BS, BL, BL; else
    /// BL, BL, BL, BL, BL.
    short_versions: bool,
}

fn record(
    r: &mut BitReader,
    strings: &mut Option<BitReader>,
    v: Version,
    layout: Layout,
) -> Result<Class, DwgError> {
    let number = r.bs()? as u16;
    let flags = r.bs()? as u16;
    let mut text = |r: &mut BitReader| -> Result<String, DwgError> {
        match strings {
            Some(s) => s.text16(),
            None => r.text(),
        }
    };
    let app_name = text(r)?;
    let cpp_name = text(r)?;
    let dxf_name = text(r)?;
    r.bit()?;
    let item = r.bs()? as u16;
    if v >= Version::R2004 {
        r.bl()?;
        if layout.short_versions {
            r.bs()?;
            r.bs()?;
        } else {
            r.bl()?;
            r.bl()?;
        }
        r.bl()?;
        r.bl()?;
    }
    if item != 0x1f2 && item != 0x1f3 {
        return Err(DwgError::Corrupt(format!(
            "class {number} ({dxf_name}) has the item class id {item:#x}"
        )));
    }
    Ok(Class {
        number,
        flags,
        app_name,
        cpp_name,
        dxf_name,
        entity: item == 0x1f2,
    })
}

fn plausible(classes: &[Class]) -> bool {
    classes.iter().enumerate().all(|(i, c)| {
        usize::from(c.number) == 500 + i
            && !c.dxf_name.is_empty()
            && c.dxf_name.chars().all(|ch| ch.is_ascii_graphic())
    })
}

/// Reads the classes from the classes section (from its sentinel on).
pub fn read(section: &[u8], version: Version, maintenance: u8) -> Result<Vec<Class>, DwgError> {
    if section.is_empty() {
        return Ok(Vec::new());
    }
    if section.get(..16) != Some(&CLASSES_SENTINEL[..]) {
        return Err(DwgError::Corrupt("the classes have no sentinel".into()));
    }
    let size = section
        .get(16..20)
        .map(|s| u32::from_le_bytes([s[0], s[1], s[2], s[3]]) as usize)
        .ok_or_else(|| DwgError::Corrupt("the classes end after their sentinel".into()))?;
    let mut start = 20;
    if (matches!(version, Version::R2010 | Version::R2013) && maintenance > 3)
        || version >= Version::R2018
    {
        start += 4;
    }
    let data_end = (start + size).min(section.len());
    let mut last = None;
    for short_versions in [true, false] {
        let layout = Layout { short_versions };
        for (bit_size, long_max) in candidates(version) {
            match read_with(
                section, version, start, data_end, layout, bit_size, long_max,
            ) {
                Ok(classes) if plausible(&classes) => return Ok(classes),
                Ok(_) => {}
                Err(e) => last = Some(e),
            }
        }
        if version < Version::R2004 {
            break;
        }
    }
    Err(last.unwrap_or_else(|| DwgError::Corrupt("the classes do not number from 500".into())))
}

/// The layouts of the section's start: a bit size (R2007 on), the
/// maximum class number as BL instead of BS.
fn candidates(v: Version) -> Vec<(bool, bool)> {
    if v < Version::R2004 {
        return vec![(false, false)];
    }
    if v < Version::R2007 {
        return vec![(false, false), (false, true)];
    }
    vec![(true, false), (true, true), (false, false), (false, true)]
}

fn read_with(
    section: &[u8],
    v: Version,
    start: usize,
    data_end: usize,
    layout: Layout,
    bit_size: bool,
    long_max: bool,
) -> Result<Vec<Class>, DwgError> {
    let mut r = BitReader::at(section, v, start * 8, data_end * 8);
    let mut end = data_end * 8;
    let mut strings = None;
    if bit_size {
        let bits = r.rl()? as usize;
        // The bit size counts from the section's data, before or after
        // itself; either way the string stream ends just before it.
        for base in [start * 8, (start + 4) * 8] {
            let e = base + bits;
            if e <= data_end * 8
                && let Ok(Some(s)) = r.string_stream(e)
            {
                end = e;
                strings = Some(s);
                break;
            }
        }
        if strings.is_none() {
            return Err(DwgError::Corrupt("no string stream in the classes".into()));
        }
    }
    let mut out = Vec::new();
    if v >= Version::R2004 {
        if long_max {
            r.bl()?;
        } else {
            r.bs()?;
        }
        if !bit_size || !long_max {
            r.rc()?;
            r.rc()?;
        }
        r.bit()?;
    }
    let stop = match &strings {
        Some(s) => s.position().min(end),
        None => end,
    };
    // Records until the data runs out (a record takes at least 30 bits).
    while r.position() + 30 <= stop {
        out.push(record(&mut r, &mut strings, v, layout)?);
    }
    Ok(out)
}

/// A class of the format's own as its drawings record it: the DXF name,
/// the application that has it, its flags (DXF 90) and the drawing version
/// and maintenance release it came with.
struct Known {
    name: &'static str,
    app: &'static str,
    flags: u16,
    version: (i16, i16),
}

const fn known(name: &'static str, app: &'static str, flags: u16, version: (i16, i16)) -> Known {
    Known {
        name,
        app,
        flags,
        version,
    }
}

const DBX: &str = "ObjectDBX Classes";
const IMAGES: &str = "ISM";

/// The classes of the kinds the writer lays out, as the class records of
/// the format's own drawings have them (mitcad#6406): the same in every
/// drawing read of R2004 to R2018 but where [`facts`] says so. The writer
/// left these fields zero before; no drawing read has a table's or a
/// multileader's class so.
const KNOWN: &[Known] = &[
    known("ACDBDICTIONARYWDFLT", DBX, 0, (22, 42)),
    known("ACDBPLACEHOLDER", DBX, 0, (22, 42)),
    known("LAYOUT", DBX, 0, (22, 42)),
    known("PLOTSETTINGS", DBX, 0, (22, 42)),
    known("DICTIONARYVAR", DBX, 0, (20, 0)),
    known("SORTENTSTABLE", DBX, 0, (20, 0)),
    known("IDBUFFER", DBX, 0, (20, 0)),
    known("SPATIAL_FILTER", DBX, 0, (20, 0)),
    known("IMAGE", IMAGES, 2175, (20, 0)),
    known("IMAGEDEF", IMAGES, 0, (20, 0)),
    known("IMAGEDEF_REACTOR", IMAGES, 1, (20, 0)),
    known("RASTERVARIABLES", IMAGES, 0, (20, 0)),
    known("ACAD_TABLE", DBX, 1025, (25, 20)),
    known("TABLESTYLE", DBX, 4095, (25, 20)),
    known("FIELD", DBX, 1152, (25, 20)),
    known("FIELDLIST", DBX, 1152, (25, 20)),
    known("SCALE", DBX, 1153, (27, 1)),
    known("MULTILEADER", "ACDB_MLEADER_CLASS", 1025, (27, 25)),
    known("MLEADERSTYLE", "ACDB_MLEADERSTYLE_CLASS", 4095, (27, 25)),
    known("ACDB_MLEADEROBJECTCONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
    known("ACDB_TEXTOBJECTCONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
    known("ACDB_MTEXTOBJECTCONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
    known("ACDB_ALDIMOBJECTCONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
    known("ACDB_RADIMOBJECTCONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
    known("ACDB_BLKREFOBJECTCONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
    known("ACDB_HATCHSCALECONTEXTDATA_CLASS", DBX, 1153, (27, 0)),
];

/// A kind's class record in a file of `v`: its application, flags and
/// version; None for a class not of [`KNOWN`]. Two differ by the file's
/// version: a table style's flags in R2004, and a multileader style's
/// version, which is that of the file from R2010 on (the multileader's too:
/// its data changed with the style's; no drawing read has one there).
fn facts(name: &str, v: Version) -> Option<(&'static str, u16, (i16, i16))> {
    let k = KNOWN.iter().find(|k| k.name.eq_ignore_ascii_case(name))?;
    let mut out = (k.app, k.flags, k.version);
    match k.name {
        "TABLESTYLE" if v <= Version::R2004 => out.1 = 2047,
        "MULTILEADER" | "MLEADERSTYLE" => {
            out.2 = match v {
                Version::R2010 => (29, 2),
                Version::R2013 => (31, 125),
                Version::R2018 => (33, 155),
                _ => k.version,
            };
        }
        _ => {}
    }
    Some(out)
}

/// An object's type, from its bytes as a file has them (its size first).
fn type_of(bytes: &[u8], v: Version) -> Option<u16> {
    let mut p = 0;
    modular_short(bytes, &mut p).ok()?;
    if v >= Version::R2010 {
        modular_char(bytes, &mut p, false).ok()?;
    }
    BitReader::at(bytes, v, p * 8, bytes.len() * 8).ot().ok()
}

/// Writes the classes (the test files) as `read` reads them: R2004 on
/// with BS versions; R2007 on with a bit size counted from the data and
/// the names in a string stream. Their versions and object counts are
/// zero ([`write_counted`] writes them).
pub fn write(classes: &[Class], v: Version) -> Vec<u8> {
    let records: Vec<Record> = classes
        .iter()
        .map(|c| Record {
            app: &c.app_name,
            flags: c.flags,
            count: 0,
            version: (0, 0),
        })
        .collect();
    write_records(classes, &records, v)
}

/// Writes the classes of a drawing (mitcad#6406): each kind of the
/// format's own with the application, flags and version its class has in
/// the format's drawings ([`KNOWN`]), any other as given; from R2004 on
/// each with the number of its objects among `objects`.
pub(crate) fn write_counted(
    classes: &[Class],
    objects: &BTreeMap<u64, Vec<u8>>,
    v: Version,
) -> Vec<u8> {
    let mut counts: BTreeMap<u16, i32> = BTreeMap::new();
    for bytes in objects.values() {
        if let Some(code) = type_of(bytes, v) {
            *counts.entry(code).or_default() += 1;
        }
    }
    // The objects of a class: by its number, or by the fixed type of a kind
    // that has one too (a layout, a placeholder), as the format's drawings
    // count them.
    let count = |c: &Class| -> i32 {
        let fixed = (0u16..500)
            .find(|t| fixed_type_name(*t).is_some_and(|n| n.eq_ignore_ascii_case(&c.dxf_name)));
        [Some(c.number), fixed]
            .into_iter()
            .flatten()
            .filter_map(|t| counts.get(&t))
            .sum()
    };
    let records: Vec<Record> = classes
        .iter()
        .map(|c| {
            let (app, flags, version) =
                facts(&c.dxf_name, v).unwrap_or((c.app_name.as_str(), c.flags, (0, 0)));
            Record {
                app,
                flags,
                count: count(c),
                version,
            }
        })
        .collect();
    write_records(classes, &records, v)
}

/// What a class's record holds beside its number, names and item class.
struct Record<'a> {
    app: &'a str,
    flags: u16,
    count: i32,
    version: (i16, i16),
}

fn write_records(classes: &[Class], records: &[Record], v: Version) -> Vec<u8> {
    let mut w = BitWriter::new(v);
    let mut s = BitWriter::new(v);
    if v >= Version::R2004 {
        w.bs(classes.len() as i16 + 499).rc(0).rc(0).bit(true);
    }
    for (c, r) in classes.iter().zip(records) {
        w.bs(c.number as i16).bs(r.flags as i16);
        for name in [r.app, c.cpp_name.as_str(), c.dxf_name.as_str()] {
            if v >= Version::R2007 {
                s.text16(name);
            } else {
                w.text(name);
            }
        }
        w.bit(false).bs(if c.entity { 0x1f2 } else { 0x1f3 });
        if v >= Version::R2004 {
            w.bl(r.count).bs(r.version.0).bs(r.version.1).bl(0).bl(0);
        }
    }
    let mut body = BitWriter::new(v);
    if v >= Version::R2007 {
        let mut data = w.clone();
        data.append(&s);
        data.rs(s.len as u16).bit(true);
        // The bit size counts from the start of the section's data: the
        // 32 bits of the size field and the data.
        body.rl((data.len + 32) as u32);
        body.append(&data);
    } else {
        body = w;
    }
    body.align();
    let mut out = CLASSES_SENTINEL.to_vec();
    out.extend_from_slice(&(body.data.len() as u32).to_le_bytes());
    if (matches!(v, Version::R2010 | Version::R2013) && crate::header::maintenance_of(v) > 3)
        || v >= Version::R2018
    {
        out.extend_from_slice(&0u32.to_le_bytes());
    }
    out.extend_from_slice(&body.data);
    let crc = crate::crc::crc16(0xC0C1, &out[16..]);
    out.extend_from_slice(&crc.to_le_bytes());
    out.extend_from_slice(&crate::container::CLASSES_END_SENTINEL);
    if v >= Version::R2004 {
        // Eight zero bytes end the section; a strict reader takes the
        // file as damaged without them.
        out.extend_from_slice(&[0; 8]);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::ObjectWriter;

    /// A class record's fields after its names, read as the specification
    /// lays them out: its flags, item class, object count and version.
    fn fields(section: &[u8], v: Version, classes: usize) -> Vec<(u16, u16, i32, (i16, i16))> {
        let mut start = 20;
        if (matches!(v, Version::R2010 | Version::R2013) && crate::header::maintenance_of(v) > 3)
            || v >= Version::R2018
        {
            start += 4;
        }
        let mut r = BitReader::at(section, v, start * 8, section.len() * 8);
        if v >= Version::R2007 {
            r.rl().unwrap();
        }
        if v >= Version::R2004 {
            r.bs().unwrap();
            r.rc().unwrap();
            r.rc().unwrap();
            r.bit().unwrap();
        }
        (0..classes)
            .map(|_| {
                r.bs().unwrap();
                let flags = r.bs().unwrap() as u16;
                if v < Version::R2007 {
                    for _ in 0..3 {
                        r.text().unwrap();
                    }
                }
                r.bit().unwrap();
                let item = r.bs().unwrap() as u16;
                let (mut count, mut version) = (0, (0, 0));
                if v >= Version::R2004 {
                    count = r.bl().unwrap();
                    version = (r.bs().unwrap(), r.bs().unwrap());
                    r.bl().unwrap();
                    r.bl().unwrap();
                }
                (flags, item, count, version)
            })
            .collect()
    }

    /// A drawing's class records (mitcad#6406): a table's and a
    /// multileader's as the format's own drawings have them (their
    /// application, flags and version), a class of another program as
    /// given, each with the number of its objects from R2004 on.
    #[test]
    fn class_records_have_their_flags_versions_and_counts() {
        let class = |number, dxf: &str, entity| Class {
            number,
            flags: 129,
            app_name: "Another program".into(),
            cpp_name: format!("AcDb{number}"),
            dxf_name: dxf.into(),
            entity,
        };
        let classes = [
            class(500, "ACAD_TABLE", true),
            class(501, "MULTILEADER", true),
            class(502, "THING", false),
            class(503, "LAYOUT", false),
        ];
        for v in [
            Version::R2000,
            Version::R2004,
            Version::R2007,
            Version::R2010,
            Version::R2013,
            Version::R2018,
        ] {
            let mut objects = BTreeMap::new();
            for (h, code) in [
                (0x30, 500),
                (0x31, 502),
                (0x32, 502),
                (0x33, 0x13),
                (0x34, 0x52),
            ] {
                let entity = matches!(code, 500 | 0x13);
                objects.insert(h, ObjectWriter::new(v, code, h, entity).finish(false));
            }
            let section = write_counted(&classes, &objects, v);
            let counted = |n| if v >= Version::R2004 { n } else { 0 };
            let version = |x| if v >= Version::R2004 { x } else { (0, 0) };
            let mleader = match v {
                Version::R2010 => (29, 2),
                Version::R2013 => (31, 125),
                Version::R2018 => (33, 155),
                _ => (27, 25),
            };
            assert_eq!(
                fields(&section, v, 4),
                [
                    (1025, 0x1f2, counted(1), version((25, 20))),
                    (1025, 0x1f2, 0, version(mleader)),
                    (129, 0x1f3, counted(2), (0, 0)),
                    (0, 0x1f3, counted(1), version((22, 42))),
                ],
                "{v}"
            );
            let back = read(&section, v, crate::header::maintenance_of(v)).unwrap();
            let apps: Vec<&str> = back.iter().map(|c| c.app_name.as_str()).collect();
            assert_eq!(
                apps,
                [
                    "ObjectDBX Classes",
                    "ACDB_MLEADER_CLASS",
                    "Another program",
                    "ObjectDBX Classes"
                ],
                "{v}"
            );
            assert_eq!(back[2], classes[2], "{v}");
        }
    }

    #[test]
    fn a_section_of_the_sentinel_only_is_corrupt() {
        // The size after the sentinel was indexed directly (mitcad#931):
        // a panic.
        assert!(matches!(
            read(&CLASSES_SENTINEL, Version::R2000, 0),
            Err(DwgError::Corrupt(_))
        ));
        let mut short = CLASSES_SENTINEL.to_vec();
        short.extend([1, 2, 3]);
        for v in Version::ALL {
            assert!(read(&short, v, 0).is_err(), "{v}");
        }
    }
}
