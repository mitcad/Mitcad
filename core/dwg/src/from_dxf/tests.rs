// SPDX-License-Identifier: MIT
//! The writer against the reader: the 2D test drawing ([`crate::sample2d`])
//! read as DXF's groups, written back and read again gives the same groups
//! in every version written.

use mitcad_dxf::Pair;

use super::*;
use crate::sample2d::{self, handles};
use crate::to_dxf::convert;

/// The records of the groups: each `0` group with the groups up to the
/// next one.
fn records(pairs: &[Pair]) -> Vec<(&str, &[Pair])> {
    let mut out = Vec::new();
    let mut start = 0;
    for k in 1..=pairs.len() {
        if k == pairs.len() || pairs[k].code == 0 {
            out.push((pairs[start].value.as_str(), &pairs[start + 1..k]));
            start = k;
        }
    }
    out
}

fn value(groups: &[Pair], code: i32) -> Option<&str> {
    groups
        .iter()
        .find(|p| p.code == code)
        .map(|p| p.value.as_str())
}

/// A record's handle (group 5, 105 for a dimension style).
fn handle_of(groups: &[Pair]) -> Option<&str> {
    groups
        .iter()
        .take_while(|p| p.code != 100)
        .find(|p| p.code == 5 || p.code == 105)
        .map(|p| p.value.as_str())
}

/// The records of a section.
fn section<'a>(recs: &[(&'a str, &'a [Pair])], name: &str) -> Vec<(&'a str, &'a [Pair])> {
    let Some(start) = recs
        .iter()
        .position(|(k, g)| *k == "SECTION" && value(g, 2) == Some(name))
    else {
        return Vec::new();
    };
    recs[start + 1..]
        .iter()
        .take_while(|(k, _)| *k != "ENDSEC")
        .copied()
        .collect()
}

/// Whether two groups' values are the same: texts equal, numbers equal
/// to a part in 10^9 (an angle goes through radians and back).
fn same_value(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    match (a.trim().parse::<f64>(), b.trim().parse::<f64>()) {
        (Ok(x), Ok(y)) => (x - y).abs() <= 1e-9 * x.abs().max(y.abs()).max(1.0),
        _ => false,
    }
}

/// The groups of two records compared: the first difference.
fn compare(a: &[Pair], b: &[Pair]) -> Result<(), String> {
    for (k, (x, y)) in a.iter().zip(b).enumerate() {
        if x.code != y.code || !same_value(&x.value, &y.value) {
            return Err(format!(
                "group {k}: {} {:?} against {} {:?}",
                x.code, x.value, y.code, y.value
            ));
        }
    }
    if a.len() != b.len() {
        return Err(format!("{} groups against {}", a.len(), b.len()));
    }
    Ok(())
}

fn options(v: Version) -> Options {
    Options {
        version: v,
        kept_version: Some(v),
        time: Some(1_800_000_000.0),
    }
}

/// What the writer leaves out of the test drawing in every version: the
/// kinds DWG TrueView refuses as their layouts are written ([`refused`],
/// mitcad#4877).
const LEFT_OUT: [&str; 6] = [
    "ACAD_TABLE",
    "TABLESTYLE",
    "MULTILEADER",
    "MLEADERSTYLE",
    "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS",
    "REGION",
];

/// What a file of R2000 or R2004 leaves out of it, having no place for it
/// (mitcad#4877): a multileader and its context data (its style is
/// written in every version).
const NOT_BEFORE_R2007: [&str; 2] = ["MULTILEADER", "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS"];

/// What a file of R2000 leaves out besides, having no place for it: tables,
/// table styles and multileader styles (written there, DWG TrueView
/// refuses the file as damaged).
const NOT_IN_R2000: [&str; 3] = ["ACAD_TABLE", "TABLESTYLE", "MLEADERSTYLE"];

/// The test drawing read, written and read again: every record of the
/// first reading but those left out comes back with the same groups, and
/// every object written reads.
#[test]
fn the_2d_drawing_comes_back_in_every_version() {
    for v in VERSIONS {
        let first = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let written = write(&first.pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(written.version, v);
        for kind in written.left_out.keys() {
            let old = v < Version::R2007 && NOT_BEFORE_R2007.contains(&kind.as_str())
                || v < Version::R2004 && NOT_IN_R2000.contains(&kind.as_str());
            assert!(
                LEFT_OUT.contains(&kind.as_str()) || old,
                "{v}: {kind} left out"
            );
        }
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.version, v);
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let (a, b) = (records(&first.pairs), records(&again.pairs));
        for name in ["TABLES", "BLOCKS", "ENTITIES", "OBJECTS"] {
            let theirs = section(&b, name);
            for (kind, groups) in section(&a, name) {
                if matches!(kind, "TABLE" | "ENDTAB") {
                    continue;
                }
                let Some(h) = handle_of(groups) else {
                    continue;
                };
                let found = theirs
                    .iter()
                    .find(|(k, g)| *k == kind && handle_of(g) == Some(h));
                match found {
                    Some((_, g)) => {
                        if let Err(e) = compare(groups, g) {
                            panic!("{v}: {kind} {h} of {name}: {e}");
                        }
                    }
                    None => assert!(
                        written.left_out.contains_key(kind) || LEFT_OUT.contains(&kind),
                        "{v}: {kind} {h} of {name} did not come back"
                    ),
                }
            }
        }
        // The entities by type, but those left out.
        let left: Vec<&str> = LEFT_OUT
            .into_iter()
            .chain(written.left_out.keys().map(String::as_str))
            .collect();
        let mut expected = first.entities.clone();
        for kind in &left {
            expected.remove(*kind);
        }
        let mut got = again.entities.clone();
        for kind in &left {
            got.remove(*kind);
        }
        assert_eq!(got, expected, "{v}");
    }
}

/// The R2000 file is a whole one: its header names the drawing's own
/// tables, dictionaries and spaces, and the header read back has its
/// units and extents.
#[test]
fn the_r2000_file_is_whole() {
    let first = convert(&sample2d::drawing(Version::R2000)).unwrap();
    let written = write(&first.pairs, &options(COMPLETE)).unwrap();
    let header = |bytes: &[u8]| {
        let (v, sections) = crate::container::read(bytes).unwrap();
        assert_eq!(v, Version::R2000);
        crate::header::read(&sections.header, v, sections.maintenance).unwrap()
    };
    let vars = header(&written.bytes);
    let theirs = header(&sample2d::drawing(Version::R2000));
    assert_eq!(vars.insunits, theirs.insunits);
    assert!(vars.handseed.unwrap_or(0) > handles::TABLE_STYLES);
}

fn le32(b: &[u8], at: usize) -> u32 {
    u32::from_le_bytes(b[at..at + 4].try_into().unwrap())
}

/// A system page of an R2004 file at `at`: its type and checksum checked,
/// its data decompressed.
fn system_page(file: &[u8], at: usize, kind: u32) -> Vec<u8> {
    use crate::crc::page_checksum;
    assert_eq!(le32(file, at), kind, "the system page at {at:#x}");
    let size = le32(file, at + 4) as usize;
    let compressed = le32(file, at + 8) as usize;
    let mut head = file[at..at + 0x14].to_vec();
    head[16..20].fill(0);
    let data = &file[at + 0x14..at + 0x14 + compressed];
    let sum = page_checksum(page_checksum(0, &head), data);
    assert_eq!(sum, le32(file, at + 16), "the system page at {at:#x}");
    crate::lz::decompress(data, size).unwrap()
}

/// The R2004 to R2018 files (but R2007's, in its own container below) are
/// whole: the file header data with its CRC and its copy at the end, every
/// page with its checksums, compressed pages that fill their page size,
/// the sections a strict reader expects with ids one after another, the
/// auxiliary header of its version's size, and the header variables read
/// back with the drawing's units.
#[test]
fn the_later_files_are_whole() {
    use crate::container::{
        DATA_PAGE_TYPE, PAGE_MAP_TYPE, SECTION_MAP_TYPE, magic_sequence, r2004_header,
    };
    use crate::crc::{crc32, page_checksum};
    for v in [
        Version::R2004,
        Version::R2010,
        Version::R2013,
        Version::R2018,
    ] {
        let drawing = sample2d::drawing(v);
        let first = convert(&drawing).unwrap();
        let file = write(&first.pairs, &options(v)).unwrap().bytes;
        assert_eq!(&file[..6], v.id().as_bytes());
        // The file header data: its CRC, and its copy at the end.
        let mask = magic_sequence(0x6c);
        let data: Vec<u8> = file[0x80..0xec]
            .iter()
            .zip(&mask)
            .map(|(a, b)| a ^ b)
            .collect();
        let mut zeroed = data.clone();
        zeroed[0x68..].fill(0);
        assert_eq!(crc32(0, &zeroed), le32(&data, 0x68), "{v}");
        let second = u64::from_le_bytes(data[0x34..0x3c].try_into().unwrap()) as usize;
        assert_eq!(second, file.len() - 0x6c, "{v}");
        assert_eq!(&file[second..], &file[0x80..0xec], "{v}");
        // The page map: every page, the data pages with their checksums.
        let h = r2004_header(&file).unwrap();
        let map = system_page(&file, h.page_map_address as usize, PAGE_MAP_TYPE);
        let mut address = 0x100usize;
        let mut addresses = BTreeMap::new();
        for pair in map.as_chunks::<8>().0 {
            let (number, size) = (le32(pair, 0), le32(pair, 4) as usize);
            assert!(number > 0, "{v}: no gaps");
            addresses.insert(number, address);
            address += size;
        }
        assert_eq!(addresses.len() as u32, h.page_count, "{v}");
        assert_eq!(*addresses.keys().last().unwrap(), h.page_map_id, "{v}");
        let mut compressed_pages = BTreeMap::new();
        for (&number, &at) in &addresses {
            if number >= h.section_map_id {
                continue;
            }
            let key = 0x4164_536b_u32 ^ at as u32;
            let head: Vec<u32> = (0..8).map(|k| le32(&file, at + 4 * k) ^ key).collect();
            assert_eq!(head[0], DATA_PAGE_TYPE, "{v}: page {number}");
            let stored = &file[at + 32..at + 32 + head[2] as usize];
            assert_eq!(head[7], page_checksum(0, stored), "{v}: page {number}");
            let mut plain: Vec<u8> = head.iter().flat_map(|x| x.to_le_bytes()).collect();
            plain[24..28].fill(0);
            assert_eq!(
                head[6],
                page_checksum(head[7], &plain),
                "{v}: page {number}"
            );
            compressed_pages.insert(number, stored.to_vec());
        }
        // The section map: the sections, their ids one after another.
        let smap = system_page(&file, addresses[&h.section_map_id], SECTION_MAP_TYPE);
        let count = le32(&smap, 0) as usize;
        let mut at = 0x14;
        let mut ids = Vec::new();
        let mut names = Vec::new();
        for _ in 0..count {
            let pages = le32(&smap, at + 8) as usize;
            let page_size = le32(&smap, at + 12) as usize;
            let compressed = le32(&smap, at + 0x14) == 2;
            let name = crate::bits::latin1(&smap[at + 0x20..at + 0x60]);
            if !name.is_empty() {
                ids.push(le32(&smap, at + 0x18));
                names.push(name);
            }
            at += 0x60;
            for _ in 0..pages {
                let stored = &compressed_pages[&le32(&smap, at)];
                if compressed {
                    // Each page holds the whole page size.
                    let out = crate::lz::decompress(stored, page_size).unwrap();
                    assert_eq!(out.len(), page_size, "{v}");
                } else {
                    assert_eq!(stored.len(), page_size, "{v}");
                    assert_eq!(page_size % 0x80, 0, "{v}");
                }
                at += 16;
            }
        }
        ids.sort_unstable();
        assert_eq!(ids, (1..=ids.len() as u32).collect::<Vec<_>>(), "{v}");
        let mut expected = vec![
            "AcDb:Header",
            "AcDb:AuxHeader",
            "AcDb:Classes",
            "AcDb:Handles",
            "AcDb:Template",
            "AcDb:ObjFreeSpace",
            "AcDb:AcDbObjects",
            "AcDb:RevHistory",
            "AcDb:Preview",
            "AcDb:FileDepList",
        ];
        if v >= Version::R2007 {
            expected.extend(["AcDb:SummaryInfo", "AcDb:AppInfo"]);
        }
        if v >= Version::R2013 {
            expected.push(crate::container::DATA_STORAGE);
        }
        expected.sort_unstable();
        names.sort_unstable();
        assert_eq!(names, expected, "{v}");
        // The sections as the reader reads them.
        let (read_v, sections) = crate::container::read(&file).unwrap();
        assert_eq!(read_v, v);
        let aux = if v >= Version::R2018 { 0x87 } else { 0x7b };
        assert_eq!(sections.listed.get("AcDb:AuxHeader"), Some(&aux), "{v}");
        let vars = crate::header::read(&sections.header, v, sections.maintenance).unwrap();
        let (_, theirs) = crate::container::read(&drawing).unwrap();
        let theirs = crate::header::read(&theirs.header, v, theirs.maintenance).unwrap();
        assert_eq!(vars.insunits, theirs.insunits, "{v}");
        assert!(vars.handseed.unwrap_or(0) > handles::TABLE_STYLES, "{v}");
        assert_eq!(vars.extmin.is_some(), theirs.extmin.is_some(), "{v}");
    }
}

/// The R2007 file in its own container: the file header, the maps and
/// every page of a compressed section coded as the format's own files code
/// them ([`crate::r2007::walk`]), the maps' and the file header's copies,
/// every page in the page map one after another, each page's checksum and
/// every CRC ([`crate::r2007::check`]), the sections a strict reader
/// expects with their hash codes, and the drawing read back. With
/// `MITCAD_DXF_PROBE_DIR` set the file is kept there under `4877/` for a
/// strict reader's check, with files of some of its CRCs or its file
/// header's check data zero beside it ([`crate::r2007::probe_variants`]),
/// to tell which a refusal is about.
#[test]
fn the_r2007_file_in_its_own_container_is_whole() {
    let v = Version::R2007;
    let drawing = sample2d::drawing(v);
    let first = convert(&drawing).unwrap();
    let file = write(&first.pairs, &options(v)).unwrap().bytes;
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = std::path::PathBuf::from(dir).join("4877");
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("sample2d-R2007-own.dwg"), &file).unwrap();
        for (name, variant) in crate::r2007::probe_variants(&file) {
            let path = dir.join(format!("sample2d-R2007-own-{name}.dwg"));
            std::fs::write(path, variant).unwrap();
        }
    }
    assert_eq!(&file[..6], b"AC1021");
    if let Err(e) = crate::r2007::check(&file) {
        panic!("{e}");
    }
    let walked = crate::r2007::walk(&file);
    let g = |at: usize| u64::from_le_bytes(walked.header[at..at + 8].try_into().unwrap()) as usize;
    // The file's size, the file header's copy at the end.
    assert_eq!(g(0x08), file.len());
    assert_eq!(&file[0x480 + g(0x48)..], &file[0x80..0x480]);
    // The pages one after another up to the copy, numbered up to the
    // page map's copy; the maps' copies.
    let sizes: usize = walked.pages.iter().map(|p| p.2).sum();
    assert_eq!(sizes, g(0x48));
    assert_eq!(walked.pages.len(), g(0x60));
    let last = walked.pages.iter().map(|p| p.0).max();
    assert_eq!(last, Some(g(0x68) as i64));
    let page = |id: usize| {
        let (_, at, size) = *walked.pages.iter().find(|p| p.0 == id as i64).unwrap();
        &file[0x480 + at..0x480 + at + size]
    };
    assert_eq!(page(g(0x30)), page(g(0x40)), "the page map's copy");
    assert_eq!(page(g(0xb8)), page(g(0xc0)), "the section map's copy");
    // Each page's checksum, as written.
    for (theirs, ours) in &walked.checksums {
        assert_eq!(theirs, ours);
    }
    // The sections, each named one with its hash code.
    let mut names: Vec<&str> = walked.sections.iter().map(|s| s.1.as_str()).collect();
    names.sort_unstable();
    let mut expected = vec![
        "",
        "AcDb:Header",
        "AcDb:AuxHeader",
        "AcDb:Classes",
        "AcDb:Handles",
        "AcDb:Template",
        "AcDb:ObjFreeSpace",
        "AcDb:AcDbObjects",
        "AcDb:RevHistory",
        "AcDb:Preview",
        "AcDb:FileDepList",
        "AcDb:SummaryInfo",
        "AcDb:AppInfo",
    ];
    expected.sort_unstable();
    assert_eq!(names, expected);
    for (head, name, _) in &walked.sections {
        assert_eq!(head[3] == 0, name.is_empty(), "{name}");
    }
    // The sections as the reader reads them.
    let (read_v, sections) = crate::container::read(&file).unwrap();
    assert_eq!(read_v, v);
    assert_eq!(sections.listed.get("AcDb:AuxHeader"), Some(&0x7b));
    let vars = crate::header::read(&sections.header, v, sections.maintenance).unwrap();
    let (_, theirs) = crate::container::read(&drawing).unwrap();
    let theirs = crate::header::read(&theirs.header, v, theirs.maintenance).unwrap();
    assert_eq!(vars.insunits, theirs.insunits);
    assert!(vars.handseed.unwrap_or(0) > handles::TABLE_STYLES);
    // The drawing read back (its entities: the test above).
    let again = convert(&file).unwrap();
    assert_eq!(again.failed, 0, "{:?}", again.warnings);
}

/// An object kept as stored (a constraint group of the associative
/// framework, mitcad#5117) is written back as stored, under its own
/// type, in the version it was stored in; in another version as a proxy
/// object of its class, without its bytes (mitcad#4877).
#[test]
fn kept_objects_go_back_as_stored() {
    for v in VERSIONS {
        let bytes = sample2d::drawing_with(v, "ACDBASSOC2DCONSTRAINTGROUP");
        let first = convert(&bytes).unwrap();
        let written = write(&first.pairs, &options(v)).unwrap();
        let again = convert(&written.bytes).unwrap();
        assert_eq!(
            again.kept_raw.get("ACDBASSOC2DCONSTRAINTGROUP"),
            Some(&1),
            "{v}"
        );
        let (a, b) = (records(&first.pairs), records(&again.pairs));
        let h = format!("{:X}", handles::UNKNOWN);
        fn find<'a>(recs: &[(&'a str, &'a [Pair])], h: &str) -> Option<(&'a str, &'a [Pair])> {
            recs.iter().find(|(_, g)| handle_of(g) == Some(h)).copied()
        }
        let (kind, groups) = find(&a, &h).unwrap();
        let (kind2, groups2) = find(&b, &h).unwrap_or_else(|| panic!("{v}: not written"));
        assert_eq!(kind, kind2, "{v}");
        compare(groups, groups2).unwrap_or_else(|e| panic!("{v}: {e}"));
        // In another version: left out, refused as a proxy object of its
        // class; that layout written for its test.
        let other = if v == Version::R2000 {
            Version::R2018
        } else {
            Version::R2000
        };
        let options = Options {
            version: other,
            kept_version: Some(v),
            time: Some(0.0),
        };
        let file = write(&first.pairs, &options).unwrap();
        assert!(
            file.left_out
                .keys()
                .any(|k| k.starts_with("ACAD_PROXY_OBJECT (stored in")),
            "{v}: {:?}",
            file.left_out
        );
        // (The drawing's proxy entity, an entity kept as stored, is still
        // left out there.)
        let written = write_refused_too(&first.pairs, &options).unwrap();
        assert!(
            !written
                .left_out
                .keys()
                .any(|k| k.starts_with("ACAD_PROXY_OBJECT (stored in")),
            "{v}: {:?}",
            written.left_out
        );
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let (kind2, groups2) =
            find(&records(&again.pairs), &h).unwrap_or_else(|| panic!("{v}: no proxy"));
        assert_eq!(kind2, "ACAD_PROXY_OBJECT", "{v}");
        let class = |g: &[Pair]| value(g, 91).map(str::to_string);
        assert_eq!(class(groups2), class(groups), "{v}");
    }
}

/// The groups of a drawing with MitCad's constraint record: an extended
/// record of texts, numbers and handles under the named object
/// dictionary, the way the drafting crate writes constraints.
fn constraint_drawing() -> Vec<Pair> {
    let text = "0\nSECTION\n2\nHEADER\n9\n$ACADVER\n1\nAC1015\n9\n$INSUNITS\n70\n4\n0\nENDSEC\n\
0\nSECTION\n2\nTABLES\n\
0\nTABLE\n2\nLAYER\n5\n2\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLAYER\n5\n10\n330\n2\n100\nAcDbSymbolTableRecord\n100\nAcDbLayerTableRecord\n2\n0\n70\n0\n62\n7\n6\nContinuous\n\
0\nENDTAB\n\
0\nTABLE\n2\nLTYPE\n5\n5\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nLTYPE\n5\n14\n330\n5\n100\nAcDbSymbolTableRecord\n100\nAcDbLinetypeTableRecord\n2\nContinuous\n70\n0\n3\nSolid line\n72\n65\n73\n0\n40\n0.0\n\
0\nENDTAB\n\
0\nTABLE\n2\nSTYLE\n5\n3\n330\n0\n100\nAcDbSymbolTable\n70\n1\n\
0\nSTYLE\n5\n11\n330\n3\n100\nAcDbSymbolTableRecord\n100\nAcDbTextStyleTableRecord\n2\nStandard\n70\n0\n40\n0.0\n41\n1.0\n50\n0.0\n71\n0\n42\n2.5\n3\ntxt\n4\n\n\
0\nENDTAB\n\
0\nTABLE\n2\nBLOCK_RECORD\n5\n1\n330\n0\n100\nAcDbSymbolTable\n70\n2\n\
0\nBLOCK_RECORD\n5\n18\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*Model_Space\n\
0\nBLOCK_RECORD\n5\n19\n330\n1\n100\nAcDbSymbolTableRecord\n100\nAcDbBlockTableRecord\n2\n*Paper_Space\n\
0\nENDTAB\n0\nENDSEC\n\
0\nSECTION\n2\nBLOCKS\n\
0\nBLOCK\n5\n20\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockBegin\n2\n*Model_Space\n70\n0\n10\n0\n20\n0\n30\n0\n3\n*Model_Space\n1\n\n\
0\nENDBLK\n5\n21\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbBlockEnd\n\
0\nBLOCK\n5\n22\n330\n19\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbBlockBegin\n2\n*Paper_Space\n70\n0\n10\n0\n20\n0\n30\n0\n3\n*Paper_Space\n1\n\n\
0\nENDBLK\n5\n23\n330\n19\n100\nAcDbEntity\n67\n1\n8\n0\n100\nAcDbBlockEnd\n\
0\nENDSEC\n\
0\nSECTION\n2\nENTITIES\n\
0\nLINE\n5\n30\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n0\n20\n0\n30\n0\n11\n100\n21\n0\n31\n0\n\
0\nLINE\n5\n31\n330\n18\n100\nAcDbEntity\n8\n0\n100\nAcDbLine\n10\n100\n20\n0\n30\n0\n11\n100\n21\n50\n31\n0\n\
0\nENDSEC\n\
0\nSECTION\n2\nOBJECTS\n\
0\nDICTIONARY\n5\nC\n330\n0\n100\nAcDbDictionary\n281\n1\n3\nMITCAD_CONSTRAINTS\n350\n40\n\
0\nXRECORD\n5\n40\n330\nC\n100\nAcDbXrecord\n280\n1\n1\nperpendicular\n90\n2\n330\n30\n330\n31\n40\n0.5\n10\n1\n20\n2\n30\n3\n290\n1\n\
0\nENDSEC\n0\nEOF\n";
    mitcad_dxf::tokenize(text.as_bytes()).unwrap()
}

/// MitCad's constraint record comes back with its groups in every
/// version, under the named object dictionary.
#[test]
fn the_constraint_record_comes_back_in_every_version() {
    let pairs = constraint_drawing();
    for v in VERSIONS {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let recs = records(&again.pairs);
        let objects = section(&recs, "OBJECTS");
        let (_, root) = objects
            .iter()
            .find(|(k, g)| *k == "DICTIONARY" && handle_of(g) == Some("C"))
            .unwrap_or_else(|| panic!("{v}: no named object dictionary"));
        assert_eq!(value(root, 3), Some("MITCAD_CONSTRAINTS"), "{v}");
        assert_eq!(value(root, 350), Some("40"), "{v}");
        let (_, record) = objects
            .iter()
            .find(|(k, g)| *k == "XRECORD" && handle_of(g) == Some("40"))
            .unwrap_or_else(|| panic!("{v}: no constraint record"));
        let groups: Vec<(i32, &str)> = record
            .iter()
            .skip_while(|p| p.value != "AcDbXrecord")
            .skip(1)
            .map(|p| (p.code, p.value.as_str()))
            .collect();
        let expected = [
            (280, "1"),
            (1, "perpendicular"),
            (90, "2"),
            (330, "30"),
            (330, "31"),
            (40, "0.5"),
            (10, "1"),
            (20, "2"),
            (30, "3"),
            (290, "1"),
        ];
        assert_eq!(groups.len(), expected.len(), "{v}: {groups:?}");
        for (g, e) in groups.iter().zip(expected) {
            assert_eq!(g.0, e.0, "{v}: {groups:?}");
            assert!(same_value(g.1, e.1), "{v}: {groups:?}");
        }
        // The lines in the model space.
        assert_eq!(again.entities.get("LINE"), Some(&2), "{v}");
    }
}

/// A version the reader reads but the writer does not write is refused.
#[test]
fn r14_is_not_written() {
    let pairs = constraint_drawing();
    assert!(write(&pairs, &Options::new(Version::R14)).is_err());
}

/// An object kept as stored of a class whose number changed is written
/// under the class's number now, its other bits as they were.
#[test]
fn a_stored_object_takes_its_class_s_number_now() {
    for v in VERSIONS {
        let mut w = ObjectWriter::new(v, 501, 0x66, false);
        w.data.bl(0);
        if v >= Version::R2004 {
            w.data.bit(true);
        }
        if v >= Version::R2013 {
            w.data.bit(false);
        }
        w.h(4, 0x60);
        // Before R2004 an object always has its extension dictionary's
        // handle (0 for none): no bit says it is missing.
        if v < Version::R2004 {
            w.h(3, 0);
        }
        w.data.bl(1234).bd(2.5);
        let bytes = w.finish(false);
        // Its bytes from its type on, and its handle stream's size.
        let mut p = 0;
        let size = crate::bits::modular_short(&bytes, &mut p).unwrap() as usize;
        let handle_bits = if v >= Version::R2010 {
            Some(crate::bits::modular_char(&bytes, &mut p, false).unwrap() as usize)
        } else {
            None
        };
        let st = Stored {
            type_code: 501,
            handle_bits,
            bytes: bytes[p..p + size].to_vec(),
        };
        let same = stored_object(&st, v, 0x66, None).unwrap();
        assert_eq!(same, bytes, "{v}");
        for code in [502, 777] {
            let out = stored_object(&st, v, 0x66, Some(code)).unwrap();
            let classes = [Class {
                number: code,
                app_name: "x".to_string(),
                cpp_name: "x".to_string(),
                dxf_name: "THING".to_string(),
                entity: false,
            }];
            let mut o = crate::to_dxf::frame::read(&out, 0, v, &classes)
                .unwrap_or_else(|e| panic!("{v} {code}: {e}"));
            assert_eq!((o.handle, o.type_code), (0x66, code), "{v}");
            let common = crate::to_dxf::frame::object_common(&mut o).unwrap();
            assert_eq!(common.owner, 0x60, "{v} {code}");
            assert_eq!(o.data.bl().unwrap(), 1234, "{v} {code}");
            assert_eq!(o.data.bd().unwrap(), 2.5, "{v} {code}");
        }
        assert!(stored_object(&st, v, 0x67, None).is_err(), "{v}");
    }
}

/// A drawing whose named object dictionary holds a spatial filter (a
/// rectangle's corners, front plane set, a reference's inverse moving by
/// -5, -5) in a filter dictionary, the clip frame shown and plotted
/// (mitcad#5215).
fn spatial_filter_drawing() -> Vec<Pair> {
    let constraint = constraint_drawing();
    let text: String = constraint
        .iter()
        .map(|p| format!("{}\n{}\n", p.code, p.value))
        .collect();
    let text = text.replace(
        "9\n$INSUNITS\n70\n4\n",
        "9\n$INSUNITS\n70\n4\n9\n$XCLIPFRAME\n280\n1\n",
    );
    let matrices = "40\n1\n40\n0\n40\n0\n40\n-5\n40\n0\n40\n1\n40\n0\n40\n-5\n40\n0\n40\n0\n40\n1\n40\n0\n\
40\n1\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n0\n40\n0\n40\n0\n40\n0\n40\n1\n40\n0\n";
    let objects = format!(
        "0\nDICTIONARY\n5\nC\n330\n0\n100\nAcDbDictionary\n281\n1\n3\nMITCAD_FILTERS\n350\n42\n\
0\nDICTIONARY\n5\n42\n330\nC\n100\nAcDbDictionary\n280\n1\n281\n1\n3\nSPATIAL\n360\n43\n\
0\nSPATIAL_FILTER\n5\n43\n330\n42\n100\nAcDbFilter\n100\nAcDbSpatialFilter\n70\n2\n\
10\n0\n20\n0\n10\n50\n20\n25\n210\n0\n220\n0\n230\n1\n11\n0\n21\n0\n31\n0\n71\n1\n72\n1\n40\n7.5\n73\n0\n{matrices}"
    );
    let start = text.find("0\nDICTIONARY\n5\nC\n").expect("the root");
    let end = text.find("0\nENDSEC\n0\nEOF").expect("the end");
    let text = format!("{}{objects}{}", &text[..start], &text[end..]);
    mitcad_dxf::tokenize(text.as_bytes()).unwrap()
}

/// A spatial filter comes back with its groups in every version, and the
/// clip frame from R2004 on (mitcad#5215).
#[test]
fn a_spatial_filter_and_the_clip_frame_come_back_in_every_version() {
    let pairs = spatial_filter_drawing();
    let first = records(&pairs);
    let (_, expected) = section(&first, "OBJECTS")
        .into_iter()
        .find(|(k, _)| *k == "SPATIAL_FILTER")
        .expect("the filter written");
    let expected: Vec<(i32, String)> = expected
        .iter()
        .skip_while(|p| p.value != "AcDbSpatialFilter")
        .skip(1)
        .map(|p| (p.code, p.value.clone()))
        .collect();
    // 70, the points, 210, 11, 71, 72 with 40, 73 and the matrices.
    assert_eq!(
        expected.len(),
        1 + 4 + 3 + 3 + 1 + 2 + 1 + 24,
        "{expected:?}"
    );
    for v in VERSIONS {
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert!(
            !written.left_out.contains_key("SPATIAL_FILTER"),
            "{v}: {:?}",
            written.left_out
        );
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let recs = records(&again.pairs);
        let objects = section(&recs, "OBJECTS");
        let (_, filter) = objects
            .iter()
            .find(|(k, _)| *k == "SPATIAL_FILTER")
            .unwrap_or_else(|| panic!("{v}: no spatial filter"));
        let groups: Vec<(i32, &str)> = filter
            .iter()
            .skip_while(|p| p.value != "AcDbSpatialFilter")
            .skip(1)
            .map(|p| (p.code, p.value.as_str()))
            .collect();
        assert_eq!(groups.len(), expected.len(), "{v}: {groups:?}");
        for (g, e) in groups.iter().zip(&expected) {
            assert_eq!(g.0, e.0, "{v}: {groups:?}");
            assert!(same_value(g.1, &e.1), "{v}: {groups:?}");
        }
        let (_, dict) = objects
            .iter()
            .find(|(k, g)| *k == "DICTIONARY" && value(g, 3) == Some("SPATIAL"))
            .unwrap_or_else(|| panic!("{v}: no filter dictionary"));
        assert!(
            value(dict, 360).or(value(dict, 350)).is_some(),
            "{v}: {dict:?}"
        );
        if v >= Version::R2004 {
            let (_, header) = recs
                .iter()
                .find(|(k, g)| *k == "SECTION" && value(g, 2) == Some("HEADER"))
                .unwrap_or_else(|| panic!("{v}: no header"));
            let at = header
                .iter()
                .position(|p| p.code == 9 && p.value == "$XCLIPFRAME")
                .unwrap_or_else(|| panic!("{v}: no $XCLIPFRAME"));
            let frame = &header[at + 1];
            assert_eq!((frame.code, frame.value.trim()), (280, "1"), "{v}");
        }
    }
}

/// An entity kept as stored in R2000 is linked to the entities around it
/// where it is written now, not where its bytes came from (mitcad#4877):
/// the test drawing's proxy entity moved to the front of the model space
/// is read back in the order written, its chain whole (the reader
/// follows R2000's links).
#[test]
fn a_stored_entity_of_r2000_is_linked_where_it_is_written() {
    let v = Version::R2000;
    let first = convert(&sample2d::drawing(v)).unwrap();
    let pairs = &first.pairs;
    let starts: Vec<usize> = (0..pairs.len()).filter(|k| pairs[*k].code == 0).collect();
    let at = |kind: &str, after: usize| {
        starts
            .iter()
            .copied()
            .find(|k| *k >= after && pairs[*k].value == kind)
    };
    let section = (0..pairs.len())
        .find(|k| pairs[*k].code == 2 && pairs[*k].value == "ENTITIES")
        .unwrap();
    let proxy = at("ACAD_PROXY_ENTITY", section).unwrap();
    let end = starts.iter().copied().find(|k| *k > proxy).unwrap();
    let copy = |r: std::ops::Range<usize>| {
        pairs[r].iter().map(|p| Pair {
            code: p.code,
            value: p.value.clone(),
            line: p.line,
        })
    };
    let moved: Vec<Pair> = copy(0..section + 1)
        .chain(copy(proxy..end))
        .chain(copy(section + 1..proxy))
        .chain(copy(end..pairs.len()))
        .collect();
    let order = |pairs: &[Pair]| -> Vec<String> {
        let recs = records(pairs);
        let from = recs
            .iter()
            .position(|(k, g)| *k == "SECTION" && value(g, 2) == Some("ENTITIES"))
            .unwrap();
        recs[from + 1..]
            .iter()
            .take_while(|(k, _)| *k != "ENDSEC")
            .filter(|(_, g)| value(g, 67).is_none())
            .filter_map(|(_, g)| handle_of(g).map(String::from))
            .collect()
    };
    let written = write(&moved, &options(v)).unwrap();
    let again = convert(&written.bytes).unwrap();
    assert_eq!(again.failed, 0, "{:?}", again.warnings);
    let want = order(&moved);
    assert_eq!(want[0], format!("{:X}", handles::PROXY));
    // (Those R2000 has no place for are left out.)
    let got = order(&again.pairs);
    let want: Vec<String> = want.into_iter().filter(|h| got.contains(h)).collect();
    assert!(want.len() > 10, "{want:?}");
    assert_eq!(got, want);
}

/// The kinds DWG TrueView refuses as written are left out of every
/// version, each counted and said, and every one of [`LEFT_OUT`] is one
/// (mitcad#4877); with them written too, the test drawing has each.
#[test]
fn the_kinds_refused_are_left_out_of_every_version() {
    for kind in LEFT_OUT {
        assert!(refused(kind), "{kind}");
    }
    for v in VERSIONS {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let written = write(&first.pairs, &options(v)).unwrap();
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        for kind in LEFT_OUT {
            let has = first.pairs.iter().any(|p| p.code == 0 && p.value == kind);
            if !has {
                continue;
            }
            assert!(written.left_out.contains_key(kind), "{v}: {kind}");
            assert!(
                !again.pairs.iter().any(|p| p.code == 0 && p.value == kind),
                "{v}: {kind} written"
            );
        }
        // (R2000 says it has none.)
        assert!(
            v < Version::R2004 || written.warnings.iter().any(|w| w.contains(REFUSED)),
            "{v}: {:?}",
            written.warnings
        );
    }
}
