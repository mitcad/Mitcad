// SPDX-License-Identifier: MIT
//! A table of the design's parameters on a drawing's sheet (mitcad#8220), on
//! the mock kernel: which parameters its Rows list, how it follows their
//! values and names, and that the exports, a saved design, a duplicated sheet
//! and the sheet's template keep it.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

fn command(doc: &mut Doc, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

/// The entry of the annotation `id` on the drawing's sheet `sheet`.
fn entry(doc: &Doc, sheet: usize, id: &Value) -> Value {
    let query = json!({"query": "drawing", "drawing": "D1", "sheet": sheet});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    answer["sheets"][sheet]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["id"] == *id)
        .cloned()
        .unwrap_or_else(|| panic!("no annotation {id}: {answer}"))
}

/// The cells of the table `id` on the first sheet, a row each.
fn cells(doc: &Doc, id: &Value) -> Value {
    entry(doc, 0, id)["cells"].clone()
}

/// The names of its rows.
fn names(doc: &Doc, id: &Value) -> Vec<String> {
    cells(doc, id)
        .as_array()
        .unwrap()
        .iter()
        .map(|row| row[0].as_str().unwrap().to_owned())
        .collect()
}

fn add_table(doc: &mut Doc, more: Value) -> Value {
    let mut add = json!({"cmd": "add_drawing_annotation", "drawing": "D1", "sheet": 0,
                         "type": "parameter_table", "at": [20, 250]});
    for (key, value) in more.as_object().unwrap() {
        add[key] = value.clone();
    }
    command(doc, add)["annotation"].clone()
}

fn edit(doc: &mut Doc, id: &Value, key: &str, value: Value) {
    let mut edit = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id});
    edit[key] = value;
    command(doc, edit);
}

/// The reporter's case: a plate `length` long whose length, material text
/// and thickness are user parameters, the model's own parameters (`d1`, …)
/// beside them, and a drawing.
fn plate() -> Doc {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_parameter", "name": "length", "expression": "120 mm", "comment": "overall"},
            {"cmd": "add_parameter", "name": "material", "expression": "'S235'"},
            {"cmd": "add_parameter", "name": "Height", "expression": "length / 4"},
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude",
              "profiles": [{"sketch": "F1", "region": "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}"}],
              "extent": {"type": "distance", "distance": 20}, "operation": "new_body"}},
            {"cmd": "add_drawing", "size": "A3", "template": "iso"},
        ]),
    );
    doc
}

fn exported(doc: &mut Doc, dir: &std::path::Path, file: &str) -> Vec<u8> {
    let path = dir.join(file);
    command(
        doc,
        json!({"cmd": "export_drawing", "drawing": "D1", "path": path.to_string_lossy()}),
    );
    std::fs::read(&path).unwrap()
}

fn has(bytes: &[u8], needle: &str) -> bool {
    bytes
        .windows(needle.len())
        .any(|part| part == needle.as_bytes())
}

#[test]
fn a_table_lists_the_chosen_kind_of_parameters_and_follows_them() {
    let mut doc = plate();
    let id = add_table(&mut doc, json!({}));
    // User Parameters, the default: by name, with values and comments.
    let shown = entry(&doc, 0, &id);
    assert_eq!(shown["type"], "parameter_table");
    assert_eq!(shown["columns"], json!(["name", "value", "comment"]));
    assert_eq!(shown["shown_title"], "PARAMETERS");
    assert_eq!(
        shown["cells"],
        json!([
            ["Height", "30 mm", ""],
            ["length", "120 mm", "overall"],
            ["material", "S235", ""]
        ])
    );
    // All Parameters: the model's own too.
    edit(&mut doc, &id, "parameter_table", json!({"rows": "all"}));
    let all = names(&doc, &id);
    assert!(all.contains(&"d1".to_owned()) && all.len() > 3, "{all:?}");
    // Published, by the key the ticket's Favorites has too.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Height", "favorite": true}),
    );
    edit(
        &mut doc,
        &id,
        "parameter_table",
        json!({"rows": "favorites"}),
    );
    assert_eq!(names(&doc, &id), ["Height"]);
    assert_eq!(entry(&doc, 0, &id)["parameter_table"]["rows"], "published");
    // Chosen: exactly the two named.
    edit(
        &mut doc,
        &id,
        "parameter_table",
        json!({"rows": "chosen", "parameters": ["material", "length"]}),
    );
    assert_eq!(names(&doc, &id), ["length", "material"]);

    // A new value, and a chosen parameter renamed.
    command(
        &mut doc,
        json!([
            {"cmd": "set_parameter", "name": "length", "expression": "150 mm"},
            {"cmd": "rename_parameter", "name": "material", "new_name": "grade"},
        ]),
    );
    let now = json!([["grade", "S235", ""], ["length", "150 mm", "overall"]]);
    assert_eq!(cells(&doc, &id), now);

    // In the files as on the sheet.
    let exe = std::env::current_exe().expect("the test program's path");
    let dir = exe
        .parent()
        .expect("the test program's folder")
        .join("test-folders")
        .join(format!("parameter-table-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for file in ["table.pdf", "table.dxf", "table.svg"] {
        let bytes = exported(&mut doc, &dir, file);
        for word in ["PARAMETERS", "grade", "S235", "150 mm", "overall"] {
            assert!(has(&bytes, word), "{file}: {word}");
        }
        assert!(!has(&bytes, "37.5 mm"), "{file}: a parameter not chosen");
    }
    std::fs::remove_dir_all(&dir).ok();

    // Saved and read back; a deleted parameter drops out.
    let mut doc = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(cells(&doc, &id), now);
    command(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "grade"}),
    );
    assert_eq!(names(&doc, &id), ["length"]);
}

#[test]
fn its_settings_go_with_a_duplicated_sheet_and_the_sheets_template() {
    let mut doc = plate();
    let id = add_table(
        &mut doc,
        json!({"parameter_table": {"parameters": ["length", "Height"]},
               "table": {"columns": ["value", "name", "expression"], "sort": "value",
                         "descending": true, "title": ""}}),
    );
    // Names alone are the rows; sorted by the values' sizes, not their texts.
    let shown = entry(&doc, 0, &id);
    assert_eq!(shown["shown_title"], "");
    assert_eq!(
        shown["cells"],
        json!([
            ["120 mm", "length", "120 mm"],
            ["30 mm", "Height", "length / 4"]
        ])
    );
    // A copy on another sheet lists the same and follows a rename too.
    command(
        &mut doc,
        json!([
            {"cmd": "duplicate_drawing_sheet", "drawing": "D1", "sheet": 0},
            {"cmd": "rename_parameter", "name": "Height", "new_name": "rise"},
        ]),
    );
    let query = json!({"query": "drawing", "drawing": "D1", "sheet": 1});
    let answer: Value = serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap();
    let copy = answer["sheets"][1]["annotations"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["type"] == "parameter_table")
        .unwrap_or_else(|| panic!("no copy: {answer}"));
    assert_eq!(
        copy["cells"],
        json!([
            ["120 mm", "length", "120 mm"],
            ["30 mm", "rise", "length / 4"]
        ])
    );

    // The template keeps its look; which parameters it lists is each table's.
    command(
        &mut doc,
        json!({"cmd": "save_drawing_table_format", "drawing": "D1", "annotation": id}),
    );
    let next = add_table(&mut doc, json!({}));
    assert_eq!(
        cells(&doc, &next),
        json!([
            ["S235", "material", "'S235'"],
            ["120 mm", "length", "120 mm"],
            ["30 mm", "rise", "length / 4"]
        ])
    );

    // What a table cannot list or show is refused, and nothing changes.
    let before = doc.to_json();
    for wrong in [
        json!({"parameter_table": {"parameters": ["width"]}}),
        json!({"table": {"columns": ["name", "quantity"]}}),
    ] {
        let mut edit = json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": id});
        for (key, value) in wrong.as_object().unwrap() {
            edit[key] = value.clone();
        }
        assert!(doc.command(&edit.to_string()).is_err(), "{edit}");
    }
    assert_eq!(doc.to_json(), before);
}
