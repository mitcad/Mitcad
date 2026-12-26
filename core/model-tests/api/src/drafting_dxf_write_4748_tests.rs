// SPDX-License-Identifier: MIT
//! DXF read and write of a drawing's spaces (mitcad#4748):
//! `drafting_import_dxf` makes each layout a sheet with its paper space and
//! a model space viewport for each of its viewports; `drafting_export_dxf`
//! writes the drawing back with its sheets as layouts, or one of its
//! blocks as a file of its own.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::read_file;
use mitcad_model::drafting::entity::EntityKind;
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

/// A millimetre drawing: a line in the model space, the block `Mark`, and
/// the layout `Plan` with a title, its own viewport and a model space
/// viewport (1:1, 200 by 100 on the paper, the model's 50, 25 in its
/// middle, in a UCS turned a quarter).
fn plan() -> String {
    dxf("0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
         0|SECTION|2|TABLES
         0|TABLE|2|BLOCK_RECORD|5|1|70|3
         0|BLOCK_RECORD|5|1F|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Model_Space|340|22
         0|BLOCK_RECORD|5|1B|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space|340|1E
         0|BLOCK_RECORD|5|B0|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|Mark
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|BLOCKS
         0|BLOCK|5|20|330|1F|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0
         0|ENDBLK|5|21|330|1F|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|BLOCK|5|1C|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0
         10|0|20|0|30|0
         0|ENDBLK|5|1D|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
         0|BLOCK|5|B1|330|B0|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|Mark|70|0|10|5|20|5|30|0
         0|CIRCLE|5|B2|330|B0|100|AcDbEntity|8|0|100|AcDbCircle|10|5|20|5|30|0|40|1
         0|ENDBLK|5|B3|330|B0|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|ENDSEC
         0|SECTION|2|ENTITIES
         0|LINE|5|30|330|1F|100|AcDbEntity|8|0|100|AcDbLine|10|0|20|0|30|0|11|100|21|50|31|0
         0|TEXT|5|31|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbText|10|20|20|10|30|0|40|5|1|PLAN
         100|AcDbText
         0|VIEWPORT|5|32|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbViewport|10|210|20|148.5|30|0
         40|420|41|297|68|1|69|1|12|210|22|148.5|45|297
         0|VIEWPORT|5|33|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbViewport|10|150|20|100|30|0
         40|200|41|100|68|2|69|2|12|50|22|25|16|0|26|0|36|1|17|0|27|0|37|0|45|100|51|0|90|32768
         110|10|120|20|130|0|111|0|121|1|131|0|112|-1|122|0|132|0|79|0|146|0
         0|ENDSEC
         0|SECTION|2|OBJECTS
         0|DICTIONARY|5|C|330|0|100|AcDbDictionary|281|1|3|ACAD_LAYOUT|350|1A
         0|DICTIONARY|5|1A|330|C|100|AcDbDictionary|281|1|3|Model|350|22|3|Plan|350|1E
         0|LAYOUT|5|22|330|1A|100|AcDbPlotSettings|100|AcDbLayout|1|Model|70|1|71|0|330|1F
         0|LAYOUT|5|1E|330|1A|100|AcDbPlotSettings|100|AcDbLayout|1|Plan|70|1|71|1|330|1B
         0|ENDSEC|0|EOF")
}

#[test]
fn a_layout_becomes_a_sheet_with_its_viewports_and_is_written_back() {
    let dir = unique_temp_dir("drafting-dxf-4748");
    let path = dir.join("plan.dxf");
    std::fs::write(&path, plan()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(imported["sheets"], json!(["Plan"]), "{imported}");

    // The layout is a sheet with its paper space and a model space
    // viewport: the model's 200 by 100 around 50, 25, at 1:1, in its
    // place on the paper.
    let drawing = doc.find_drawing("D1").unwrap();
    assert_eq!(drawing.sheets.len(), 1);
    let sheet = &drawing.sheets[0];
    assert_eq!(sheet.name, "Plan");
    assert_eq!(sheet.paper.as_deref(), Some("*Paper_Space"));
    assert_eq!(sheet.views.len(), 1, "the layout's own viewport is no view");
    let view = &sheet.views[0];
    assert_eq!(view.place, [150.0, 100.0]);
    let Some(Subject::ModelSpace { window, scale, .. }) = &view.subject else {
        panic!("not a model space viewport: {:?}", view.subject);
    };
    assert_eq!(*scale, 1.0);
    assert_eq!((window.min, window.max), ([-50.0, -25.0], [150.0, 75.0]));

    // Written back: the model space, the layout with its title and its
    // viewports, the block.
    let out = dir.join("plan-out.dxf");
    let exported = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": out.to_str().unwrap()}),
    );
    assert_eq!(exported["layouts"], 1, "{exported}");
    let back = read_file(&out).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    assert!(back.drafting.model.get(Handle(0x30)).is_some());
    assert_eq!(back.layouts.len(), 1);
    assert_eq!(back.layouts[0].name, "Plan");
    let paper = &back.drafting.papers[&back.layouts[0].key];
    assert!(paper.get(Handle(0x31)).is_some(), "the title");
    let viewport = paper
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Viewport(v) if v.id != 1 => Some(v.clone()),
            _ => None,
        })
        .expect("the model space viewport");
    assert_eq!(viewport.center, [150.0, 100.0]);
    assert_eq!((viewport.width, viewport.height), (200.0, 100.0));
    assert_eq!(viewport.view_center, [50.0, 25.0]);
    assert_eq!(viewport.view_height, 100.0);
    assert!(back.drafting.tables.blocks.by_name("Mark").is_some());

    // Its block as a file of its own, moved to its base point.
    let mark = dir.join("mark.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": mark.to_str().unwrap(),
               "block": "Mark"}),
    );
    let block = read_file(&mark).unwrap();
    let circles: Vec<[f64; 2]> = block
        .drafting
        .model
        .iter()
        .filter_map(|e| match &e.kind {
            EntityKind::Circle(c) => Some(c.center),
            _ => None,
        })
        .collect();
    assert_eq!(circles, [[0.0, 0.0]]);
    // A block the drawing does not have: refused in words.
    let error = doc
        .command(
            &json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                    "path": dir.join("none.dxf").to_str().unwrap(), "block": "Nothing"})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("no block"), "{error}");
}

/// The window of the first sheet's only model space viewport.
fn window_of(doc: &Document<MockKernel>) -> [[f64; 2]; 2] {
    let sheet = &doc.find_drawing("D1").unwrap().sheets[0];
    assert_eq!(sheet.views.len(), 1);
    let Some(Subject::ModelSpace { window, .. }) = &sheet.views[0].subject else {
        panic!("not a model space viewport: {:?}", sheet.views[0].subject);
    };
    [window.min, window.max]
}

/// The view center and target of the first sheet's only model space
/// viewport's `VIEWPORT`.
fn center_and_target(doc: &Document<MockKernel>) -> ([f64; 2], [f64; 3]) {
    doc.find_drawing("D1")
        .unwrap()
        .paper(0)
        .unwrap()
        .iter()
        .find_map(|e| match &e.kind {
            EntityKind::Viewport(v) if v.id != 1 => Some((v.view_center, v.view_target)),
            _ => None,
        })
        .expect("the model space viewport")
}

/// D1 written to a file and read into a design of its own.
fn there_and_back(doc: &mut Document<MockKernel>, path: &std::path::Path) -> Document<MockKernel> {
    let path = path.to_str().unwrap();
    command(
        doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path}),
    );
    let mut again = Document::new(MockKernel::default());
    command(
        &mut again,
        json!({"cmd": "drafting_import_dxf", "path": path}),
    );
    again
}

/// A viewport whose view target is off the origin (mitcad#6841) shows the
/// model about its view center from that target, 50,25 from 30,-20: read,
/// written back and read again, as the file has it and panned.
#[test]
fn a_viewport_with_a_view_target_keeps_its_window_there_and_back() {
    let dir = unique_temp_dir("drafting-dxf-6841");
    let path = dir.join("target.dxf");
    let origin = "17\n0\n27\n0\n37\n0\n";
    let file = plan();
    assert_eq!(file.matches(origin).count(), 1);
    std::fs::write(&path, file.replace(origin, "17\n30\n27\n-20\n37\n5\n")).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let target = [30.0, -20.0, 5.0];
    let shown = [[-20.0, -45.0], [180.0, 55.0]];
    assert_eq!(window_of(&doc), shown);
    let back = there_and_back(&mut doc, &dir.join("as-read.dxf"));
    assert_eq!(window_of(&back), shown);
    assert_eq!(center_and_target(&back), ([50.0, 25.0], target));

    // Panned by 10,5: the sheet's own frame and the file written follow.
    let view = doc.find_drawing("D1").unwrap().sheets[0].views[0].id;
    command(
        &mut doc,
        json!({"cmd": "drafting_edit_viewport", "drawing": "D1", "view": view, "pan": [10, 5]}),
    );
    let panned = [[-10.0, -40.0], [190.0, 60.0]];
    assert_eq!(window_of(&doc), panned);
    assert_eq!(center_and_target(&doc), ([60.0, 30.0], target));
    let back = there_and_back(&mut doc, &dir.join("panned.dxf"));
    assert_eq!(window_of(&back), panned);
    assert_eq!(center_and_target(&back), ([60.0, 30.0], target));
}

#[test]
fn a_new_drawing_is_written_with_its_sheets_as_layouts() {
    let dir = unique_temp_dir("drafting-dxf-4748-new");
    let path = dir.join("plate.dxf");
    std::fs::write(
        &path,
        dxf("0|SECTION|2|ENTITIES|0|LINE|5|30|8|0|10|0|20|0|11|10|21|0|0|ENDSEC|0|EOF"),
    )
    .unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    let out = dir.join("plate-out.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": out.to_str().unwrap()}),
    );
    let back = read_file(&out).unwrap();
    assert!(back.defects.is_empty(), "{:?}", back.defects);
    assert_eq!(back.drafting.model.len(), 1);
    let text = std::fs::read_to_string(&out).unwrap();
    // A file other programs open: its header, tables, blocks, entities and
    // objects, the sheet's layout among them.
    for section in ["HEADER", "TABLES", "BLOCKS", "ENTITIES", "OBJECTS"] {
        assert!(text.contains(&format!("  2\n{section}\n")), "{section}");
    }
    assert!(text.contains("  1\nSheet1\n"), "the sheet's layout");
    assert!(text.ends_with("  0\nEOF\n"));
}
