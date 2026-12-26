// SPDX-License-Identifier: MIT
//! A DXF file's 2D content as a drawing (mitcad#4736): `drafting_import_dxf`
//! reads a small synthetic ASCII DXF into a new drawing whose model space
//! holds it, in the file's unit, one undo step, what it does not read yet
//! counted; saved and opened again the same.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

use crate::drafting_dxf_groups::dxf;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// An inch drawing: a line, a circle, a polyline with an arc, a text and an
/// OLE frame (not read yet; a hatch is read since mitcad#4746).
fn plate() -> String {
    dxf("0|SECTION|2|HEADER|9|$INSUNITS|70|1|0|ENDSEC
         0|SECTION|2|TABLES|0|TABLE|2|LAYER
         0|LAYER|5|10|2|Outline|70|0|62|7|6|Continuous
         0|ENDTAB|0|ENDSEC
         0|SECTION|2|ENTITIES
         0|LINE|5|20|8|Outline|10|0|20|0|11|4|21|0
         0|CIRCLE|5|21|8|Outline|10|2|20|1|40|0.25
         0|LWPOLYLINE|5|22|8|Outline|90|3|70|0
         10|4|20|0|42|1
         10|4|20|2
         10|0|20|2
         0|TEXT|5|23|8|0|10|0.5|20|2.5|40|0.125|1|PLATE
         0|OLE2FRAME|5|24|8|0
         0|ENDSEC|0|EOF")
}

/// The model space's entity types, in draw order.
fn types(doc: &Document<MockKernel>, drawing: &str) -> Vec<String> {
    query(
        doc,
        json!({"query": "drafting_query", "drawing": drawing,
               "window": [[-100, -100], [100, 100]], "crossing": true}),
    )["entities"]
        .as_array()
        .unwrap()
        .iter()
        .map(|e| e["type"].as_str().unwrap().to_owned())
        .collect()
}

#[test]
fn a_dxf_file_becomes_a_drawing_whose_model_space_holds_it() {
    let dir = unique_temp_dir("drafting-dxf-4736");
    let path = dir.join("plate.dxf");
    std::fs::write(&path, plate()).unwrap();
    let mut doc = Document::new(MockKernel::default());

    let imported = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(imported["drawing"], "D1", "{imported}");
    assert_eq!(imported["name"], "plate", "{imported}");
    assert_eq!(imported["entities"], 4, "{imported}");
    assert_eq!(imported["not_read"]["OLE2FRAME"], 1, "{imported}");
    assert_eq!(imported["defects"], json!([]), "{imported}");
    // The file's unit is the drawing's; lengths as the file has them.
    assert_eq!(imported["units"]["unit"], "inches", "{imported}");
    let undo = query(&doc, json!({"query": "document"}))["undo"].clone();
    assert_eq!(undo, "Add plate");

    assert_eq!(types(&doc, "D1"), ["LINE", "CIRCLE", "LWPOLYLINE", "TEXT"]);
    let drawing = query(&doc, json!({"query": "drawing", "drawing": "D1"}));
    assert_eq!(drawing["sheets"].as_array().unwrap().len(), 1, "{drawing}");
    assert_eq!(drawing["drafting_units"]["unit"], "inches");
    // The paper space has none of it.
    let paper = query(
        &doc,
        json!({"query": "drafting_query", "drawing": "D1", "sheet": 0,
               "window": [[-1000, -1000], [1000, 1000]]}),
    );
    assert_eq!(paper["entities"], json!([]), "{paper}");
    // A circle as the file has it, in inches.
    let circle = query(
        &doc,
        json!({"query": "drafting_pick", "drawing": "D1", "at": [2.25, 1.0], "tolerance": 0.01}),
    );
    assert_eq!(circle["entity"]["type"], "CIRCLE", "{circle}");
    assert_eq!(circle["entity"]["radius"], 0.25, "{circle}");
    // Its layer by its table entry's handle, as the file has it.
    assert_eq!(circle["entity"]["layer"], "10", "{circle}");

    // Saved and opened again the same.
    let saved = doc.to_json();
    let opened = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(opened.to_json(), saved);
    assert_eq!(types(&opened, "D1"), types(&doc, "D1"));

    // A second import of a file of that name gets the next free name; one
    // undo takes it back.
    let again = command(
        &mut doc,
        json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}),
    );
    assert_eq!(again["drawing"], "D2", "{again}");
    assert_ne!(again["name"], "plate", "{again}");
    command(&mut doc, json!({"cmd": "undo"}));
    let drawings = query(&doc, json!({"query": "drawings"}));
    assert_eq!(drawings.as_array().map_or(0, Vec::len), 1, "{drawings}");
}

#[test]
fn a_file_that_is_no_dxf_is_refused_in_words() {
    let dir = unique_temp_dir("drafting-dxf-4736-refused");
    let path = dir.join("notes.dxf");
    std::fs::write(&path, "just some text\n").unwrap();
    let mut doc = Document::new(MockKernel::default());
    let before = query(&doc, json!({"query": "document"}))["undo"].clone();
    let error = doc
        .command(&json!({"cmd": "drafting_import_dxf", "path": path.to_str().unwrap()}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("invalid group code"), "{error}");
    assert_eq!(
        query(&doc, json!({"query": "document"}))["undo"],
        before,
        "nothing added"
    );
    assert_eq!(query(&doc, json!({"query": "drawings"})), json!([]));
}
