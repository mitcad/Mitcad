// SPDX-License-Identifier: MIT
//! A drafting drawing's dimensional constraint whose expression looks its
//! value up in a table of the design that nothing else reads (mitcad#6720):
//! it follows the table's and the column's rename and an edited cell, each
//! in the edit's own undo step, and keeps the table from being deleted and
//! its column from being left out.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was not refused: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// The table `name`: a column of lengths `column` with `first` in its first
/// row, and the column Wide that nothing reads.
fn sizes(name: &str, column: &str, first: f64) -> Value {
    json!({"cmd": "set_table", "name": name, "table": {
        "columns": [{"name": column, "unit": "mm"}, {"name": "Wide", "unit": "mm"}],
        "rows": [[first, 5], [45, 6]]}})
}

/// The table Sizes without the column `without`.
fn sizes_without(without: &str) -> Value {
    let (left, cell) = if without == "Long" {
        ("Wide", 5)
    } else {
        ("Long", 30)
    };
    json!({"cmd": "set_table", "name": "Sizes", "table": {
        "columns": [{"name": left, "unit": "mm"}], "rows": [[cell]]}})
}

/// A line in the drawing as long as the first cell of Sizes.Long.
fn sized_line(doc: &mut Document<MockKernel>, drawing: &str) {
    let r = command(
        doc,
        json!({"cmd": "drafting_add", "drawing": drawing, "entities": [
            {"type": "LINE", "start": [0, 0], "end": [10, 0]}]}),
    );
    let line = r["handles"][0].clone();
    command(
        doc,
        json!({"cmd": "drafting_add_constraint", "drawing": drawing, "kind": "aligned",
               "refs": [{"entity": line}], "expression": "INDEX(Sizes.Long; 1)"}),
    );
}

/// A design with the table Sizes, which only a dimensional constraint of
/// its drawing D1 reads.
fn drawing_with_table() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(&mut doc, sizes("Sizes", "Long", 30.0));
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    sized_line(&mut doc, "D1");
    doc
}

/// The constraint's expression, and the length its line has.
fn state(doc: &Document<MockKernel>) -> (String, f64) {
    let listed = query(
        doc,
        json!({"query": "drafting_constraints", "drawing": "D1"}),
    );
    let expression = listed["constraints"][0]["dimensional"]["expression"]
        .as_str()
        .unwrap_or_else(|| panic!("no expression: {listed}"))
        .to_owned();
    let r = query(
        doc,
        json!({"query": "drafting_query", "drawing": "D1",
               "window": [[-1000, -1000], [1000, 1000]], "crossing": true}),
    );
    let line = &r["entities"][0];
    let at = |end: &str, i: usize| {
        line[end][i]
            .as_f64()
            .unwrap_or_else(|| panic!("no {end}: {r}"))
    };
    let length = (at("end", 0) - at("start", 0)).hypot(at("end", 1) - at("start", 1));
    (expression, length)
}

fn assert_state(doc: &Document<MockKernel>, expression: &str, length: f64) {
    let (found, long) = state(doc);
    assert_eq!(found, expression);
    assert!((long - length).abs() < 1e-6, "{long}, not {length}");
}

fn undo_label(doc: &Document<MockKernel>) -> Value {
    query(doc, json!({"query": "document"}))["undo"].clone()
}

#[test]
fn a_constraint_follows_its_table_renamed_and_edited() {
    let mut doc = drawing_with_table();
    assert_state(&doc, "INDEX(Sizes.Long; 1)", 30.0);

    command(
        &mut doc,
        json!({"cmd": "rename_table", "name": "Sizes", "new_name": "Parts"}),
    );
    assert_eq!(undo_label(&doc), "Rename Table Sizes to Parts");
    assert_state(&doc, "INDEX(Parts.Long; 1)", 30.0);
    command(
        &mut doc,
        json!({"cmd": "rename_table_column", "table": "Parts", "name": "Long",
               "new_name": "Reach"}),
    );
    assert_eq!(undo_label(&doc), "Rename Column Parts.Long to Reach");
    assert_state(&doc, "INDEX(Parts.Reach; 1)", 30.0);
    // A column it does not read changes nothing in it.
    command(
        &mut doc,
        json!({"cmd": "rename_table_column", "table": "Parts", "name": "Wide",
               "new_name": "Broad"}),
    );
    assert_state(&doc, "INDEX(Parts.Reach; 1)", 30.0);
    command(&mut doc, json!({"cmd": "undo"}));

    // The cell changed: no parameter reads it, the drawing follows.
    let r = command(&mut doc, sizes("Parts", "Reach", 42.0));
    assert_eq!(r["changed"], json!([]), "{r}");
    assert_state(&doc, "INDEX(Parts.Reach; 1)", 42.0);

    // Each step undone: the old size, then the old names.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_state(&doc, "INDEX(Parts.Reach; 1)", 30.0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_state(&doc, "INDEX(Parts.Long; 1)", 30.0);
    command(&mut doc, json!({"cmd": "undo"}));
    assert_state(&doc, "INDEX(Sizes.Long; 1)", 30.0);
    // The old table is the one it reads again.
    command(&mut doc, sizes("Sizes", "Long", 36.0));
    assert_state(&doc, "INDEX(Sizes.Long; 1)", 36.0);
}

#[test]
fn a_table_or_column_only_a_constraint_reads_stays() {
    let mut doc = drawing_with_table();
    let user = "a dimensional constraint of the drawing Drawing1";
    let before = doc.to_json();
    assert_eq!(
        refused(&mut doc, json!({"cmd": "delete_table", "name": "Sizes"})),
        format!("table Sizes is used by {user}")
    );
    assert_eq!(
        refused(&mut doc, sizes_without("Long")),
        format!("column Sizes.Long is used by {user}")
    );
    assert_eq!(doc.to_json(), before);

    // A component's drawing of the same name is told apart by its component.
    let (bracket, _) = doc
        .create_component(Some("Bracket"), Transform::IDENTITY, false)
        .unwrap();
    let added = command(
        &mut doc,
        json!({"cmd": "add_drawing", "component": bracket.to_string(), "size": "A3"}),
    );
    let second = added["uid"]
        .as_str()
        .or_else(|| added["drawing"].as_str())
        .unwrap_or_else(|| panic!("no drawing id: {added}"))
        .to_owned();
    sized_line(&mut doc, &second);
    assert_eq!(
        refused(&mut doc, json!({"cmd": "delete_table", "name": "Sizes"})),
        format!("table Sizes is used by {user}, {user} in Bracket")
    );

    // The column nothing reads can go, and the table once nothing reads it.
    command(&mut doc, sizes_without("Wide"));
    for drawing in ["D1", second.as_str()] {
        command(
            &mut doc,
            json!({"cmd": "drafting_edit_constraint", "drawing": drawing,
                   "constraint": "d1", "expression": "30"}),
        );
    }
    command(&mut doc, json!({"cmd": "delete_table", "name": "Sizes"}));
    assert_eq!(undo_label(&doc), "Delete Table Sizes");
}
