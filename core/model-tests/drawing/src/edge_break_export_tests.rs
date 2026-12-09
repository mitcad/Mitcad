// SPDX-License-Identifier: MIT
//! Edge break symbols (ISO 13715, mitcad#3793) in the exported files: the
//! signs and limits the sheet writes, the upper limit above the lower, are
//! in the PDF, the SVG, the DXF and the DWG as the sheet draws them, with
//! the symbol's lines.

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

/// A 40 x 30 x 20 block (F2.b0) in a front view at 1:1, two of its edges
/// along y seen end on as corners: an external one (x 40, z 20) with a
/// passing of up to 1, and an internal one (x 14, z 16, a dovetail
/// groove's bottom) with a passing of up to 0.3 or an undercut of up to
/// 0.1; a third symbol either way by 0.05.
fn broken_edges() -> Document<MockKernel> {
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
        for (name, [x, z]) in names.iter().zip([[40.0, 20.0], [14.0, 16.0]]) {
            curves.insert(
                name.clone(),
                CurveGeometry::Line {
                    start: [x, 0.0, z],
                    end: [x, 30.0, z],
                },
            );
        }
    }
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
               "at": [100, 120], "scale": "1:1"}),
    );
    let corner = |edge: &str| json!({"body": "F2.b0", "edge": edge, "point": "start"});
    for (edge, at, edge_break) in [
        (
            &names[0],
            [140, 150],
            json!({"deviation": "passing", "upper": 1}),
        ),
        (
            &names[1],
            [60, 160],
            json!({"deviation": "either", "upper": 0.3, "lower": -0.1}),
        ),
        (
            &names[0],
            [140, 90],
            json!({"deviation": "either", "upper": 0.05, "lower": -0.05}),
        ),
    ] {
        command(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1,
                   "type": "edge_break", "picks": [corner(edge)], "at": at,
                   "edge_break": edge_break}),
        );
    }
    let sheet = &query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0];
    for entry in sheet["annotations"].as_array().unwrap() {
        assert_eq!(entry["broken"], false, "{entry}");
    }
    doc
}

#[test]
fn edge_break_symbols_are_exported_as_the_sheet_draws_them() {
    let mut doc = broken_edges();
    let dir = own_folder("edge-break-export");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        path
    };
    // The sheet's own texts of the symbols, and where the range's limits
    // stand.
    let sheet = &query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0];
    let drawn: Vec<(String, f64)> = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "edge-break-symbol")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| Some((i["text"].as_str()?.to_owned(), i["at"][1].as_f64()?)))
        .collect();
    let mut words: Vec<&str> = drawn.iter().map(|(t, _)| t.as_str()).collect();
    words.sort_unstable();
    assert_eq!(words, ["+0.3", "+1", "-0.1", "±0.05"], "{drawn:?}");
    let y = |text: &str| drawn.iter().find(|(t, _)| t == text).unwrap().1;
    assert!(y("+0.3") > y("-0.1"), "the upper limit above the lower");

    // The PDF: each a text of its own, ± in WinAnsi (0xB1).
    let pdf = std::fs::read(export(&mut doc, "sheet.pdf")).unwrap();
    let has = |needle: &[u8]| pdf.windows(needle.len()).any(|w| w == needle);
    for needle in [&b"(+1)"[..], b"(+0.3)", b"(-0.1)", b"(\xb10.05)"] {
        assert!(
            has(needle),
            "{} in the PDF",
            String::from_utf8_lossy(needle)
        );
    }

    // The SVG as the sheet writes it.
    let svg = std::fs::read_to_string(export(&mut doc, "sheet.svg")).unwrap();
    for text in ["+1", "+0.3", "-0.1", "±0.05"] {
        assert!(svg.contains(&format!(">{text}<")), "{text} in the SVG");
    }

    // The DXF and the DWG: the same texts, the upper limit above the lower.
    let dxf = mitcad_dxf::read_file(export(&mut doc, "sheet.dxf")).unwrap();
    let dwg_bytes = std::fs::read(export(&mut doc, "sheet.dwg")).unwrap();
    let dwg_file = mitcad_dwg::read(&dwg_bytes).unwrap();
    let dwg = mitcad_dwg::flat::drawing(&dwg_file);
    for (what, drawing) in [("DXF", &dxf), ("DWG", &dwg)] {
        let texts: Vec<(&str, f64)> = drawing
            .entities
            .iter()
            .filter_map(|e| match &e.geometry {
                Geometry::Text(t) => Some((t.content.as_str(), t.position.y)),
                _ => None,
            })
            .collect();
        for text in ["+1", "+0.3", "-0.1", "±0.05"] {
            assert!(
                texts.iter().any(|(t, _)| *t == text),
                "{text} in the {what}: {texts:?}"
            );
        }
        let at = |text: &str| texts.iter().find(|(t, _)| *t == text).unwrap().1;
        assert!(at("+0.3") > at("-0.1"), "the {what}'s upper limit above");
    }
    std::fs::remove_dir_all(&dir).ok();
}
