// SPDX-License-Identifier: MIT
//! A component's own Supplier over its library's (mitcad#3538): the Bill
//! of Materials lists the component's own Supplier when it has one, the
//! library's otherwise; the read-only `Library/Supplier` row keeps the
//! library's, and the row's cells say where the own value is set.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::file::MemoryStore;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap_or(Value::Null)
}

/// A 40 x 30 x 5 plate.
fn plate() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!([
            {"cmd": "sketch.create"},
            {"cmd": "sketch.add_rectangle", "sketch": "F1", "corner": [0, 0], "width": 40, "height": 30},
            {"cmd": "add_feature", "def": {"type": "extrude", "profiles": [{"sketch": "F1", "region": R}],
              "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}},
        ]),
    );
    doc
}

/// The library in memory: the plate, from the supplier Plate Works.
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-plates".to_owned(),
            url: "https://example.org/plates.git".to_owned(),
            library_name: "Test plates".to_owned(),
            component: request.component.clone(),
            authors: vec!["Plate makers".to_owned()],
            path: "plates/plate.mitcad".to_owned(),
            name: "Plate".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Plate 40 x 30".to_owned(),
            supplier: Some("Plate Works".to_owned()),
            part_number: Some("PW-40".to_owned()),
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn listed(doc: &Document<MockKernel>, component: &str) -> Value {
    query(
        doc,
        json!({"query": "parts_list", "properties": ["Library/Supplier", "Library"]}),
    )["rows"]
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["component"] == component)
        .unwrap_or_else(|| panic!("{component} is not listed"))
        .clone()
}

/// The text of the component's property `set`/`key` in Property Sets.
fn shown(doc: &Document<MockKernel>, component: &str, set: &str, key: &str) -> Option<String> {
    let levels = query(
        doc,
        json!({"query": "property_sets", "component": component}),
    );
    levels["levels"][0]["sets"]
        .as_array()?
        .iter()
        .find(|s| s["name"] == set)?["properties"]
        .as_array()?
        .iter()
        .find(|p| p["key"] == key)
        .and_then(|p| p["text"].as_str().map(str::to_owned))
}

#[test]
fn a_components_own_supplier_comes_before_its_librarys() {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: plate().to_json(),
    })));
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": {"id": "test-plates",
               "url": "https://example.org/plates.git", "rev": V1, "component": "plate"}}),
    );
    let plate = answer["component"].as_str().unwrap().to_owned();
    let row = listed(&doc, &plate);
    assert_eq!(row["supplier"], "Plate Works", "{row}");
    assert_eq!(row["part_number"], "PW-40", "{row}");
    assert_eq!(row["owner"], plate.as_str());
    assert_eq!(
        row["edit"]["supplier"],
        json!({"set": "Identity", "key": "Supplier"})
    );
    // The library's data stays read-only.
    assert!(
        row["edit"]["properties"]["Library/Supplier"].is_null(),
        "{row}"
    );
    assert!(row["edit"]["properties"]["Library"].is_null(), "{row}");

    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": plate, "set": "Identity",
               "key": "Supplier", "value": "Local Shop"}),
    );
    let row = listed(&doc, &plate);
    assert_eq!(row["supplier"], "Local Shop", "{row}");
    assert_eq!(
        row["properties"]["Library/Supplier"], "Plate Works",
        "{row}"
    );
    assert_eq!(
        shown(&doc, &plate, "Library", "Supplier").as_deref(),
        Some("Plate Works")
    );
    assert_eq!(
        shown(&doc, &plate, "Identity", "Supplier").as_deref(),
        Some("Local Shop")
    );
    // Its own number likewise.
    command(
        &mut doc,
        json!({"cmd": "set_property", "owner": plate, "set": "Identity",
               "key": "Part number", "value": "OWN-9"}),
    );
    assert_eq!(listed(&doc, &plate)["part_number"], "OWN-9");
    assert_eq!(
        shown(&doc, &plate, "Library", "Part number").as_deref(),
        Some("PW-40")
    );
    // Undone: the library's again.
    command(&mut doc, json!({"cmd": "undo"}));
    command(&mut doc, json!({"cmd": "undo"}));
    assert_eq!(listed(&doc, &plate)["supplier"], "Plate Works");
    assert_eq!(listed(&doc, &plate)["part_number"], "PW-40");
}
