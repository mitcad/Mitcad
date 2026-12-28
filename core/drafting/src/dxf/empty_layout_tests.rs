// SPDX-License-Identifier: MIT
//! A file's layouts with empty paper spaces (mitcad#5084): each paper
//! space a `LAYOUT` names is read as a layout in tab order with its name
//! and paper, also when nothing is drawn on it; an empty paper space no
//! `LAYOUT` names is none. Written back, the file has its own layouts
//! only, each with its own block record and tab order, and a layout made
//! in MitCad gets a tab after the file's. The 2D DXF corpus
//! (`MITCAD_DXF2D_CORPUS`): each file opens with its layouts Layout1 and
//! Layout2 and is written back with those two only.

use std::path::PathBuf;

use super::tests::dxf;
use super::{DxfRead, LayoutOut, WriteOptions, read, read_file, write_bytes};
use crate::handle::Handle;
use crate::raw::RawObject;

/// Two layouts whose paper spaces are empty, their blocks in another
/// order than their tabs: `Detail` (A4 landscape, tab 2) on
/// `*Paper_Space`, `Plan` (A3 landscape, tab 1) on `*Paper_Space0`; and
/// an empty paper space block `*Paper_Space1` that no `LAYOUT` names. A
/// line in the model space.
const FILE: &str = "
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|3
0|BLOCK_RECORD|5|100|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|340|104
0|BLOCK_RECORD|5|110|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space0|340|114
0|BLOCK_RECORD|5|120|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space1
0|ENDTAB|0|ENDSEC
0|SECTION|2|BLOCKS
0|BLOCK|5|101|330|100|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space
70|0|10|0|20|0|30|0
0|ENDBLK|5|103|330|100|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|BLOCK|5|111|330|110|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space0
70|0|10|0|20|0|30|0
0|ENDBLK|5|113|330|110|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|BLOCK|5|121|330|120|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space1
70|0|10|0|20|0|30|0
0|ENDBLK|5|123|330|120|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|ENDSEC
0|SECTION|2|ENTITIES
0|LINE|5|30|8|0|10|0|20|0|11|100|21|50
0|ENDSEC
0|SECTION|2|OBJECTS
0|LAYOUT|5|104|100|AcDbPlotSettings|44|297|45|210|72|1|73|0|100|AcDbLayout|1|Detail
70|1|71|2|330|100
0|LAYOUT|5|114|100|AcDbPlotSettings|44|420|45|297|72|1|73|0|100|AcDbLayout|1|Plan
70|1|71|1|330|110
0|ENDSEC
0|EOF";

/// A layout read: its key, name, tab order and paper (width, height).
type Read = (String, String, i64, Option<(f64, f64)>);

fn layouts(read: &DxfRead) -> Vec<Read> {
    read.layouts
        .iter()
        .map(|l| {
            (
                l.key.clone(),
                l.name.clone(),
                l.tab,
                l.paper.map(|p| (p.width, p.height)),
            )
        })
        .collect()
}

/// A `LAYOUT` object's groups after its `AcDbLayout` marker.
fn after_marker(o: &RawObject) -> &[crate::raw::RawGroup] {
    let at = o
        .groups
        .iter()
        .position(|g| g.0 == 100 && g.1.trim() == "AcDbLayout")
        .expect("a LAYOUT object");
    &o.groups[at + 1..]
}

/// The paper space layouts of a drawing's file objects: each `LAYOUT`
/// but the model space's, as (name, tab order, its block record's name),
/// by tab order.
fn file_layouts(read: &DxfRead) -> Vec<(String, i64, String)> {
    let d = &read.drafting;
    let record_name = |h: Handle| {
        d.objects
            .iter()
            .find(|o| o.kind == "BLOCK_RECORD" && o.handle == h)
            .and_then(|o| o.value(2))
            .map(|n| n.trim().to_string())
            .unwrap_or_default()
    };
    let mut out: Vec<(String, i64, String)> = d
        .objects
        .iter()
        .filter(|o| o.kind == "LAYOUT")
        .map(|o| {
            let rest = after_marker(o);
            let value = |code: i32| {
                rest.iter()
                    .find(|g| g.0 == code)
                    .map(|g| g.1.trim().to_string())
                    .unwrap_or_default()
            };
            let record = rest
                .iter()
                .rev()
                .find(|g| g.0 == 330)
                .and_then(|g| Handle::parse_hex(&g.1))
                .unwrap_or(Handle::NONE);
            (
                value(1),
                value(71).parse::<i64>().unwrap_or(-1),
                record_name(record),
            )
        })
        .filter(|(_, _, record)| !record.eq_ignore_ascii_case("*Model_Space"))
        .collect();
    out.sort_by_key(|l| l.1);
    out
}

fn layout(key: &str, name: &str) -> LayoutOut {
    LayoutOut {
        key: key.to_string(),
        name: name.to_string(),
        viewports: None,
        paper: None,
    }
}

/// The two layouts as the file has them, as a sheet of each would write
/// them.
fn sheets() -> Vec<LayoutOut> {
    vec![
        layout("*Paper_Space0", "Plan"),
        layout("*Paper_Space", "Detail"),
    ]
}

/// Written, and read again.
fn written(first: &DxfRead, options: &WriteOptions) -> DxfRead {
    let bytes = write_bytes(&first.drafting, options);
    read(&bytes).unwrap_or_else(|e| panic!("{e}\n{}", String::from_utf8_lossy(&bytes)))
}

#[test]
fn a_layout_with_an_empty_paper_space_is_read() {
    let read = read(&dxf(FILE)).unwrap();
    let l = |key: &str, name: &str, tab: i64, paper: (f64, f64)| -> Read {
        (key.to_string(), name.to_string(), tab, Some(paper))
    };
    assert_eq!(
        layouts(&read),
        [
            l("*Paper_Space0", "Plan", 1, (420.0, 297.0)),
            l("*Paper_Space", "Detail", 2, (297.0, 210.0)),
        ]
    );
    // Both paper spaces are the drawing's, empty; the paper space no
    // layout names is not.
    let d = &read.drafting;
    assert!(d.papers["*Paper_Space"].is_empty());
    assert!(d.papers["*Paper_Space0"].is_empty());
    assert!(!d.papers.contains_key("*Paper_Space1"));
    assert_eq!(d.model.len(), 1);
}

#[test]
fn a_file_s_empty_layouts_are_written_back_as_they_were() {
    let first = read(&dxf(FILE)).unwrap();
    let expected = [
        ("Plan".to_string(), 1, "*Paper_Space0".to_string()),
        ("Detail".to_string(), 2, "*Paper_Space".to_string()),
    ];
    assert_eq!(file_layouts(&first), expected);
    // Written with its sheets, or with no layouts named: the same two
    // layouts, each with its own block record and tab order, and no
    // other.
    for options in [
        WriteOptions {
            layouts: sheets(),
            ..Default::default()
        },
        WriteOptions::default(),
    ] {
        let back = written(&first, &options);
        assert_eq!(layouts(&back), layouts(&first), "{options:?}");
        assert_eq!(file_layouts(&back), expected, "{options:?}");
        // And again.
        let again = written(&back, &options);
        assert_eq!(layouts(&again), layouts(&first), "{options:?}");
        assert_eq!(file_layouts(&again), expected, "{options:?}");
    }
}

#[test]
fn a_layout_made_in_mitcad_comes_after_the_file_s() {
    let first = read(&dxf(FILE)).unwrap();
    // A sheet made in MitCad, named first: its layout still comes after
    // the file's.
    let mut made = vec![layout("sheet 3", "Added")];
    made.extend(sheets());
    let options = WriteOptions {
        layouts: made,
        ..Default::default()
    };
    let back = written(&first, &options);
    let names: Vec<(String, i64)> = back
        .layouts
        .iter()
        .map(|l| (l.name.clone(), l.tab))
        .collect();
    assert_eq!(
        names,
        [
            ("Plan".to_string(), 1),
            ("Detail".to_string(), 2),
            ("Added".to_string(), 3),
        ]
    );
    let file = file_layouts(&back);
    assert_eq!(file.len(), 3, "{file:?}");
    assert_eq!(file[2].0, "Added");
    assert_eq!(file[2].1, 3);
    // A block record of its own, beside the file's three paper spaces.
    assert_eq!(file[2].2, "*Paper_Space2");
    // Read back, its empty paper space is a layout too.
    assert!(back.drafting.papers[&back.layouts[2].key].is_empty());
}

/// The corpus files with layouts Layout1 and Layout2 and nothing on their
/// paper spaces.
const CORPUS_FILES: [&str; 2] = ["sample-bracket.dxf", "sample-floorplan.dxf"];

#[test]
#[ignore = "needs the drawings of MITCAD_DXF2D_CORPUS (the ctest core.drafting-dxf2d)"]
fn the_corpus_files_open_with_their_layouts() {
    let Some(root) = std::env::var_os("MITCAD_DXF2D_CORPUS") else {
        eprintln!("MITCAD_DXF2D_CORPUS is not set: the 2D DXF corpus is skipped");
        return;
    };
    let root = PathBuf::from(root);
    for name in CORPUS_FILES {
        let path = root.join(name);
        assert!(path.is_file(), "{name} is not in MITCAD_DXF2D_CORPUS");
        let first = read_file(&path).unwrap();
        let names: Vec<(&str, i64)> = first
            .layouts
            .iter()
            .map(|l| (l.name.as_str(), l.tab))
            .collect();
        assert_eq!(names, [("Layout1", 1), ("Layout2", 2)], "{name}");
        let expected = file_layouts(&first);
        assert_eq!(expected.len(), 2, "{name}: {expected:?}");
        let options = WriteOptions {
            layouts: first
                .layouts
                .iter()
                .map(|l| layout(&l.key, &l.name))
                .collect(),
            ..Default::default()
        };
        let back = written(&first, &options);
        assert_eq!(layouts(&back), layouts(&first), "{name}");
        assert_eq!(file_layouts(&back), expected, "{name}");
    }
}
