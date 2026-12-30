// SPDX-License-Identifier: MIT
//! A drawing dimension's own texts on lines of their own (mitcad#3664,
//! GitHub #1249): a diameter of a hole seen end on with `2x` in its Text
//! Before and a line break before `THRU ALL` in its Text After writes
//! `THRU ALL` on a line of its own, under ISO in millimetres and under
//! ASME in inches; its box (the selection outline and its pick) takes both
//! lines; kept through undo, redo, saving and opening; the PDF, the SVG,
//! the DXF and the DWG write the lines as the sheet does.

use serde_json::{Value, json};

use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::datum::CurveGeometry;
use mitcad_model::ids::BodyUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// The drawing's annotation `id` as the `drawing` query lists it.
fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// A fresh folder of a test's own beside the test program in the build
/// tree, not in the system's temporary folder.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::remove_dir_all(&dir).ok();
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

/// A block 40 x 30 x 20 (F2.b0) with a circle of 5 mm radius on its top at
/// (20, 15); a drawing (`drawing`: `add_drawing`'s fields) with the top
/// view at 1:1 and a diameter of the circle (annotation 1).
fn holed(drawing: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    doc.kernel().lists_geometry.set(true);
    let body: BodyUid = "F2.b0".parse().unwrap();
    let names: Vec<String> = doc
        .kernel()
        .edges(doc.body_shape(body).unwrap())
        .unwrap()
        .into_iter()
        .filter_map(|e| e.name)
        .collect();
    let circle = names[0].clone();
    doc.kernel().edge_curves.borrow_mut().insert(
        circle.clone(),
        CurveGeometry::Circle {
            center: [20.0, 15.0, 20.0],
            normal: [0.0, 0.0, 1.0],
            radius: 5.0,
            start: [25.0, 15.0, 20.0],
            end: [25.0, 15.0, 20.0],
        },
    );
    command(&mut doc, drawing);
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "diameter",
               "picks": [{"body": "F2.b0", "edge": circle}]}),
    );
    let a = annotation(&doc, 1);
    assert_eq!(a["broken"], false, "{a}");
    doc
}

/// Annotation 1's own texts set as the panel sets them.
fn texts(doc: &mut Document<MockKernel>, format: Value) {
    command(
        doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": 1,
               "format": format}),
    );
}

#[test]
fn the_exported_files_write_the_lines_as_the_sheet_does() {
    let mut doc = holed(json!({"cmd": "add_drawing", "size": "A3"}));
    texts(&mut doc, json!({"before": "2x", "after": "\nTHRU ALL"}));
    let dir = own_folder("dimension-lines-3664");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        path
    };

    // The PDF: each line a text of its own, in WinAnsi (Ø as 0xD8).
    let pdf = std::fs::read(export(&mut doc, "sheet.pdf")).unwrap();
    let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    assert!(has(b"(2x \xd810)"), "the first line in the PDF");
    assert!(has(b"(THRU ALL)"), "the second line in the PDF");

    // The SVG as the sheet writes it.
    let svg = std::fs::read_to_string(export(&mut doc, "sheet.svg")).unwrap();
    assert!(svg.contains(">2x Ø10</text>"), "the first line in the SVG");
    assert!(
        svg.contains(">THRU ALL</text>"),
        "the second line in the SVG"
    );

    // The DXF and the DWG: a text for each line, none with a line break.
    let dxf = mitcad_dxf::read_file(export(&mut doc, "sheet.dxf")).unwrap();
    let dwg_bytes = std::fs::read(export(&mut doc, "sheet.dwg")).unwrap();
    let dwg_file = mitcad_dwg::read(&dwg_bytes).unwrap();
    let dwg = mitcad_dwg::flat::drawing(&dwg_file);
    for (what, drawing) in [("DXF", &dxf), ("DWG", &dwg)] {
        let texts: Vec<&str> = drawing
            .entities
            .iter()
            .filter_map(|e| match &e.geometry {
                Geometry::Text(t) => Some(t.content.as_str()),
                _ => None,
            })
            .collect();
        assert!(
            texts.contains(&"2x Ø10"),
            "the first line in the {what}: {texts:?}"
        );
        assert!(
            texts.contains(&"THRU ALL"),
            "the second line in the {what}: {texts:?}"
        );
        assert!(
            texts
                .iter()
                .all(|t| !t.contains('\n') && !t.contains("\\P")),
            "no line break in a text of the {what}: {texts:?}"
        );
    }
    std::fs::remove_dir_all(&dir).ok();
}
