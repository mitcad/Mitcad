// SPDX-License-Identifier: MIT
//! A supplier's order list from the Bill of Materials (mitcad#6166) with
//! the mock kernel and a library in memory: two M6x20 screws in different
//! materials, a nut and a part without an article; a component's own
//! supplier, a purchased item, a screw of a library version without the
//! material option (several articles, one chosen and kept with the design),
//! the packs of a supplier whose part numbers mean packs (mitcad#6313),
//! and the same pieces in every view of the Bill of Materials,
//! grouped or not. The list's rules part by part, and its upload files, are
//! in `core/model-leaves/src/order_list.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{
    LibraryRequest, LibraryRow, LibrarySource, LinkResolver, SupplierPart,
};
use mitcad_model::order_list::{OrderRequest, order_list, parts_of_rows};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryPart, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "6166616661666166616661666166616661666166";

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// The fastener's design: a `d` x `d` block 10 mm high with its sizes.
fn fastener() -> String {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "d", "expression": "6 mm"}),
    )
    .unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("d".into()),
            &ValueInput::Name("d".into()),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": 10}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    let rows: Vec<Value> = ["M6x20 8.8", "M6x20 A2", "M6x20", "M6"]
        .iter()
        .map(|name| json!({"name": name, "select": {"Size": name}, "values": {"d": "6 mm"}}))
        .collect();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "selectors": ["Size"], "parameters": ["d"], "default": "M6x20", "rows": rows}}),
    )
    .unwrap();
    doc.to_json()
}

fn article(number: &str, material: &str) -> SupplierPart {
    SupplierPart {
        supplier: "wurth".to_owned(),
        supplier_name: "Würth".to_owned(),
        part_number: number.to_owned(),
        material: material.to_owned(),
        ..SupplierPart::default()
    }
}

struct Library {
    text: String,
    rows: BTreeMap<String, LibraryRow>,
}

impl Library {
    /// The screws' articles by their rows; the row without a material has
    /// both.
    fn new() -> Arc<Self> {
        let steel = article("0084 6 20", "8.8");
        let stainless = article("0096 6 20", "A2");
        let row = |supplier_parts: Vec<SupplierPart>| LibraryRow {
            standards: Vec::new(),
            supplier_parts,
        };
        Arc::new(Self {
            text: fastener(),
            rows: BTreeMap::from([
                ("M6x20 8.8".to_owned(), row(vec![steel.clone()])),
                ("M6x20 A2".to_owned(), row(vec![stainless.clone()])),
                ("M6x20".to_owned(), row(vec![steel, stainless])),
                ("M6".to_owned(), row(vec![article("0317 6", "8")])),
            ]),
        })
    }
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-fasteners".to_owned(),
            url: "https://example.org/fasteners.git".to_owned(),
            library_name: "Test fasteners".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: "fasteners/fastener.mitcad".to_owned(),
            name: "Fastener".to_owned(),
            standard: "TP 1".to_owned(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: self.rows.clone(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn insert(doc: &mut Document<MockKernel>, config: &str) -> ComponentUid {
    let part = LibraryPart {
        library: "test-fasteners".to_owned(),
        url: "https://example.org/fasteners.git".to_owned(),
        rev: V1.to_owned(),
        component: "fastener".to_owned(),
        config: Some(config.to_owned()),
        standard: String::new(),
        part: None,
    };
    doc.insert_library_component(&part, &InsertOptions::default())
        .unwrap()
        .0
}

fn set(doc: &mut Document<MockKernel>, owner: &Value, set: &str, key: &str, value: &str) {
    command(
        doc,
        json!({"cmd": "set_property", "owner": owner, "set": set, "key": key, "value": value}),
    )
    .unwrap();
}

/// The ticket's design: a bracket placed twice that holds two M6x20 screws
/// in 8.8; an M6x20 screw in A2, an M6 nut and a purchased bushing without
/// an article beside it. The ids of the screw in 8.8 and of the nut.
fn design() -> (Document<MockKernel>, ComponentUid, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Library::new()));
    let bracket = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    )
    .unwrap();
    let steel = insert(&mut doc, "M6x20 8.8");
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": "TP 1 M6x20 8.8:1"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": bracket["occurrence"]}),
    )
    .unwrap();
    insert(&mut doc, "M6x20 A2");
    let nut = insert(&mut doc, "M6");
    let bushing = command(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bushing", "activate": false}),
    )
    .unwrap();
    set(
        &mut doc,
        &bushing["component"],
        "Bill of Materials",
        "BOM Structure",
        "Purchased",
    );
    (doc, steel, nut)
}

fn ask(doc: &Document<MockKernel>) -> Value {
    query(
        doc,
        json!({"query": "order_list", "supplier": "Würth", "region": "FI"}),
    )
}

/// A list's lines: the part number in the shop's form, the material and
/// the pieces.
fn lines(list: &Value) -> Vec<(String, String, u64)> {
    list["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|line| {
            (
                line["shop_part_number"].as_str().unwrap().to_owned(),
                line["material"].as_str().unwrap().to_owned(),
                line["pieces"].as_u64().unwrap(),
            )
        })
        .collect()
}

fn line(number: &str, material: &str, pieces: u64) -> (String, String, u64) {
    (number.to_owned(), material.to_owned(), pieces)
}

#[test]
fn two_materials_a_nut_and_a_part_without_an_article() {
    let (doc, ..) = design();
    let list = ask(&doc);
    assert_eq!(
        lines(&list),
        [
            line("00846  20", "8.8", 4),
            line("00966  20", "A2", 1),
            line("03176", "8", 1)
        ],
        "{list}"
    );
    assert_eq!(list["left_out"].as_array().unwrap().len(), 1, "{list}");
    assert_eq!(list["left_out"][0]["designation"], "Bushing");
    assert_eq!(list["left_out"][0]["reason"], "not_sold");
    assert_eq!(
        list["totals"],
        json!({"lines": 3, "pieces": 6, "unresolved": 0, "left_out": 1})
    );
    // Sold by the piece: no packs, and nothing waits for them.
    assert_eq!(list["supplier"]["numbers_are_packs"], false);
    assert_eq!(list["lines"][0]["packs"], Value::Null);
    assert_eq!(list["lines"][0]["unresolved"], false);
    assert_eq!(
        list["lines"][0]["product_url"],
        "https://eshop.wurth.fi/product/00846%20%2020.sku/fi/FI/EUR/"
    );
    // Without a supplier: the one that sells the most.
    let first = query(&doc, json!({"query": "order_list"}));
    assert_eq!(first["supplier"]["id"], "wurth");
    assert_eq!(first["supplier"]["parts"], 3);
    // The Bill of Materials' filters are the list's.
    let normal = query(
        &doc,
        json!({"query": "order_list", "supplier": "wurth", "bom_structure": ["Normal"]}),
    );
    assert_eq!(normal["totals"]["lines"], 0, "{normal}");
    let error = doc
        .query(&json!({"query": "order_list", "supplier": "Acme"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("Acme sells none of the parts"), "{error}");
}

/// However the window lists the parts, its rows give the same order: the
/// structured view counts per parent, and Group identical parts puts two
/// spacers of one shape and different articles in one row, also below the
/// two equal stacks that hold them.
#[test]
fn every_view_and_grouping_orders_the_same_pieces() {
    let (mut doc, ..) = design();
    for (name, number) in [("A", "0700 1"), ("B", "0700 2")] {
        command(
            &mut doc,
            json!({"cmd": "create_component", "name": format!("Stack {name}")}),
        )
        .unwrap();
        let spacer = command(
            &mut doc,
            json!({"cmd": "create_component", "name": format!("Spacer {name}")}),
        )
        .unwrap()["component"]
            .clone();
        doc.add_feature(
            &def(
                json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 10,
                        "width": 10, "height": 10, "operation": "new_body"}),
            ),
            None,
        )
        .unwrap();
        set(&mut doc, &spacer, "Identity", "Supplier", "Würth");
        set(&mut doc, &spacer, "Identity", "Part number", number);
        command(
            &mut doc,
            json!({"cmd": "activate_component", "component": "C0"}),
        )
        .unwrap();
    }
    doc.kernel().measures.set(true);
    let wanted = lines(&ask(&doc));
    assert_eq!(wanted.len(), 5, "{wanted:?}");
    let request = OrderRequest {
        supplier: "wurth".to_owned(),
        region: "FI".to_owned(),
        ..OrderRequest::default()
    };
    for view in ["list", "structured", "parts"] {
        for grouped in [false, true] {
            let answer = query(
                &doc,
                json!({"query": "parts_list", "view": view, "group_identical": grouped,
                       "order": true}),
            );
            let rows = answer["rows"].as_array().unwrap();
            let combined = rows
                .iter()
                .any(|row| row["order_parts"].as_array().unwrap().len() > 1);
            assert_eq!(combined, grouped, "{view}: {answer}");
            let list = order_list(&parts_of_rows(rows), &request).unwrap();
            let mut got = lines(&json!(list));
            got.sort();
            let mut sorted = wanted.clone();
            sorted.sort();
            assert_eq!(got, sorted, "{view}, grouped {grouped}: {answer}");
            assert_eq!(list.totals.left_out, 1, "{view}, grouped {grouped}");
        }
    }
    // Asked without `order`, a row carries none of it.
    let plain = query(&doc, json!({"query": "parts_list"}));
    assert_eq!(plain["rows"][0].get("order_parts"), None);
}

#[test]
fn an_own_supplier_and_a_purchased_item_are_in_the_list() {
    let (mut doc, steel, nut) = design();
    // The component's own article before its library's, in the shop's form
    // as a person copies it.
    let owner = json!(steel);
    set(&mut doc, &owner, "Identity", "Supplier", "Würth");
    set(&mut doc, &owner, "Identity", "Part number", "00846  25");
    // A part number alone is the project's own: the library's stands.
    set(&mut doc, &json!(nut), "Identity", "Part number", "BR-0012");
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Grease", "quantity": "2",
               "supplier": "Würth", "part_number": "0893 1"}),
    )
    .unwrap();
    let list = ask(&doc);
    assert_eq!(
        lines(&list),
        [
            // Not the library's article: its material is not known.
            line(
                "00846  25",
                list["lines"][0]["material"].as_str().unwrap(),
                4
            ),
            line("00966  20", "A2", 1),
            line("03176", "8", 1),
            line("08931", "", 2)
        ],
        "{list}"
    );
}

#[test]
fn a_choice_between_articles_is_kept_with_the_design() {
    let (mut doc, ..) = design();
    let open = insert(&mut doc, "M6x20");
    let list = ask(&doc);
    assert_eq!(list["totals"]["unresolved"], 1, "{list}");
    assert_eq!(list["totals"]["lines"], 3, "{list}");
    let choice = list["unresolved"][0]["choice"].clone();
    assert_eq!(choice["owner"], json!(open));
    let materials: Vec<&str> = choice["articles"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["material"].as_str().unwrap())
        .collect();
    assert_eq!(materials, ["8.8", "A2"]);
    // Chosen: in the article's line, one undo step, kept in the file.
    set(
        &mut doc,
        &choice["owner"],
        choice["set"].as_str().unwrap(),
        choice["key"].as_str().unwrap(),
        choice["articles"][1]["part_number"].as_str().unwrap(),
    );
    let list = ask(&doc);
    assert_eq!(list["totals"]["unresolved"], 0, "{list}");
    assert_eq!(lines(&list)[1], line("00966  20", "A2", 2));
    assert_eq!(list["lines"][1]["choices"][0]["owner"], json!(open));
    let reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(lines(&ask(&reopened)), lines(&list));
    doc.undo().unwrap();
    assert_eq!(ask(&doc)["totals"]["unresolved"], 1);
}

/// mitcad#6313: a supplier whose part numbers mean packs. 25 pieces are
/// never 25 packs: the line is unresolved until the packs are given.
#[test]
fn a_supplier_by_the_pack_waits_for_the_packs() {
    let (mut doc, ..) = design();
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Rivet", "quantity": "25",
               "supplier": "Acme", "part_number": "R-4"}),
    )
    .unwrap();
    let list = query(
        &doc,
        json!({"query": "order_list", "supplier": "Acme", "pack_suppliers": ["Acme"]}),
    );
    assert_eq!(list["supplier"]["numbers_are_packs"], true, "{list}");
    assert_eq!(lines(&list), [line("R-4", "", 25)]);
    assert_eq!(list["lines"][0]["packs"], Value::Null);
    assert_eq!(list["lines"][0]["unresolved"], true);
    assert_eq!(list["totals"]["lines"], 0);
    assert_eq!(list["totals"]["unresolved"], 1);
    let given = query(
        &doc,
        json!({"query": "order_list", "supplier": "Acme", "pack_suppliers": ["Acme"],
               "packs": [{"part_number": "R-4", "packs": 3}]}),
    );
    assert_eq!(given["lines"][0]["packs"], 3, "{given}");
    assert_eq!(given["lines"][0]["unresolved"], false);
    assert_eq!(given["totals"]["lines"], 1);
    assert_eq!(given["totals"]["unresolved"], 0);
}
