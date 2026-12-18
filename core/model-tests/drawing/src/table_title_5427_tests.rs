// SPDX-License-Identifier: MIT
//! A drawing table's cleared title (mitcad#5427, a follow-up of
//! mitcad#5247): a Bill of Materials or a Hole Table whose title is set
//! empty (`"title": ""`) draws no title on the sheet nor in its SVG, PDF
//! and DXF exports, and its grid stays where it was (its place moves down
//! by the title's room, and back up when a title is set again); `null`
//! brings its own title back; a design saved without a title reads and
//! writes as it was. The query gives the title the sheet shows and the
//! table's own, which the panel's Title field shows.

use serde_json::{Value, json};

use mitcad_dxf::Geometry;
use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

/// A title's height and the gap under it at the drawing's own letters
/// (3.5 mm: the table's scale 1).
const TITLE_ROOM: f64 = 5.5;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The texts of a table's group on the sheet.
fn table_texts(doc: &Document<MockKernel>, id: u64) -> Vec<String> {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0]["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == format!("A{id}"))
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| Some(i["text"].as_str()?.to_owned()))
        .collect()
}

fn edit(id: u64, table: Value) -> Value {
    json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id, "table": table})
}

/// Where a table's grid lies: its columns' borders and its top and bottom.
fn grid(doc: &Document<MockKernel>, id: u64) -> (Vec<f64>, f64, f64) {
    let entry = annotation(doc, id);
    let grid = &entry["grid"];
    (
        grid["x"]
            .as_array()
            .unwrap()
            .iter()
            .map(|x| x.as_f64().unwrap())
            .collect(),
        grid["top"].as_f64().unwrap(),
        grid["bottom"].as_f64().unwrap(),
    )
}

fn place(doc: &Document<MockKernel>, id: u64) -> [f64; 2] {
    let entry = annotation(doc, id);
    let p = &entry["table"]["place"];
    [p[0].as_f64().unwrap(), p[1].as_f64().unwrap()]
}

fn same_grid(a: &(Vec<f64>, f64, f64), b: &(Vec<f64>, f64, f64)) {
    assert_eq!(a.0.len(), b.0.len(), "{a:?} {b:?}");
    for (x, y) in a.0.iter().zip(&b.0) {
        assert!((x - y).abs() < 1e-9, "{a:?} {b:?}");
    }
    assert!((a.1 - b.1).abs() < 1e-9, "{a:?} {b:?}");
    assert!((a.2 - b.2).abs() < 1e-9, "{a:?} {b:?}");
}

/// Two placements of a Plate and a Pin, their drawing's top view with a
/// bill of materials at (250, 280).
fn bom() -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    let plate = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Plate"}),
    )["occurrence"]
        .as_str()
        .unwrap()
        .to_owned();
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": plate,
               "transform": {"translation": [50, 0, 0]}}),
    );
    command(&mut doc, json!({"cmd": "create_component", "name": "Pin"}));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F3", "corner": [0, 40], "width": 10, "height": 10},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F3", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [250, 280],
               "table": {"columns": ["item", "quantity", "name", "part_number", "description"]}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, list)
}

/// The texts of a drawing's exports: SVG, PDF (its raw bytes) and DXF.
fn exported(doc: &mut Document<MockKernel>, name: &str) -> (String, Vec<u8>, Vec<String>) {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let export = |doc: &mut Document<MockKernel>, file: &str| {
        let path = dir.join(file);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        path
    };
    let svg = std::fs::read_to_string(export(doc, "sheet.svg")).unwrap();
    let pdf = std::fs::read(export(doc, "sheet.pdf")).unwrap();
    let dxf = mitcad_dxf::read_file(export(doc, "sheet.dxf")).unwrap();
    let texts = dxf
        .entities
        .iter()
        .filter_map(|e| match &e.geometry {
            Geometry::Text(t) => Some(t.content.clone()),
            _ => None,
        })
        .collect();
    let _ = std::fs::remove_dir_all(&dir);
    (svg, pdf, texts)
}

fn pdf_has(pdf: &[u8], needle: &str) -> bool {
    let needle = needle.as_bytes();
    pdf.windows(needle.len()).any(|w| w == needle)
}

#[test]
fn a_cleared_bill_of_materials_title_draws_none_and_keeps_the_grid() {
    let (mut doc, list) = bom();
    // Its own title while it is left out; the query says what is shown.
    let entry = annotation(&doc, list);
    assert_eq!(entry["shown_title"], "BILL OF MATERIALS", "{entry}");
    assert_eq!(entry["default_title"], "BILL OF MATERIALS", "{entry}");
    assert!(entry["table"].get("title").is_none(), "{entry}");
    assert!(table_texts(&doc, list).contains(&"BILL OF MATERIALS".to_owned()));
    let titled = grid(&doc, list);
    assert!((titled.1 - (280.0 - TITLE_ROOM)).abs() < 1e-9, "{titled:?}");
    let header_and_rows = table_texts(&doc, list).len() - 1;
    let (svg, pdf, dxf) = exported(&mut doc, "table-title-5427-before");
    assert!(svg.contains("BILL OF MATERIALS"));
    assert!(pdf_has(&pdf, "(BILL OF MATERIALS)"));
    assert!(
        dxf.iter().any(|t| t.contains("BILL OF MATERIALS")),
        "{dxf:?}"
    );

    // Cleared: stored as an empty title, none drawn, the grid where it
    // was, its place now the grid's upper left corner.
    command(&mut doc, edit(list, json!({"title": ""})));
    let entry = annotation(&doc, list);
    assert_eq!(entry["table"]["title"], "", "{entry}");
    assert_eq!(entry["shown_title"], "", "{entry}");
    assert_eq!(entry["default_title"], "BILL OF MATERIALS", "{entry}");
    let texts = table_texts(&doc, list);
    assert!(!texts.iter().any(|t| t == "BILL OF MATERIALS"), "{texts:?}");
    assert!(texts.iter().all(|t| !t.trim().is_empty()), "{texts:?}");
    assert_eq!(texts.len(), header_and_rows, "{texts:?}");
    for header in ["ITEM", "QTY", "NAME", "PART NUMBER", "DESCRIPTION"] {
        assert!(texts.iter().any(|t| t == header), "{header}: {texts:?}");
    }
    same_grid(&grid(&doc, list), &titled);
    let at = place(&doc, list);
    assert!((at[0] - 250.0).abs() < 1e-9 && (at[1] - (280.0 - TITLE_ROOM)).abs() < 1e-9);
    // Its balloons and their numbers as they were.
    assert_eq!(entry["label"], "1 Pin x1; 2 Plate x2", "{entry}");
    let (svg, pdf, dxf) = exported(&mut doc, "table-title-5427-cleared");
    assert!(!svg.contains("BILL OF MATERIALS"));
    assert!(svg.contains("PART NUMBER"));
    assert!(!pdf_has(&pdf, "BILL OF MATERIALS"));
    assert!(pdf_has(&pdf, "(PART NUMBER)"));
    assert!(
        !dxf.iter().any(|t| t.contains("BILL OF MATERIALS")),
        "{dxf:?}"
    );
    assert!(dxf.iter().any(|t| t.contains("PART NUMBER")), "{dxf:?}");

    // Undone and redone: the title and the place with it.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(annotation(&doc, list)["shown_title"], "BILL OF MATERIALS");
    assert!((place(&doc, list)[1] - 280.0).abs() < 1e-9);
    same_grid(&grid(&doc, list), &titled);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(annotation(&doc, list)["shown_title"], "");
    same_grid(&grid(&doc, list), &titled);

    // Spaces only are no title either, and the place does not move again.
    command(&mut doc, edit(list, json!({"title": "   "})));
    assert_eq!(annotation(&doc, list)["table"]["title"], "");
    assert!((place(&doc, list)[1] - (280.0 - TITLE_ROOM)).abs() < 1e-9);
    same_grid(&grid(&doc, list), &titled);

    // Saved with its empty title and read again as it was.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0]["table"];
    assert_eq!(kept["title"], "", "{kept}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    // Loading evaluates nothing: built again as on opening a design.
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(annotation(&loaded, list)["shown_title"], "");
    same_grid(&grid(&loaded, list), &titled);

    // A title typed: drawn over the grid, which stays; the place back up.
    command(&mut doc, edit(list, json!({"title": " PARTS "})));
    let entry = annotation(&doc, list);
    assert_eq!(entry["table"]["title"], "PARTS", "{entry}");
    assert_eq!(entry["shown_title"], "PARTS", "{entry}");
    assert!(table_texts(&doc, list).contains(&"PARTS".to_owned()));
    assert!((place(&doc, list)[1] - 280.0).abs() < 1e-9);
    same_grid(&grid(&doc, list), &titled);

    // Cleared again, then `null`: its own title back, the grid kept.
    command(&mut doc, edit(list, json!({"title": ""})));
    same_grid(&grid(&doc, list), &titled);
    command(&mut doc, edit(list, json!({"title": null})));
    let entry = annotation(&doc, list);
    assert!(entry["table"].get("title").is_none(), "{entry}");
    assert_eq!(entry["shown_title"], "BILL OF MATERIALS", "{entry}");
    assert!(table_texts(&doc, list).contains(&"BILL OF MATERIALS".to_owned()));
    assert!((place(&doc, list)[1] - 280.0).abs() < 1e-9);
    same_grid(&grid(&doc, list), &titled);
}

#[test]
fn a_design_without_a_title_reads_and_writes_as_it_was() {
    let (doc, list) = bom();
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0]["table"];
    assert!(kept.get("title").is_none(), "{kept}");
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    command(&mut loaded, json!({"cmd": "recompute"}));
    assert_eq!(
        annotation(&loaded, list)["shown_title"],
        "BILL OF MATERIALS"
    );
    assert!(table_texts(&loaded, list).contains(&"BILL OF MATERIALS".to_owned()));
    let (_, top, _) = grid(&loaded, list);
    assert!((top - (280.0 - TITLE_ROOM)).abs() < 1e-9);
}

#[test]
fn a_table_added_without_a_title_is_placed_by_its_grid() {
    let (mut doc, _) = bom();
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [250, 200], "table": {"title": ""}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let (_, top, _) = grid(&doc, list);
    assert!((top - 200.0).abs() < 1e-9, "{top}");
    assert!(
        !table_texts(&doc, list)
            .iter()
            .any(|t| t == "BILL OF MATERIALS")
    );
}

#[test]
fn a_hole_table_title_is_cleared_as_well() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().box_holes.set(Some(6.6));
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
        ]),
    );
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [100, 150], "scale": "1:1"}),
    );
    let table = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "hole_table",
               "at": [250, 270]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let entry = annotation(&doc, table);
    assert_eq!(entry["shown_title"], "HOLES (mm)", "{entry}");
    assert_eq!(entry["default_title"], "HOLES (mm)", "{entry}");
    assert!(table_texts(&doc, table).contains(&"HOLES (mm)".to_owned()));
    let titled = grid(&doc, table);
    command(&mut doc, edit(table, json!({"title": ""})));
    let entry = annotation(&doc, table);
    assert_eq!(entry["shown_title"], "", "{entry}");
    let texts = table_texts(&doc, table);
    assert!(!texts.iter().any(|t| t.starts_with("HOLES")), "{texts:?}");
    // Its tags on the view stay.
    assert!(texts.iter().any(|t| t == "TAG"), "{texts:?}");
    same_grid(&grid(&doc, table), &titled);
    let (svg, pdf, dxf) = exported(&mut doc, "table-title-5427-holes");
    assert!(!svg.contains("HOLES ("));
    assert!(!pdf_has(&pdf, "HOLES"));
    assert!(!dxf.iter().any(|t| t.contains("HOLES")), "{dxf:?}");
    command(&mut doc, edit(table, json!({"title": null})));
    assert_eq!(annotation(&doc, table)["shown_title"], "HOLES (mm)");
    assert!(table_texts(&doc, table).contains(&"HOLES (mm)".to_owned()));
    same_grid(&grid(&doc, table), &titled);
}
