// SPDX-License-Identifier: MIT
//! A shaded drawing view without its edges (mitcad#4621, Edges): the
//! sheet, the SVG and the PDF show its faces alone, without the projected
//! model strokes (outlines, hidden and tangent edges); Edges on again
//! draws them as before. The view keeps its box, the setting is saved per
//! view, a drawing saved before reads with Edges on, an unshaded view
//! draws its lines whatever its Edges, and the DXF and the DWG, which
//! draw no shading, keep the line work.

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

/// A plate and a block, an isometric base view of them, shaded, with its
/// hidden and tangent edges off (the reported view), and a front view
/// beside it, shaded too.
fn shaded_plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 80, "height": 50},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 6}, "operation": "new_body"}},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [90, 0], "width": 20, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}},
            {"cmd": "add_drawing", "name": "Plate"},
            {"cmd": "add_drawing_view", "drawing": "Plate", "type": "base", "direction": "iso",
             "at": [120, 150], "scale": "1:2",
             "style": {"shaded": true, "hidden_lines": false, "tangent_edges": false}},
            {"cmd": "add_drawing_view", "drawing": "Plate", "type": "base", "direction": "front",
             "at": [300, 150], "scale": "1:2", "style": {"shaded": true}},
        ]),
    );
    doc
}

/// Sets a view's whole style, as the view's panel does.
fn set_style(doc: &mut Document<MockKernel>, view: u32, style: Value) {
    command(
        doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": view, "style": style}),
    );
}

/// The first sheet of the `drawing` query.
fn sheet(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone()
}

/// A view's entry of the first sheet (its `box` and `group`).
fn view(sheet: &Value, id: u64) -> Value {
    sheet["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no view {id}: {sheet}"))
}

/// The items of a view's group.
fn view_items(sheet: &Value, id: u64) -> Vec<Value> {
    let group = view(sheet, id)["group"].as_str().unwrap().to_owned();
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["class"] == "view" && g["id"] == group.as_str())
        .unwrap_or_else(|| panic!("no group {group}: {sheet}"))["items"]
        .as_array()
        .unwrap()
        .clone()
}

/// A view's shaded areas and its strokes (lines, arcs, polylines).
fn counts(sheet: &Value, id: u64) -> (usize, usize) {
    let items = view_items(sheet, id);
    let shades = items.iter().filter(|i| i.get("shade").is_some()).count();
    let strokes = items
        .iter()
        .filter(|i| {
            i.get("line").is_some() || i.get("arc").is_some() || i.get("polyline").is_some()
        })
        .count();
    (shades, strokes)
}

/// The text of an SVG group with the given id.
fn svg_group<'a>(svg: &'a str, id: &str) -> &'a str {
    let start = svg
        .find(&format!(r#"id="{id}">"#))
        .unwrap_or_else(|| panic!("no group {id}"));
    let rest = &svg[start..];
    &rest[..rest.find("</g>").unwrap_or(rest.len())]
}

/// How many strokes an SVG group draws.
fn svg_strokes(group: &str) -> usize {
    ["<line ", "<path ", "<polyline "]
        .iter()
        .map(|tag| group.matches(tag).count())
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

#[test]
fn a_shaded_view_without_edges_shows_its_faces_alone_on_the_sheet() {
    let mut doc = shaded_plate();
    let before = sheet(&doc);
    let (shades, strokes) = counts(&before, 1);
    assert!(shades > 0, "{before}");
    assert!(strokes > 0, "the shaded view draws its edges: {before}");
    let iso_box = view(&before, 1)["box"].clone();
    let front = counts(&before, 2);

    // Edges off: its faces alone, its box as it was; the other view as it
    // was.
    set_style(
        &mut doc,
        1,
        json!({"shaded": true, "hidden_lines": false, "tangent_edges": false, "edges": false}),
    );
    let off = sheet(&doc);
    assert_eq!(counts(&off, 1), (shades, 0), "{off}");
    assert_eq!(view(&off, 1)["box"], iso_box);
    assert_eq!(view(&off, 1)["style"]["edges"], false);
    assert_eq!(counts(&off, 2), front, "each view its own Edges");

    // Its tangent edges turned on stay off the sheet too, and their
    // setting is kept.
    set_style(
        &mut doc,
        1,
        json!({"shaded": true, "hidden_lines": false, "tangent_edges": true, "edges": false}),
    );
    let tangent = sheet(&doc);
    assert_eq!(counts(&tangent, 1).1, 0, "{tangent}");
    assert_eq!(view(&tangent, 1)["style"]["tangent_edges"], true);

    // Edges on again: the strokes as before.
    set_style(
        &mut doc,
        1,
        json!({"shaded": true, "hidden_lines": false, "tangent_edges": false, "edges": true}),
    );
    let on = sheet(&doc);
    assert_eq!(counts(&on, 1), (shades, strokes), "{on}");
    // On is the default: not written in the style.
    assert!(view(&on, 1)["style"].get("edges").is_none(), "{on}");
}

#[test]
fn an_unshaded_view_draws_its_lines_whatever_its_edges() {
    let mut doc = shaded_plate();
    set_style(&mut doc, 1, json!({"shaded": false}));
    let plain = counts(&sheet(&doc), 1);
    assert_eq!(plain.0, 0);
    assert!(plain.1 > 0);
    set_style(&mut doc, 1, json!({"shaded": false, "edges": false}));
    assert_eq!(counts(&sheet(&doc), 1), plain);
}

#[test]
fn edges_are_saved_per_view_and_a_drawing_saved_before_reads_with_them_on() {
    let mut doc = shaded_plate();
    // A view's style as the file keeps it.
    let style = |file: &str, id: u64| {
        let file: Value = serde_json::from_str(file).unwrap();
        file["drawings"][0]["sheets"][0]["views"]
            .as_array()
            .unwrap()
            .iter()
            .find(|v| v["id"] == id)
            .map(|v| v["style"].clone())
            .unwrap_or_else(|| panic!("no view {id}"))
    };
    // As saved before the option: no `edges` in its styles.
    let old = doc.to_json();
    assert_eq!(style(&old, 1)["shaded"], true);
    assert!(style(&old, 1).get("edges").is_none() && style(&old, 2).get("edges").is_none());
    let mut reopened = Document::from_json(&old, MockKernel::default()).unwrap();
    command(&mut reopened, json!({"cmd": "recompute"}));
    let drawn = sheet(&reopened);
    assert!(
        counts(&drawn, 1).1 > 0 && counts(&drawn, 2).1 > 0,
        "{drawn}"
    );

    set_style(&mut doc, 2, json!({"shaded": true, "edges": false}));
    let saved = doc.to_json();
    assert_eq!(style(&saved, 2)["edges"], false);
    assert!(style(&saved, 1).get("edges").is_none());
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    let drawn = sheet(&loaded);
    assert!(counts(&drawn, 1).1 > 0, "{drawn}");
    assert_eq!(counts(&drawn, 2).1, 0, "{drawn}");
    assert!(counts(&drawn, 2).0 > 0, "{drawn}");
}

#[test]
fn exports_leave_the_strokes_out_of_the_svg_and_pdf_and_keep_them_in_the_dxf() {
    let mut doc = shaded_plate();
    let dir = mitcad_model::testing::unique_temp_dir("shaded-edges-4621");
    let path = |name: &str| dir.join(name).to_string_lossy().into_owned();
    let export = |doc: &mut Document<MockKernel>, file: &str| {
        command(
            doc,
            json!({"cmd": "export_drawing", "path": file, "drawing": "D1"}),
        );
    };
    export(&mut doc, &path("on.svg"));
    export(&mut doc, &path("on.pdf"));
    export(&mut doc, &path("on.dxf"));
    set_style(
        &mut doc,
        1,
        json!({"shaded": true, "hidden_lines": false, "tangent_edges": false, "edges": false}),
    );
    export(&mut doc, &path("off.svg"));
    export(&mut doc, &path("off.pdf"));
    export(&mut doc, &path("off.dxf"));
    let group = view(&sheet(&doc), 1)["group"].as_str().unwrap().to_owned();
    let read = |name: &str| std::fs::read_to_string(path(name)).unwrap();

    // The SVG: the view's faces, no strokes; the other view as it was.
    let (on, off) = (read("on.svg"), read("off.svg"));
    assert!(svg_strokes(svg_group(&on, &group)) > 0);
    assert_eq!(svg_strokes(svg_group(&off, &group)), 0);
    assert!(svg_group(&off, &group).contains("<polygon "), "its faces");
    let front = view(&sheet(&doc), 2)["group"].as_str().unwrap().to_owned();
    assert_eq!(svg_group(&on, &front), svg_group(&off, &front));

    // The PDF: the same pages, fewer strokes drawn.
    let pdf_on = std::fs::read(path("on.pdf")).unwrap();
    let pdf_off = std::fs::read(path("off.pdf")).unwrap();
    assert!(pdf_off.starts_with(b"%PDF"));
    assert!(
        pdf_off.len() < pdf_on.len(),
        "{} {}",
        pdf_off.len(),
        pdf_on.len()
    );

    // The DXF, which draws no shading: the line work as with Edges on.
    let (dxf_on, dxf_off) = (
        dxf_entities(&read("on.dxf")),
        dxf_entities(&read("off.dxf")),
    );
    assert!(!dxf_on.is_empty());
    assert_eq!(dxf_on, dxf_off);
    std::fs::remove_dir_all(&dir).ok();
}
