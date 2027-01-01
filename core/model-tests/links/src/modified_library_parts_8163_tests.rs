// SPDX-License-Identifier: MIT
//! Library parts with another value than their row sets (mitcad#8163, GitHub
//! #2177), with the mock kernel and a library in memory: a screw whose rows
//! set its head height `k` and its Pitch beside the options Size and Length,
//! and a bar cut to length whose rows set its width. Changed, a part is
//! listed as `modified from` its row's part without that one's number, page
//! and articles, apart from it and from others in every view, in a drawing
//! and in the numbering of a project; with the row's values it is that part
//! again. Linked and copied. A dimension that no row sets:
//! `library_rows_7319_tests.rs`.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::library::{
    LibraryRequest, LibraryRow, LibrarySource, LinkResolver, SupplierPart,
};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_tests_support::test_library::{V1, query};
use mitcad_model_tests_support::valves::{own, run};

const URL: &str = "https://example.org/test-screws.git";

const STANDARD: &str = "ISO 4017 M5x20|A 5 20|1 page|1 articles";
const MODIFIED: &str = "modified from ISO 4017 M5x20||0 page|0 articles";

/// A block `side` x `side`, `height` high, with its parameters and table.
fn block(parameters: &[(&str, &str)], side: &str, height: &str, table: Value) -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in parameters {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let side = ValueInput::Name(side.to_owned());
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &side, &side)
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                   "extent": {"type": "distance", "distance": height}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": table}),
    );
    doc.to_json()
}

fn screw() -> String {
    let row = |size: &str, length: u32, d: &str, k: &str, pitch: &str| {
        json!({"name": format!("{size}x{length}"),
               "part_number": format!("A {} {length}", &size[1..]),
               "supplier_url": format!("https://example.org/{size}x{length}"),
               "values": {"Size": format!("'{size}'"), "Length": format!("{length} mm"),
                          "d": d, "k": k, "Pitch": pitch}})
    };
    block(
        &[
            ("Size", "'M5'"),
            ("Length", "20 mm"),
            ("d", "5 mm"),
            ("k", "3.5 mm"),
            ("Pitch", "0.8 mm"),
        ],
        "d",
        "Length + k",
        json!({"options": ["Size", "Length"], "closed": true, "parameters": ["d", "k", "Pitch"],
               "default": "M5x20", "rows": [
                   row("M5", 20, "5 mm", "3.5 mm", "0.8 mm"),
                   row("M5", 30, "5 mm", "3.5 mm", "0.8 mm"),
                   row("M6", 20, "6 mm", "4 mm", "1 mm")]}),
    )
}

fn bar() -> String {
    block(
        &[("w", "10 mm"), ("L", "1000 mm")],
        "w",
        "L",
        json!({"closed": true, "parameters": ["w"], "default": "S10", "rows": [
            {"name": "S10", "values": {"w": "10 mm"}},
            {"name": "S20", "values": {"w": "20 mm"}}]}),
    )
}

struct Library {
    screw: String,
    bar: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let bar = request.component == "bar";
        let article = |row: &str| LibraryRow {
            standards: Vec::new(),
            supplier_parts: vec![SupplierPart {
                supplier: "acme".to_owned(),
                supplier_name: "Acme".to_owned(),
                part_number: format!("W {row}"),
                ..SupplierPart::default()
            }],
        };
        let rows: BTreeMap<String, LibraryRow> = ["M5x20", "M5x30", "M6x20"]
            .map(|row| (row.to_owned(), article(row)))
            .into();
        Ok(LibrarySource {
            text: if bar { &self.bar } else { &self.screw }.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-screws".to_owned(),
            url: URL.to_owned(),
            library_name: "Test screws".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: format!("{}.mitcad", request.component),
            name: if bar { "Bar" } else { "Screw" }.to_owned(),
            standard: if bar { "" } else { "ISO 4017" }.to_owned(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: Some("Acme".to_owned()),
            part_number: None,
            supplier_url: None,
            build: bar.then(|| json!({"length": {"parameter": "L"}})),
            rows: if bar { BTreeMap::new() } else { rows },
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.set_link_resolver(Some(Arc::new(Library {
        screw: screw(),
        bar: bar(),
    })));
    doc
}

/// Inserts `component` in the row `config` with the command's other fields.
#[track_caller]
fn insert(doc: &mut Document<MockKernel>, component: &str, config: &str, fields: Value) -> Value {
    let mut step = fields;
    step["cmd"] = json!("insert_component");
    step["library"] = json!({"id": "test-screws", "url": URL, "rev": V1, "component": component, "config": config});
    run(doc, step)
}

/// Another screw M5x20, `x` mm along x; its component.
#[track_caller]
fn add_screw(doc: &mut Document<MockKernel>, x: f64) -> Value {
    let at = json!({"transform": {"translation": [x, 0, 0]}});
    insert(doc, "screw", "M5x20", at)["component"].clone()
}

/// Gives a component options; it, or the component that takes its place.
#[track_caller]
fn change(doc: &mut Document<MockKernel>, component: &Value, parameters: Value) -> Value {
    let step = json!({"cmd": "set_component_parameters", "component": component,
                      "parameters": parameters});
    match &run(doc, step)["component"] {
        Value::Null => component.clone(),
        changed => changed.clone(),
    }
}

fn uid(component: &Value) -> ComponentUid {
    component.as_str().unwrap().parse().unwrap()
}

/// The rows of every view, grouped and not, which must be the same: each
/// `<quantity> <designation>|<part number>|<page>|<articles>`, sorted.
#[track_caller]
fn assert_rows(doc: &Document<MockKernel>, wanted: &[(u64, &str)], what: &str) {
    let mut wanted: Vec<String> = wanted.iter().map(|(n, row)| format!("{n} {row}")).collect();
    wanted.sort();
    for view in ["list", "structured", "parts"] {
        for grouped in [false, true] {
            let answer = query(
                doc,
                json!({"query": "parts_list", "view": view, "group_identical": grouped,
                       "order": true}),
            );
            let mut rows = Vec::new();
            for row in answer["rows"].as_array().unwrap() {
                let text = |key: &str| row[key].as_str().unwrap_or_default();
                let count = |list: &Value| list.as_array().map_or(0, Vec::len);
                rows.push(format!(
                    "{} {}|{}|{} page|{} articles",
                    row["quantity"],
                    text("designation"),
                    text("part_number"),
                    usize::from(!text("supplier_url").is_empty()),
                    count(&row["supplier_parts"]),
                ));
                // What is ordered for it is as the row says.
                for part in row["order_parts"].as_array().unwrap() {
                    assert_eq!(part["designation"], row["designation"], "{what}: {part}");
                    let articles = count(&part["supplier_parts"]);
                    assert_eq!(articles, count(&row["supplier_parts"]), "{what}: {part}");
                    let library = part["named"]
                        .as_array()
                        .is_some_and(|named| named.iter().any(|n| n["part_number"] == "A 5 20"));
                    assert!(articles > 0 || !library, "{what}: {part}");
                }
            }
            rows.sort();
            assert_eq!(rows, wanted, "{what}, {view}, grouped {grouped}");
        }
    }
}

/// How many parts a project numbers as one with `component`.
fn numbered_together(doc: &Document<MockKernel>, component: &Value) -> usize {
    let owner = mitcad_model::properties::PropertyOwner::Component(uid(component));
    let equal = doc.equal_library_parts();
    doc.equal_parts_of(&equal, &[owner]).len()
}

#[test]
fn a_linked_screw_with_another_head_is_a_part_of_its_own_until_the_head_is_the_rows() {
    let mut doc = design();
    let first = add_screw(&mut doc, 0.0);
    let first = change(&mut doc, &first, json!({"k": "10 mm"}));
    let second = add_screw(&mut doc, 16.0);
    let apart = [(1, MODIFIED), (1, STANDARD)];
    assert_rows(&doc, &apart, "the reported design");
    assert_eq!(numbered_together(&doc, &second), 0);
    let name = doc.assembly().name(uid(&first));
    assert_eq!(name, "ISO 4017 M5x20", "its name stays");

    for value in [json!("3.5 mm"), json!("0.35 cm"), Value::Null] {
        change(&mut doc, &first, json!({"k": value}));
        assert_rows(&doc, &[(2, STANDARD)], "the row's head");
        assert_eq!(numbered_together(&doc, &second), 2);
        doc.undo().unwrap();
        assert_rows(&doc, &apart, "undone");
    }

    // Changed alike they are one part; to another head, a third.
    let second = change(&mut doc, &second, json!({"k": "1 cm"}));
    assert_rows(&doc, &[(2, MODIFIED)], "two alike");
    assert_eq!(numbered_together(&doc, &second), 2);
    add_screw(&mut doc, 32.0);
    change(&mut doc, &second, json!({"k": "12 mm"}));
    assert_rows(
        &doc,
        &[(1, MODIFIED), (1, MODIFIED), (1, STANDARD)],
        "two heads and the standard one",
    );

    // Another size lets go of the head: the row's part.
    change(&mut doc, &second, json!({"Size": "'M6'"}));
    assert_rows(
        &doc,
        &[
            (1, MODIFIED),
            (1, STANDARD),
            (1, "ISO 4017 M6x20|A 6 20|1 page|1 articles"),
        ],
        "another size",
    );
}

/// Measured, both screws are the same: only the values tell them apart.
#[test]
fn a_change_that_does_not_show_in_the_geometry_keeps_grouped_parts_apart() {
    let mut doc = design();
    let first = add_screw(&mut doc, 0.0);
    change(&mut doc, &first, json!({"Pitch": "0.5 mm"}));
    let at = json!({"transform": {"translation": [16, 0, 0]}, "parameters": {}});
    let second = uid(&insert(&mut doc, "screw", "M5x20", at)["component"]);
    let measured = |component| doc.part_signature(&doc.component_bodies(component));
    let changed = doc.assembly().components.iter().find(|c| c.uid != second);
    let changed = measured(changed.unwrap().uid).expect("it is measured");
    assert!(changed.matches(&measured(second).unwrap()));
    assert_rows(&doc, &[(1, MODIFIED), (1, STANDARD)], "another pitch");

    run(&mut doc, json!({"cmd": "add_drawing", "size": "A3"}));
    run(
        &mut doc,
        json!({"cmd": "add_drawing_view", "drawing": "D1", "type": "base", "direction": "top",
               "at": [150, 150], "scale": "1:1"}),
    );
    let list = run(
        &mut doc,
        json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "parts_list",
               "at": [300, 280]}),
    )["annotation"]
        .clone();
    let mut ids = vec![list.clone()];
    let placed: Vec<_> = doc.assembly().occurrences.iter().map(|o| o.uid).collect();
    for occurrence in placed {
        let component = doc.assembly().occurrence(occurrence).unwrap().component;
        let body = doc.component_bodies(component)[0];
        let edges = doc.kernel().edges(doc.body_shape(body).unwrap()).unwrap();
        let edge = edges.into_iter().find_map(|e| e.name).unwrap();
        let balloon = run(
            &mut doc,
            json!({"cmd": "add_drawing_annotation", "drawing": "D1", "view": 1, "type": "balloon",
                   "picks": [{"body": body.to_string(), "occurrence": occurrence.to_string(),
                              "edge": edge}]}),
        );
        ids.push(balloon["annotation"].clone());
    }
    for grouped in [false, true] {
        run(
            &mut doc,
            json!({"cmd": "edit_drawing_annotation", "drawing": "D1", "annotation": list,
                   "table": {"levels": "parts", "group_identical": grouped}}),
        );
        let sheet = query(&doc, json!({"query": "drawing", "drawing": "D1"}))["sheets"][0].clone();
        let labels: Vec<&Value> = ids
            .iter()
            .map(|id| {
                let all = sheet["annotations"].as_array().unwrap();
                &all.iter().find(|a| a["id"] == *id).unwrap()["label"]
            })
            .collect();
        assert_eq!(
            labels,
            [
                "1 ISO 4017 M5x20 x1; 2 modified from ISO 4017 M5x20 x1",
                "2",
                "1"
            ],
            "grouped {grouped}"
        );
    }
}

#[test]
fn a_head_bound_to_a_parameter_is_changed_while_its_value_is_not_the_rows() {
    let mut doc = design();
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Head", "expression": "3.5 mm"}),
    );
    let screw = add_screw(&mut doc, 0.0);
    let screw = change(&mut doc, &screw, json!({"k": "Head"}));
    own(&mut doc, uid(&screw), "Part number", "OWN-1");
    let standard = "ISO 4017 M5x20|OWN-1|1 page|1 articles";
    let set = |doc: &mut Document<MockKernel>, value: &str| {
        run(
            doc,
            json!({"cmd": "set_parameter", "name": "Head", "expression": value}),
        );
    };
    assert_rows(&doc, &[(1, standard)], "bound to the row's value");
    set(&mut doc, "4 mm");
    let modified = "modified from ISO 4017 M5x20|OWN-1|0 page|0 articles";
    assert_rows(&doc, &[(1, modified)], "bound to another");
    // It stays bound in another row, which has that head.
    change(&mut doc, &screw, json!({"Size": "'M6'"}));
    let larger = "ISO 4017 M6x20|OWN-1|1 page|1 articles";
    assert_rows(&doc, &[(1, larger)], "the new row's value");
    doc.undo().unwrap();
    set(&mut doc, "3.5 mm");
    assert_rows(&doc, &[(1, standard)], "back");
}

/// Placed linked without values of its own, a screw's first change makes
/// another component in its place.
#[test]
fn a_part_number_typed_on_the_standard_screw_stays_through_its_first_change_and_back() {
    let standard = "ISO 4017 M5x20|OWN-1|1 page|1 articles";
    let modified = "modified from ISO 4017 M5x20|OWN-1|0 page|0 articles";
    let mut doc = design();
    let screw = add_screw(&mut doc, 0.0);
    own(&mut doc, uid(&screw), "Part number", "OWN-1");
    assert_rows(&doc, &[(1, standard)], "typed");
    let changed = change(&mut doc, &screw, json!({"k": "10 mm"}));
    assert_ne!(changed, screw);
    assert_rows(&doc, &[(1, modified)], "changed");
    doc.undo().unwrap();
    assert_rows(&doc, &[(1, standard)], "undone");
    doc.redo().unwrap();
    assert_rows(&doc, &[(1, modified)], "done again");
    for value in [json!("3.5 mm"), Value::Null] {
        change(&mut doc, &changed, json!({"k": value}));
        assert_rows(&doc, &[(1, standard)], "the row's head");
        doc.undo().unwrap();
    }

    // One of two places alone: both have the number.
    let mut doc = design();
    let screw = add_screw(&mut doc, 0.0);
    own(&mut doc, uid(&screw), "Part number", "OWN-1");
    let placed = doc.assembly().occurrences[0].uid.to_string();
    let copy = run(
        &mut doc,
        json!({"cmd": "copy_occurrence", "occurrence": placed}),
    );
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "occurrence": copy["occurrence"],
               "parameters": {"k": "10 mm"}}),
    );
    assert_rows(&doc, &[(1, modified), (1, standard)], "one place");
}

#[test]
fn a_bar_cut_to_length_is_changed_by_its_section_only() {
    let mut doc = design();
    let bar = insert(
        &mut doc,
        "bar",
        "S10",
        json!({"parameters": {"L": "500 mm"}}),
    )["component"]
        .clone();
    let row = |name: &str| format!("{name}||0 page|0 articles");
    assert_rows(&doc, &[(1, &row("Bar S10"))], "a length");
    let bar = change(&mut doc, &bar, json!({"w": "12 mm"}));
    assert_rows(&doc, &[(1, &row("modified from Bar S10"))], "a section");
    change(&mut doc, &bar, json!({"L": "700 mm", "w": null}));
    assert_rows(&doc, &[(1, &row("Bar S10"))], "another length");
}

#[test]
fn a_copy_tells_its_changes_without_the_library() {
    let mut doc = design();
    insert(&mut doc, "screw", "M5x20", json!({"link": false}));
    assert_rows(&doc, &[(1, STANDARD)], "copied");
    let head = |doc: &mut Document<MockKernel>, value: &str| {
        run(
            doc,
            json!({"cmd": "set_parameter", "name": "k", "expression": value}),
        );
    };
    head(&mut doc, "10 mm");
    assert_rows(&doc, &[(1, MODIFIED)], "changed");
    doc.undo().unwrap();
    assert_rows(&doc, &[(1, STANDARD)], "undone");
    doc.redo().unwrap();
    assert_rows(&doc, &[(1, MODIFIED)], "done again");

    let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_rows(&reopened, &[(1, MODIFIED)], "opened again");
    head(&mut reopened, "0.35 cm");
    assert_rows(&reopened, &[(1, STANDARD)], "set back");

    // One saved before MitCad kept what the row set stays as it was.
    let mut old: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let kept = old
        .as_object_mut()
        .unwrap()
        .remove("library_row_dimensions");
    assert!(kept.is_some());
    let old = Document::from_json(&old.to_string(), MockKernel::default()).unwrap();
    assert_rows(&old, &[(1, STANDARD)], "saved before");
}
