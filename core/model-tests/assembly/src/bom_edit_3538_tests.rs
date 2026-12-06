// SPDX-License-Identifier: MIT
//! Editing the Bill of Materials (mitcad#3538) with the mock kernel: each
//! row of the `parts_list` query names the owner whose Property Sets its
//! cells set (a component's, shared by its occurrences, or a body's that
//! is listed on its own) and where each editable cell is set; values set
//! there show in the row, are one undo step and are kept in the file; a
//! typed property refuses a value of another type; a row that combines
//! several owners names none; values worked out stay read-only. A body
//! listed on its own has its own Part number, in its Property Sets, its row
//! and a drawing's parts list.

use mitcad_model::Document;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let answer = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

/// A 10 x 10 x `length` block of the active component: its body.
fn block(doc: &mut Document<MockKernel>, length: f64) -> String {
    command(
        doc,
        json!({"cmd": "add_feature", "def": {
            "type": "box", "plane": {"type": "origin", "plane": "xy"},
            "corner": [0, 0], "length": length, "width": 10, "height": 10,
            "operation": "new_body"
        }}),
    )["uid"]
        .as_str()
        .unwrap()
        .to_owned()
        + ".b0"
}

/// A new component `name` with blocks of these lengths, placed once in
/// the root: its component, its occurrence and its bodies.
fn component(
    doc: &mut Document<MockKernel>,
    name: &str,
    lengths: &[f64],
) -> (String, String, Vec<String>) {
    let made = command(doc, json!({"cmd": "create_component", "name": name}));
    let bodies = lengths.iter().map(|l| block(doc, *l)).collect();
    command(doc, json!({"cmd": "activate_component", "component": "C0"}));
    (
        made["component"].as_str().unwrap().to_owned(),
        made["occurrence"].as_str().unwrap().to_owned(),
        bodies,
    )
}

/// The design: Bracket (one block) placed twice, Frame (two blocks, each
/// a row of its own) and a block of the root's own.
struct Design {
    doc: Document<MockKernel>,
    bracket: String,
    frame: Vec<String>,
    root_body: String,
}

fn design() -> Design {
    let mut doc = Document::new(MockKernel::default());
    let (bracket, occurrence, _) = component(&mut doc, "Bracket", &[10.0]);
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": occurrence}),
    );
    let (_, _, frame) = component(&mut doc, "Frame", &[20.0, 30.0]);
    let root_body = block(&mut doc, 40.0);
    Design {
        doc,
        bracket,
        frame,
        root_body,
    }
}

fn rows(doc: &Document<MockKernel>, keys: &[&str]) -> Vec<Value> {
    query(doc, json!({"query": "parts_list", "properties": keys}))["rows"]
        .as_array()
        .unwrap()
        .clone()
}

/// The row whose owner is `owner`.
fn row_of(doc: &Document<MockKernel>, keys: &[&str], owner: &str) -> Value {
    rows(doc, keys)
        .into_iter()
        .find(|r| r["owner"] == owner)
        .unwrap_or_else(|| panic!("no row of {owner}: {:?}", rows(doc, keys)))
}

/// Sets a row's cell where its `edit` says: `cell` is `part_number`,
/// `supplier` or a property column's key.
fn set_cell(
    doc: &mut Document<MockKernel>,
    row: &Value,
    cell: &str,
    value: &str,
) -> Result<(), String> {
    let edit = &row["edit"];
    let target = match cell {
        "part_number" | "supplier" => &edit[cell],
        key => &edit["properties"][key],
    };
    assert!(target.is_object(), "{cell} of {row} cannot be set");
    let command = json!({"cmd": "set_property", "owner": row["owner"], "set": target["set"],
                         "key": target["key"], "value": value});
    doc.command(&command.to_string())
        .map(|_| ())
        .map_err(|e| e.to_string())
}

const KEYS: [&str; 4] = ["Mark", "Mass", "Library", "Revision"];

#[test]
fn rows_name_their_owner_and_where_each_cell_is_set() {
    let Design {
        mut doc,
        bracket,
        frame,
        root_body,
    } = design();
    // The component, placed twice: one row of its own owner.
    let row = row_of(&doc, &KEYS, &bracket);
    assert_eq!(row["quantity"], 2, "{row}");
    assert_eq!(
        row["edit"]["part_number"],
        json!({"set": "Identity", "key": "Part number"})
    );
    assert_eq!(
        row["edit"]["supplier"],
        json!({"set": "Identity", "key": "Supplier"})
    );
    assert_eq!(
        row["edit"]["properties"]["Mark"],
        json!({"set": "Identity", "key": "Mark"})
    );
    // Worked out or a library's: read-only.
    assert!(row["edit"]["properties"]["Mass"].is_null(), "{row}");
    assert!(row["edit"]["properties"]["Library"].is_null(), "{row}");
    // Each body listed on its own is its own owner; the root's too.
    for body in frame.iter().chain([&root_body]) {
        let row = row_of(&doc, &KEYS, body);
        assert_eq!(row["body"], body.as_str(), "{row}");
        assert!(row["edit"]["part_number"].is_object(), "{row}");
    }

    // Set from the list: the occurrences share the value.
    set_cell(&mut doc, &row, "part_number", "BR-100").unwrap();
    set_cell(&mut doc, &row, "supplier", "Shop A").unwrap();
    set_cell(&mut doc, &row, "Mark", "M-1").unwrap();
    let row = row_of(&doc, &KEYS, &bracket);
    assert_eq!(row["part_number"], "BR-100");
    assert_eq!(row["supplier"], "Shop A");
    assert_eq!(row["properties"]["Mark"], "M-1");
    assert_eq!(row["quantity"], 2);
    // A Mark of another owner goes to the set the design keeps Marks in.
    let first = row_of(&doc, &KEYS, &frame[0]);
    assert_eq!(
        first["edit"]["properties"]["Mark"],
        json!({"set": "Identity", "key": "Mark"})
    );

    // A body's own number: its row, its Property Sets' standing row.
    let level = |doc: &Document<MockKernel>, body: &str| {
        query(doc, json!({"query": "property_sets", "body": body}))["levels"][0].clone()
    };
    let part_number = |level: &Value| {
        level["sets"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|s| s["properties"].as_array().unwrap().clone())
            .find(|p| p["key"] == "Part number")
    };
    let standing = part_number(&level(&doc, &frame[0])).expect("a standing Part number");
    assert_eq!(standing["standing"], true, "{standing}");
    set_cell(&mut doc, &first, "part_number", "FR-1").unwrap();
    assert_eq!(row_of(&doc, &KEYS, &frame[0])["part_number"], "FR-1");
    assert_eq!(row_of(&doc, &KEYS, &frame[1])["part_number"], "");
    assert_eq!(
        part_number(&level(&doc, &frame[0])).unwrap()["text"],
        "FR-1"
    );

    // A typed property refuses a value of another type.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": bracket, "set": "Identity",
               "key": "Revision", "type": "integer", "value": 3}),
    );
    let row = row_of(&doc, &KEYS, &bracket);
    assert_eq!(
        row["edit"]["properties"]["Revision"],
        json!({"set": "Identity", "key": "Revision"})
    );
    assert!(set_cell(&mut doc, &row, "Revision", "three").is_err());
    set_cell(&mut doc, &row, "Revision", "4").unwrap();
    assert_eq!(row_of(&doc, &KEYS, &bracket)["properties"]["Revision"], "4");

    // One undo step each.
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(row_of(&doc, &KEYS, &bracket)["properties"]["Revision"], "3");

    // Kept in the file.
    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    reopened.recompute();
    let row = row_of(&reopened, &KEYS, &bracket);
    assert_eq!(row["part_number"], "BR-100");
    assert_eq!(row["supplier"], "Shop A");
    assert_eq!(row_of(&reopened, &KEYS, &frame[0])["part_number"], "FR-1");

    // The structured view names the same owners.
    let structured = query(
        &doc,
        json!({"query": "parts_list", "view": "structured", "properties": KEYS}),
    );
    let row = structured["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["owner"] == bracket.as_str())
        .unwrap_or_else(|| panic!("{structured}"))
        .clone();
    assert_eq!(row["part_number"], "BR-100");
    assert!(row["edit"]["part_number"].is_object());
    let root_row = structured["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["owner"] == root_body.as_str())
        .unwrap_or_else(|| panic!("{structured}"))
        .clone();
    assert_eq!(root_row["part_number"], "");
}

#[test]
fn a_row_of_several_owners_names_none() {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    component(&mut doc, "First", &[10.0]);
    component(&mut doc, "Second", &[10.0]);
    let grouped = query(
        &doc,
        json!({"query": "parts_list", "group_identical": true}),
    );
    let row = &grouped["rows"][0];
    assert_eq!(row["quantity"], 2, "{grouped}");
    assert_eq!(row["owners"], 2, "{row}");
    assert!(row.get("owner").is_none(), "{row}");
    assert!(row.get("edit").is_none(), "{row}");
    // Shown separately, each is set on its own.
    let separate = query(&doc, json!({"query": "parts_list"}));
    assert!(
        separate["rows"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["owner"].is_string() && r["edit"].is_object()),
        "{separate}"
    );
}

#[test]
fn a_drawing_lists_a_root_bodys_own_number() {
    let Design {
        mut doc, root_body, ..
    } = design();
    command(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    command(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    command(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280], "table": {"columns": ["item", "name", "part_number"]}}),
    );
    let texts = |doc: &Document<MockKernel>| -> Vec<String> {
        query(doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0]["groups"]
            .as_array()
            .unwrap()
            .iter()
            .flat_map(|g| g["items"].as_array().unwrap().clone())
            .filter_map(|i| i["text"].as_str().map(str::to_owned))
            .collect()
    };
    assert!(!texts(&doc).iter().any(|t| t == "RB-7"));
    let row = row_of(&doc, &[], &root_body);
    set_cell(&mut doc, &row, "part_number", "RB-7").unwrap();
    assert!(texts(&doc).iter().any(|t| t == "RB-7"), "{:?}", texts(&doc));
    assert_eq!(row_of(&doc, &[], &root_body)["part_number"], "RB-7");
}
