// SPDX-License-Identifier: MIT
//! A DXF layout's paper size as its sheet's (mitcad#5032):
//! `drafting_import_dxf` makes each layout a sheet of its paper's size (a
//! standard size where it is one, landscape or portrait as the paper lies
//! after its rotation; else a size of its own; its limits where it gives
//! no paper size; the default where it gives neither), in a millimeter and
//! an inch file; `drafting_export_dxf` writes a new sheet's size as its
//! layout's paper, and a file's layout back with its plot settings as
//! they were unless the sheet's size was changed.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::read_file;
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

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let result = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The handle of the `LAYOUT` object of a test file's layout `i`.
fn layout_handle(i: usize) -> Handle {
    Handle(0x104 + 0x10 * i as u64)
}

/// A file in a unit (`$INSUNITS`) with a layout for each (name, its plot
/// settings' groups, its layout's groups before its block record), each
/// with a line on its paper space.
fn file(unit: i64, layouts: &[(&str, &str, &str)]) -> String {
    let block = |i: usize| {
        if i == 0 {
            "*Paper_Space".to_string()
        } else {
            format!("*Paper_Space{}", i - 1)
        }
    };
    let mut text = format!(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|{unit}|0|ENDSEC
         0|SECTION|2|TABLES|0|TABLE|2|BLOCK_RECORD|5|1|70|3\n"
    );
    for i in 0..layouts.len() {
        let record = 0x100 + 0x10 * i;
        text.push_str(&format!(
            "0|BLOCK_RECORD|5|{record:X}|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord
             2|{}|340|{:X}\n",
            block(i),
            record + 4
        ));
    }
    text.push_str("0|ENDTAB|0|ENDSEC|0|SECTION|2|BLOCKS\n");
    for i in 0..layouts.len() {
        let record = 0x100 + 0x10 * i;
        text.push_str(&format!(
            "0|BLOCK|5|{:X}|330|{record:X}|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|{}
             70|0|10|0|20|0|30|0
             0|LINE|5|{:X}|330|{record:X}|100|AcDbEntity|67|1|8|0|100|AcDbLine
             10|10|20|10|30|0|11|50|21|10|31|0
             0|ENDBLK|5|{:X}|330|{record:X}|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd\n",
            record + 1,
            block(i),
            record + 2,
            record + 3
        ));
    }
    text.push_str("0|ENDSEC|0|SECTION|2|OBJECTS\n");
    for (i, (name, plot, layout)) in layouts.iter().enumerate() {
        let record = 0x100 + 0x10 * i;
        text.push_str(&format!(
            "0|LAYOUT|5|{:X}|100|AcDbPlotSettings|{plot}|100|AcDbLayout|1|{name}|70|1
             71|{}|{layout}|330|{record:X}\n",
            record + 4,
            i + 1
        ));
    }
    text.push_str("0|ENDSEC|0|EOF");
    dxf(&text)
}

/// A sheet as the query `drawing` gives it: name, size, orientation,
/// width and height.
type Sheet = (String, String, String, f64, f64);

/// The sheets of a drawing.
fn sheets(doc: &Document<MockKernel>, drawing: &str) -> Vec<Sheet> {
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
                s["width"].as_f64().unwrap(),
                s["height"].as_f64().unwrap(),
            )
        })
        .collect()
}

fn import(doc: &mut Document<MockKernel>, path: &std::path::Path) -> Value {
    command(
        doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    )
}

fn export(doc: &mut Document<MockKernel>, drawing: &str, path: &std::path::Path) {
    command(
        doc,
        json!({"cmd": "drafting_export_dxf", "drawing": drawing, "path": path.to_str().unwrap()}),
    );
}

/// An A1 layout with a page setup, A3 landscape, A3 portrait (its paper
/// turned a quarter), one with only its limits (594 by 420), one with
/// nothing, one of a size of its own.
fn millimeter_file() -> String {
    file(
        4,
        &[
            (
                "A1",
                "2|PDF writer|4|ISO_A1_(841.00_x_594.00_MM)|40|7.5|41|20|42|7.5|43|20
                 44|841|45|594|72|1|73|0",
                "10|0|20|0|11|841|21|594",
            ),
            ("A3 landscape", "44|420|45|297|72|1|73|0", "12|0|22|0"),
            ("A3 portrait", "44|420|45|297|72|1|73|1", "12|0|22|0"),
            ("Limits", "72|1|73|0", "10|0|20|0|11|594|21|420"),
            ("Nothing", "72|1|73|0", "12|0|22|0"),
            ("Own", "44|500|45|300|72|1|73|0", "12|0|22|0"),
        ],
    )
}

fn sheet(name: &str, size: &str, orientation: &str, width: f64, height: f64) -> Sheet {
    (name.into(), size.into(), orientation.into(), width, height)
}

#[test]
fn a_layouts_paper_size_opens_as_its_sheets_size() {
    let dir = unique_temp_dir("drafting-layout-paper-5032");
    let path = dir.join("sizes.dxf");
    std::fs::write(&path, millimeter_file()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &path);
    assert_eq!(
        sheets(&doc, "D1"),
        [
            sheet("A1", "A1", "landscape", 841.0, 594.0),
            sheet("A3 landscape", "A3", "landscape", 420.0, 297.0),
            sheet("A3 portrait", "A3", "portrait", 297.0, 420.0),
            sheet("Limits", "A2", "landscape", 594.0, 420.0),
            sheet("Nothing", "A4", "landscape", 297.0, 210.0),
            sheet("Own", "custom", "landscape", 500.0, 300.0),
        ]
    );

    // An inch file: ANSI D given in millimeters and turned; ANSI B given
    // in inches by its writer; its limits in inches.
    let inch = dir.join("inch.dxf");
    std::fs::write(
        &inch,
        file(
            1,
            &[
                (
                    "D",
                    "4|ANSI_D_(22.00_x_34.00_Inches)|44|558.8|45|863.6|72|0|73|1",
                    "12|0|22|0",
                ),
                ("B", "44|11|45|17|72|0|73|0", "12|0|22|0"),
                ("Limits", "72|0|73|0", "10|0|20|0|11|17|21|11"),
            ],
        ),
    )
    .unwrap();
    import(&mut doc, &inch);
    let inch_sheets = sheets(&doc, "D2");
    let sizes: Vec<(&str, &str)> = inch_sheets
        .iter()
        .map(|s| (s.1.as_str(), s.2.as_str()))
        .collect();
    assert_eq!(
        sizes,
        [
            ("ANSI_D", "landscape"),
            ("ANSI_B", "portrait"),
            ("ANSI_B", "landscape"),
        ]
    );
}

#[test]
fn a_sheets_size_is_written_as_its_layouts_paper() {
    let dir = unique_temp_dir("drafting-layout-paper-5032-write");

    // A new sheet made A2: written as an A2 layout, read back as an A2
    // sheet.
    let plate = dir.join("plate.dxf");
    std::fs::write(
        &plate,
        dxf("0|SECTION|2|ENTITIES|0|LINE|5|30|8|0|10|0|20|0|11|10|21|0|0|ENDSEC|0|EOF"),
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    import(&mut doc, &plate);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "size": "A2"}),
    );
    // Something on its paper space, which makes it a layout of the file.
    command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "sheet": 0, "entities": [
            {"type": "LINE", "start": [20, 20], "end": [100, 20]}
        ]}),
    );
    let out = dir.join("plate-out.dxf");
    export(&mut doc, "D1", &out);
    let back = read_file(&out).unwrap();
    let sheet1 = back
        .layouts
        .iter()
        .find(|l| l.name == "Sheet1")
        .expect("the sheet's layout");
    let paper = sheet1.paper.expect("its paper");
    assert_eq!((paper.width, paper.height), (594.0, 420.0));
    assert!(!paper.from_limits);
    let text = std::fs::read_to_string(&out).unwrap();
    assert!(text.contains("ISO_A2_(594.00_x_420.00_MM)"));
    import(&mut doc, &out);
    let again = sheets(&doc, "D2");
    let back_sheet = again.iter().find(|s| s.0 == "Sheet1").unwrap();
    assert_eq!(back_sheet.1, "A2");
    assert_eq!((back_sheet.3, back_sheet.4), (594.0, 420.0));

    // A file's layouts written back with their plot settings as they were.
    let sizes = dir.join("sizes.dxf");
    std::fs::write(&sizes, millimeter_file()).unwrap();
    let original = read_file(&sizes).unwrap();
    let groups = |read: &mitcad_model::drafting::dxf::DxfRead, i: usize| {
        read.drafting
            .objects
            .get(layout_handle(i))
            .map(|o| o.groups.clone())
            .unwrap()
    };
    import(&mut doc, &sizes);
    let kept = dir.join("sizes-kept.dxf");
    export(&mut doc, "D3", &kept);
    let kept = read_file(&kept).unwrap();
    for i in 0..6 {
        assert_eq!(groups(&kept, i), groups(&original, i), "layout {i}");
    }

    // The A1 sheet made A2: its layout's paper and limits change, its
    // device and margins stay; the other layouts as they were.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_sheet", "drawing": "D3", "sheet": 0, "size": "A2"}),
    );
    let changed = dir.join("sizes-changed.dxf");
    export(&mut doc, "D3", &changed);
    let changed = read_file(&changed).unwrap();
    let a1 = changed
        .layouts
        .iter()
        .find(|l| l.name == "A1")
        .unwrap()
        .paper
        .unwrap();
    assert_eq!((a1.width, a1.height), (594.0, 420.0));
    let o = changed.drafting.objects.get(layout_handle(0)).unwrap();
    let setup = mitcad_model::drafting::plot::page_setup(o).unwrap();
    assert_eq!(setup.device, "PDF writer");
    assert_eq!(setup.margins, [7.5, 20.0, 7.5, 20.0]);
    for i in 1..6 {
        assert_eq!(groups(&changed, i), groups(&original, i), "layout {i}");
    }
}
