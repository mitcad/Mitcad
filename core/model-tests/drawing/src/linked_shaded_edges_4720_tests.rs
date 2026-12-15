// SPDX-License-Identifier: MIT
//! A shaded view of a linked design drawn without its edges (mitcad#4720,
//! follow-up of mitcad#4621) on an assembly sheet: the sheet, the SVG and
//! the PDF show its faces alone, while the DXF and the DWG, which draw no
//! shading, keep its projected line work as with Edges on, as for a view
//! of the design's own bodies. Both a view of the linked design's own
//! drawing placed on the sheet (mitcad#3661) and a Base View of the
//! assembly that shows the linked component.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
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

fn base(dir: &Path) -> String {
    dir.to_string_lossy().into_owned()
}

/// A 40 x 30 x 20 block with a drawing Block: an isometric base view (1),
/// shaded, with its hidden edges off and Edges as given.
fn block(edges: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "name": "Block", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
             "at": [150, 120], "scale": "1:1",
             "style": {"shaded": true, "hidden_lines": false, "edges": edges}},
        ]),
    );
    doc
}

/// The folder with `block.mitcad` (Edges on in its view) and an assembly
/// that links it, with a drawing Assembly of no view.
fn project(name: &str) -> (PathBuf, Document<MockKernel>) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    std::fs::write(dir.join("block.mitcad"), block(true).to_json()).unwrap();
    let mut main = Document::new(MockKernel::default());
    command(
        &mut main,
        json!({"cmd": "insert_component", "path": "block.mitcad", "base": base(&dir)}),
    );
    command(
        &mut main,
        json!({"cmd": "add_drawing", "name": "Assembly", "size": "A3"}),
    );
    (dir, main)
}

/// The first sheet of the `drawing` query.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// The items of the sheet's view group `group`.
fn group_items(sheet: &Value, group: &str) -> Vec<Value> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == group)
        .unwrap_or_else(|| panic!("no view group {group}: {sheet}"))["items"]
        .as_array()
        .unwrap()
        .clone()
}

/// A view group's shaded areas and its strokes (lines, arcs, polylines).
fn counts(sheet: &Value, group: &str) -> (usize, usize) {
    let items = group_items(sheet, group);
    let shades = items.iter().filter(|i| i.get("shade").is_some()).count();
    let strokes = items
        .iter()
        .filter(|i| {
            i.get("line").is_some() || i.get("arc").is_some() || i.get("polyline").is_some()
        })
        .count();
    (shades, strokes)
}

/// How many strokes an SVG file draws.
fn svg_strokes(svg: &str) -> usize {
    ["<line ", "<path ", "<polyline "]
        .iter()
        .map(|tag| svg.matches(tag).count())
        .sum()
}

/// The number of entities of each kind in a DXF file's text.
fn dxf_entities(text: &str) -> Vec<(String, usize)> {
    let mut kinds: Vec<(String, usize)> = Vec::new();
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    for pair in lines.windows(2) {
        if pair[0] == "0" && ["LINE", "ARC", "CIRCLE", "LWPOLYLINE", "POLYLINE"].contains(&pair[1])
        {
            match kinds.iter_mut().find(|(k, _)| k == pair[1]) {
                Some((_, n)) => *n += 1,
                None => kinds.push((pair[1].to_owned(), 1)),
            }
        }
    }
    kinds.sort();
    kinds
}

/// The number of entities a DWG file holds.
fn dwg_entities(path: &str) -> usize {
    let bytes = std::fs::read(path).unwrap();
    let file = mitcad_dwg::read(&bytes).unwrap();
    assert!(file.failed.is_empty(), "{:?}", file.failed);
    mitcad_dwg::flat::drawing(&file).entities.len()
}

/// The drawing D1 exported as `<stem>.svg`, `.pdf`, `.dxf` and `.dwg` in
/// `dir`.
fn export_all(doc: &mut Document<MockKernel>, dir: &Path, stem: &str) {
    for ext in ["svg", "pdf", "dxf", "dwg"] {
        let path = dir.join(format!("{stem}.{ext}"));
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
    }
}

/// What the exports `on.*` and `off.*` in `dir` show: the SVG and the PDF
/// lose the view's strokes with Edges off, the DXF and the DWG keep them.
fn assert_line_work_kept(dir: &Path) {
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let read = |name: &str| std::fs::read_to_string(path(name)).unwrap();

    // The SVG and the PDF: the faces alone, fewer strokes drawn.
    let (svg_on, svg_off) = (svg_strokes(&read("on.svg")), svg_strokes(&read("off.svg")));
    assert!(svg_off < svg_on, "{svg_off} {svg_on}");
    assert!(read("off.svg").contains("<polygon "), "its faces");
    let pdf_on = std::fs::read(path("on.pdf")).unwrap();
    let pdf_off = std::fs::read(path("off.pdf")).unwrap();
    assert!(pdf_off.starts_with(b"%PDF"));
    assert!(
        pdf_off.len() < pdf_on.len(),
        "{} {}",
        pdf_off.len(),
        pdf_on.len()
    );

    // The DXF and the DWG, which draw no shading: the line work as with
    // Edges on.
    let (dxf_on, dxf_off) = (
        dxf_entities(&read("on.dxf")),
        dxf_entities(&read("off.dxf")),
    );
    assert!(!dxf_on.is_empty());
    assert_eq!(dxf_on, dxf_off);
    let dwg_on = dwg_entities(&path("on.dwg"));
    assert!(dwg_on > 0);
    assert_eq!(dwg_entities(&path("off.dwg")), dwg_on);
}

#[test]
fn a_linked_designs_shaded_view_without_edges_keeps_its_line_work_in_dxf_and_dwg() {
    let (dir, mut main) = project("linked-shaded-edges-4720");
    let added = command(
        &mut main,
        json!({"cmd": "add_linked_drawing_view", "drawing": "D1", "source": "block.mitcad",
               "source_drawing": "D1", "source_view": 1, "at": [200, 150],
               "base": base(&dir)}),
    );
    let id = added["view"].as_u64().unwrap_or_else(|| panic!("{added}"));
    let group = format!("L{id}");
    let on = sheet(&main);
    let (shades, strokes) = counts(&on, &group);
    assert!(shades > 0, "{on}");
    assert!(strokes > 0, "the linked view draws its edges: {on}");
    export_all(&mut main, &dir, "on");

    // Edges off in the linked design's view, saved there: its faces alone
    // on this sheet.
    std::fs::write(dir.join("block.mitcad"), block(false).to_json()).unwrap();
    let off = sheet(&main);
    assert_eq!(counts(&off, &group), (shades, 0), "{off}");
    export_all(&mut main, &dir, "off");

    assert_line_work_kept(&dir);
    mitcad_model::testing::remove_temp(&dir);
}

#[test]
fn an_assembly_view_of_the_linked_component_without_edges_keeps_its_line_work() {
    let (dir, mut main) = project("assembly-shaded-edges-4720");
    command(
        &mut main,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "iso",
               "at": [200, 150], "scale": "1:1",
               "style": {"shaded": true, "hidden_lines": false}}),
    );
    let view_group = |sheet: &Value| {
        sheet["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == 1)
            .and_then(|v| v["group"].as_str())
            .unwrap_or_else(|| panic!("no view 1: {sheet}"))
            .to_owned()
    };
    let on = sheet(&main);
    let group = view_group(&on);
    let (shades, strokes) = counts(&on, &group);
    assert!(shades > 0, "{on}");
    assert!(strokes > 0, "the view draws the component's edges: {on}");
    export_all(&mut main, &dir, "on");

    command(
        &mut main,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "style": {"shaded": true, "hidden_lines": false, "edges": false}}),
    );
    let off = sheet(&main);
    assert_eq!(counts(&off, &group), (shades, 0), "{off}");
    export_all(&mut main, &dir, "off");

    assert_line_work_kept(&dir);
    mitcad_model::testing::remove_temp(&dir);
}
