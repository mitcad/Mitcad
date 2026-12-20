// SPDX-License-Identifier: MIT
//! A DXF file's layouts with empty paper spaces as sheets (mitcad#5084):
//! `drafting_import_dxf` makes each layout a sheet in tab order with its
//! name and paper size, also when nothing is drawn on its paper space, and
//! with `fit_model` fits a model space viewport to each;
//! `drafting_export_dxf` writes the file's layouts back and no other, and
//! a sheet added in MitCad as a layout after them.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{DxfRead, read_file};
use mitcad_model::drafting::handle::Handle;
use mitcad_model::drawing::def::Subject;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let result = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Two layouts with empty paper spaces, their blocks in another order
/// than their tabs: `Detail` (A4 landscape, tab 2) on `*Paper_Space`,
/// `Plan` (A3 landscape, tab 1) on `*Paper_Space0`; a line in the model
/// space.
const FILE: &str = "
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|2
0|BLOCK_RECORD|5|100|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|340|104
0|BLOCK_RECORD|5|110|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space0|340|114
0|ENDTAB|0|ENDSEC
0|SECTION|2|BLOCKS
0|BLOCK|5|101|330|100|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space
70|0|10|0|20|0|30|0
0|ENDBLK|5|103|330|100|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
0|BLOCK|5|111|330|110|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space0
70|0|10|0|20|0|30|0
0|ENDBLK|5|113|330|110|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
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

/// The sheets of a drawing: name, size, orientation.
fn sheets(doc: &Document<MockKernel>, drawing: &str) -> Vec<(String, String, String)> {
    let answer = query(doc, json!({"query": "drawing", "drawing": drawing}));
    answer["sheets"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| {
            (
                s["name"].as_str().unwrap().to_owned(),
                s["size"].as_str().unwrap().to_owned(),
                s["orientation"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn sheet(name: &str, size: &str) -> (String, String, String) {
    (name.into(), size.into(), "landscape".into())
}

/// The file's paper space layouts (each `LAYOUT` but the model space's,
/// whose block record is no paper space's) as (name, tab order), by tab
/// order.
fn written_layouts(read: &DxfRead) -> Vec<(String, i64)> {
    let d = &read.drafting;
    let paper_record = |h: Handle| {
        d.objects
            .iter()
            .find(|o| o.kind == "BLOCK_RECORD" && o.handle == h)
            .and_then(|o| o.value(2))
            .is_some_and(|n| n.trim().to_ascii_lowercase().starts_with("*paper_space"))
    };
    let mut out: Vec<(String, i64)> = d
        .objects
        .iter()
        .filter(|o| o.kind == "LAYOUT")
        .filter_map(|o| {
            let at = o
                .groups
                .iter()
                .position(|g| g.0 == 100 && g.1.trim() == "AcDbLayout")?;
            let rest = &o.groups[at + 1..];
            let record = rest
                .iter()
                .rev()
                .find(|g| g.0 == 330)
                .and_then(|g| Handle::parse_hex(&g.1))?;
            if !paper_record(record) {
                return None;
            }
            let name = rest.iter().find(|g| g.0 == 1)?.1.trim().to_owned();
            let tab: i64 = rest.iter().find(|g| g.0 == 71)?.1.trim().parse().ok()?;
            Some((name, tab))
        })
        .collect();
    out.sort_by_key(|l| l.1);
    out
}

fn layouts(names: &[(&str, i64)]) -> Vec<(String, i64)> {
    names.iter().map(|(n, t)| ((*n).to_owned(), *t)).collect()
}

#[test]
fn a_layout_with_an_empty_paper_space_opens_as_a_sheet() {
    let dir = unique_temp_dir("drafting-empty-layouts-5084");
    let path = dir.join("empty.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(imported["sheets"], json!(["Plan", "Detail"]), "{imported}");
    assert_eq!(
        sheets(&doc, "D1"),
        [sheet("Plan", "A3"), sheet("Detail", "A4")]
    );
    let drawing = doc.find_drawing("D1").unwrap();
    let papers: Vec<Option<&str>> = drawing
        .sheets
        .iter()
        .map(|sheet| sheet.paper.as_deref())
        .collect();
    assert_eq!(papers, [Some("*Paper_Space0"), Some("*Paper_Space")]);
    assert!(
        drawing.sheets.iter().all(|s| s.views.is_empty()),
        "a viewport made unasked"
    );

    // Read with `fit_model` (mitcad-cli's PDF of a file): each empty sheet
    // shows the whole model space.
    let mut fitted = Document::new(MockKernel::default());
    command(
        &mut fitted,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap(),
               "fit_model": true}),
    );
    let drawing = fitted.find_drawing("D1").unwrap();
    assert_eq!(drawing.sheets.len(), 2);
    for s in &drawing.sheets {
        assert_eq!(s.views.len(), 1, "{}: its fitted viewport", s.name);
        let Some(Subject::ModelSpace { window, .. }) = &s.views[0].subject else {
            panic!("{}: not a model space viewport", s.name);
        };
        assert!(
            window.min[0] <= 0.0 && window.max[0] >= 100.0,
            "{}: {window:?}",
            s.name
        );
        assert!(
            window.min[1] <= 0.0 && window.max[1] >= 50.0,
            "{}: {window:?}",
            s.name
        );
    }
}

#[test]
fn a_files_empty_layouts_are_written_back_and_a_new_sheet_after_them() {
    let dir = unique_temp_dir("drafting-empty-layouts-5084-write");
    let path = dir.join("empty.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );

    // Written back: the file's two layouts with their tabs, no other.
    let out = dir.join("empty-out.dxf");
    let exported = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": out.to_str().unwrap()}),
    );
    assert_eq!(exported["layouts"], 2, "{exported}");
    let back = read_file(&out).unwrap();
    assert_eq!(
        written_layouts(&back),
        layouts(&[("Plan", 1), ("Detail", 2)])
    );
    let read: Vec<(&str, i64)> = back
        .layouts
        .iter()
        .map(|l| (l.name.as_str(), l.tab))
        .collect();
    assert_eq!(read, [("Plan", 1), ("Detail", 2)]);
    // Opened again: the same sheets.
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": out.to_str().unwrap()}),
    );
    assert_eq!(
        sheets(&doc, "D2"),
        [sheet("Plan", "A3"), sheet("Detail", "A4")]
    );

    // A sheet added before writing: a layout after the file's.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1", "name": "Added"}),
    );
    let added = dir.join("empty-added.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": added.to_str().unwrap()}),
    );
    let back = read_file(&added).unwrap();
    assert_eq!(
        written_layouts(&back),
        layouts(&[("Plan", 1), ("Detail", 2), ("Added", 3)])
    );
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": added.to_str().unwrap()}),
    );
    let names: Vec<String> = sheets(&doc, "D3").into_iter().map(|s| s.0).collect();
    assert_eq!(names, ["Plan", "Detail", "Added"]);
}
