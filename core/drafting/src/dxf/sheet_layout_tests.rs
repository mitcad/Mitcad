// SPDX-License-Identifier: MIT
//! A file's layouts written as the drawing's sheets are (mitcad#5105):
//! written with its sheets ([`WriteOptions::complete`]), a layout whose
//! sheet was deleted is in no part of the file (its `LAYOUT` object and
//! dictionary entry, block record, block, entities and what they own);
//! when it was the file's `*Paper_Space`, the first sheet's layout takes
//! that block, with its entities; the tab orders are the sheets' order,
//! a new sheet's in its place among them, and nothing else of a kept
//! layout changes. Each case in an R2013 (`AC1027`) and an R2000
//! (`AC1015`) file.
//!
//! With `MITCAD_DXF_PROBE_DIR` set, the files written are saved there
//! (`5105-*.dxf`), to be opened by another program's reader.

use std::collections::HashSet;

use super::tests::dxf;
use super::{DxfRead, LayoutOut, WriteOptions, read, write_bytes};
use crate::handle::Handle;
use crate::raw::RawGroup;
use crate::space::Drafting;

const VERSIONS: [&str; 2] = ["AC1027", "AC1015"];

/// A `LAYOUT` object in the `ACAD_LAYOUT` dictionary `D`: its plot
/// settings (its paper, millimeters), name, tab order and block record;
/// `head` the groups after its reactors (an extension dictionary).
fn layout(
    handle: &str,
    head: &str,
    name: &str,
    tab: u32,
    paper: (u32, u32),
    record: &str,
) -> String {
    let (w, h) = paper;
    format!(
        "0|LAYOUT|5|{handle}|102|{{ACAD_REACTORS|330|D|102|}}{head}|330|D\n\
         100|AcDbPlotSettings|1||4||6||40|0|41|0|42|0|43|0|44|{w}|45|{h}|46|0|47|0|48|0|49|0\n\
         140|0|141|0|142|1|143|1|70|688|72|1|73|0|74|5|7||75|16|147|1|76|0|77|2|78|300\n\
         148|0|149|0|100|AcDbLayout|1|{name}|70|1|71|{tab}|10|0|20|0|11|{w}|21|{h}\n\
         12|0|22|0|32|0|14|0|24|0|34|0|15|{w}|25|{h}|35|0|146|0|13|0|23|0|33|0\n\
         16|1|26|0|36|0|17|0|27|1|37|0|76|0|330|{record}\n"
    )
}

/// Three layouts, each with a line on its paper space: `One` (tab 1, A4)
/// on `*Paper_Space` (record 100, block 101/103, its line 105 in the
/// ENTITIES section), `Two` (tab 2, A3) on `*Paper_Space0` (record 110
/// with an extension dictionary 118, block 111/113, line 115; its
/// `LAYOUT` 114 with an extension dictionary 116 holding a record 117),
/// `Three` (tab 3, A2) on `*Paper_Space1` (record 120, block 121/123,
/// line 125); a line (30) in the model space.
fn file(version: &str) -> Vec<u8> {
    let mut text = format!(
        "
0|SECTION|2|HEADER|9|$ACADVER|1|{version}|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|330|0|100|AcDbSymbolTable|70|3
0|BLOCK_RECORD|5|100|330|1|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord
2|*Paper_Space|340|104
0|BLOCK_RECORD|5|110|102|{{ACAD_XDICTIONARY|360|118|102|}}|330|1
100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space0|340|114
0|BLOCK_RECORD|5|120|330|1|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord
2|*Paper_Space1|340|124
0|ENDTAB|0|ENDSEC
0|SECTION|2|BLOCKS
0|BLOCK|5|101|330|100|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space
70|0|10|0|20|0|30|0
0|ENDBLK|5|103|330|100|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|BLOCK|5|111|330|110|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space0
70|0|10|0|20|0|30|0
0|LINE|5|115|330|110|100|AcDbEntity|67|1|8|0|100|AcDbLine|10|20|20|20|30|0|11|80|21|20|31|0
0|ENDBLK|5|113|330|110|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|BLOCK|5|121|330|120|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space1
70|0|10|0|20|0|30|0
0|LINE|5|125|330|120|100|AcDbEntity|67|1|8|0|100|AcDbLine|10|30|20|30|30|0|11|90|21|30|31|0
0|ENDBLK|5|123|330|120|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|30|8|0|100|AcDbLine|10|0|20|0|30|0|11|100|21|50|31|0
0|LINE|5|105|330|100|100|AcDbEntity|67|1|8|0|100|AcDbLine|10|10|20|10|30|0|11|70|21|10|31|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_LAYOUT|350|D
0|DICTIONARY|5|D|102|{{ACAD_REACTORS|330|C|102|}}|330|C|100|AcDbDictionary|281|1
3|One|350|104|3|Two|350|114|3|Three|350|124
"
    );
    text.push_str(&layout("104", "", "One", 1, (297, 210), "100"));
    text.push_str(&layout(
        "114",
        "|102|{ACAD_XDICTIONARY|360|116|102|}",
        "Two",
        2,
        (420, 297),
        "110",
    ));
    text.push_str(&layout("124", "", "Three", 3, (594, 420), "120"));
    text.push_str(
        "
0|DICTIONARY|5|116|330|114|100|AcDbDictionary|281|1|3|MITCAD_LAYOUT_NOTE|350|117
0|XRECORD|5|117|330|116|100|AcDbXrecord|280|1|1|kept with its layout
0|DICTIONARY|5|118|330|110|100|AcDbDictionary|281|1
0|ENDSEC
0|EOF",
    );
    dxf(&text)
}

fn h(value: u64) -> Handle {
    Handle(value)
}

/// What each layout of the file is made of: record, block begin and end,
/// line, `LAYOUT` object.
const ONE: [u64; 5] = [0x100, 0x101, 0x103, 0x105, 0x104];
/// And the objects under `Two`'s `LAYOUT` and record.
const TWO: [u64; 8] = [0x110, 0x111, 0x113, 0x115, 0x114, 0x116, 0x117, 0x118];
const THREE: [u64; 5] = [0x120, 0x121, 0x123, 0x125, 0x124];

fn first(version: &str) -> DxfRead {
    let read = read(&file(version)).unwrap();
    assert_eq!(
        layouts(&read),
        [
            ("*Paper_Space".to_string(), "One".to_string(), 1),
            ("*Paper_Space0".to_string(), "Two".to_string(), 2),
            ("*Paper_Space1".to_string(), "Three".to_string(), 3),
        ],
        "{version}"
    );
    read
}

/// A drawing's layouts read: key, name, tab order.
fn layouts(read: &DxfRead) -> Vec<(String, String, i64)> {
    read.layouts
        .iter()
        .map(|l| (l.key.clone(), l.name.clone(), l.tab))
        .collect()
}

fn expected(list: &[(&str, &str, i64)]) -> Vec<(String, String, i64)> {
    list.iter()
        .map(|(k, n, t)| ((*k).to_string(), (*n).to_string(), *t))
        .collect()
}

/// The drawing's sheets as the layouts written: (paper space, name).
fn sheets(list: &[(&str, &str)]) -> WriteOptions {
    WriteOptions {
        layouts: list
            .iter()
            .map(|(key, name)| LayoutOut {
                key: (*key).to_string(),
                name: (*name).to_string(),
                viewports: None,
                paper: None,
            })
            .collect(),
        complete: true,
        version: None,
    }
}

/// Written (and saved for a probe when asked), and read again.
fn written(d: &Drafting, options: &WriteOptions, name: &str, version: &str) -> (Vec<u8>, DxfRead) {
    let bytes = write_bytes(d, options);
    if let Some(dir) = std::env::var_os("MITCAD_DXF_PROBE_DIR") {
        let dir = std::path::PathBuf::from(dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join(format!("5105-{name}-{version}.dxf")), &bytes).unwrap();
    }
    let back = read(&bytes).unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)));
    (bytes, back)
}

/// A record of a written file: (section, kind, groups).
type Record = (String, String, Vec<(i32, String)>);

/// A written file's records.
fn records(bytes: &[u8]) -> Vec<Record> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().collect();
    let mut out: Vec<Record> = Vec::new();
    let mut section = String::new();
    let (pairs, _) = lines.as_chunks::<2>();
    for [code, value] in pairs {
        let code: i32 = code.trim().parse().expect("a group code");
        let value = value.trim().to_string();
        if code == 0 {
            out.push((section.clone(), value, Vec::new()));
            continue;
        }
        let Some(last) = out.last_mut() else {
            continue;
        };
        if last.1 == "SECTION" && code == 2 && last.2.is_empty() {
            section = value.clone();
        }
        last.2.push((code, value));
    }
    out
}

fn value(groups: &[(i32, String)], code: i32) -> Option<&str> {
    groups.iter().find(|g| g.0 == code).map(|g| g.1.as_str())
}

/// The handles a written file gives its records (DXF 5, a dimension
/// style's 105).
fn handles(bytes: &[u8]) -> HashSet<Handle> {
    records(bytes)
        .iter()
        .filter_map(|(_, kind, groups)| {
            let code = if kind == "DIMSTYLE" { 105 } else { 5 };
            value(groups, code).and_then(Handle::parse_hex)
        })
        .collect()
}

/// The handles a written file's records name: owners, reactors,
/// dictionary entries, a block record's layout (DXF 330, 340, 350, 360).
fn named(bytes: &[u8]) -> HashSet<Handle> {
    records(bytes)
        .iter()
        .flat_map(|(_, _, groups)| groups.iter())
        .filter(|g| matches!(g.0, 330 | 340 | 350 | 360))
        .filter_map(|g| Handle::parse_hex(&g.1))
        .collect()
}

/// The paper space block records (handle, name) and blocks (begin, name)
/// of a written file.
fn paper_records(bytes: &[u8], kind: &str) -> Vec<(Handle, String)> {
    records(bytes)
        .iter()
        .filter(|(_, k, _)| k == kind)
        .filter_map(|(_, _, groups)| {
            let name = value(groups, 2)?.to_string();
            let handle = value(groups, 5).and_then(Handle::parse_hex)?;
            name.to_ascii_lowercase()
                .starts_with("*paper_space")
                .then_some((handle, name))
        })
        .collect()
}

/// Whether none of these handles is in the file, given or named.
fn in_no_part(bytes: &[u8], gone: &[u64]) -> Result<(), String> {
    let given = handles(bytes);
    let names = named(bytes);
    for g in gone.iter().map(|g| h(*g)) {
        if given.contains(&g) {
            return Err(format!("{} is written", g.hex()));
        }
        if names.contains(&g) {
            return Err(format!("{} is named", g.hex()));
        }
    }
    Ok(())
}

fn all_written(bytes: &[u8], kept: &[u64]) -> Result<(), String> {
    let given = handles(bytes);
    match kept.iter().map(|k| h(*k)).find(|k| !given.contains(k)) {
        Some(k) => Err(format!("{} is not written", k.hex())),
        None => Ok(()),
    }
}

/// A `LAYOUT` object's groups with its tab order (DXF 71 after its
/// `AcDbLayout` marker) set: what else it has stays.
fn with_tab(groups: &[RawGroup], tab: i64) -> Vec<RawGroup> {
    let mut out = groups.to_vec();
    let at = out
        .iter()
        .position(|g| g.0 == 100 && g.1.trim() == "AcDbLayout")
        .expect("a LAYOUT object");
    if let Some(g) = out[at + 1..].iter_mut().find(|g| g.0 == 71) {
        g.1 = tab.to_string();
    }
    out
}

/// A `LAYOUT` object of a drawing, by its handle.
fn layout_groups(d: &Drafting, handle: u64) -> Vec<RawGroup> {
    d.objects
        .get(h(handle))
        .map(|o| o.groups.clone())
        .unwrap_or_else(|| panic!("no LAYOUT {handle:X}"))
}

#[test]
fn a_deleted_sheet_s_layout_is_in_no_part_of_the_file() {
    for version in VERSIONS {
        let first = first(version);
        // Its sheet deleted: its paper space goes with it.
        let mut d = first.drafting.clone();
        d.papers.remove("*Paper_Space0");
        let options = sheets(&[("*Paper_Space", "One"), ("*Paper_Space1", "Three")]);
        let (bytes, back) = written(&d, &options, "second-deleted", version);
        assert_eq!(
            layouts(&back),
            expected(&[("*Paper_Space", "One", 1), ("*Paper_Space1", "Three", 2)]),
            "{version}"
        );
        let text = String::from_utf8_lossy(&bytes);
        assert!(!text.contains("Two"), "{version}: its name is written");
        assert!(
            !text.to_ascii_lowercase().contains("*paper_space0"),
            "{version}: its block is written"
        );
        in_no_part(&bytes, &TWO).unwrap_or_else(|e| panic!("{version}: {e}"));
        all_written(&bytes, &ONE).unwrap_or_else(|e| panic!("{version}: {e}"));
        all_written(&bytes, &THREE).unwrap_or_else(|e| panic!("{version}: {e}"));
        // The layout dictionary lists the two.
        let dictionary = records(&bytes)
            .into_iter()
            .find(|(_, kind, groups)| kind == "DICTIONARY" && value(groups, 5) == Some("D"))
            .expect("the layout dictionary");
        let entries: Vec<&str> = dictionary
            .2
            .iter()
            .filter(|g| g.0 == 3)
            .map(|g| g.1.as_str())
            .collect();
        assert!(
            entries.contains(&"One") && entries.contains(&"Three") && !entries.contains(&"Two"),
            "{version}: {entries:?}"
        );
        // The kept layouts keep their entities.
        assert!(back.drafting.papers["*Paper_Space"].contains(h(0x105)));
        assert!(back.drafting.papers["*Paper_Space1"].contains(h(0x125)));
        assert!(!back.drafting.papers.contains_key("*Paper_Space0"));
        // Three is now the second: only its tab changed.
        assert_eq!(
            layout_groups(&back.drafting, 0x124),
            with_tab(&layout_groups(&first.drafting, 0x124), 2),
            "{version}"
        );
        assert_eq!(
            layout_groups(&back.drafting, 0x104),
            layout_groups(&first.drafting, 0x104),
            "{version}"
        );
    }
}

#[test]
fn a_deleted_sheet_s_paper_space_kept_in_the_drawing_is_not_written() {
    // An empty paper space stays with the drawing when its sheet is
    // deleted; this one has a line.
    for version in VERSIONS {
        let first = first(version);
        let options = sheets(&[("*Paper_Space", "One"), ("*Paper_Space0", "Two")]);
        let (bytes, back) = written(&first.drafting, &options, "third-deleted", version);
        assert_eq!(
            layouts(&back),
            expected(&[("*Paper_Space", "One", 1), ("*Paper_Space0", "Two", 2)]),
            "{version}"
        );
        in_no_part(&bytes, &THREE).unwrap_or_else(|e| panic!("{version}: {e}"));
        all_written(&bytes, &TWO).unwrap_or_else(|e| panic!("{version}: {e}"));
        // Nothing of the kept layouts changed.
        for layout in [0x104, 0x114] {
            assert_eq!(
                layout_groups(&back.drafting, layout),
                layout_groups(&first.drafting, layout),
                "{version}"
            );
        }
    }
}

#[test]
fn the_first_sheet_takes_the_paper_space_of_a_deleted_first_one() {
    for version in VERSIONS {
        let first = first(version);
        let mut d = first.drafting.clone();
        d.papers.remove("*Paper_Space");
        let options = sheets(&[("*Paper_Space0", "Two"), ("*Paper_Space1", "Three")]);
        let (bytes, back) = written(&d, &options, "first-deleted", version);
        // Two's layout is the file's `*Paper_Space`.
        assert_eq!(
            layouts(&back),
            expected(&[("*Paper_Space", "Two", 1), ("*Paper_Space1", "Three", 2)]),
            "{version}"
        );
        let records_written = paper_records(&bytes, "BLOCK_RECORD");
        assert_eq!(
            records_written,
            [
                (h(0x110), "*Paper_Space".to_string()),
                (h(0x120), "*Paper_Space1".to_string())
            ],
            "{version}"
        );
        let blocks = paper_records(&bytes, "BLOCK");
        assert_eq!(
            blocks,
            [
                (h(0x111), "*Paper_Space".to_string()),
                (h(0x121), "*Paper_Space1".to_string())
            ],
            "{version}"
        );
        // Its line in the ENTITIES section, as the active layout's are.
        let in_entities = records(&bytes)
            .into_iter()
            .any(|(section, _, groups)| section == "ENTITIES" && value(&groups, 5) == Some("115"));
        assert!(in_entities, "{version}");
        let paper = &back.drafting.papers["*Paper_Space"];
        assert!(paper.contains(h(0x115)) && !paper.contains(h(0x105)));
        // One is gone, Two's objects stay.
        in_no_part(&bytes, &ONE).unwrap_or_else(|e| panic!("{version}: {e}"));
        all_written(&bytes, &TWO).unwrap_or_else(|e| panic!("{version}: {e}"));
        // Two's layout: its tab only changed (2 to 1).
        assert_eq!(
            layout_groups(&back.drafting, 0x114),
            with_tab(&layout_groups(&first.drafting, 0x114), 1),
            "{version}"
        );
        // Written again as read: the same.
        let again_options = sheets(&[("*Paper_Space", "Two"), ("*Paper_Space1", "Three")]);
        let (_, again) = written(
            &back.drafting,
            &again_options,
            "first-deleted-again",
            version,
        );
        assert_eq!(layouts(&again), layouts(&back), "{version}");
    }
}

#[test]
fn moved_sheets_are_written_in_their_order() {
    for version in VERSIONS {
        let first = first(version);
        // The last moved to the first place.
        let options = sheets(&[
            ("*Paper_Space1", "Three"),
            ("*Paper_Space", "One"),
            ("*Paper_Space0", "Two"),
        ]);
        let (bytes, back) = written(&first.drafting, &options, "moved", version);
        assert_eq!(
            layouts(&back),
            expected(&[
                ("*Paper_Space1", "Three", 1),
                ("*Paper_Space", "One", 2),
                ("*Paper_Space0", "Two", 3),
            ]),
            "{version}"
        );
        all_written(&bytes, &ONE).unwrap_or_else(|e| panic!("{version}: {e}"));
        all_written(&bytes, &TWO).unwrap_or_else(|e| panic!("{version}: {e}"));
        all_written(&bytes, &THREE).unwrap_or_else(|e| panic!("{version}: {e}"));
        // Each layout: its tab only changed.
        for (layout, tab) in [(0x124, 1), (0x104, 2), (0x114, 3)] {
            assert_eq!(
                layout_groups(&back.drafting, layout),
                with_tab(&layout_groups(&first.drafting, layout), tab),
                "{version}: {layout:X}"
            );
        }
        // Written in its new order again: as it is.
        let again = sheets(&[
            ("*Paper_Space1", "Three"),
            ("*Paper_Space", "One"),
            ("*Paper_Space0", "Two"),
        ]);
        let (_, twice) = written(&back.drafting, &again, "moved-again", version);
        assert_eq!(layouts(&twice), layouts(&back), "{version}");
    }
}

#[test]
fn a_new_sheet_s_layout_is_written_in_its_place() {
    for version in VERSIONS {
        let first = first(version);
        let options = sheets(&[
            ("*Paper_Space", "One"),
            ("sheet 2", "Added"),
            ("*Paper_Space0", "Two"),
            ("*Paper_Space1", "Three"),
        ]);
        let (_, back) = written(&first.drafting, &options, "added", version);
        let names: Vec<(String, i64)> = back
            .layouts
            .iter()
            .map(|l| (l.name.clone(), l.tab))
            .collect();
        let want: Vec<(String, i64)> = [("One", 1), ("Added", 2), ("Two", 3), ("Three", 4)]
            .iter()
            .map(|(n, t)| ((*n).to_string(), *t))
            .collect();
        assert_eq!(names, want, "{version}");
    }
}
