// SPDX-License-Identifier: MIT
//! Write Block of 2D drafting (mitcad#5223) as JSON and through the
//! command line: `drafting_export_dxf` with `block`, `handles` (with
//! `sheet` and `base`) or `space` writes a block, objects of a space or
//! the model space alone as a drawing of its own with only the layers and
//! blocks (nested ones too) its entities use, an external reference's path
//! relative to the new file's folder with `folder`; `drafting_command_line`'s
//! Write Block writes the same into the design's folder.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{DxfRead, read_file};
use mitcad_model::drafting::entity::EntityKind;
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

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    doc.command(&command.to_string())
        .expect_err("refused")
        .to_string()
}

/// A millimetre drawing: the layers Walls and Unused (nothing on it); the
/// block Bolt (a circle) nested in the block Door (Bolt and a line on
/// Walls, its base point 5, 5); the external reference `site`
/// (`plans/site.dxf`); in the model space a line on Walls (30), a line
/// on 0 (31), Door placed at 50, 50 (32) and `site` placed (33).
fn plan() -> String {
    dxf("0|SECTION|2|HEADER|9|$ACADVER|1|AC1027|9|$INSUNITS|70|4|0|ENDSEC
         0|SECTION|2|TABLES
         0|TABLE|2|LAYER
         0|LAYER|5|10|2|0|70|0|62|7|6|Continuous
         0|LAYER|5|11|2|Walls|70|0|62|1|6|Continuous
         0|LAYER|5|12|2|Unused|70|0|62|3|6|Continuous
         0|ENDTAB
         0|TABLE|2|BLOCK_RECORD|5|1|70|5
         0|BLOCK_RECORD|5|1F|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Model_Space
         0|BLOCK_RECORD|5|1B|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|*Paper_Space
         0|BLOCK_RECORD|5|B0|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|Bolt
         0|BLOCK_RECORD|5|C0|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|Door
         0|BLOCK_RECORD|5|D0|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|site
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|BLOCKS
         0|BLOCK|5|20|330|1F|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|*Model_Space|70|0|10|0|20|0|30|0
         0|ENDBLK|5|21|330|1F|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|BLOCK|5|1C|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockBegin|2|*Paper_Space|70|0
         10|0|20|0|30|0
         0|ENDBLK|5|1D|330|1B|100|AcDbEntity|67|1|8|0|100|AcDbBlockEnd
         0|BLOCK|5|B1|330|B0|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|Bolt|70|0|10|0|20|0|30|0
         0|CIRCLE|5|B2|330|B0|100|AcDbEntity|8|0|100|AcDbCircle|10|0|20|0|30|0|40|1
         0|ENDBLK|5|B3|330|B0|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|BLOCK|5|C1|330|C0|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|Door|70|0|10|5|20|5|30|0
         0|LINE|5|C2|330|C0|100|AcDbEntity|8|Walls|100|AcDbLine|10|5|20|5|30|0|11|5|21|8|31|0
         0|INSERT|5|C3|330|C0|100|AcDbEntity|8|0|100|AcDbBlockReference|2|Bolt|10|5|20|5|30|0
         0|ENDBLK|5|C4|330|C0|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|BLOCK|5|D1|330|D0|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|site|70|4|10|0|20|0|30|0
         1|plans/site.dxf
         0|ENDBLK|5|D2|330|D0|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|ENDSEC
         0|SECTION|2|ENTITIES
         0|LINE|5|30|330|1F|100|AcDbEntity|8|Walls|100|AcDbLine|10|0|20|0|30|0|11|10|21|0|31|0
         0|LINE|5|31|330|1F|100|AcDbEntity|8|0|100|AcDbLine|10|20|20|0|30|0|11|30|21|0|31|0
         0|INSERT|5|32|330|1F|100|AcDbEntity|8|0|100|AcDbBlockReference|2|Door|10|50|20|50|30|0
         0|INSERT|5|33|330|1F|100|AcDbEntity|8|0|100|AcDbBlockReference|2|site|10|0|20|0|30|0
         0|ENDSEC|0|EOF")
}

/// A document with the plan imported as `D1`, and the test's folder.
fn imported(name: &str) -> (Document<MockKernel>, std::path::PathBuf) {
    let dir = unique_temp_dir(name);
    let path = dir.join("plan.dxf");
    std::fs::write(&path, plan()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    (doc, dir)
}

fn has_layer(read: &DxfRead, name: &str) -> bool {
    read.drafting.tables.layers.by_name(name).is_some()
}

fn has_block(read: &DxfRead, name: &str) -> bool {
    read.drafting.tables.blocks.by_name(name).is_some()
}

fn line_at(read: &DxfRead, h: Handle) -> ([f64; 2], [f64; 2]) {
    match &read.drafting.model.get(h).expect("written").kind {
        EntityKind::Line(l) => (l.start, l.end),
        other => panic!("not a line: {}", other.dxf_type()),
    }
}

#[test]
fn a_block_objects_and_the_model_space_are_written_with_only_what_they_use() {
    let (mut doc, dir) = imported("drafting-wblock-5223");

    // The block: its nested block, not itself; its layer, not the others.
    let door = dir.join("door.dxf");
    let written = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": door.to_str().unwrap(),
               "block": "Door", "version": "r2000"}),
    );
    assert_eq!(written["version"], "AC1015", "{written}");
    assert_eq!(written["layouts"], 0, "{written}");
    let read = read_file(&door).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert_eq!(read.drafting.model.len(), 2);
    assert!(has_block(&read, "Bolt") && !has_block(&read, "Door"));
    assert!(!has_block(&read, "site"));
    assert!(has_layer(&read, "Walls") && !has_layer(&read, "Unused"));
    assert!(
        read.drafting
            .tables
            .linetypes
            .by_name("Continuous")
            .is_some()
    );

    // Objects: the line on Walls and the door, from the door's place.
    let objects = dir.join("objects.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1",
               "path": objects.to_str().unwrap(), "handles": ["30", "32"], "base": [50, 50]}),
    );
    let read = read_file(&objects).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert_eq!(read.drafting.model.len(), 2);
    assert_eq!(
        line_at(&read, Handle(0x30)),
        ([-50.0, -50.0], [-40.0, -50.0])
    );
    assert!(has_block(&read, "Door") && has_block(&read, "Bolt"));
    assert!(!has_block(&read, "site") && !has_layer(&read, "Unused"));

    // The model space alone: every entity of it, not moved, the
    // reference's path relative to the new file's folder.
    let out = dir.join("out");
    std::fs::create_dir_all(&out).unwrap();
    let model = out.join("model.dxf");
    command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": model.to_str().unwrap(),
               "space": "model", "folder": dir.to_str().unwrap()}),
    );
    let read = read_file(&model).unwrap();
    assert!(read.defects.is_empty(), "{:?}", read.defects);
    assert_eq!(read.drafting.model.len(), 4);
    assert_eq!(line_at(&read, Handle(0x31)), ([20.0, 0.0], [30.0, 0.0]));
    assert!(has_block(&read, "Door") && has_block(&read, "Bolt"));
    assert!(!has_layer(&read, "Unused"));
    let site = read.drafting.tables.blocks.by_name("site").expect("site");
    assert_eq!(site.xref_path, "../plans/site.dxf");
}

#[test]
fn write_block_s_fields_are_refused_in_words_where_they_do_not_fit() {
    let (mut doc, dir) = imported("drafting-wblock-5223-refused");
    let path = dir.join("x.dxf");
    let path = path.to_str().unwrap();
    for (fields, expected) in [
        (
            json!({"block": "Door", "space": "model"}),
            "give one of block, handles and space",
        ),
        (json!({"sheet": 0}), "sheet and base go with handles"),
        (json!({"base": [1, 2]}), "sheet and base go with handles"),
        (json!({"space": "paper"}), "unknown space"),
        (json!({"handles": []}), "Select the objects to write."),
        (
            json!({"handles": ["FFFFF"]}),
            "An entity selected is not in this space.",
        ),
        (json!({"handles": ["30"], "sheet": 9}), "has no sheet 9"),
    ] {
        let mut cmd = json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": path});
        for (k, v) in fields.as_object().unwrap() {
            cmd[k] = v.clone();
        }
        let error = refused(&mut doc, cmd);
        assert!(error.contains(expected), "{fields}: {error}");
    }
    assert!(!dir.join("x.dxf").exists(), "nothing written");
}

#[test]
fn the_command_line_s_write_block_writes_into_the_design_s_folder() {
    let (mut doc, dir) = imported("drafting-wblock-5223-line");
    let base = dir.to_str().unwrap();
    let typed = |doc: &mut Document<MockKernel>, text: &str| {
        let input = if text.is_empty() {
            json!({"input": "enter"})
        } else {
            json!({"input": "text", "text": text})
        };
        command(
            doc,
            json!({"cmd": "drafting_command_line", "drawing": "D1", "input": input,
                   "base": base}),
        )
    };
    for text in ["w", "entire", "whole", ""] {
        typed(&mut doc, text);
    }
    let read = read_file(dir.join("whole.dxf")).unwrap();
    assert_eq!(read.drafting.model.len(), 4);
    assert!(!has_layer(&read, "Unused"));
    // The block by name, Bolt alone.
    for text in ["wblock", "block", "Bolt", "bolt", "r2018"] {
        typed(&mut doc, text);
    }
    let read = read_file(dir.join("bolt.dxf")).unwrap();
    assert_eq!(read.drafting.model.len(), 1);
    assert!(!has_layer(&read, "Walls") && !has_block(&read, "Door"));
}
