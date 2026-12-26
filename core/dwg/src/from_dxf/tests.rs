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

/// What a file of a version leaves out of the test drawing (mitcad#4877):
/// what the version has no place for (multileaders and their styles
/// before R2007, tables and their styles in R2000) and the kinds whose
/// layout in it is not checked ([`refused`]).
fn left_out(v: Version) -> &'static [&'static str] {
    match v {
        Version::R2000 => &["ACAD_TABLE", "MLEADERSTYLE", "MULTILEADER", "TABLESTYLE"],
        Version::R2004 => &["ACAD_TABLE", "MLEADERSTYLE", "MULTILEADER"],
        Version::R2007 => &[],
        _ => &["ACAD_TABLE", "MULTILEADER"],
    }
}

/// What goes with an entity [`left_out`] (mitcad#6524): the fields of a
/// table's cells, which the drawing has from R2007 on.
fn gone_with_it(v: Version) -> &'static [&'static str] {
    if v >= Version::R2007 && refused("ACAD_TABLE", v) {
        &["FIELD"]
    } else {
        &[]
    }
}

/// A dictionary's or a field list's groups without the objects that are
/// not among `there` (mitcad#6524), another record's as they are.
fn of_the_file(kind: &str, groups: &[Pair], there: &HashSet<&str>) -> Vec<Pair> {
    let mut out: Vec<Pair> = Vec::new();
    let mut gone = 0;
    let own = groups.iter().position(|p| p.code == 100).unwrap_or(0);
    for (k, p) in groups.iter().enumerate() {
        let entry = k > own
            && match kind {
                "DICTIONARY" => matches!(p.code, 350 | 360),
                "FIELDLIST" => p.code == 330,
                _ => false,
            };
        if entry && !there.contains(p.value.as_str()) {
            gone += 1;
            // The entry's name.
            if kind == "DICTIONARY" {
                out.pop();
            }
            continue;
        }
        out.push(Pair {
            code: p.code,
            value: p.value.clone(),
            line: p.line,
        });
    }
    // A field list counts its fields.
    if kind == "FIELDLIST"
        && let Some(count) = out.iter_mut().find(|p| p.code == 90)
    {
        count.value = (count.value.trim().parse::<i32>().unwrap() - gone).to_string();
    }
    out
}

/// A record's groups without the mark the writer gives a multileader and
/// its style of R2007 ([`mleader::NEW_FORMAT_APP`]).
fn unmarked(groups: &[Pair]) -> &[Pair] {
    match groups {
        [rest @ .., app, two]
            if app.code == 1001 && app.value == mleader::NEW_FORMAT_APP && two.code == 1070 =>
        {
            rest
        }
        _ => groups,
    }
}

/// The test drawing read, written and read again: every record of the
/// first reading but those left out comes back with the same groups (a
/// dictionary and the field list without what was left out), and every
/// object written reads.
#[test]
fn the_2d_drawing_comes_back_in_every_version() {
    for v in VERSIONS {
        let first = convert(&sample2d::drawing(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let written = write(&first.pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(written.version, v);
        let left: Vec<&str> = written.left_out.keys().map(String::as_str).collect();
        let mut want = [left_out(v), gone_with_it(v)].concat();
        want.sort_unstable();
        assert_eq!(left, want, "{v}: {:?}", written.warnings);
        let again = convert(&written.bytes).unwrap_or_else(|e| panic!("{v}: {e}"));
        assert_eq!(again.version, v);
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let (a, b) = (records(&first.pairs), records(&again.pairs));
        let there: HashSet<&str> = b.iter().filter_map(|(_, g)| handle_of(g)).collect();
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
                        let groups = of_the_file(kind, groups, &there);
                        if let Err(e) = compare(&groups, unmarked(g)) {
                            panic!("{v}: {kind} {h} of {name}: {e}");
                        }
                    }
                    None => assert!(
                        left.contains(&kind),
                        "{v}: {kind} {h} of {name} did not come back"
                    ),
                }
            }
        }
        // The entities by type, but those left out.
        let mut expected = first.entities.clone();
        for kind in &left {
            expected.remove(*kind);
        }
        assert_eq!(again.entities, expected, "{v}");
    }
}

/// An object of a file as it is stored: its frame, read past its common
/// data by `f`.
pub(super) fn object<T>(
    bytes: &[u8],
    handle: u64,
    f: impl FnOnce(&mut crate::to_dxf::frame::Obj) -> T,
) -> T {
    let (v, sections) = crate::container::read(bytes).unwrap();
    let map = crate::objmap::read(&sections.handles).unwrap();
    let classes = crate::classes::read(&sections.classes, v, sections.maintenance).unwrap();
    let at = map[&handle] as usize;
    let mut o = crate::to_dxf::frame::read(&sections.objects, at, v, &classes).unwrap();
    f(&mut o)
}

/// From R2004 on a layout lists the viewports of its block, the active one
/// (the paper's own) first, and names the view it plots by its handle; the
/// model's layout lists none. (The reader gives neither a DXF group but
/// the view's name.)
#[test]
fn a_layout_lists_its_viewports_and_names_the_view_it_plots() {
    use crate::to_dxf::frame::object_common;
    for v in VERSIONS {
        let mut pairs = convert(&sample2d::drawing_with_views(v)).unwrap().pairs;
        // Layout1 plots its view `Title` (a 74 of 3, the name in 6).
        let layout = pairs
            .iter()
            .position(|p| p.code == 1 && p.value == "Layout1")
            .unwrap();
        let plot = pairs[..layout]
            .iter()
            .rposition(|p| p.code == 100 && p.value == "AcDbPlotSettings")
            .unwrap();
        pairs.insert(
            plot + 1,
            Pair {
                code: 6,
                value: "Title".to_string(),
                line: 0,
            },
        );
        let written = write(&pairs, &options(v)).unwrap_or_else(|e| panic!("{v}: {e}"));
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        let recs = records(&again.pairs);
        let find = |h: u64| {
            let h = format!("{h:X}");
            recs.iter()
                .find(|(k, g)| *k == "LAYOUT" && handle_of(g) == Some(h.as_str()))
                .map(|(_, g)| *g)
                .unwrap_or_else(|| panic!("{v}: no layout {h}"))
        };
        assert_eq!(value(find(handles::LAYOUT1), 6), Some("Title"), "{v}");
        assert_eq!(value(find(handles::MODEL_LAYOUT), 6), None, "{v}");
        if v < Version::R2004 {
            continue;
        }
        let last_handles = |handle: u64| {
            object(&written.bytes, handle, |o| {
                object_common(o).unwrap();
                o.rest_handles()
            })
        };
        // The view, (R2007 on) a visual style, the block, the active
        // viewport, two UCSs, then the viewports.
        let own = if v >= Version::R2007 { 6 } else { 5 };
        let paper = last_handles(handles::LAYOUT1);
        assert_eq!(paper[0], (5, handles::VIEW_PAPER), "{v}");
        assert_eq!(
            paper[own..],
            [(4, handles::PAPER_VIEWPORT), (4, handles::MODEL_VIEWPORT)],
            "{v}"
        );
        let model = last_handles(handles::MODEL_LAYOUT);
        assert_eq!(model.len(), own, "{v}: {model:?}");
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
    if std::env::var_os("MITCAD_DXF_PROBE_DIR").is_some() {
        super::probe_file_tests::keep_as("sample2d-R2007-own", "sample2d-R2007-own", v, &file);
        for (name, variant) in crate::r2007::probe_variants(&file) {
            let stem = format!("sample2d-R2007-own-{name}");
            super::probe_file_tests::keep_as(&stem, &stem, v, &variant);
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
/// type, in the version it was stored in; in another version it is left
/// out, counted and said, or a proxy (the test after this one).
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
    }
}

/// The objects and entities kept as stored, as proxies in every version,
/// and no other unchecked layout.
const KEPT_TOO: Beyond = Beyond {
    kept_objects: true,
    kept_entities: true,
    tables: false,
    multileaders: false,
    raw_alignment: false,
    no_reference: false,
};

/// A drawing's object kept as stored in a file of another version
/// (mitcad#4877): from R2007 and R2010 into R2013 a proxy object of its
/// class with its data as it was; into any other version left out,
/// counted and said. The layout reaches every version (its test writes
/// them, a proxy entity with its graphics too) but R2000 and R2004 with
/// data of R2007 or later, whose strings have no known place there:
/// the class's number, the version of the data, the data's bits, the
/// class's name before the data's strings and its handles. With
/// `MITCAD_DXF_PROBE_DIR` set the files are kept under `4877/`, those with
/// the objects as `proxies-<from>-<version>.dwg` and those with the entity
/// as `proxy-entities-<from>-<version>.dwg`.
#[test]
fn a_kept_object_goes_into_another_version_as_a_proxy() {
    use crate::to_dxf::frame::{entity_common, object_common};
    for from in VERSIONS {
        let number = match from {
            Version::R2000 => 23,
            Version::R2004 => 25,
            Version::R2007 => 27,
            Version::R2010 => 29,
            Version::R2013 => 31,
            _ => 33,
        };
        let bytes = sample2d::drawing_with(from, "ACDBASSOC2DCONSTRAINTGROUP");
        let first = convert(&bytes).unwrap();
        for v in VERSIONS.into_iter().filter(|v| *v != from) {
            let what = format!("{from} into {v}");
            let options = Options {
                version: v,
                kept_version: Some(from),
                time: Some(0.0),
            };
            let object_key = format!("ACAD_PROXY_OBJECT (stored in {})", from.name());
            let entity_key = format!("ACAD_PROXY_ENTITY (stored in {})", from.name());
            let file = write(&first.pairs, &options).unwrap();
            let checked = v == Version::R2013 && matches!(from, Version::R2007 | Version::R2010);
            assert_eq!(!file.left_out.contains_key(&object_key), checked, "{what}");
            assert!(file.left_out.contains_key(&entity_key), "{what}");
            let written = write_beyond(&first.pairs, &options, KEPT_TOO).unwrap();
            let laid_out = from < Version::R2007 || v >= Version::R2007;
            for key in [&object_key, &entity_key] {
                assert_eq!(
                    !written.left_out.contains_key(key),
                    laid_out,
                    "{what}: {key}"
                );
            }
            if !laid_out {
                continue;
            }
            // For a strict reader the objects and the entity apart, so that
            // a refusal is about one of them (mitcad#6522).
            for (name, objects) in [("proxies", true), ("proxy-entities", false)] {
                let beyond = Beyond {
                    kept_objects: objects,
                    kept_entities: !objects,
                    ..Beyond::default()
                };
                let alone = write_beyond(&first.pairs, &options, beyond).unwrap();
                let name = format!("{name}-{}", from.name());
                super::probe_file_tests::keep(&name, v, &alone.bytes);
                assert_eq!(!alone.left_out.contains_key(&entity_key), !objects);
                assert_eq!(
                    !alone.left_out.contains_key(&object_key),
                    objects || checked,
                    "{what}"
                );
                if checked && objects {
                    assert_eq!(alone.left_out, file.left_out, "{what}");
                }
            }
            let again = convert(&written.bytes).unwrap();
            assert_eq!(again.failed, 0, "{what}: {:?}", again.warnings);
            for (bytes, handle, code, name) in [
                (&written.bytes, handles::UNKNOWN, 499, "cn:MitCadData"),
                (&written.bytes, handles::PROXY, 498, "cn:MitCadThing"),
            ] {
                object(bytes, handle, |o| {
                    assert_eq!(o.type_code, code, "{what}");
                    if code == 498 {
                        assert_eq!(o.graphics, Some(sample2d::proxy_graphics()), "{what}");
                        entity_common(o).unwrap();
                    } else {
                        assert_eq!(object_common(o).unwrap().owner, handles::ROOT, "{what}");
                    }
                    let class = if code == 498 { 500 } else { 501 };
                    assert_eq!(o.data.bl().unwrap(), class, "{what}");
                    let format = o.data.bl().unwrap();
                    assert_eq!(format & 0xffff, number, "{what}");
                    if v >= Version::R2018 {
                        o.data.bl().unwrap();
                    }
                    assert!(!o.data.bit().unwrap(), "{what}");
                    // The object's own data: the number 42.
                    assert_eq!(o.data.bl().unwrap(), 42, "{what}");
                    o.at_data_end().unwrap();
                    if v >= Version::R2007 {
                        assert_eq!(o.text().unwrap(), name, "{what}");
                    }
                });
            }
            // A file of its own version keeps the object's type.
            if checked {
                let recs = records(&again.pairs);
                let h = format!("{:X}", handles::UNKNOWN);
                let (kind, groups) = recs
                    .iter()
                    .find(|(_, g)| handle_of(g) == Some(h.as_str()))
                    .unwrap_or_else(|| panic!("{what}: no proxy"));
                assert_eq!(*kind, "ACAD_PROXY_OBJECT", "{what}");
                assert_eq!(value(groups, 91), Some("501"), "{what}");
            }
        }
    }
}

/// The `{MITCAD_DWG` group of an object of `from` kept as stored.
pub(super) fn stored_group(from: Version, code: u16, w: ObjectWriter) -> Vec<(i32, String)> {
    let bytes = w.finish(false);
    let mut p = 0;
    let size = crate::bits::modular_short(&bytes, &mut p).unwrap() as usize;
    let mut g = crate::to_dxf::G::default();
    g.s(102, "{MITCAD_DWG");
    g.s(1, from.id());
    g.i(70, i64::from(code));
    if from >= Version::R2010 {
        let bits = crate::bits::modular_char(&bytes, &mut p, false).unwrap();
        g.i(90, bits);
    }
    crate::to_dxf::frame::binary(&mut g, 310, &bytes[p..p + size]);
    g.s(102, "}");
    g.0.into_iter()
        .map(|(code, value)| match value {
            crate::to_dxf::V::S(s) => (code, s),
            crate::to_dxf::V::I(i) => (code, i.to_string()),
            _ => (code, String::new()),
        })
        .collect()
}

/// The groups with the `{MITCAD_DWG` group of the object of a handle
/// replaced.
pub(super) fn with_stored(pairs: &[Pair], handle: &str, group: Vec<(i32, String)>) -> Vec<Pair> {
    let mut group = Some(group);
    let mut out: Vec<Pair> = Vec::new();
    let mut its = false;
    let mut inside = false;
    let add = |out: &mut Vec<Pair>, code: i32, value: String| {
        out.push(Pair {
            code,
            value,
            line: 0,
        });
    };
    for p in pairs {
        if p.code == 0 {
            its = false;
        }
        its |= p.code == 5 && p.value == handle;
        if its && p.code == 102 && p.value == "{MITCAD_DWG" {
            inside = true;
            for (code, value) in group.take().unwrap_or_default() {
                add(&mut out, code, value);
            }
        }
        if !inside {
            add(&mut out, p.code, p.value.clone());
        }
        if inside && p.code == 102 && p.value == "}" {
            inside = false;
        }
    }
    out
}

/// Data of R2004 in a proxy of a later version (mitcad#6406): its text
/// stays among its bits, as the data's version reads it, and the string
/// stream has the class's name only. Data of R2018 partly in the file's
/// data storage goes into no other version.
#[test]
fn a_proxy_of_older_data_keeps_its_texts_among_its_bits() {
    use crate::to_dxf::frame::object_common;
    let h = format!("{:X}", handles::UNKNOWN);
    let kept = |from: Version| {
        let bytes = sample2d::drawing_with(from, "ACDBASSOC2DCONSTRAINTGROUP");
        convert(&bytes).unwrap().pairs
    };
    let into = |v: Version, from: Version, pairs: &[Pair]| {
        let options = Options {
            version: v,
            kept_version: Some(from),
            time: Some(0.0),
        };
        write_beyond(pairs, &options, KEPT_TOO).unwrap()
    };
    let from = Version::R2004;
    let mut w = ObjectWriter::new(from, 501, handles::UNKNOWN, false);
    w.data.bl(0).bit(true);
    w.h(4, handles::ROOT);
    w.data.bl(7);
    w.text("kept");
    w.data.bd(2.5);
    w.h(4, handles::LINE);
    let pairs = with_stored(&kept(from), &h, stored_group(from, 501, w));
    for v in VERSIONS.into_iter().filter(|v| *v >= Version::R2007) {
        let written = into(v, from, &pairs);
        object(&written.bytes, handles::UNKNOWN, |o| {
            assert_eq!(o.type_code, 499, "{v}");
            object_common(o).unwrap();
            assert_eq!(o.data.bl().unwrap(), 501, "{v}");
            assert_eq!(o.data.bl().unwrap() & 0xffff, 25, "{v}");
            if v >= Version::R2018 {
                o.data.bl().unwrap();
            }
            assert!(!o.data.bit().unwrap(), "{v}");
            assert_eq!(o.data.bl().unwrap(), 7, "{v}");
            assert_eq!(o.data.text8().unwrap(), "kept", "{v}");
            assert_eq!(o.data.bd().unwrap(), 2.5, "{v}");
            o.at_data_end().unwrap();
            assert_eq!(o.text().unwrap(), "cn:MitCadData", "{v}");
            assert_eq!(o.rest_handles(), [(4, handles::LINE)], "{v}");
        });
    }

    let from = Version::R2018;
    for in_storage in [false, true] {
        let mut w = ObjectWriter::new(from, 501, handles::UNKNOWN, false);
        w.data.bl(0).bit(true).bit(in_storage).bl(7);
        w.h(4, handles::ROOT);
        let pairs = with_stored(&kept(from), &h, stored_group(from, 501, w));
        let written = into(Version::R2013, from, &pairs);
        let key = "ACAD_PROXY_OBJECT (stored in R2018)";
        assert_eq!(written.left_out.contains_key(key), in_storage);
    }
}

/// A proxy's strings and handles come after its class's name and as they
/// were: a stored object of R2010 with a text and two handles of its own,
/// in R2013; and a proxy stored in R2010 keeps its data's version.
#[test]
fn a_proxy_keeps_its_data_s_strings_and_handles() {
    use crate::to_dxf::frame::object_common;
    let from = Version::R2010;
    let stored = |code: u16, proxy: bool| -> Vec<(i32, String)> {
        let mut w = ObjectWriter::new(from, code, handles::UNKNOWN, false);
        w.data.bl(0).bit(true);
        w.h(4, handles::ROOT);
        if proxy {
            // Its class, its data of R2007, not of DXF's form.
            w.data.bl(501).bl(27 | (6 << 16)).bit(false);
            w.text("cn:MitCadData");
        }
        w.data.bl(7).bd(2.5);
        w.text("kept");
        w.h(4, handles::LINE);
        w.h(3, handles::CIRCLE);
        stored_group(from, code, w)
    };
    let first = convert(&sample2d::drawing_with(from, "ACDBASSOC2DCONSTRAINTGROUP")).unwrap();
    let h = format!("{:X}", handles::UNKNOWN);
    for (code, proxy, number) in [(501, false, 29), (499, true, 27)] {
        // The object's stored bytes replaced by these, their version named
        // by their group (the drawing's own is another).
        let pairs = with_stored(&first.pairs, &h, stored(code, proxy));
        let written = write(
            &pairs,
            &Options {
                version: Version::R2013,
                kept_version: Some(Version::R2018),
                time: Some(0.0),
            },
        )
        .unwrap();
        object(&written.bytes, handles::UNKNOWN, |o| {
            assert_eq!(o.type_code, 499);
            object_common(o).unwrap();
            assert_eq!(o.data.bl().unwrap(), 501);
            assert_eq!(o.data.bl().unwrap() & 0xffff, number);
            assert!(!o.data.bit().unwrap());
            assert_eq!(o.data.bl().unwrap(), 7);
            assert_eq!(o.data.bd().unwrap(), 2.5);
            o.at_data_end().unwrap();
            assert_eq!(o.text().unwrap(), "cn:MitCadData");
            assert_eq!(o.text().unwrap(), "kept");
            assert_eq!(o.rest_handles(), [(4, handles::LINE), (3, handles::CIRCLE)]);
        });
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
            version: None,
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
                flags: 0,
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

/// What a version leaves out of the test drawing is counted, said with
/// its reason and not in the file: that the version has none, or that its
/// layout there is not checked ([`refused`], mitcad#4877).
#[test]
fn what_a_version_leaves_out_is_said() {
    for v in VERSIONS {
        let first = convert(&sample2d::drawing(v)).unwrap();
        let written = write(&first.pairs, &options(v)).unwrap();
        let again = convert(&written.bytes).unwrap();
        assert_eq!(again.failed, 0, "{v}: {:?}", again.warnings);
        for kind in left_out(v) {
            assert!(
                first.pairs.iter().any(|p| p.code == 0 && p.value == *kind),
                "{v}: no {kind} in the test drawing"
            );
            assert!(
                !again.pairs.iter().any(|p| p.code == 0 && p.value == *kind),
                "{v}: {kind} written"
            );
            let why = if mleader::needs_r2007(kind) && !mleader::written_in(v) {
                mleader::BEFORE_R2007
            } else if table::needs_r2004(kind) && !table::written_in(v) {
                table::BEFORE_R2004
            } else {
                assert!(refused(kind, v), "{v}: {kind}");
                REFUSED
            };
            let said = format!("{kind} left out: {why}");
            assert!(
                written.warnings.contains(&said),
                "{v}: {:?}",
                written.warnings
            );
        }
    }
}
