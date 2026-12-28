// SPDX-License-Identifier: MIT
//! The zone an inspection table's Fiducial column names is the one the
//! sheet's frame marks (mitcad#7074), on the mock kernel: by ASME Y14.1 on
//! ANSI B and by ISO 5457 on A3, beside the letter and the number drawn
//! there; it follows Zones switched on and off and the sheet's size, also
//! from a table on another sheet; an ISO sheet without zones is as before.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";
/// Where the fiducials are: up on the left, and down on the right.
const PLACES: [[f64; 2]; 2] = [[85.0, 220.0], [400.0, 20.0]];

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

/// A sheet of D1 as it is drawn.
fn sheet(doc: &Document<MockKernel>, index: usize) -> Value {
    query(
        doc,
        json!({"query": "drawing", "drawing": "D1", "sheet": index}),
    )["sheets"][index]
        .clone()
}

/// Zones in Edit Title Block, on or off.
fn zones(doc: &mut Document<MockKernel>, index: usize, on: bool) {
    let block = sheet(doc, index)["title_block_layout"].clone();
    command(
        doc,
        json!({"cmd": "edit_drawing_title_block", "drawing": "D1", "sheet": index,
               "title_block": block, "zones": on}),
    );
    assert_eq!(sheet(doc, index)["template"]["zones"], on);
}

/// D1 with a sheet in this template.
fn drawing(template: Value) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "template": template},
        ]),
    );
    doc
}

/// A text of the first sheet as inspection item 1, its fiducials on the
/// sheet `on` and the inspection table on the first.
fn inspect(doc: &mut Document<MockKernel>, on: usize) {
    let text = command(
        doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0, "type": "text",
               "at": [40, 60], "text": "BREAK SHARP EDGES"}),
    )["annotation"]
        .clone();
    command(
        doc,
        json!({"cmd": "add_inspection_balloons", "drawing": "D1", "annotations": [text]}),
    );
    for at in PLACES {
        command(
            doc,
            json!({"cmd": "add_fiducial", "drawing": "D1", "sheet": on, "item": 1, "at": at}),
        );
    }
    command(
        doc,
        json!({"cmd": "add_inspection_table", "drawing": "D1", "sheet": 0, "at": [150, 200]}),
    );
}

/// Item 1's cell of the table's Fiducial column.
fn cell(doc: &Document<MockKernel>) -> String {
    let first = sheet(doc, 0);
    let table = first["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["type"] == "inspection_table")
        .unwrap_or_else(|| panic!("no table: {first}"));
    let column = table["columns"]
        .as_array()
        .unwrap()
        .iter()
        .position(|c| c == "fiducial")
        .unwrap();
    table["cells"][0][column].as_str().unwrap().to_owned()
}

/// The letter and the number drawn along the frame nearest to a place.
fn marks_beside(sheet: &Value, at: [f64; 2]) -> String {
    let marks: Vec<(String, [f64; 2])> = sheet["groups"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|g| g["class"] == "zones")
        .flat_map(|g| g["items"].as_array().unwrap())
        .filter_map(|i| {
            let place = [i["at"][0].as_f64()?, i["at"][1].as_f64()?];
            Some((i["text"].as_str()?.to_owned(), place))
        })
        .collect();
    let nearest = |numbers: bool, axis: usize| {
        marks
            .iter()
            .filter(|(name, _)| name.starts_with(|c: char| c.is_ascii_digit()) == numbers)
            .min_by(|(_, a), (_, b)| {
                (a[axis] - at[axis])
                    .abs()
                    .total_cmp(&(b[axis] - at[axis]).abs())
            })
            .map(|(name, _)| name.clone())
            .unwrap_or_else(|| panic!("no marks: {sheet}"))
    };
    format!("{}{}", nearest(false, 1), nearest(true, 0))
}

/// What the column says on a sheet of this template with Zones on: the
/// names standing on the frame beside the fiducials, and these.
fn named_as_marked(template: &str, expected: [&str; 2]) {
    let mut doc = drawing(json!(template));
    inspect(&mut doc, 0);
    zones(&mut doc, 0, true);
    let drawn = sheet(&doc, 0);
    assert_eq!(PLACES.map(|at| marks_beside(&drawn, at)), expected);
    let [first, second] = expected;
    assert_eq!(cell(&doc), format!("Sheet1 {first}, Sheet1 {second}"));
}

#[test]
fn on_an_ansi_b_sheet_the_column_names_the_field_marked_beside_the_fiducial() {
    named_as_marked("ansi", ["B4", "A1"]);
}

#[test]
fn on_an_iso_a3_sheet_the_column_names_the_field_marked_beside_the_fiducial() {
    named_as_marked("iso", ["B2", "F8"]);
}

#[test]
fn the_column_follows_the_sheets_size_with_and_without_zones() {
    let mut doc = drawing(json!("iso"));
    inspect(&mut doc, 0);
    // An ISO sheet without zones: ISO 5457's fields, as before.
    assert_eq!(cell(&doc), "Sheet1 B2, Sheet1 F8");
    for on in [false, true] {
        zones(&mut doc, 0, on);
        for (size, expected) in [
            ("A2", "Sheet1 D2, Sheet1 H9"),
            ("ANSI_B", "Sheet1 B4, Sheet1 A1"),
            ("A3", "Sheet1 B2, Sheet1 F8"),
        ] {
            command(
                &mut doc,
                json!({"cmd": "edit_drawing_sheet", "drawing": "D1", "sheet": 0, "size": size}),
            );
            assert_eq!(cell(&doc), expected, "{size}, zones {on}");
        }
    }
}

#[test]
fn zones_switched_on_and_off_on_another_sheet_update_the_column() {
    // The frame of this template leaves no room for the first field: its
    // marks count from the next one.
    let templates = query(
        &drawing(json!("iso")),
        json!({"query": "drawing_templates"}),
    );
    let mut wide = templates["templates"]
        .as_array()
        .unwrap()
        .iter()
        .find(|t| t["choice"] == "iso")
        .unwrap_or_else(|| panic!("no ISO template: {templates}"))
        .clone();
    wide.as_object_mut().unwrap().remove("choice");
    wide["margins"] = json!([70, 10, 10, 10]);

    let mut doc = drawing(json!("iso"));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_sheet", "drawing": "D1", "size": "A3", "template": wide}),
    );
    inspect(&mut doc, 1);
    let whole = "Sheet2 B2, Sheet2 F8";
    assert_eq!(cell(&doc), whole);
    zones(&mut doc, 1, true);
    let drawn = sheet(&doc, 1);
    assert_eq!(PLACES.map(|at| marks_beside(&drawn, at)), ["B1", "F7"]);
    assert_eq!(cell(&doc), "Sheet2 B1, Sheet2 F7");
    zones(&mut doc, 1, false);
    assert_eq!(cell(&doc), whole);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(cell(&doc), "Sheet2 B1, Sheet2 F7");
}
