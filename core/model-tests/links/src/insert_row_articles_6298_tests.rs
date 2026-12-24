// SPDX-License-Identifier: MIT
//! The suppliers' articles of a library component with options
//! (mitcad#6298), with the mock kernel and a library in memory: a pin whose
//! rows have articles. Inserted by the row's name and by `parameters`,
//! `library_parts` gives the same `supplier_parts`; changed to another row,
//! that row's; none when its values match no row.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::library::{
    LibraryRequest, LibraryRow, LibrarySource, LinkResolver, SupplierPart,
};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

/// The pin's rows: its Size, D, Length (mm) and how many articles it has.
const ROWS: [(&str, f64, f64, usize); 3] = [
    ("M6", 6.0, 20.0, 1),
    ("M8", 8.0, 40.0, 2),
    ("M10", 10.0, 60.0, 0),
];

/// The articles of the row `size`, as the library gives them.
fn articles(size: &str) -> Vec<SupplierPart> {
    let (.., count) = ROWS.iter().find(|row| row.0 == size).unwrap();
    (1..=*count)
        .map(|k| SupplierPart {
            supplier: "acme".to_owned(),
            supplier_name: "Acme".to_owned(),
            part_number: format!("A {size} {k}"),
            material: "A2".to_owned(),
            ..SupplierPart::default()
        })
        .collect()
}

#[track_caller]
fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = doc.command(&command.to_string()).unwrap();
    serde_json::from_str(&text).unwrap_or(Value::Null)
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A square pin D x D, Length long. `closed`: its option is Size, and D and
/// Length follow the row; else D and Length are the options, free to take
/// values that no row has.
fn pin(closed: bool) -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Size", "'M6'"), ("D", "6 mm"), ("Length", "20 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(
            sketch,
            [0.0, 0.0],
            &ValueInput::Name("D".into()),
            &ValueInput::Name("D".into()),
        )
        .unwrap()
        .region;
    doc.add_feature(
        &def(
            json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
                    "extent": {"type": "distance", "distance": "Length"}, "operation": "new_body"}),
        ),
        None,
    )
    .unwrap();
    let rows: Vec<Value> = ROWS
        .iter()
        .map(|(size, d, length, _)| {
            let mut values = json!({"D": format!("{d} mm"), "Length": format!("{length} mm")});
            if closed {
                values["Size"] = json!(format!("'{size}'"));
            }
            json!({"name": size, "values": values})
        })
        .collect();
    let table = if closed {
        json!({"options": ["Size"], "closed": true, "parameters": ["D", "Length"],
               "default": "M6", "rows": rows})
    } else {
        json!({"options": ["D", "Length"], "default": "M6", "rows": rows})
    };
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": table}),
    );
    doc.to_json()
}

/// The library in memory: the pin at one version with its rows' articles.
/// The row M6 names a standard too; M8 has articles only.
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let rows: BTreeMap<String, LibraryRow> = ROWS
            .iter()
            .map(|(size, ..)| {
                let standards = match *size {
                    "M6" => vec!["ISO 2338".to_owned()],
                    _ => Vec::new(),
                };
                let row = LibraryRow {
                    standards,
                    supplier_parts: articles(size),
                };
                ((*size).to_owned(), row)
            })
            .collect();
        Ok(LibrarySource {
            text: self.text.clone(),
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-pins".to_owned(),
            url: "https://example.org/pins.git".to_owned(),
            library_name: "Test pins".to_owned(),
            component: request.component.clone(),
            authors: vec!["Pin makers".to_owned()],
            path: "pins/pin.mitcad".to_owned(),
            name: "Pin".to_owned(),
            standard: "ISO 2338".to_owned(),
            license: "CC0-1.0".to_owned(),
            designation: "Pin {D}x{Length}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows,
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn design(closed: bool) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library { text: pin(closed) })));
    doc
}

/// Inserts the pin, in the row `config` when given, with the other fields
/// of the command; its component.
#[track_caller]
fn insert(doc: &mut Document<MockKernel>, config: Option<&str>, fields: Value) -> Value {
    let mut library = json!({"id": "test-pins", "url": "https://example.org/pins.git",
                             "rev": V1, "component": "pin"});
    if let Some(row) = config {
        library["config"] = json!(row);
    }
    let mut asked = fields;
    asked["cmd"] = json!("insert_component");
    asked["library"] = library;
    command(doc, asked)["component"].clone()
}

/// Changes the component's options; the component that has them.
#[track_caller]
fn change(doc: &mut Document<MockKernel>, component: &Value, fields: Value) -> Value {
    let mut asked = fields;
    asked["cmd"] = json!("set_component_parameters");
    asked["component"] = component.clone();
    match &command(doc, asked)["component"] {
        Value::Null => component.clone(),
        changed => changed.clone(),
    }
}

/// The component's line in the query's list.
#[track_caller]
fn line(doc: &Document<MockKernel>, asked: &str, list: &str, component: &Value) -> Value {
    let answer = query(doc, json!({"query": asked}));
    let lines = answer[list].as_array().unwrap();
    let own = lines.iter().find(|line| line["component"] == *component);
    own.unwrap_or_else(|| panic!("{component} is not in {answer}"))
        .clone()
}

/// The component records exactly `wanted`, and the parts list has them.
#[track_caller]
fn assert_articles(doc: &Document<MockKernel>, component: &Value, wanted: &[SupplierPart]) {
    let library = line(doc, "library_parts", "parts", component)["library"].clone();
    // An empty list is left out of a library record.
    let recorded = library.get("supplier_parts").cloned();
    assert_eq!(recorded.unwrap_or(json!([])), json!(wanted), "{library}");
    let listed = line(doc, "parts_list", "rows", component);
    assert_eq!(listed["supplier_parts"], json!(wanted), "{listed}");
}

#[test]
fn options_in_parameters_record_the_same_articles_as_the_rows_name() {
    for (size, ..) in ROWS {
        let by_option = json!({"parameters": {"Size": format!("'{size}'")}});
        for (config, fields) in [
            // By the row's name: linked in its row, and with its options.
            (Some(size), json!({})),
            (Some(size), json!({"parameters": {}})),
            // By its option, from the default row and from another one.
            (None, by_option.clone()),
            (Some("M8"), by_option),
        ] {
            let mut doc = design(true);
            let pin = insert(&mut doc, config, fields);
            assert_articles(&doc, &pin, &articles(size));
        }
    }
}

#[test]
fn a_component_changed_to_another_row_records_that_rows_articles() {
    for (config, fields) in [
        (Some("M6"), json!({})),
        (Some("M6"), json!({"parameters": {}})),
        (None, json!({"parameters": {"Size": "'M6'"}})),
    ] {
        let mut doc = design(true);
        let mut pin = insert(&mut doc, config, fields);
        for (size, by) in [
            ("M8", json!({"parameters": {"Size": "'M8'"}})),
            ("M6", json!({"config": "M6"})),
            ("M10", json!({"parameters": {"Size": "'M10'"}})),
            ("M8", json!({"config": "M8"})),
        ] {
            pin = change(&mut doc, &pin, by);
            assert_articles(&doc, &pin, &articles(size));
        }
        // Opened again without the library: the design's source keeps the
        // rows' articles.
        let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        assert_articles(&reopened, &pin, &articles("M8"));
        let pin = change(&mut reopened, &pin, json!({"parameters": {"Size": "'M6'"}}));
        assert_articles(&reopened, &pin, &articles("M6"));
    }
}

#[test]
fn values_that_match_no_row_have_no_articles() {
    let mut doc = design(false);
    let given = |d: &str, length: &str| json!({"parameters": {"D": d, "Length": length}});
    let pin = insert(&mut doc, Some("M8"), given("8 mm", "55 mm"));
    assert_articles(&doc, &pin, &[]);
    let pin = change(&mut doc, &pin, given("8 mm", "40 mm"));
    assert_articles(&doc, &pin, &articles("M8"));
    let pin = change(&mut doc, &pin, given("6 mm", "40 mm"));
    assert_articles(&doc, &pin, &[]);
}

/// A design saved before its source kept the rows' articles takes them when
/// the library's component is placed again.
#[test]
fn a_source_saved_without_articles_takes_them_from_the_library() {
    let mut doc = design(true);
    let pin = insert(&mut doc, None, json!({"parameters": {"Size": "'M6'"}}));
    let saved: Value = serde_json::from_str(&doc.to_json()).unwrap();
    let mut without_rows = saved.clone();
    let source = without_rows["library_sources"][0].as_object_mut().unwrap();
    assert!(source.remove("rows").is_some());
    let mut standards_only = saved;
    standards_only["library_sources"][0]["rows"] = json!({"M6": {"standards": ["ISO 2338"]}});
    for old in [without_rows, standards_only] {
        let mut doc = Document::from_json(&old.to_string(), MockKernel::default()).unwrap();
        doc.set_link_resolver(Some(Arc::new(Library {
            text: self::pin(true),
        })));
        insert(&mut doc, None, json!({"parameters": {"Size": "'M10'"}}));
        assert_eq!(doc.state().library_sources.iter().count(), 1);
        let pin = change(&mut doc, &pin, json!({"parameters": {"Size": "'M8'"}}));
        assert_articles(&doc, &pin, &articles("M8"));
    }
}
