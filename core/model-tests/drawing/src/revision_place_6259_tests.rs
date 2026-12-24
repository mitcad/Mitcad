// SPDX-License-Identifier: MIT
//! A revision table in the frame's upper right corner and the refusal of
//! one that does not fit (mitcad#6259, GitHub #1878): a company's ANSI B
//! sheet whose title block is as high as its frame, its cells along the
//! bottom. A table above that block is refused in rounded lengths with what
//! would fit; with `place` `frame_top_right` it is drawn in the corner on
//! the sheet and in the PDF, SVG, DXF and DWG files, views keep clear of
//! it, the design file, Save as Template… and a new drawing keep it, and
//! one undo takes it back; a block that draws under it is refused.

use serde_json::{Value, json};

use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// The frame of the sheet: half an inch off its sides, a quarter off its
/// bottom and top, so 406.4 x 266.7 mm of the 431.8 x 279.4 mm sheet.
const FRAME: [[f64; 2]; 2] = [[12.7, 6.35], [419.1, 273.05]];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was accepted: {result}"),
        Err(e) => e.to_string(),
    }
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

/// The reported block: the frame's width and `height`, its cells in a
/// strip 40 mm high along the bottom.
fn block(height: f64) -> Value {
    json!({"width": 406.4, "height": height,
           "lines": [[0, 40, 406.4, 40], [0, 20, 406.4, 20], [200, 0, 200, 40]],
           "fields": [
               {"label": "APPROVALS", "text": "", "at": [0, 20], "size": [200, 20]},
               {"label": "NOTES", "text": "UNLESS OTHERWISE SPECIFIED", "at": [200, 20],
                "size": [206.4, 20]},
               {"label": "DRAWN BY", "text": "{author}", "at": [200, 0], "size": [206.4, 20]}]})
}

/// A 40 x 30 x 20 body and a drawing on the company's ANSI B template,
/// whose block is as high as its frame and which has no revision table;
/// the drawing's id.
fn company_drawing() -> (Document<MockKernel>, Value) {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    let template = json!({"id": "company-ansi-b", "name": "Company ANSI B", "size": "ANSI_B",
                          "margins": [12.7, 6.35, 12.7, 6.35], "title_block": block(266.7)});
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": template}),
    );
    (doc, added["drawing"].clone())
}

fn sheet(doc: &Document<MockKernel>, id: &Value) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": id, "title": "Bracket"}),
    )["sheets"][0]
        .clone()
}

fn edit(id: &Value, block: Value, table: Value) -> Value {
    json!({"cmd": "edit_drawing_title_block", "drawing": id, "title_block": block,
           "revision_table": table})
}

fn revise(doc: &mut Document<MockKernel>, id: &Value, description: &str) {
    command(
        doc,
        json!({"cmd": "add_drawing_revision", "drawing": id, "description": description}),
    );
}

/// The revision table's items on a sheet, none without one.
fn table_items(sheet: &Value) -> Vec<Value> {
    sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "revision-table")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .collect()
}

/// The table's outline: its left, bottom, right and top.
fn table_box(sheet: &Value) -> [f64; 4] {
    let items = table_items(sheet);
    let points: Vec<[f64; 2]> = items
        .iter()
        .find_map(|i| i["polyline"].as_array())
        .expect("the revision table's outline")
        .iter()
        .map(|p| [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()])
        .collect();
    let low = |k: usize| points.iter().map(|p| p[k]).fold(f64::INFINITY, f64::min);
    let high = |k: usize| {
        points
            .iter()
            .map(|p| p[k])
            .fold(f64::NEG_INFINITY, f64::max)
    };
    [low(0), low(1), high(0), high(1)]
}

/// The y of the table's row that shows this text.
fn row_of(sheet: &Value, text: &str) -> f64 {
    table_items(sheet)
        .iter()
        .find(|i| i["text"] == text)
        .unwrap_or_else(|| panic!("no {text} in the revision table"))["at"][1]
        .as_f64()
        .unwrap()
}

fn near(a: [f64; 4], b: [f64; 4]) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() < 1e-6)
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[test]
fn a_table_above_a_block_as_high_as_the_frame_is_refused_with_what_fits() {
    let (mut doc, id) = company_drawing();
    let undo = undo_label(&doc);
    // The report: Revision table on with its 4 rows.
    let error = refused(&mut doc, edit(&id, block(266.7), json!({"rows": 4})));
    assert!(
        error.ends_with(
            "its title block and revision table (406.4\u{a0}×\u{a0}291.7\u{a0}mm) do not fit in \
             its frame (406.4\u{a0}×\u{a0}266.7\u{a0}mm) on a \
             431.8\u{a0}×\u{a0}279.4\u{a0}mm sheet. Make the title block at most \
             241.7\u{a0}mm high."
        ),
        "{error}"
    );
    // A lower block: the rows that fit above it too, one row as one.
    let error = refused(&mut doc, edit(&id, block(250.0), json!({"rows": 4})));
    assert!(
        error.ends_with(
            "Make the title block at most 241.7\u{a0}mm high, or show at most 2 revision rows."
        ),
        "{error}"
    );
    let error = refused(&mut doc, edit(&id, block(255.0), json!({"rows": 4})));
    assert!(
        error.ends_with(
            "Make the title block at most 241.7\u{a0}mm high, or show only 1 revision row."
        ),
        "{error}"
    );
    assert_eq!(undo_label(&doc), undo);
    // What the refusals name fits.
    for (height, rows) in [(241.7, 4), (250.0, 2), (255.0, 1)] {
        command(&mut doc, edit(&id, block(height), json!({"rows": rows})));
    }
}

#[test]
fn a_table_in_the_frames_corner_is_drawn_kept_and_undone() {
    let (mut doc, id) = company_drawing();
    let corner = json!({"rows": 4, "place": "frame_top_right"});
    command(&mut doc, edit(&id, block(266.7), corner.clone()));
    assert_eq!(undo_label(&doc), "Edit title block of Sheet1 of Drawing1");
    command(&mut doc, json!({"cmd": "undo"}));
    assert!(sheet(&doc, &id)["revision_table_layout"].is_null());
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(sheet(&doc, &id)["revision_table_layout"], corner);

    // A view placed before the first revision keeps clear of all its rows
    // and of the block's cells: the middle between them.
    let [[left, bottom], [right, top]] = FRAME;
    let view = command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": id, "type": "base", "direction": "front",
               "scale": "1:1"}),
    )["view"]
        .clone();
    let shown = sheet(&doc, &id);
    let b = shown["views"]
        .as_array()
        .unwrap()
        .iter()
        .find(|v| v["id"] == view)
        .unwrap()["box"]
        .clone();
    let (low, high) = (b[0][1].as_f64().unwrap(), b[1][1].as_f64().unwrap());
    assert!(low > bottom + 40.0 && high < top - 25.0, "{b}");
    let middle = (bottom + 40.0 + top - 25.0) / 2.0;
    assert!(((low + high) / 2.0 - middle).abs() < 1e-6, "{b}");

    // Two revisions: in the corner, the header on top, the latest at the
    // bottom.
    revise(&mut doc, &id, "First release");
    revise(&mut doc, &id, "Second release");
    let shown = sheet(&doc, &id);
    assert!(
        near(table_box(&shown), [left, top - 15.0, right, top]),
        "{:?}",
        table_box(&shown)
    );
    let rows = ["DESCRIPTION", "First release", "Second release"].map(|t| row_of(&shown, t));
    assert!(rows[0] > rows[1] && rows[1] > rows[2], "{rows:?}");
    // Five: the latest four, as high as the views keep clear of.
    for description in ["Third release", "Fourth release", "Fifth release"] {
        revise(&mut doc, &id, description);
    }
    let shown = sheet(&doc, &id);
    assert!(near(table_box(&shown), [left, top - 25.0, right, top]));
    assert!(
        !table_items(&shown)
            .iter()
            .any(|i| i["text"] == "First release")
    );

    // The exported files draw it there.
    let out = own_folder("revision-place");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = out.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": id, "path": path.to_string_lossy()}),
        );
        path
    };
    let svg = std::fs::read_to_string(export(&mut doc, "sheet.svg")).unwrap();
    assert!(svg.contains(">Fifth release</text>"));
    let pdf = std::fs::read(export(&mut doc, "sheet.pdf")).unwrap();
    assert!(String::from_utf8_lossy(&pdf).contains("Fifth release"));
    let dxf = mitcad_dxf::read_file(export(&mut doc, "sheet.dxf")).unwrap();
    let dwg = std::fs::read(export(&mut doc, "sheet.dwg")).unwrap();
    let dwg = mitcad_dwg::flat::drawing(&mitcad_dwg::read(&dwg).unwrap());
    // The heights of the header and the latest revision, mm from the
    // sheet's bottom edge in either file.
    for (what, file) in [("DXF", &dxf), ("DWG", &dwg)] {
        let y = |text: &str| {
            file.entities
                .iter()
                .find_map(|e| match &e.geometry {
                    Geometry::Text(t) if t.content == text => Some(t.position.y),
                    _ => None,
                })
                .unwrap_or_else(|| panic!("no {text} in the {what}"))
        };
        let down = y("DESCRIPTION") - y("Fifth release");
        assert!((down - 20.0).abs() < 1e-3, "{what}: {down}");
    }

    // Kept in the design file, and by Save as Template… for the next
    // drawing.
    let saved = doc.to_json();
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    assert_eq!(sheet(&loaded, &id)["revision_table_layout"], corner);
    let folder = out.to_string_lossy().into_owned();
    let saved = command(
        &mut doc,
        json!({"cmd": "save_drawing_template", "drawing": id, "library": "project",
               "name": "Company with revisions", "project": folder}),
    );
    let listed = query(
        &doc,
        json!({"query": "drawing_templates", "project": folder}),
    );
    let mut template = listed["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == saved["choice"])
        .unwrap_or_else(|| panic!("not listed: {listed}"))
        .clone();
    assert_eq!(template["revision_table"], corner);
    template.as_object_mut().unwrap().remove("choice");
    let second = command(
        &mut doc,
        json!({"cmd": "add_drawing", "template": template}),
    )["drawing"]
        .clone();
    revise(&mut doc, &second, "Another drawing");
    let drawn = table_box(&sheet(&doc, &second));
    assert!(near(drawn, [left, top - 10.0, right, top]), "{drawn:?}");

    // Back above the block: `place` is left out again.
    command(
        &mut doc,
        edit(
            &second,
            block(40.0),
            json!({"rows": 4, "place": "above_block"}),
        ),
    );
    let shown = sheet(&doc, &second);
    assert_eq!(shown["revision_table_layout"], json!({"rows": 4}));
    let drawn = table_box(&shown);
    assert!(
        near(drawn, [left, bottom + 40.0, right, bottom + 50.0]),
        "{drawn:?}"
    );
    std::fs::remove_dir_all(&out).ok();
}

#[test]
fn a_block_that_draws_under_the_corner_table_is_refused() {
    let (mut doc, id) = company_drawing();
    let corner = json!({"rows": 4, "place": "frame_top_right"});
    let undo = undo_label(&doc);
    // The block's top edge would run through the table.
    let error = refused(&mut doc, edit(&id, block(250.0), corner.clone()));
    assert!(
        error.ends_with(
            "its revision table (406.4\u{a0}×\u{a0}25\u{a0}mm) in the frame's upper right corner \
             overlaps its title block (406.4\u{a0}×\u{a0}250\u{a0}mm). Make the title block at \
             most 241.7\u{a0}mm high, or show at most 2 revision rows."
        ),
        "{error}"
    );
    // As high as the frame, with a cell in the corner.
    let mut under = block(266.7);
    under["fields"][0]["at"] = json!([200, 240]);
    let error = refused(&mut doc, edit(&id, under.clone(), corner));
    assert!(error.contains("overlaps its title block"), "{error}");
    // A table wider than the frame, its columns' own widths.
    let wide = json!({"rows": 1, "place": "frame_top_right", "columns": [
        {"heading": "REV", "width": 12}, {"heading": "CHANGE", "width": 400.25},
        {"heading": "DATE", "width": 24}, {"heading": "BY", "width": 28}]});
    let error = refused(&mut doc, edit(&id, block(266.7), wide));
    assert!(
        error.ends_with(
            "its revision table (464.3\u{a0}mm wide) does not fit in its frame \
             (406.4\u{a0}mm wide) on a 431.8\u{a0}×\u{a0}279.4\u{a0}mm sheet"
        ),
        "{error}"
    );
    // A table higher than the frame of a small sheet, which no title block
    // goes under (mitcad#6393).
    let small = json!({"id": "small", "name": "Small", "size": "A4",
                       "margins": [10, 10, 10, 10],
                       "title_block": {"width": 180, "height": 36, "lines": [], "fields": []},
                       "revision_table": {"rows": 50, "place": "frame_top_right"}});
    let error = refused(&mut doc, json!({"cmd": "add_drawing", "template": small}));
    assert!(
        error.ends_with(
            "its revision table (180\u{a0}×\u{a0}255\u{a0}mm) does not fit in its frame \
             (277\u{a0}×\u{a0}190\u{a0}mm) on a 297\u{a0}×\u{a0}210\u{a0}mm sheet. Show at most \
             29 revision rows."
        ),
        "{error}"
    );
    // Another place than the two.
    refused(
        &mut doc,
        edit(&id, block(40.0), json!({"rows": 4, "place": "middle"})),
    );
    assert_eq!(undo_label(&doc), undo);
    // A narrow table beside the cell fits: its left edge at 279.1, the
    // cell's right edge at 212.7.
    under["fields"][0]["at"] = json!([0, 240]);
    let narrow = json!({"rows": 4, "place": "frame_top_right", "columns": [
        {"heading": "REV", "width": 12}, {"heading": "CHANGE", "width": 76},
        {"heading": "DATE", "width": 24}, {"heading": "BY", "width": 28}]});
    command(&mut doc, edit(&id, under, narrow));
    revise(&mut doc, &id, "First release");
    let [_, [right, top]] = FRAME;
    let drawn = table_box(&sheet(&doc, &id));
    assert!(
        near(drawn, [right - 140.0, top - 10.0, right, top]),
        "{drawn:?}"
    );
}
