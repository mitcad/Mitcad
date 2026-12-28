// SPDX-License-Identifier: MIT
//! Inspection balloons, fiducials, inspection tables and the PDF's fields
//! (mitcad#6963, cloud report #2494) on the mock kernel: three dimensions
//! (±0.05, H7 and one without a tolerance) and a text on two sheets
//! numbered 1 to 4; the table's rows, its fiducials' sheet and zone, its
//! typed cells that stay with their items however it is sorted; what an
//! edited tolerance, a changed model and a deleted dimension do to it;
//! Renumber; its format in the sheet's template and its dock; the form of
//! the exported PDF, and the files without inspection items as before.

use mitcad_dxf::Geometry;
use serde_json::{Value, json};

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

fn drawing(doc: &Document<MockKernel>, sheet: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": sheet}),
    )
}

/// A sheet as it is drawn.
fn sheet(doc: &Document<MockKernel>, index: usize) -> Value {
    drawing(doc, index)["sheets"][index].clone()
}

fn entry(doc: &Document<MockKernel>, on: usize, id: u64) -> Value {
    sheet(doc, on)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id} on sheet {on}"))
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

fn point(value: &Value) -> [f64; 2] {
    [value[0].as_f64().unwrap(), value[1].as_f64().unwrap()]
}

/// The middle of an annotation's box.
fn middle(entry: &Value) -> [f64; 2] {
    let (a, b) = (point(&entry["box"][0]), point(&entry["box"][1]));
    [(a[0] + b[0]) / 2.0, (a[1] + b[1]) / 2.0]
}

fn near(a: [f64; 2], b: [f64; 2]) -> bool {
    (a[0] - b[0]).abs() < 1e-6 && (a[1] - b[1]).abs() < 1e-6
}

/// The ids of a sheet's annotations of a type.
fn of_type(doc: &Document<MockKernel>, on: usize, kind: &str) -> Vec<u64> {
    sheet(doc, on)["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|a| a["type"] == kind)
        .map(|a| a["id"].as_u64().unwrap())
        .collect()
}

/// The table's column of this key, top down.
fn column(table: &Value, key: &str) -> Vec<String> {
    let at = table["columns"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c == key)
        .unwrap_or_else(|| panic!("no column {key}: {}", table["columns"]));
    table["cells"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row[at].as_str().unwrap().to_owned())
        .collect()
}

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

/// The two upright sides of the block's front, `width` apart, as the
/// kernel lists them.
fn set_sides(doc: &Document<MockKernel>, names: &[String], width: f64) {
    let mut curves = doc.kernel().edge_curves.borrow_mut();
    for (name, x) in names.iter().zip([0.0, width]) {
        curves.insert(
            name.clone(),
            CurveGeometry::Line {
                start: [x, 0.0, 0.0],
                end: [x, 0.0, 20.0],
            },
        );
    }
}

fn block(width: f64) -> Value {
    json!({"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
           "extent": {"type": "distance", "distance": width}, "operation": "new_body"})
}

/// The annotations of [`two_sheets`].
struct Made {
    names: Vec<String>,
    /// 12.5 ±0.05 and 12.5 H7 on the first sheet, 12.5 and a text on the
    /// second.
    annotations: [u64; 4],
}

/// A block 12.5 mm wide and a drawing of two A3 sheets: its front view (1)
/// with a dimension of its width ±0.05 and one H7 on the first; another
/// front view (2) with the width without a tolerance, and a text, on the
/// second.
fn two_sheets() -> (Document<MockKernel>, Made) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 12.5, "height": 30},
            {"cmd": "add_feature", "def": block(20.0)},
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
    assert_eq!(names.len(), 2);
    set_sides(&doc, &names, 12.5);
    command(
        &mut doc,
        json!([
            {"cmd": "add_drawing", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "front",
             "at": [100, 120], "scale": "1:1"},
            {"cmd": "add_drawing_sheet", "drawing": "D1", "size": "A3"},
            {"cmd": "add_drawing_view", "drawing": "D1", "sheet": 1, "type": "base",
             "direction": "front", "at": [200, 150], "scale": "1:1"},
        ]),
    );
    let mut dimension = |view: u32, at: [f64; 2], tolerance: Value| {
        let mut c = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": view,
            "type": "linear", "at": at,
            "picks": [{"body": "F2.b0", "edge": names[0]}, {"body": "F2.b0", "edge": names[1]}]});
        if !tolerance.is_null() {
            c["tolerance"] = tolerance;
        }
        command(&mut doc, c)["annotation"].as_u64().unwrap()
    };
    let first = dimension(
        1,
        [100.0, 160.0],
        json!({"type": "symmetric", "value": 0.05}),
    );
    let second = dimension(1, [100.0, 80.0], json!({"type": "fit", "code": "H7"}));
    let third = dimension(2, [200.0, 190.0], Value::Null);
    let text = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 1, "type": "text",
               "at": [40, 60], "text": "BREAK SHARP EDGES"}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (
        doc,
        Made {
            names,
            annotations: [first, second, third, text],
        },
    )
}

/// [`two_sheets`] with inspection balloons 1 to 4 in the order of its
/// annotations, a fiducial of item 2 on the second sheet and the table on
/// the first: the balloons, the fiducial and the table.
fn inspected() -> (Document<MockKernel>, Made, Vec<u64>, u64, u64) {
    let (mut doc, made) = two_sheets();
    let added = command(
        &mut doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": made.annotations}),
    );
    let balloons: Vec<u64> = added["balloons"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["annotation"].as_u64().unwrap())
        .collect();
    let fiducial = command(
        &mut doc,
        json!({"cmd": "add_fiducial", "drawing": "D1", "sheet": 1, "item": 2, "at": [100, 200]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let table = command(
        &mut doc,
        json!({"cmd": "add_inspection_table", "drawing": "D1", "sheet": 0, "at": [150, 280]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    (doc, made, balloons, fiducial, table)
}

#[test]
fn dimensions_and_a_text_on_two_sheets_are_numbered_and_listed() {
    let (mut doc, made, balloons, fiducial, table) = inspected();
    assert_eq!(
        undo_label(&doc),
        format!("Add inspection table {table} to Drawing1")
    );
    // The items 1 to 4 over both sheets, each number in its balloon.
    let items = drawing(&doc, 0)["inspection"].clone();
    let of = |key: &str| -> Vec<u64> {
        items
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i[key].as_u64().unwrap())
            .collect()
    };
    assert_eq!(of("item"), [1, 2, 3, 4]);
    assert_eq!(of("of"), made.annotations);
    assert_eq!(of("sheet"), [0, 0, 1, 1]);
    for (i, (id, on)) in balloons.iter().zip([0, 0, 1, 1]).enumerate() {
        let balloon = entry(&doc, on, *id);
        assert_eq!(balloon["type"], "inspection_balloon");
        assert_eq!(balloon["label"], (i + 1).to_string());
        assert_eq!(balloon["broken"], false, "{balloon}");
        assert!(balloon["view"].is_null());
    }
    // The table: every item with its value and tolerance, the hand-filled
    // cells blank, the fiducial's sheet and zone in its row.
    let laid = entry(&doc, 0, table);
    assert_eq!(laid["type"], "inspection_table");
    assert_eq!(laid["shown_title"], "INSPECTION TABLE");
    assert_eq!(column(&laid, "item"), ["1", "2", "3", "4"]);
    assert_eq!(
        column(&laid, "dimension"),
        ["12.5", "12.5", "12.5", "BREAK SHARP EDGES"]
    );
    assert_eq!(column(&laid, "tolerance"), ["±0.05", "H7", "", ""]);
    let second = sheet(&doc, 1)["name"].as_str().unwrap().to_owned();
    assert_eq!(
        column(&laid, "fiducial"),
        ["", &format!("{second} B2"), "", ""]
    );
    for blank in ["name", "inspected_value", "inspection_date", "inspector"] {
        assert!(column(&laid, blank).iter().all(String::is_empty), "{blank}");
    }
    let mark = entry(&doc, 1, fiducial);
    assert_eq!(
        (&mark["type"], &mark["item"]),
        (&json!("fiducial"), &json!(2))
    );
    // The sign-off row's labels, and the default headers.
    let texts: Vec<String> = sheet(&doc, 0)["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "inspection-table")
        .flat_map(|g| g["items"].as_array().unwrap().clone())
        .filter_map(|i| i["text"].as_str().map(str::to_owned))
        .collect();
    for wanted in [
        "Item Number",
        "Inspected Value",
        "Inspection Date",
        "Inspector",
        "Serial Number",
        "Purchase Order",
        "Company Name",
        "Signatory",
        "Date-Time",
        "Signature",
    ] {
        assert!(texts.iter().any(|t| t == wanted), "{wanted}: {texts:?}");
    }

    // A balloon follows its dimension when it moves.
    let before = middle(&entry(&doc, 0, balloons[0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": made.annotations[0], "move": [0, 15]}),
    );
    let after = middle(&entry(&doc, 0, balloons[0]));
    assert!(
        near([before[0], before[1] + 15.0], after),
        "{before:?} {after:?}"
    );
    // One that has a balloon keeps it: alone it is refused.
    let twice = refused(
        &mut doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1",
               "annotations": [made.annotations[1]]}),
    );
    assert!(
        twice.contains("already has its inspection balloon"),
        "{twice}"
    );
    let own = refused(
        &mut doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": [balloons[0]]}),
    );
    assert!(own.contains("not another inspection item"), "{own}");

    // Kept in the design file and read back.
    let saved = doc.to_json();
    let reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(reopened.to_json(), saved);

    // Each step undone alone.
    for _ in 0..3 {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    assert_eq!(undo_label(&doc), "Add 4 inspection balloons to Drawing1");
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(drawing(&doc, 0)["inspection"], json!([]));
}

#[test]
fn the_table_follows_the_tolerance_the_model_and_a_deleted_dimension() {
    let (mut doc, made, balloons, fiducial, table) = inspected();
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1",
               "annotation": made.annotations[0],
               "tolerance": {"type": "deviations", "upper": 0.1, "lower": -0.05}}),
    );
    let laid = entry(&doc, 0, table);
    assert_eq!(column(&laid, "tolerance")[0], "+0.10/-0.05");
    // The model 14 mm wide: every dimension of it, on both sheets.
    set_sides(&doc, &made.names, 14.0);
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": "F2", "def": block(25.0)}),
    );
    let laid = entry(&doc, 0, table);
    assert_eq!(column(&laid, "dimension")[..3], ["14", "14", "14"]);

    // The second dimension deleted: its balloon stays, broken, and so does
    // its row, without a value.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1",
               "annotation": made.annotations[1]}),
    );
    let balloon = entry(&doc, 0, balloons[1]);
    assert_eq!(balloon["broken"], true, "{balloon}");
    assert_eq!(balloon["level"], "warning");
    let laid = entry(&doc, 0, table);
    assert_eq!(column(&laid, "item"), ["1", "2", "3", "4"]);
    assert_eq!(column(&laid, "dimension")[1], "?");
    let broken: Vec<bool> = laid["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|i| i["broken"].as_bool().unwrap())
        .collect();
    assert_eq!(broken, [false, true, false, false]);
    assert!(laid["warning"].is_string(), "{laid}");

    // Renumber closes the gap in one undo step; the fiducial goes with the
    // item it showed.
    let done = command(
        &mut doc,
        json!({"cmd": "renumber_inspection_balloons", "drawing": "D1"}),
    );
    assert_eq!(done["renumbered"], 2);
    assert_eq!(done["removed"], json!([balloons[1], fiducial]));
    assert_eq!(undo_label(&doc), "Renumber Inspection Balloons of Drawing1");
    let laid = entry(&doc, 0, table);
    assert_eq!(column(&laid, "item"), ["1", "2", "3"]);
    assert_eq!(
        column(&laid, "dimension"),
        ["14", "14", "BREAK SHARP EDGES"]
    );
    assert_eq!(entry(&doc, 1, balloons[3])["label"], "3");
    // Nothing left to close: no undo step.
    let again = command(
        &mut doc,
        json!({"cmd": "renumber_inspection_balloons", "drawing": "D1"}),
    );
    assert_eq!(again["renumbered"], 0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(column(&entry(&doc, 0, table), "item"), ["1", "2", "3", "4"]);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(entry(&doc, 0, balloons[1])["broken"], false);
}

#[test]
fn typed_cells_stay_with_their_items_and_the_tables_own_columns() {
    let (mut doc, _, balloons, _, table) = inspected();
    command(
        &mut doc,
        json!([
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
             "inspection": {"own_columns": ["Gauge"]}},
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[0],
             "inspection": {"cells": {"name": "Shaft", "own:Gauge": "Caliper"}}},
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[2],
             "inspection": {"cells": {"name": "Bore", "tolerance": "ISO 2768-m"}}},
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
             "table": {"sort": "name", "descending": true}},
        ]),
    );
    let laid = entry(&doc, 0, table);
    assert_eq!(column(&laid, "name")[..2], ["Shaft", "Bore"]);
    assert_eq!(column(&laid, "item")[..2], ["1", "3"]);
    assert_eq!(column(&laid, "own:Gauge")[..2], ["Caliper", ""]);
    assert_eq!(column(&laid, "tolerance")[..2], ["±0.05", "ISO 2768-m"]);
    // Where each typed cell lies, for typing in it on the sheet: a
    // dimension's own value takes none.
    let typed = laid["typed_cells"].as_array().unwrap().clone();
    let has = |item: u64, column: &str| {
        typed
            .iter()
            .any(|c| c["item"] == item && c["column"] == column && c["box"].is_array())
    };
    assert!(has(1, "name") && has(1, "own:Gauge") && has(3, "tolerance") && has(4, "dimension"));
    assert!(!has(1, "dimension") && !has(1, "tolerance") && !has(1, "inspector"));
    let own = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[0],
               "inspection": {"cells": {"dimension": "13"}}}),
    );
    assert!(own.contains("writes this cell itself"), "{own}");
    refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[0],
               "inspection": {"cells": {"inspector": "MK"}}}),
    );
    // What only another annotation has is refused, not passed over.
    let foreign = refused(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[0],
               "pitch_circle": true}),
    );
    assert!(foreign.contains("its typed cells"), "{foreign}");

    // The column taken away and back: its texts are the items'.
    for names in [json!([]), json!(["Gauge"])] {
        command(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
                   "inspection": {"own_columns": names}}),
        );
    }
    assert_eq!(
        column(&entry(&doc, 0, table), "own:Gauge")[..2],
        ["Caliper", ""]
    );

    // Only the columns asked for, without the sign-off row.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
               "table": {"columns": ["item", "dimension"], "sort": null, "descending": false},
               "inspection": {"sign_off": false}}),
    );
    let laid = entry(&doc, 0, table);
    assert_eq!(laid["columns"], json!(["item", "dimension"]));
    assert_eq!(laid["sign_off"], false);
    assert_eq!(column(&laid, "item"), ["1", "2", "3", "4"]);
}

#[test]
fn a_fiducial_moves_with_its_view_and_goes_with_its_item_or_its_view() {
    let (mut doc, _, balloons, _, table) = inspected();
    let on_view = command(
        &mut doc,
        json!({"cmd": "add_fiducial", "drawing": "D1", "sheet": 1, "item": 1, "at": [230, 150],
               "view": 2}),
    )["annotation"]
        .as_u64()
        .unwrap();
    assert!(near(point(&entry(&doc, 1, on_view)["at"]), [230.0, 150.0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_view", "drawing": "D1", "view": 2, "move": [20, 10]}),
    );
    assert!(near(point(&entry(&doc, 1, on_view)["at"]), [250.0, 160.0]));
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": on_view,
               "move": [-50, 0]}),
    );
    assert!(near(point(&entry(&doc, 1, on_view)["at"]), [200.0, 160.0]));
    let none = refused(
        &mut doc,
        json!({"cmd": "add_fiducial", "drawing": "D1", "item": 9, "at": [10, 10]}),
    );
    assert!(none.contains("there is no such item"), "{none}");

    // Its item's balloon deleted, both go in one step.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_annotation", "drawing": "D1", "annotation": balloons[0]}),
    );
    assert_eq!(of_type(&doc, 1, "fiducial").len(), 1);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(of_type(&doc, 1, "fiducial").len(), 2);
    // The view deleted: the fiducial on it goes, the sheet's own stays, and
    // the item on the view's dimension is broken.
    command(
        &mut doc,
        json!({"cmd": "delete_drawing_view", "drawing": "D1", "view": 2}),
    );
    assert_eq!(of_type(&doc, 1, "fiducial").len(), 1);
    assert_eq!(entry(&doc, 1, balloons[2])["broken"], true);
    assert_eq!(column(&entry(&doc, 0, table), "dimension")[2], "?");

    // A duplicated sheet starts without inspection items: each number is
    // one item's.
    command(&mut doc, json!({"cmd": "undo"}));
    command(
        &mut doc,
        json!({"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0}),
    );
    assert!(of_type(&doc, 1, "inspection_balloon").is_empty());
    assert_eq!(of_type(&doc, 0, "inspection_balloon").len(), 2);
}

#[test]
fn an_inspection_tables_format_is_kept_in_the_template_and_it_docks() {
    let (mut doc, _, _, _, table) = inspected();
    command(
        &mut doc,
        json!([
            {"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "template": "iso"},
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
             "table": {"title": "REPORT", "columns": ["item", "dimension", "own:Gauge"],
                       "column_formats": {"item": {"header": "No.", "width": 15}},
                       "dock": {"outline": "frame", "at": "upper_right"}},
             "inspection": {"own_columns": ["Gauge"], "sign_off": false}},
            {"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": table},
        ]),
    );
    let laid = entry(&doc, 0, table);
    // Flush in the frame's corner, inside the sheet.
    let corner = point(&laid["table_box"][1]);
    assert!(
        corner[0] < 420.0 && corner[1] < 297.0 && corner[0] > 380.0,
        "{corner:?}"
    );
    let second = command(
        &mut doc,
        json!({"cmd": "add_inspection_table", "drawing": "D1", "sheet": 0, "at": [60, 280]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let new = entry(&doc, 0, second);
    for key in ["columns", "own_columns", "sign_off", "shown_title"] {
        assert_eq!(new[key], laid[key], "{key}");
    }
    assert_eq!(
        new["table"]["column_formats"],
        laid["table"]["column_formats"]
    );

    // One placed before takes it back in one step.
    command(
        &mut doc,
        json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": second,
               "table": {"title": null, "columns": []}, "inspection": {"sign_off": true}}),
    );
    command(
        &mut doc,
        json!({"cmd": "apply_drawing_table_format", "drawing": "D1", "annotation": second}),
    );
    let again = entry(&doc, 0, second);
    for key in ["columns", "own_columns", "sign_off", "shown_title"] {
        assert_eq!(again[key], laid[key], "{key}");
    }
    assert_eq!(
        undo_label(&doc),
        format!("Apply template format to Inspection Table {second} of Drawing1")
    );
}

/// The drawing exported to this name in `dir`, with these options.
fn exported(
    doc: &mut Document<MockKernel>,
    dir: &std::path::Path,
    name: &str,
    options: Value,
) -> Vec<u8> {
    let path = dir.join(name);
    let mut c = json!({"cmd": "export_drawing", "drawing": "D1", "title": "Report",
                       "path": path.to_string_lossy()});
    for (key, value) in options.as_object().unwrap() {
        c[key] = value.clone();
    }
    command(doc, c);
    std::fs::read(path).unwrap()
}

/// How often `what` is in a file.
fn count(bytes: &[u8], what: &str) -> usize {
    bytes
        .windows(what.len())
        .filter(|w| *w == what.as_bytes())
        .count()
}

#[test]
fn the_exported_pdf_has_the_blank_cells_and_the_sign_off_row_as_fields() {
    let (mut doc, _, balloons, _, table) = inspected();
    command(
        &mut doc,
        json!([
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
             "inspection": {"own_columns": ["Gauge"]}},
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[0],
             "inspection": {"cells": {"own:Gauge": "Caliper"}}},
        ]),
    );
    let dir = own_folder("inspection-export");
    let pdf = exported(&mut doc, &dir, "form.pdf", json!({}));
    // Three columns of four rows, the three blank cells of the table's own,
    // five sign-off cells and the signature.
    assert_eq!(count(&pdf, "/AcroForm"), 1);
    assert_eq!(count(&pdf, "/FT /Tx"), 3 * 4 + 3 + 5);
    assert_eq!(count(&pdf, "/FT /Sig"), 1);
    assert_eq!(count(&pdf, "/T (Item 1 Inspected Value)"), 1);
    assert_eq!(count(&pdf, "/T (Item 1 Gauge)"), 0);
    assert_eq!(count(&pdf, "/T (Item 2 Gauge)"), 1);
    assert_eq!(count(&pdf, "/T (Purchase Order)"), 1);

    // Off: a plain PDF that draws the same.
    let plain = exported(
        &mut doc,
        &dir,
        "plain.pdf",
        json!({"fillable_fields": false}),
    );
    for what in ["/AcroForm", "/Annots", "/Widget"] {
        assert_eq!(count(&plain, what), 0, "{what}");
    }
    assert_eq!(count(&plain, "(Purchase Order)"), 1);
    // The other files draw the balloons, the table and its labels.
    let svg = exported(&mut doc, &dir, "sheet.svg", json!({}));
    for what in ["inspection-balloon", "inspection-table", "Purchase Order"] {
        assert!(count(&svg, what) > 0, "{what}");
    }
    // In Auto their lines and texts are on the pens' layers and TEXT as
    // every annotation's; only one of a color of its own has layers of its
    // category's name.
    let texts = |drawing: &mitcad_dxf::Drawing, layer: &str| -> Vec<String> {
        drawing
            .entities
            .iter()
            .filter(|e| e.layer == layer)
            .filter_map(|e| match &e.geometry {
                Geometry::Text(t) => Some(t.content.clone()),
                _ => None,
            })
            .collect()
    };
    let read = |doc: &mut Document<MockKernel>, name: &str| {
        let dxf = exported(doc, &dir, &format!("{name}.dxf"), json!({}));
        let dwg = exported(doc, &dir, &format!("{name}.dwg"), json!({}));
        [
            mitcad_dxf::read(&dxf).unwrap(),
            mitcad_dwg::flat::drawing(&mitcad_dwg::read(&dwg).unwrap()),
        ]
    };
    let auto = read(&mut doc, "auto");
    for drawing in &auto {
        let drawn = texts(drawing, "TEXT");
        for what in ["Purchase Order", "Caliper"] {
            assert!(drawn.iter().any(|t| t == what), "{what}: {drawn:?}");
        }
        assert!(
            !drawing
                .layers
                .iter()
                .any(|l| l.name.starts_with("INSPECTION_")),
            "{:?}",
            drawing.layers
        );
    }
    command(
        &mut doc,
        json!([
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": balloons[0],
             "color": "red"},
            {"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": table,
             "color": "blue"},
        ]),
    );
    for (drawing, before) in read(&mut doc, "colored").iter().zip(&auto) {
        // The balloon's number in its hexagon on its leader, and the
        // table's labels and typed cell.
        assert_eq!(texts(drawing, "INSPECTION_BALLOON_RED_TEXT"), ["1"]);
        let lines = drawing
            .entities
            .iter()
            .filter(|e| e.layer == "INSPECTION_BALLOON_RED_THIN")
            .count();
        assert_eq!(lines, 6 + 1, "a hexagon and its leader");
        let drawn = texts(drawing, "INSPECTION_TABLE_BLUE_TEXT");
        for what in ["Purchase Order", "Caliper"] {
            assert!(drawn.iter().any(|t| t == what), "{what}: {drawn:?}");
        }
        assert_eq!(drawing.entities.len(), before.entities.len());
    }
}

#[test]
fn a_drawing_without_inspection_items_is_as_before() {
    let (mut doc, made) = two_sheets();
    let dir = own_folder("inspection-none");
    let before = exported(&mut doc, &dir, "before.pdf", json!({}));
    let file = doc.to_json();
    assert!(!file.contains("inspection"), "nothing written for none");
    for what in ["/AcroForm", "/Annots"] {
        assert_eq!(count(&before, what), 0, "{what}");
    }
    let svg = exported(&mut doc, &dir, "before.svg", json!({}));
    // Made and undone, the drawing and its files are the same.
    command(
        &mut doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": made.annotations}),
    );
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), file);
    assert_eq!(exported(&mut doc, &dir, "after.svg", json!({})), svg);

    // A Bill of Materials, its balloon and Add Missing Balloons do the same
    // with inspection balloons beside them as without.
    let list = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [250, 280]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let balloon = command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
               "at": [140, 150], "picks": [{"body": "F2.b0", "edge": made.names[0]}]}),
    )["annotation"]
        .as_u64()
        .unwrap();
    let labels =
        |doc: &Document<MockKernel>| [list, balloon].map(|id| entry(doc, 0, id)["label"].clone());
    let missing = |doc: &mut Document<MockKernel>| {
        doc.command(
            &json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
                    "add_missing_balloons": true})
            .to_string(),
        )
        .map(|_| of_type(doc, 0, "balloon").len())
        .map_err(|e| e.to_string())
    };
    let without = labels(&doc);
    let state = doc.to_json();
    let added = missing(&mut doc);
    if added.is_ok() && doc.to_json() != state {
        command(&mut doc, json!({"cmd": "undo"}));
    }
    command(
        &mut doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1",
               "annotations": [made.annotations[1], list, balloon]}),
    );
    assert_eq!(of_type(&doc, 0, "inspection_balloon").len(), 3);
    assert_eq!(of_type(&doc, 0, "balloon"), [balloon]);
    assert_eq!(labels(&doc), without);
    assert_eq!(missing(&mut doc), added);
    assert_eq!(of_type(&doc, 0, "inspection_balloon").len(), 3);
}
