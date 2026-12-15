// SPDX-License-Identifier: MIT
//! A drawing table's own formatting (mitcad#4704, GitHub #1563): each
//! column's width, alignment and header, kept by the column's key, and the
//! rows' least height, on a bill of materials of an assembly's view on the
//! mock kernel: typed and refused, following the column when the columns
//! are shown in another order, undone and redone, saved and read again, and
//! written into the exported files; a hole table and a bend table take the
//! same settings.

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

/// The texts of a table's group on the sheet: each text, its place and its
/// anchor.
fn table_texts(doc: &Document<MockKernel>, id: u64) -> Vec<(String, [f64; 2], String)> {
    sheet(doc)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["id"] == format!("A{id}"))
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| {
            Some((
                i["text"].as_str()?.to_owned(),
                [i["at"][0].as_f64()?, i["at"][1].as_f64()?],
                i["anchor"].as_str()?.to_owned(),
            ))
        })
        .collect()
}

/// A table's columns' borders on the sheet (its entry's `grid`).
fn borders(doc: &Document<MockKernel>, id: u64) -> Vec<f64> {
    annotation(doc, id)["grid"]["x"]
        .as_array()
        .unwrap()
        .iter()
        .map(|x| x.as_f64().unwrap())
        .collect()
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
    let x = borders(doc, id);
    x[i + 1] - x[i]
}

fn edit(id: u64, table: Value) -> Value {
    json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id, "table": table})
}

/// Two placements of a Plate and a Pin, their drawing's top view with a
/// bill of materials of item, quantity, name, part number, description
/// and a property column.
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
               "table": {"columns": ["item", "quantity", "name", "part_number", "description",
                                     "Vendor"]}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, list)
}

#[test]
fn a_bill_of_materials_takes_widths_alignment_order_and_headers_of_its_own() {
    let (mut doc, list) = bom();
    // Its default appearance: headers in capitals, every text at the left.
    let before = table_texts(&doc, list);
    for header in [
        "ITEM",
        "QTY",
        "NAME",
        "PART NUMBER",
        "DESCRIPTION",
        "VENDOR",
    ] {
        assert!(before.iter().any(|t| t.0 == header), "{header}: {before:?}");
    }
    assert!(before.iter().all(|t| t.2 == "start"), "{before:?}");
    let default_rows = annotation(&doc, list)["grid"].clone();
    let auto_name = width_of(&doc, list, "name");

    // Item numbers and quantities centred and right, headers of a
    // Portuguese drawing as typed, the description 40 mm wide, the rows at
    // least 8 mm high: one step.
    command(
        &mut doc,
        edit(
            list,
            json!({"column_formats": {
                "item": {"align": "center", "header": "ITEM"},
                "quantity": {"align": "right", "header": " QTD "},
                "description": {"width": 40, "header": "DESCRIÇÃO DA PEÇA COMPLETA E ACABAMENTO"},
                "Vendor": {"header": "Fornecedor"}},
             "row_height": 8}),
        ),
    );
    let entry = annotation(&doc, list);
    assert_eq!(
        entry["table"]["column_formats"]["quantity"],
        json!({"align": "right", "header": "QTD"})
    );
    assert_eq!(entry["table"]["row_height"], 8.0);
    let quantity = entry["available"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["column"] == "quantity")
        .unwrap()
        .clone();
    assert_eq!(quantity["header"], "QTD");
    assert_eq!(quantity["default_header"], "QTY");
    assert!((width_of(&doc, list, "description") - 40.0).abs() < 1e-9);
    let texts = table_texts(&doc, list);
    let x = borders(&doc, list);
    let qtd = texts.iter().find(|t| t.0 == "QTD").unwrap();
    assert_eq!(qtd.2, "end");
    assert!(qtd.1[0] < x[2] && qtd.1[0] > x[2] - 2.0, "{qtd:?} {x:?}");
    // Every row's quantity at the right, its item number in the middle.
    let rights: Vec<&str> = texts
        .iter()
        .filter(|t| t.2 == "end")
        .map(|t| t.0.as_str())
        .collect();
    assert_eq!(rights, ["QTD", "1", "2"], "{texts:?}");
    let middles: Vec<f64> = texts
        .iter()
        .filter(|t| t.2 == "middle")
        .map(|t| t.1[0])
        .collect();
    assert_eq!(middles.len(), 3, "{texts:?}");
    assert!(
        middles
            .iter()
            .all(|m| (m - (x[0] + x[1]) / 2.0).abs() < 1e-9)
    );
    // The long header wraps within its 40 mm, its accents kept, and its
    // row grows; the rows are taller than they were.
    let pieces: Vec<&str> = texts
        .iter()
        .filter(|t| (t.1[0] - (x[4] + 1.5)).abs() < 1e-9)
        .map(|t| t.0.as_str())
        .collect();
    assert!(pieces.len() > 1, "{texts:?}");
    assert_eq!(pieces.join(" "), "DESCRIÇÃO DA PEÇA COMPLETA E ACABAMENTO");
    assert!(texts.iter().any(|t| t.0 == "Fornecedor"));
    let grid = &annotation(&doc, list)["grid"];
    let high = |g: &Value| g["top"].as_f64().unwrap() - g["bottom"].as_f64().unwrap();
    assert!(high(grid) >= 5.0 + 4.0 + 2.0 * 8.0 - 1e-9, "{grid}");
    assert!(high(grid) > high(&default_rows));
    // The other columns as wide as their texts still.
    assert!((width_of(&doc, list, "name") - auto_name).abs() < 1e-9);

    // The columns in another order (the description first, the Vendor
    // before the name): each keeps its own formatting; the sort and the
    // numbers stay with the column keys.
    command(
        &mut doc,
        edit(
            list,
            json!({"columns": ["description", "item", "quantity", "Vendor", "name"]}),
        ),
    );
    let entry = annotation(&doc, list);
    assert_eq!(entry["label"], "1 Pin x1; 2 Plate x2", "{entry}");
    assert!((width_of(&doc, list, "description") - 40.0).abs() < 1e-9);
    let x = borders(&doc, list);
    let texts = table_texts(&doc, list);
    let qtd = texts.iter().find(|t| t.0 == "QTD").unwrap();
    assert_eq!(qtd.2, "end");
    assert!(qtd.1[0] < x[3] && qtd.1[0] > x[3] - 2.0, "{qtd:?} {x:?}");
    // The last column dragged wider: its right border, one step.
    let name = width_of(&doc, list, "name");
    command(
        &mut doc,
        edit(
            list,
            json!({"column_formats": {"name": {"width": name + 12.0}}}),
        ),
    );
    assert!((width_of(&doc, list, "name") - (name + 12.0)).abs() < 1e-9);
    command(&mut doc, json!({"cmd": "undo"}));
    assert!((width_of(&doc, list, "name") - name).abs() < 1e-9);
    assert!(annotation(&doc, list)["table"]["column_formats"]["name"].is_null());
    command(&mut doc, json!({"cmd": "redo"}));
    assert!((width_of(&doc, list, "name") - (name + 12.0)).abs() < 1e-9);

    // Too narrow, too low, not a header: refused in words, nothing changed.
    let narrow = refused(
        &mut doc,
        edit(list, json!({"column_formats": {"item": {"width": 2}}})),
    );
    assert!(narrow.contains("too narrow for its text"), "{narrow}");
    let low = refused(&mut doc, edit(list, json!({"row_height": 2})));
    assert!(low.contains("too low for its text"), "{low}");
    let negative = refused(
        &mut doc,
        edit(list, json!({"column_formats": {"item": {"width": -5}}})),
    );
    assert!(negative.contains("a column's width"), "{negative}");
    assert_eq!(annotation(&doc, list)["table"]["row_height"], 8.0);

    // Cleared: the header and the width back to the column's own; Auto
    // rows.
    command(
        &mut doc,
        edit(
            list,
            json!({"column_formats": {"quantity": {"header": "", "align": "left"},
                                      "name": null},
                   "row_height": null}),
        ),
    );
    let entry = annotation(&doc, list);
    assert!(
        entry["table"]["column_formats"]["quantity"].is_null(),
        "{entry}"
    );
    assert!(entry["table"]["row_height"].is_null());
    assert!(table_texts(&doc, list).iter().any(|t| t.0 == "QTY"));
    command(&mut doc, json!({"cmd": "undo"}));

    // Saved and read again: as it was; unset fields not written.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    let kept = &file["drawings"][0]["sheets"][0]["views"][0]["annotations"][0]["table"];
    assert_eq!(kept["row_height"], 8.0, "{kept}");
    assert_eq!(
        kept["column_formats"]["description"]["width"], 40.0,
        "{kept}"
    );
    assert!(kept["column_formats"]["item"].get("width").is_none());
    let loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);

    // The exported files write what the sheet shows.
    let dir = mitcad_model::testing::unique_temp_dir("table-format-4704");
    let svg = dir.join("bom.svg");
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": svg.to_string_lossy()}),
    );
    let text = std::fs::read_to_string(&svg).unwrap();
    for shown in ["QTD", "DESCRIÇÃO DA", "Fornecedor"] {
        assert!(text.contains(shown), "{shown}: {text}");
    }
    assert!(text.contains("text-anchor=\"end\"") && text.contains("text-anchor=\"middle\""));
    let dxf = dir.join("bom.dxf");
    command(
        &mut doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": dxf.to_string_lossy()}),
    );
    let text = String::from_utf8_lossy(&std::fs::read(&dxf).unwrap()).into_owned();
    assert!(
        text.contains("QTD") && text.contains("Fornecedor"),
        "{text}"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hole_tables_take_the_same_formatting_and_refuse_columns_they_cannot_show() {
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
               "at": [250, 270],
               "table": {"column_formats": {"size": {"width": 25, "align": "center",
                                                     "header": "Ø"}}}}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert!((width_of(&doc, table, "size") - 25.0).abs() < 1e-9);
    let texts = table_texts(&doc, table);
    let size = texts.iter().find(|t| t.0 == "Ø").unwrap();
    assert_eq!(size.2, "middle", "{texts:?}");
    let wrong = refused(
        &mut doc,
        edit(
            table,
            json!({"column_formats": {"Vendor": {"align": "right"}}}),
        ),
    );
    assert!(wrong.contains("cannot show"), "{wrong}");
}
