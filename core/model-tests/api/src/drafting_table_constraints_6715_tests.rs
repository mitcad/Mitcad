// SPDX-License-Identifier: MIT
//! Dimensional constraints of 2D drafting whose expressions read a table of
//! the design, without a parameter between, follow a changed cell
//! (mitcad#6715): in the undo step of the table's edit or of its CSV import;
//! an edit of a table they do not read works none of them out again.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

/// What drives the first line's length.
const EXPRESSION: &str = "INDEX(Sizes.Value; 1)";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// `set_table` of a table of one length, in its column `Value`.
fn table(name: &str, mm: f64) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": "Value", "unit": "mm"}], "rows": [[mm]]}})
}

/// A drawing of two lines: the first as long as the table Sizes says
/// (30 mm), the second half as long as the first. No parameter reads the
/// table, and nothing the table Spare. The lines' handles.
fn design() -> (Document<MockKernel>, [Value; 2]) {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, table("Sizes", 30.0));
    command(&mut doc, table("Spare", 1.0));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    let r = command(
        &mut doc,
        json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]},
            {"type": "LINE", "start": [0, 20], "end": [10, 20]}
        ]}),
    );
    let lines = [r["handles"][0].clone(), r["handles"][1].clone()];
    for (line, expression) in lines.iter().zip([EXPRESSION, "d1 / 2"]) {
        command(
            &mut doc,
            json!({"cmd": "drafting_add_constraint", "drawing": "D1", "kind": "aligned",
                   "refs": [{"entity": line}], "expression": expression}),
        );
    }
    (doc, lines)
}

/// The lengths of the drawing's lines, by their handles.
fn lengths(doc: &Document<MockKernel>, lines: &[Value; 2]) -> [f64; 2] {
    let r = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    lines.each_ref().map(|handle| {
        let line = r["entities"]
            .as_array()
            .unwrap()
            .iter()
            .find(|e| e["handle"] == *handle)
            .unwrap_or_else(|| panic!("no {handle} in {r}"));
        let along =
            |i: usize| line["end"][i].as_f64().unwrap() - line["start"][i].as_f64().unwrap();
        along(0).hypot(along(1))
    })
}

/// The values the drawing's dimensional constraints have, in their order.
fn values(doc: &Document<MockKernel>) -> Vec<f64> {
    query(
        doc,
        json!({"query": "drafting_constraints", "drawing": "D1"}),
    )["constraints"]
        .as_array()
        .unwrap()
        .iter()
        .map(|c| c["dimensional"]["value"].as_f64().unwrap())
        .collect()
}

/// The first line is `length` long, the second half of it.
fn assert_lengths(doc: &Document<MockKernel>, lines: &[Value; 2], length: f64) {
    let near = |a: f64, b: f64| (a - b).abs() < 1e-6;
    let drawn = lengths(doc, lines);
    assert!(
        near(drawn[0], length) && near(drawn[1], length / 2.0),
        "{drawn:?}, not {length}"
    );
    let values = values(doc);
    assert!(
        values.len() == 2 && near(values[0], length) && near(values[1], length / 2.0),
        "{values:?}, not {length}"
    );
}

#[test]
fn dimensional_constraints_follow_a_changed_cell() {
    let (mut doc, lines) = design();
    assert_lengths(&doc, &lines, 30.0);
    let before = doc.to_json();
    let depth = doc.undo_depth();

    // The cell changed: both lines in the step of the table's edit.
    let answer = command(&mut doc, table("Sizes", 50.0));
    assert_eq!(answer["changed"], json!([]), "{answer}");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.undo_label(), Some("Edit Table Sizes"));
    assert_lengths(&doc, &lines, 50.0);

    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(doc.to_json(), before);
    assert_lengths(&doc, &lines, 30.0);
    command(&mut doc, json!({"cmd": "redo"}));
    assert_lengths(&doc, &lines, 50.0);

    // The same by an import of the table's CSV.
    command(
        &mut doc,
        json!({"cmd": "import_table_csv", "name": "Sizes", "csv": "Value [mm]\n40\n"}),
    );
    assert_eq!(doc.undo_depth(), depth + 2);
    assert_eq!(doc.undo_label(), Some("Import Table Sizes"));
    assert_lengths(&doc, &lines, 40.0);
}

/// Gives the constraint of [`EXPRESSION`] another stored value in a saved
/// design; how many it found.
fn store_value(saved: &mut Value, value: f64) -> usize {
    match saved {
        Value::Object(map) => {
            let here =
                map.get("expression").is_some_and(|e| e == EXPRESSION) && map.contains_key("value");
            if here {
                map.insert("value".to_owned(), json!(value));
            }
            usize::from(here)
                + map
                    .values_mut()
                    .map(|v| store_value(v, value))
                    .sum::<usize>()
        }
        Value::Array(items) => items.iter_mut().map(|v| store_value(v, value)).sum(),
        _ => 0,
    }
}

#[test]
fn a_cell_of_another_table_works_no_constraint_out_again() {
    let (doc, lines) = design();
    // A design whose drawing kept an old size (saved before drawings
    // followed tables): working the constraint out would change its value.
    let mut saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    assert_eq!(store_value(&mut saved, 77.0), 1);
    let mut doc = Document::from_json(&saved.to_string(), MockKernel::default()).unwrap();
    doc.recompute();
    assert_eq!(values(&doc)[0], 77.0);

    let recomputes = doc.recompute_count();
    command(&mut doc, table("Spare", 5.0));
    assert_eq!(doc.undo_label(), Some("Edit Table Spare"));
    assert_eq!(doc.recompute_count(), recomputes);
    assert_eq!(values(&doc)[0], 77.0);

    // An edit of the one it reads does.
    command(&mut doc, table("Sizes", 50.0));
    assert_lengths(&doc, &lines, 50.0);
}
