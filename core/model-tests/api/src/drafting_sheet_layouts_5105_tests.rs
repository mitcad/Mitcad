// SPDX-License-Identifier: MIT
//! A DXF file's layouts written as the drawing's sheets are (mitcad#5105):
//! `drafting_export_dxf` leaves out the layout of a sheet deleted with
//! `delete_drawing_sheet` (its `LAYOUT`, block record and block); when it
//! was the file's `*Paper_Space`, the first sheet's layout takes that
//! block with its entities; and the layouts' tab orders follow the sheets
//! moved with `move_drawing_sheet`. Opened again, the drawing has the
//! sheets it was written with, in their order.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{DxfRead, read_file};
use mitcad_model::drafting::handle::Handle;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// Three layouts, each with a line on its paper space: `One` (tab 1) on
/// `*Paper_Space` (its line 105 in the ENTITIES section), `Two` (tab 2) on
/// `*Paper_Space0` (line 115), `Three` (tab 3) on `*Paper_Space1` (line
/// 125); a line in the model space.
const FILE: &str = "
0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|3
0|BLOCK_RECORD|5|100|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|340|104
0|BLOCK_RECORD|5|110|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space0|340|114
0|BLOCK_RECORD|5|120|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space1|340|124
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
0|LINE|5|30|8|0|10|0|20|0|11|100|21|50
0|LINE|5|105|330|100|100|AcDbEntity|67|1|8|0|100|AcDbLine|10|10|20|10|30|0|11|70|21|10|31|0
0|ENDSEC
0|SECTION|2|OBJECTS
0|LAYOUT|5|104|100|AcDbPlotSettings|44|297|45|210|72|1|73|0|100|AcDbLayout|1|One
70|1|71|1|330|100
0|LAYOUT|5|114|100|AcDbPlotSettings|44|420|45|297|72|1|73|0|100|AcDbLayout|1|Two
70|1|71|2|330|110
0|LAYOUT|5|124|100|AcDbPlotSettings|44|594|45|420|72|1|73|0|100|AcDbLayout|1|Three
70|1|71|3|330|120
0|ENDSEC
0|EOF";

/// A file's layouts read: key, name, tab order.
fn layouts(read: &DxfRead) -> Vec<(String, String, i64)> {
    read.layouts
        .iter()
        .map(|l| (l.key.clone(), l.name.clone(), l.tab))
        .collect()
}

fn expected(list: &[(&str, &str, i64)]) -> Vec<(String, String, i64)> {
    list.iter()
        .map(|(k, n, t)| ((*k).to_owned(), (*n).to_owned(), *t))
        .collect()
}

/// The names of the paper space block records of a file read.
fn paper_records(read: &DxfRead) -> Vec<String> {
    read.drafting
        .objects
        .iter()
        .filter(|o| o.kind == "BLOCK_RECORD")
        .filter_map(|o| o.value(2).map(|n| n.trim().to_owned()))
        .filter(|n| n.to_ascii_lowercase().starts_with("*paper_space"))
        .collect()
}

/// The file imported as drawing `D1` of a new design.
fn imported(path: &std::path::Path) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let answer = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(answer["sheets"], json!(["One", "Two", "Three"]), "{answer}");
    doc
}

/// The drawing exported, read, and opened again: its sheets' names.
fn exported(doc: &mut Document<MockKernel>, path: &std::path::Path) -> (DxfRead, Value) {
    command(
        doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path.to_str().unwrap()}),
    );
    let read = read_file(path).unwrap();
    let opened = command(
        doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    (read, opened["sheets"].clone())
}

#[test]
fn a_deleted_sheet_s_layout_is_not_written() {
    let dir = unique_temp_dir("drafting-sheet-layouts-5105-deleted");
    let path = dir.join("three.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = imported(&path);
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 1}),
    );
    let (read, sheets) = exported(&mut doc, &dir.join("deleted.dxf"));
    assert_eq!(
        layouts(&read),
        expected(&[("*Paper_Space", "One", 1), ("*Paper_Space1", "Three", 2)])
    );
    assert_eq!(sheets, json!(["One", "Three"]));
    assert_eq!(paper_records(&read), ["*Paper_Space", "*Paper_Space1"]);
    let d = &read.drafting;
    assert!(!d.objects.contains(Handle(0x114)), "the deleted layout");
    assert!(!d.objects.contains(Handle(0x110)), "its block record");
    assert!(!d.papers.values().any(|p| p.contains(Handle(0x115))));
    assert!(d.papers["*Paper_Space1"].contains(Handle(0x125)));
}

#[test]
fn the_first_sheet_takes_the_paper_space_of_a_deleted_first_one() {
    let dir = unique_temp_dir("drafting-sheet-layouts-5105-first");
    let path = dir.join("three.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = imported(&path);
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    let (read, sheets) = exported(&mut doc, &dir.join("first-deleted.dxf"));
    assert_eq!(
        layouts(&read),
        expected(&[("*Paper_Space", "Two", 1), ("*Paper_Space1", "Three", 2)])
    );
    assert_eq!(sheets, json!(["Two", "Three"]));
    // One `*Paper_Space`: Two's record, with Two's line.
    assert_eq!(paper_records(&read), ["*Paper_Space", "*Paper_Space1"]);
    let d = &read.drafting;
    let record = d.objects.get(Handle(0x110)).expect("Two's block record");
    assert_eq!(record.value(2).map(str::trim), Some("*Paper_Space"));
    assert!(!d.objects.contains(Handle(0x100)), "One's block record");
    assert!(!d.objects.contains(Handle(0x104)), "One's layout");
    let paper = &d.papers["*Paper_Space"];
    assert!(paper.contains(Handle(0x115)) && !paper.contains(Handle(0x105)));
}

#[test]
fn moved_sheets_are_written_in_their_order() {
    let dir = unique_temp_dir("drafting-sheet-layouts-5105-moved");
    let path = dir.join("three.dxf");
    std::fs::write(&path, dxf(FILE)).unwrap();
    let mut doc = imported(&path);
    command(
        &mut doc,
        json!({"cmd": "move_drawing_sheet", "drawing": "D1", "sheet": 2, "to": 0}),
    );
    let (read, sheets) = exported(&mut doc, &dir.join("moved.dxf"));
    assert_eq!(
        layouts(&read),
        expected(&[
            ("*Paper_Space1", "Three", 1),
            ("*Paper_Space", "One", 2),
            ("*Paper_Space0", "Two", 3),
        ])
    );
    assert_eq!(sheets, json!(["Three", "One", "Two"]));
    // A sheet added at the second place: a layout there.
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1", "name": "Added", "sheet": 1}),
    );
    let (read, sheets) = exported(&mut doc, &dir.join("added.dxf"));
    let tabs: Vec<(String, i64)> = read
        .layouts
        .iter()
        .map(|l| (l.name.clone(), l.tab))
        .collect();
    let want: Vec<(String, i64)> = [("Three", 1), ("Added", 2), ("One", 3), ("Two", 4)]
        .iter()
        .map(|(n, t)| ((*n).to_owned(), *t))
        .collect();
    assert_eq!(tabs, want);
    assert_eq!(sheets, json!(["Three", "Added", "One", "Two"]));
}
