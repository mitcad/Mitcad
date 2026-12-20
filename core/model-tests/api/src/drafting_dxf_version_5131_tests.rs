// SPDX-License-Identifier: MIT
//! The DXF version a drawing is written in (mitcad#5131):
//! `drafting_export_dxf`'s `version` writes a drawing read from an R2018
//! file as R2000 to R2018, what the version has no form for written in
//! one it has or left out and said in the notes; without it, the
//! drawing's own version, which the export does not change and the
//! drawing query gives.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::drafting::dxf::{read_file, version};
use mitcad_model::drafting::entity::{Color, EntityKind, Transparency};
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

/// An R2018 file in millimetres: a line in a true color, half
/// transparent, and a circle in the block `Mark`.
fn r2018() -> String {
    dxf(
        "0|SECTION|2|HEADER|9|$ACADVER|1|AC1032|9|$INSUNITS|70|4|0|ENDSEC
         0|SECTION|2|TABLES
         0|TABLE|2|BLOCK_RECORD|5|1|70|1
         0|BLOCK_RECORD|5|B0|100|AcDbSymbolTableRecord|100|AcDbBlockTableRecord|2|Mark
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|BLOCKS
         0|BLOCK|5|B1|330|B0|100|AcDbEntity|8|0|100|AcDbBlockBegin|2|Mark|70|0|10|5|20|5|30|0
         0|CIRCLE|5|B2|330|B0|100|AcDbEntity|8|0|100|AcDbCircle|10|5|20|5|30|0|40|1
         0|ENDBLK|5|B3|330|B0|100|AcDbEntity|8|0|100|AcDbBlockEnd
         0|ENDSEC
         0|SECTION|2|ENTITIES
         0|LINE|5|30|100|AcDbEntity|8|0|420|1689630|440|33554560|100|AcDbLine
         10|0|20|0|30|0|11|100|21|50|31|0
         0|ENDSEC|0|EOF",
    )
}

#[test]
fn a_drawing_read_as_r2018_is_written_in_the_version_chosen() {
    let dir = unique_temp_dir("drafting-dxf-5131");
    let path = dir.join("r2018.dxf");
    std::fs::write(&path, r2018()).unwrap();
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );

    // Each version: its `$ACADVER`, the line read back.
    for (name, code) in [
        ("r2000", "AC1015"),
        ("r2004", "AC1018"),
        ("r2007", "AC1021"),
        ("r2010", "AC1024"),
        ("r2013", "AC1027"),
        ("r2018", "AC1032"),
    ] {
        let out = dir.join(format!("{name}.dxf"));
        let exported = command(
            &mut doc,
            json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                   "path": out.to_str().unwrap(), "version": name}),
        );
        assert_eq!(exported["version"], code, "{exported}");
        assert_eq!(exported["left_out"], json!({}), "{exported}");
        let back = read_file(&out).unwrap();
        assert!(back.defects.is_empty(), "{name}: {:?}", back.defects);
        assert_eq!(version(&back.drafting), code);
        let line = back.drafting.model.get(Handle(0x30)).expect("the line");
        assert!(matches!(line.kind, EntityKind::Line(_)), "{name}");
        // R2000 has no true color, R2010 is the first with transparency:
        // the notes say what was written otherwise or left out.
        let notes: Vec<&str> = exported["notes"]
            .as_array()
            .unwrap()
            .iter()
            .filter_map(Value::as_str)
            .collect();
        let rgb = Color::Rgb([0x19, 0xC8, 0x1E]);
        match name {
            "r2000" => {
                assert!(matches!(line.common.color, Color::Index(_)), "{name}");
                assert_eq!(line.common.transparency, Transparency::ByLayer);
                assert_eq!(
                    notes,
                    [
                        "the transparency of 1 entity left out: a DXF file of R2000 has none",
                        "1 true color written as the nearest index color: a DXF file of R2000 \
                         has none",
                    ]
                );
            }
            "r2004" | "r2007" => {
                assert_eq!(line.common.color, rgb, "{name}");
                assert_eq!(line.common.transparency, Transparency::ByLayer);
                assert_eq!(notes.len(), 1, "{notes:?}");
                assert!(notes[0].starts_with("the transparency of 1 entity left out"));
            }
            _ => {
                assert_eq!(line.common.color, rgb, "{name}");
                assert_eq!(line.common.transparency, Transparency::Alpha(0x80));
                assert!(notes.is_empty(), "{name}: {notes:?}");
            }
        }
    }

    // Without a version: the drawing's own, which no export changed; the
    // drawing query gives it (the save dialog's first choice).
    let drawing: Value = serde_json::from_str(
        &doc.query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
            .unwrap(),
    )
    .unwrap();
    assert_eq!(drawing["drafting_dxf_version"], "AC1032", "{drawing}");
    let own = dir.join("own.dxf");
    let exported = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": own.to_str().unwrap()}),
    );
    assert_eq!(exported["version"], "AC1032", "{exported}");
    assert_eq!(version(&read_file(&own).unwrap().drafting), "AC1032");

    // A block alone in a version.
    let mark = dir.join("mark.dxf");
    let exported = command(
        &mut doc,
        json!({"cmd": "drafting_export_dxf", "drawing": "D1", "path": mark.to_str().unwrap(),
               "block": "Mark", "version": "r2000"}),
    );
    assert_eq!(exported["version"], "AC1015", "{exported}");
    assert_eq!(version(&read_file(&mark).unwrap().drafting), "AC1015");

    // A version the writer does not write: refused in words, nothing
    // written.
    let none = dir.join("r12.dxf");
    let error = doc
        .command(
            &json!({"cmd": "drafting_export_dxf", "drawing": "D1",
                    "path": none.to_str().unwrap(), "version": "r12"})
            .to_string(),
        )
        .unwrap_err()
        .to_string();
    assert!(error.contains("unknown DXF version"), "{error}");
    assert!(!none.exists());
}
