// SPDX-License-Identifier: MIT
//! Purchased items of a design (mitcad#2913) with the mock kernel and a
//! library in memory: a case `Width` wide with `Cells` cells and the switch
//! `Magnets`, whose design lists four magnets per cell while magnets are on
//! and `Pin_Count` pins as long as the case is wide less 2 mm. The parts
//! list's rows and quantities of the design itself, a parameter change, a
//! quantity of 0 left out, the case inserted with options, an option change
//! and two placements; the commands, their refusals, undo, renames and the
//! design file.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "2913291329132913291329132913291329132913";

pub(super) fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

pub(super) fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

/// The case: `Width` (100 mm), `Cells` (2) and `Magnets` (1, on) as the
/// options of the row Standard, `Pin_Count` (2) of its own; a box `Width`
/// by 20 mm, 10 mm high; the purchased items `Magnet 6x2` (four per cell
/// while magnets are on) and `Hinge pin` (`Pin_Count` of them, as long as
/// the case is wide less 2 mm, with a supplier's article).
pub(super) fn case() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Width", "expression": "100 mm"}),
    )
    .unwrap();
    for (name, expression) in [("Cells", "2"), ("Magnets", "1"), ("Pin_Count", "2")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression, "unit": ""}),
        )
        .unwrap();
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("Width".into()),
            &ValueInput::Number(20.0),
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
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Width", "Cells", "Magnets"],
            "default": "Standard",
            "rows": [{"name": "Standard",
                      "values": {"Width": "100 mm", "Cells": "2", "Magnets": "1"}}]}}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Magnet 6x2",
               "quantity": "if(Magnets; Cells * 4; 0)"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Hinge pin",
               "quantity": "Pin_Count", "length": "Width - 2 mm",
               "supplier": "Filament shop", "part_number": "PIN-175"}),
    )
    .unwrap();
    doc
}

/// The parts list's purchased rows of a view (`list`, `structured`,
/// `parts`) by name: (component, quantity). Each name is listed in one
/// row.
fn purchased(doc: &Document<MockKernel>, view: &str) -> BTreeMap<String, (Value, u64)> {
    let list = query(doc, json!({"query": "parts_list", "view": view}))["rows"].clone();
    let mut rows = BTreeMap::new();
    for r in list.as_array().unwrap() {
        if r["purchased"] != true {
            continue;
        }
        let before = rows.insert(
            r["designation"].as_str().unwrap().to_owned(),
            (r["component"].clone(), r["quantity"].as_u64().unwrap()),
        );
        assert!(before.is_none(), "{view}: a second row of {r} in {list}");
    }
    rows
}

#[test]
fn a_design_lists_its_purchased_items_as_its_parameters_give_them() {
    let mut doc = case();
    let root = json!(ComponentUid::ROOT);
    // Two rows of the root, once: the pin with its length in its name.
    let rows = purchased(&doc, "list");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows["Magnet 6x2"], (root.clone(), 8));
    assert_eq!(rows["Hinge pin, 98 mm"], (root.clone(), 2));
    let list = query(&doc, json!({"query": "parts_list"}))["rows"].clone();
    let pin = list
        .as_array()
        .unwrap()
        .iter()
        .find(|r| r["purchased_item"] == "Hinge pin")
        .unwrap()
        .clone();
    assert_eq!(pin["length"], 98.0);
    assert_eq!(pin["supplier"], "Filament shop");
    assert_eq!(pin["part_number"], "PIN-175");
    assert_eq!(pin["bom_structure"], "Purchased");
    assert_eq!(pin["features"], json!([]));
    // The other views list them too, numbered after the design's rows.
    for view in ["structured", "parts"] {
        let rows = purchased(&doc, view);
        assert_eq!(rows["Magnet 6x2"].1, 8, "{view}: {rows:?}");
        assert_eq!(rows["Hinge pin, 98 mm"].1, 2, "{view}: {rows:?}");
    }

    // A parameter changes: the rows follow, without a recompute of their
    // own.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Width", "expression": "150 mm"}),
    )
    .unwrap();
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Cells", "expression": "3"}),
    )
    .unwrap();
    let rows = purchased(&doc, "list");
    assert_eq!(rows["Magnet 6x2"].1, 12);
    assert_eq!(rows["Hinge pin, 148 mm"].1, 2);

    // Magnets off: a quantity of 0 leaves the row out; the query still
    // lists the item with its 0.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Magnets", "expression": "0"}),
    )
    .unwrap();
    let rows = purchased(&doc, "list");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert!(rows.contains_key("Hinge pin, 148 mm"), "{rows:?}");
    let items = query(&doc, json!({"query": "purchased_items"}));
    assert_eq!(items["component"], root);
    let magnet = &items["items"][0];
    assert_eq!(magnet["designation"], "Magnet 6x2");
    assert_eq!(magnet["quantity"], "if(Magnets; Cells * 4; 0)");
    assert_eq!(magnet["value"]["quantity"], 0);
    assert_eq!(magnet["error"], Value::Null);
    let pin = &items["items"][1];
    assert_eq!(pin["length"], "Width - 2 mm");
    assert_eq!(pin["value"], json!({"quantity": 2, "length": 148.0}));
}

#[test]
fn the_commands_keep_change_and_remove_items_in_one_undo_step_each() {
    let mut doc = case();
    // Refused in words.
    for (fields, wanted) in [
        (
            json!({"designation": "Magnet 6x2", "quantity": "1"}),
            "has a purchased item Magnet 6x2 already",
        ),
        (
            json!({"designation": " ", "quantity": "1"}),
            "needs a designation",
        ),
        (
            json!({"designation": "Screw", "quantity": "2 mm"}),
            "the quantity has a unit",
        ),
        (
            json!({"designation": "Screw", "quantity": "1 - Cells"}),
            "the quantity is less than 0",
        ),
        (
            json!({"designation": "Screw", "quantity": "Nothing * 2"}),
            "the quantity cannot be worked out",
        ),
        (
            json!({"designation": "Rod", "quantity": "1", "length": "30 deg"}),
            "the length must be a length",
        ),
    ] {
        let mut cmd = fields.clone();
        cmd["cmd"] = json!("add_purchased_item");
        let error = command(&mut doc, cmd).unwrap_err();
        assert!(error.contains(wanted), "{fields}: {error}");
    }
    assert_eq!(doc.purchased_items().len(), 2);

    // A number for a quantity, a bare length in the design's unit, a
    // fraction rounded up to whole items.
    let added = command(
        &mut doc,
        json!({"cmd": "add_purchased_item", "designation": "Rod", "quantity": 1.5,
               "length": 40}),
    )
    .unwrap();
    assert_eq!(added["quantity"], "1.5");
    assert_eq!(added["value"], json!({"quantity": 2, "length": 40.0}));
    assert_eq!(
        doc.undo_label().map(str::to_owned),
        Some("Add Purchased Item Rod".to_owned())
    );
    assert_eq!(purchased(&doc, "list")["Rod, 40 mm"].1, 2);

    // Changed: renamed, its quantity an expression, its length removed.
    let edited = command(
        &mut doc,
        json!({"cmd": "edit_purchased_item", "designation": "Rod",
               "new_designation": "Screw M3x8", "quantity": "Cells * 2", "length": ""}),
    )
    .unwrap();
    assert_eq!(edited["designation"], "Screw M3x8");
    assert_eq!(edited["length"], Value::Null);
    assert_eq!(edited["value"]["quantity"], 4);
    assert_eq!(
        doc.undo_label().map(str::to_owned),
        Some("Edit Purchased Item Rod".to_owned())
    );
    let error = command(
        &mut doc,
        json!({"cmd": "edit_purchased_item", "designation": "Screw M3x8",
               "new_designation": "Hinge pin"}),
    )
    .unwrap_err();
    assert!(error.contains("already"), "{error}");
    let error = command(
        &mut doc,
        json!({"cmd": "edit_purchased_item", "designation": "Washer", "quantity": "1"}),
    )
    .unwrap_err();
    assert!(error.contains("has no purchased item Washer"), "{error}");

    // Removed, and undone.
    command(
        &mut doc,
        json!({"cmd": "remove_purchased_item", "designation": "Screw M3x8"}),
    )
    .unwrap();
    assert_eq!(doc.purchased_items().len(), 2);
    doc.undo().unwrap();
    assert_eq!(doc.purchased_items()[2].designation, "Screw M3x8");
    doc.undo().unwrap();
    assert_eq!(doc.purchased_items()[2].designation, "Rod");
    doc.undo().unwrap();
    assert_eq!(doc.purchased_items().len(), 2);
}

#[test]
fn renames_follow_and_a_used_parameter_is_not_deleted() {
    let mut doc = case();
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "Pin_Count", "new_name": "Pins"}),
    )
    .unwrap();
    assert_eq!(doc.purchased_items()[1].quantity, "Pins");
    let error = command(&mut doc, json!({"cmd": "delete_parameter", "name": "Pins"})).unwrap_err();
    assert!(error.contains("the purchased item Hinge pin"), "{error}");
    // Saved and opened again: the items as written, the rows as before.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(file["purchased_items"][1]["quantity"], "Pins");
    assert_eq!(file["purchased_items"][1]["length"], "Width - 2 mm");
    assert_eq!(file["purchased_items"][0].get("length"), None);
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.recompute();
    assert_eq!(reopened.purchased_items(), doc.purchased_items());
    let rows = purchased(&reopened, "list");
    assert_eq!(rows["Magnet 6x2"].1, 8);
    assert_eq!(rows["Hinge pin, 98 mm"].1, 2);
}

/// The case in a library in memory.
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        if request.rev != V1 {
            return Err(format!("version {} is not here", request.rev));
        }
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-cases".to_owned(),
            url: "https://example.org/cases.git".to_owned(),
            library_name: "Test cases".to_owned(),
            component: request.component.clone(),
            authors: vec!["Case makers".to_owned()],
            path: "cases/case.mitcad".to_owned(),
            name: "Carry case".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Case {Width} {Cells}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: Default::default(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

/// A design with the case inserted from the library, its options 150 mm
/// wide, three cells and magnets on, and the case's component.
pub(super) fn with_case_of_options() -> (Document<MockKernel>, ComponentUid) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library {
        text: case().to_json(),
    })));
    let answer = command(
        &mut doc,
        json!({"cmd": "insert_component", "library": {"id": "test-cases",
               "url": "https://example.org/cases.git", "rev": V1, "component": "case"},
               "parameters": {"Width": "150 mm", "Cells": "3", "Magnets": "1"}}),
    )
    .unwrap();
    let case = answer["component"].as_str().unwrap().parse().unwrap();
    (doc, case)
}

#[test]
fn an_inserted_design_lists_its_items_by_its_options_and_placements() {
    let (mut doc, case) = with_case_of_options();
    let at = json!(case);
    // The case's rows: its items as its options give them, of its
    // component, once.
    let rows = purchased(&doc, "list");
    assert_eq!(rows.len(), 2, "{rows:?}");
    assert_eq!(rows["Magnet 6x2"], (at.clone(), 12));
    assert_eq!(rows["Hinge pin, 148 mm"], (at.clone(), 2));
    // The design that holds it has none of its own.
    let own = query(&doc, json!({"query": "purchased_items"}));
    assert_eq!(own["items"], json!([]));
    let items = query(
        &doc,
        json!({"query": "purchased_items", "component": case.to_string()}),
    );
    assert_eq!(items["component"], at);
    assert_eq!(items["items"][0]["value"]["quantity"], 12);

    // Placed twice: twice as many.
    let first = doc.assembly().occurrences_of(case).next().unwrap().uid;
    command(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": first}),
    )
    .unwrap();
    let rows = purchased(&doc, "list");
    assert_eq!(rows["Magnet 6x2"].1, 24);
    assert_eq!(rows["Hinge pin, 148 mm"].1, 4);
    let parts = purchased(&doc, "parts");
    assert_eq!(parts["Magnet 6x2"].1, 24);

    // Its options change: the rows follow; magnets off leaves theirs out.
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": case,
               "parameters": {"Width": "200 mm", "Cells": "4"}}),
    )
    .unwrap();
    let rows = purchased(&doc, "list");
    assert_eq!(rows["Magnet 6x2"].1, 32);
    assert_eq!(rows["Hinge pin, 198 mm"].1, 4);
    command(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": case,
               "parameters": {"Magnets": "0"}}),
    )
    .unwrap();
    let rows = purchased(&doc, "list");
    assert_eq!(rows.len(), 1, "{rows:?}");
    assert_eq!(rows["Hinge pin, 198 mm"].1, 4);

    // A component made from no design with options has none of its own.
    let error = doc
        .query(&json!({"query": "purchased_items", "component": "Nothing"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("no component Nothing"), "{error}");
}
