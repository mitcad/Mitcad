// SPDX-License-Identifier: MIT
//! A linked design's Manufacturing Method (mitcad#7292) on the mock kernel:
//! the method chosen in a part's design goes with it into the assembly that
//! links it, one chosen there stays with the part's beside it, and a change
//! saved in the part comes with Update Link.

use std::path::Path;

use serde_json::{Value, json};

use mitcad_model::ids::ComponentUid;
use mitcad_model::testing::MockKernel;
use mitcad_model::{ComponentMethod, Document, ManufacturingMethod};
use mitcad_model_api::DocumentApi;

const SET: &str = "Bill of Materials";
const KEY: &str = "Manufacturing Method";

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap_or(Value::Null)
}

fn write_part(path: &Path, method: &str) {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 10, "width": 10, "height": 10, "operation": "new_body"}},
            {"cmd": "set_property", "owner": "C0", "set": SET, "key": KEY, "value": method},
        ]),
    );
    std::fs::write(path, doc.to_json()).unwrap();
}

#[test]
fn a_linked_component_is_made_as_its_design_says() {
    let dir = mitcad_model::testing::unique_temp_dir("7292-linked-method");
    let part = dir.join("part.mitcad");
    write_part(&part, "Milling");
    let base = dir.to_string_lossy().into_owned();
    let mut doc = Document::new(MockKernel::default());
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": "part.mitcad", "base": base,
               "name": "Part", "link": true}),
    );
    let linked: ComponentUid = answer["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(
        doc.manufacturing_method(linked, None),
        ComponentMethod::Chosen(ManufacturingMethod::Milling)
    );
    // Chosen here: it stays, the part's own beside it.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": linked.to_string(), "set": SET, "key": KEY,
               "value": "3D Printing"}),
    );
    assert_eq!(
        doc.manufacturing_method(linked, None).method(),
        Some(ManufacturingMethod::Printing)
    );
    let levels: Value = serde_json::from_str(
        &doc.query(&json!({"query": "property_sets", "component": linked.to_string()}).to_string())
            .unwrap(),
    )
    .unwrap();
    let shown = levels["levels"][0]["sets"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|s| s["properties"].as_array().unwrap().clone())
        .find(|p| p["key"] == KEY)
        .unwrap();
    assert_eq!(shown["source_value"], "Milling", "{shown}");
    doc.undo();

    // Changed in the part: Update Link takes it.
    write_part(&part, "Injection Molding");
    command(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(), "base": base}),
    );
    assert_eq!(
        doc.manufacturing_method(linked, None).method(),
        Some(ManufacturingMethod::Molding)
    );
}
