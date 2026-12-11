// SPDX-License-Identifier: MIT
//! A drawing's Decimal Separator (mitcad#4149, after mitcad#4118) in its
//! edge break and weld symbols on the mock kernel: with Comma an edge break
//! of ±0.05 reads `±0,05` and a V weld's 8.5 penetration `s8,5`, on the
//! sheet and in the PDF, SVG, DXF and DWG; the weld's tail as typed; with
//! Point (as every drawing made before) as before.

use serde_json::{Value, json};

use mitcad_dxf::{Drawing, Geometry};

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// The texts the sheet draws in its groups of this class.
fn drawn(doc: &Document<MockKernel>, class: &str) -> Vec<String> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == class)
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect()
}

fn separator(doc: &mut Document<MockKernel>, separator: &str) {
    command(
        doc,
        json!({"cmd": "edit_drawing", "drawing": "D1", "decimal_separator": separator}),
    );
}

/// A folder of a test's own beside the test program in the build tree,
/// not in the system's temporary folder.
fn own_folder(name: &str) -> std::path::PathBuf {
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("{name}-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn texts_of(drawing: &Drawing) -> Vec<String> {
    drawing
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect()
}

/// What the drawing's PDF, SVG, DXF and DWG write: the PDF's bytes, the
/// SVG's text, the DXF's and the DWG's texts.
struct Exported {
    pdf: Vec<u8>,
    svg: String,
    dxf: Vec<String>,
    dwg: Vec<String>,
}

fn exported(doc: &mut Document<MockKernel>, folder: &str) -> Exported {
    let dir = own_folder(folder);
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    for name in ["sheet.pdf", "sheet.svg", "sheet.dxf", "sheet.dwg"] {
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path(name)}),
        );
    }
    let dwg_bytes = std::fs::read(path("sheet.dwg")).unwrap();
    let dwg_file = mitcad_dwg::read(&dwg_bytes).unwrap();
    Exported {
        pdf: std::fs::read(path("sheet.pdf")).unwrap(),
        svg: std::fs::read_to_string(path("sheet.svg")).unwrap(),
        dxf: texts_of(&mitcad_dxf::read_file(path("sheet.dxf")).unwrap()),
        dwg: texts_of(&mitcad_dwg::flat::drawing(&dwg_file)),
    }
}

impl Exported {
    /// Whether each file writes this text as one text of its own (the
    /// PDF's in WinAnsi: `±` is 0xB1).
    fn writes(&self, text: &str) -> [bool; 4] {
        let winansi: Vec<u8> = std::iter::once(b'(')
            .chain(text.chars().map(|c| if c == '±' { 0xb1 } else { c as u8 }))
            .chain(std::iter::once(b')'))
            .collect();
        [
            self.pdf.windows(winansi.len()).any(|w| w == winansi),
            self.svg.contains(&format!(">{text}<")),
            self.dxf.iter().any(|t| t == text),
            self.dwg.iter().any(|t| t == text),
        ]
    }
}

/// A 40 x 30 x 20 mm block (F2.b0) in a front view at 1:1 on an A3 sheet:
/// an edge along y seen end on as a corner (x 40, z 20) with an edge break
/// symbol either way by 0.05 (annotation 1), and its front's right upright
/// side (x 40, z 0 to 20) with a weld symbol, a V on the arrow side 10 deep
/// with an 8.5 penetration and the tail `ISO 4063-1.5` (annotation 2).
fn symbols() -> Document<MockKernel> {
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
        .take(2)
        .collect();
    assert_eq!(names.len(), 2, "{names:?}");
    {
        let mut curves = doc.kernel().edge_curves.borrow_mut();
        curves.insert(
            names[0].clone(),
            CurveGeometry::Line {
                start: [40.0, 0.0, 20.0],
                end: [40.0, 30.0, 20.0],
            },
        );
        curves.insert(
            names[1].clone(),
            CurveGeometry::Line {
                start: [40.0, 0.0, 0.0],
                end: [40.0, 0.0, 20.0],
            },
        );
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    let edge_break = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "edge_break",
               "picks": [{"body": "F2.b0", "edge": names[0], "point": "start"}], "at": [140, 150],
               "edge_break": {"deviation": "either", "upper": 0.05, "lower": -0.05}}),
    );
    assert_eq!(edge_break["annotation"], 1, "{edge_break}");
    let weld = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "weld",
               "picks": [{"body": "F2.b0", "edge": names[1]}], "at": [150, 100],
               "weld": {"arrow_side": {"symbol": "v", "size": 10, "penetration": 8.5},
                        "tail": "ISO 4063-1.5"}}),
    );
    assert_eq!(weld["annotation"], 2, "{weld}");
    for entry in sheet(&doc)["annotations"].as_array().unwrap() {
        assert_eq!(entry["broken"], false, "{entry}");
    }
    doc
}

#[test]
fn edge_break_and_weld_symbols_take_the_drawings_separator() {
    let mut doc = symbols();
    // A point at first, as every drawing made before.
    assert_eq!(drawn(&doc, "edge-break-symbol"), ["±0.05"]);
    let weld = drawn(&doc, "weld-symbol");
    assert!(weld.iter().any(|t| t == "s8.5"), "{weld:?}");

    // Comma: the edge break's limit and the weld's penetration; the tail
    // as typed.
    separator(&mut doc, "comma");
    assert_eq!(drawn(&doc, "edge-break-symbol"), ["±0,05"]);
    let weld = drawn(&doc, "weld-symbol");
    assert!(weld.iter().any(|t| t == "s8,5"), "{weld:?}");
    assert!(!weld.iter().any(|t| t == "s8.5"), "{weld:?}");
    assert!(weld.iter().any(|t| t == "ISO 4063-1.5"), "{weld:?}");

    // The PDF, the SVG, the DXF and the DWG write them as the sheet does.
    let files = exported(&mut doc, "decimal-separator-symbols");
    for text in ["±0,05", "s8,5", "ISO 4063-1.5"] {
        assert_eq!(
            files.writes(text),
            [true; 4],
            "{text} in the PDF, SVG, DXF and DWG: {:?} {:?}",
            files.dxf,
            files.dwg
        );
    }
    for text in ["±0.05", "s8.5"] {
        assert_eq!(files.writes(text), [false; 4], "no {text} in the files");
    }

    // Point again: as before, in the files too.
    separator(&mut doc, "point");
    assert_eq!(drawn(&doc, "edge-break-symbol"), ["±0.05"]);
    let files = exported(&mut doc, "decimal-separator-symbols-point");
    for text in ["±0.05", "s8.5", "ISO 4063-1.5"] {
        assert_eq!(
            files.writes(text),
            [true; 4],
            "{text} in the PDF, SVG, DXF and DWG: {:?} {:?}",
            files.dxf,
            files.dwg
        );
    }
}
