// SPDX-License-Identifier: MIT
//! A drawing table's header row at the bottom and its headers' style
//! (mitcad#5247, GitHub #1704): a bill of materials of an assembly's view
//! on the mock kernel put on a title block, its header the lowest row with
//! item 1 right over it, growing upward as a component is added; the
//! switch keeping the grid's lower left corner; Bold, Italic and Underline
//! on the sheet and in the SVG, PDF and DXF exports, an Auto column fitting
//! its bold header; undone and redone, saved and read again, and a design
//! without the new keys read and written as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use mitcad_model_drawing::sheet::{TextFace, text_width, text_width_in};

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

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

fn sheet(doc: &Document<MockKernel>) -> Value {
    let answer = doc
        .query(&json!({"query": "drawing", "drawing": "D1"}).to_string())
        .unwrap();
    serde_json::from_str::<Value>(&answer).unwrap()["sheets"][0].clone()
}

fn annotation(doc: &Document<MockKernel>, id: u64) -> Value {
    sheet(doc)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}"))
}

/// The items of a table's group on the sheet.
fn table_items(doc: &Document<MockKernel>, id: u64) -> Vec<Value> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == format!("A{id}"))
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .collect()
}

/// A text item of a table by its text and the x it is anchored at (the
/// first one when `x` is None).
fn text_at(items: &[Value], text: &str, x: Option<f64>) -> Value {
    items
        .iter()
        .find(|i| {
            i["text"] == text && x.is_none_or(|x| (i["at"][0].as_f64().unwrap() - x).abs() < 1e-9)
        })
        .cloned()
        .unwrap_or_else(|| panic!("no text {text} at {x:?}: {items:?}"))
}

fn y_of(item: &Value) -> f64 {
    item["at"][1].as_f64().unwrap()
}

/// A table's grid (its entry's `grid`): its left side, its bottom and its
/// top.
fn grid(doc: &Document<MockKernel>, id: u64) -> (f64, f64, f64) {
    let grid = &annotation(doc, id)["grid"];
    (
        grid["x"][0].as_f64().unwrap(),
        grid["bottom"].as_f64().unwrap(),
        grid["top"].as_f64().unwrap(),
    )
}

/// The width of a shown column, by its key.
fn width_of(doc: &Document<MockKernel>, id: u64, column: &str) -> f64 {
    let entry = annotation(doc, id);
    let i = entry["columns"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c == column)
        .unwrap_or_else(|| panic!("{column} is not shown: {entry}"));
    let x = &entry["grid"]["x"];
    x[i + 1].as_f64().unwrap() - x[i].as_f64().unwrap()
}

fn edit(id: u64, table: Value) -> Value {
    json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id, "table": table})
}

/// A component of one block at `corner` of the top view, placed in the
/// design.
fn add_component(doc: &mut Document<MockKernel>, name: &str, corner: [f64; 2]) {
    command(doc, json!({"cmd": "create_component", "name": name}));
    let sketch = command(doc, json!({"cmd": "sketch.create"}))["uid"].clone();
    command(
        doc,
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": corner, "width": 10,
               "height": 10}),
    );
    command(
        doc,
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
    );
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
}

/// A Plate and a Pin on an A3 drawing's top view with a bill of materials
/// of item, quantity, name and description, its upper left corner at
/// (250, 280).
fn bom() -> (Document<MockKernel>, u64) {
    let mut doc = Document::new(MockKernel::default());
    add_component(&mut doc, "Plate", [0.0, 0.0]);
    add_component(&mut doc, "Pin", [0.0, 40.0]);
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
               "table": {"columns": ["item", "quantity", "name", "description"]}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, list)
}

#[test]
fn a_bottom_header_is_the_lowest_row_and_the_table_grows_upward() {
    let (mut doc, list) = bom();
    let saved_before = doc.to_json();
    assert!(
        !saved_before.contains("header_row") && !saved_before.contains("header_style"),
        "{saved_before}"
    );
    // On top as before: the header the highest row, under the title.
    let (left, bottom, top) = grid(&doc, list);
    assert!((left - 250.0).abs() < 1e-9);
    assert!((top - (280.0 - 3.5 - 2.0)).abs() < 1e-9, "{top}");
    let items = table_items(&doc, list);
    let item_x = left + 1.5;
    assert!(y_of(&text_at(&items, "ITEM", None)) > y_of(&text_at(&items, "1", Some(item_x))));

    // Header Row: Bottom, one step: the grid's lower left corner stays,
    // the table's place is now that corner.
    command(&mut doc, edit(list, json!({"header_row": "bottom"})));
    let entry = annotation(&doc, list);
    assert_eq!(entry["table"]["header_row"], "bottom", "{entry}");
    let (left_b, bottom_b, top_b) = grid(&doc, list);
    assert!((left_b - left).abs() < 1e-9 && (bottom_b - bottom).abs() < 1e-9);
    assert!((top_b - top).abs() < 1e-9, "as high as before");
    let place = &entry["table"]["place"];
    assert!((place[0].as_f64().unwrap() - left).abs() < 1e-9, "{place}");
    assert!(
        (place[1].as_f64().unwrap() - bottom).abs() < 1e-9,
        "{place}"
    );
    // The header the lowest row, item 1 right over it, item 2 over that,
    // the title over the grid.
    let items = table_items(&doc, list);
    let header = y_of(&text_at(&items, "ITEM", None));
    let first = y_of(&text_at(&items, "1", Some(item_x)));
    let second = y_of(&text_at(&items, "2", Some(item_x)));
    let row = (top_b - bottom_b) / 3.0;
    assert!((first - header - row).abs() < 1e-9, "{header} {first}");
    assert!((second - first - row).abs() < 1e-9, "{first} {second}");
    assert!(header > bottom_b && header < bottom_b + row);
    for t in items.iter().filter(|i| i["text"].is_string()) {
        if t["text"] == "BILL OF MATERIALS" {
            assert!(y_of(t) > top_b, "{t}");
        } else {
            assert!(y_of(t) >= header - 1e-9 && y_of(t) < top_b, "{t}");
        }
    }
    assert_eq!(entry["label"], "1 Pin x1; 2 Plate x1", "{entry}");
    // Undone and redone: one step.
    command(&mut doc, json!({"cmd": "undo"}));
    let entry = annotation(&doc, list);
    assert!(entry["table"]["header_row"].is_null(), "{entry}");
    assert_eq!(grid(&doc, list), (left, bottom, top));
    command(&mut doc, json!({"cmd": "redo"}));
    assert_eq!(annotation(&doc, list)["table"]["header_row"], "bottom");

    // A component added: the view, placed with the design as it was,
    // shows it after Update from Model (mitcad#3649); then the table grows
    // upward, its bottom edge where it was, the new item on top.
    add_component(&mut doc, "Washer", [0.0, 60.0]);
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 1,
               "subject": {"type": "design"}}),
    );
    let entry = annotation(&doc, list);
    assert_eq!(
        entry["label"], "1 Pin x1; 2 Plate x1; 3 Washer x1",
        "{entry}"
    );
    let (left_c, bottom_c, top_c) = grid(&doc, list);
    assert!((left_c - left).abs() < 1e-9 && (bottom_c - bottom).abs() < 1e-9);
    assert!((top_c - (top_b + row)).abs() < 1e-9, "{top_b} {top_c}");
    let items = table_items(&doc, list);
    assert!((y_of(&text_at(&items, "ITEM", None)) - header).abs() < 1e-9);
    assert!((y_of(&text_at(&items, "1", Some(item_x))) - first).abs() < 1e-9);
    assert!(y_of(&text_at(&items, "3", Some(item_x))) > second);

    // Moved: the corner it is placed by moves with it.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
               "move": [-10, 5]}),
    );
    let (left_m, bottom_m, _) = grid(&doc, list);
    assert!((left_m - (left - 10.0)).abs() < 1e-9 && (bottom_m - (bottom + 5.0)).abs() < 1e-9);
    command(&mut doc, json!({"cmd": "undo"}));

    // Back on top: the corner stays again, the place its upper left
    // corner, the table as high.
    command(&mut doc, edit(list, json!({"header_row": "top"})));
    let entry = annotation(&doc, list);
    assert!(entry["table"]["header_row"].is_null(), "{entry}");
    let (left_t, bottom_t, top_t) = grid(&doc, list);
    assert!((left_t - left).abs() < 1e-9 && (bottom_t - bottom).abs() < 1e-9);
    assert!((top_t - top_c).abs() < 1e-9);
    let place = &entry["table"]["place"];
    assert!((place[1].as_f64().unwrap() - (top_t + 3.5 + 2.0)).abs() < 1e-9);
    let items = table_items(&doc, list);
    assert!(y_of(&text_at(&items, "ITEM", None)) > y_of(&text_at(&items, "1", Some(item_x))));

    // Not a side: refused in words.
    let wrong = refused(&mut doc, edit(list, json!({"header_row": "left"})));
    assert!(
        wrong.contains("header_row") || wrong.contains("variant"),
        "{wrong}"
    );

    // A new table placed with its header at the bottom: `at` its lower
    // left corner.
    let low = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [20, 60], "table": {"header_row": "bottom"}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let (left_n, bottom_n, _) = grid(&doc, low);
    assert!((left_n - 20.0).abs() < 1e-9 && (bottom_n - 60.0).abs() < 1e-9);

    // Saved and read again as it is.
    command(&mut doc, edit(list, json!({"header_row": "bottom"})));
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0]["table"];
    assert_eq!(kept["header_row"], "bottom", "{kept}");
    assert!(kept.get("header_style").is_none(), "{kept}");
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
}

#[test]
fn header_styles_show_on_the_sheet_and_in_every_export() {
    let (mut doc, list) = bom();
    let plain = table_items(&doc, list);
    assert!(
        plain
            .iter()
            .all(|i| i.get("bold").is_none() && i.get("italic").is_none())
    );
    let auto_name = width_of(&doc, list, "name");
    let lines_before = plain.iter().filter(|i| i["line"].is_array()).count();

    // Bold: the headers in bold letters, the cells not; the Auto column of
    // NAME (its cells narrower than its header) as wide as its bold header
    // and its padding.
    command(
        &mut doc,
        edit(list, json!({"header_style": {"bold": true}})),
    );
    assert_eq!(
        annotation(&doc, list)["table"]["header_style"],
        json!({"bold": true})
    );
    let items = table_items(&doc, list);
    let name = text_at(&items, "NAME", None);
    assert_eq!(name["bold"], true, "{name}");
    assert!(name.get("italic").is_none(), "{name}");
    let bold = TextFace {
        bold: true,
        italic: false,
    };
    assert!((name["width"].as_f64().unwrap() - text_width_in("NAME", 2.5, bold)).abs() < 1e-9);
    assert!(text_width_in("NAME", 2.5, bold) > text_width("NAME", 2.5));
    let wide = width_of(&doc, list, "name");
    assert!(wide > auto_name, "{auto_name} {wide}");
    assert!((wide - (text_width_in("NAME", 2.5, bold) + 3.0)).abs() < 1e-9);
    let pin = text_at(&items, "Pin", None);
    assert!(pin.get("bold").is_none(), "{pin}");

    // Italic and Underline too, each one step: every header bold and
    // italic with a line under it as wide as its letters.
    command(
        &mut doc,
        edit(list, json!({"header_style": {"italic": true}})),
    );
    command(
        &mut doc,
        edit(list, json!({"header_style": {"underline": true}})),
    );
    assert_eq!(
        annotation(&doc, list)["table"]["header_style"],
        json!({"bold": true, "italic": true, "underline": true})
    );
    let items = table_items(&doc, list);
    let lines: Vec<&Value> = items.iter().filter(|i| i["line"].is_array()).collect();
    assert_eq!(lines.len(), lines_before + 4, "a line under each header");
    for header in ["ITEM", "QTY", "NAME", "DESCRIPTION"] {
        let t = text_at(&items, header, None);
        assert_eq!(
            (t["bold"].clone(), t["italic"].clone()),
            (json!(true), json!(true))
        );
        let (x, y, w) = (
            t["at"][0].as_f64().unwrap(),
            y_of(&t),
            t["width"].as_f64().unwrap(),
        );
        assert!(
            lines.iter().any(|l| {
                let (a, b) = (&l["line"][0], &l["line"][1]);
                (a[0].as_f64().unwrap() - x).abs() < 1e-9
                    && (b[0].as_f64().unwrap() - (x + w)).abs() < 1e-9
                    && a[1] == b[1]
                    && a[1].as_f64().unwrap() < y
                    && a[1].as_f64().unwrap() > y - 1.0
            }),
            "{header}: {lines:?}"
        );
    }
    // Undone: the underline goes, the rest stays.
    command(&mut doc, json!({"cmd": "undo"}));
    let items = table_items(&doc, list);
    assert_eq!(
        items.iter().filter(|i| i["line"].is_array()).count(),
        lines_before
    );
    command(&mut doc, json!({"cmd": "redo"}));

    // The exports: SVG weight and slant, PDF Helvetica's faces, DXF text
    // styles of Arial's faces; the underlines as lines.
    let dir = mitcad_model::testing::unique_temp_dir("table-header-5247");
    let export = |doc: &mut Document<MockKernel>, name: &str| {
        let path = dir.join(name);
        command(
            doc,
            json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
        );
        String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned()
    };
    let svg = export(&mut doc, "bom.svg");
    assert!(
        svg.contains(r#"font-weight="bold" font-style="italic" text-anchor="start""#)
            && svg.contains(">NAME</text>"),
        "{svg}"
    );
    let pdf = export(&mut doc, "bom.pdf");
    assert!(pdf.contains("/BaseFont /Helvetica-BoldOblique"), "{pdf}");
    assert!(pdf.contains("/F7 ") && pdf.contains("(NAME) Tj"), "{pdf}");
    let dxf = export(&mut doc, "bom.dxf");
    assert!(
        dxf.contains("BoldItalic") && dxf.contains("arialbi.ttf"),
        "{dxf}"
    );
    // Bold alone and italic alone take their own faces.
    command(
        &mut doc,
        edit(list, json!({"header_style": {"italic": false}})),
    );
    let pdf = export(&mut doc, "bold.pdf");
    assert!(pdf.contains("/BaseFont /Helvetica-Bold "), "{pdf}");
    assert!(!pdf.contains("Oblique"), "{pdf}");
    let dxf = export(&mut doc, "bold.dxf");
    assert!(
        dxf.contains("arialbd.ttf") && !dxf.contains("arialbi.ttf"),
        "{dxf}"
    );
    let svg = export(&mut doc, "bold.svg");
    assert!(svg.contains(r#"font-weight="bold""#) && !svg.contains("font-style"));
    command(
        &mut doc,
        edit(
            list,
            json!({"header_style": {"bold": false, "italic": true, "underline": false}}),
        ),
    );
    let pdf = export(&mut doc, "italic.pdf");
    assert!(pdf.contains("/BaseFont /Helvetica-Oblique "), "{pdf}");
    let dxf = export(&mut doc, "italic.dxf");
    assert!(dxf.contains("ariali.ttf"), "{dxf}");
    let svg = export(&mut doc, "italic.svg");
    assert!(svg.contains(r#"font-style="italic""#) && !svg.contains("font-weight"));

    // Plain again: the headers as before, nothing of the style saved.
    command(
        &mut doc,
        edit(list, json!({"header_style": {"italic": false}})),
    );
    let entry = annotation(&doc, list);
    assert!(entry["table"]["header_style"].is_null(), "{entry}");
    assert!((width_of(&doc, list, "name") - auto_name).abs() < 1e-9);
    let saved = doc.to_json();
    assert!(!saved.contains("header_style"), "{saved}");
    let pdf = export(&mut doc, "plain.pdf");
    assert!(!pdf.contains("Helvetica-Bold") && !pdf.contains("Oblique"));
    let wrong = refused(
        &mut doc,
        edit(list, json!({"header_style": {"strike": true}})),
    );
    assert!(wrong.contains("strike"), "{wrong}");
    let _ = std::fs::remove_dir_all(&dir);
}
