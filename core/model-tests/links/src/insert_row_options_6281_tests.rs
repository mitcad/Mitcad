// SPDX-License-Identifier: MIT
//! An inserted component's option given in `parameters` chooses its table
//! row as the row's name does (mitcad#6281), with the mock kernel and a
//! library in memory: a pin with the option Size, the columns D and Length
//! that follow it and a standard per row. Inserted by the row's name and by
//! `parameters`, and changed to another row by either: the same box, volume
//! and designation. Values that no row has together, or that contradict the
//! row, are refused in words that name the option.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::kernel::Kernel;
use mitcad_model::library::{LibraryRequest, LibraryRow, LibrarySource, LinkResolver};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";

/// The pin's rows: its Size, D, Length (mm) and the standard it is made to.
const ROWS: [(&str, f64, f64, &str); 3] = [
    ("M6", 6.0, 20.0, "ISO 2338"),
    ("M8", 8.0, 40.0, "DIN 7"),
    ("M10", 10.0, 60.0, "ISO 8734"),
];

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap_or(Value::Null))
        .map_err(|e| e.to_string())
}

/// A square pin D x D, Length long, only in the rows of its table.
fn pin() -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Size", "'M6'"), ("D", "6 mm"), ("Length", "20 mm")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        )
        .unwrap();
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
            json!({"name": size, "values": {"Size": format!("'{size}'"),
                   "D": format!("{d} mm"), "Length": format!("{length} mm")}})
        })
        .collect();
    command(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size"], "closed": true, "parameters": ["D", "Length"],
            "default": "M6", "rows": rows}}),
    )
    .unwrap();
    doc.to_json()
}

/// The library in memory: the pin at one version, its rows' standards and
/// the pattern `{standard} pin {config}`.
struct Library {
    text: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let rows: BTreeMap<String, LibraryRow> = ROWS
            .iter()
            .map(|(size, _, _, standard)| {
                let row = LibraryRow {
                    standards: vec![(*standard).to_owned()],
                    ..LibraryRow::default()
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
            standard: "ISO 2338 / DIN 7 / ISO 8734".to_owned(),
            license: "CC0-1.0".to_owned(),
            designation: "{standard} pin {config}".to_owned(),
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

fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.kernel().measures.set(true);
    doc.set_link_resolver(Some(Arc::new(Library { text: pin() })));
    doc
}

/// Inserts the pin, in the row `config` when given, with the other fields
/// of the command.
fn insert(
    doc: &mut Document<MockKernel>,
    config: Option<&str>,
    fields: Value,
) -> Result<Value, String> {
    let mut library = json!({"id": "test-pins", "url": "https://example.org/pins.git",
                             "rev": V1, "component": "pin"});
    if let Some(row) = config {
        library["config"] = json!(row);
    }
    let mut asked = fields;
    asked["cmd"] = json!("insert_component");
    asked["library"] = library;
    command(doc, asked)
}

fn uid(answer: &Value) -> ComponentUid {
    answer["component"].as_str().unwrap().parse().unwrap()
}

/// Changes the component's options; the component that has them.
fn change(
    doc: &mut Document<MockKernel>,
    component: ComponentUid,
    fields: Value,
) -> Result<ComponentUid, String> {
    let mut asked = fields;
    asked["cmd"] = json!("set_component_parameters");
    asked["component"] = json!(component);
    let answer = command(doc, asked)?;
    Ok(answer["component"]
        .as_str()
        .map_or(component, |text| text.parse().unwrap()))
}

fn designation(doc: &Document<MockKernel>, component: ComponentUid) -> String {
    let component = doc.assembly().component(component).unwrap();
    component.library.as_ref().unwrap().designation.clone()
}

/// The size of the component's one body and its volume.
fn measured(doc: &Document<MockKernel>, component: ComponentUid) -> ([f64; 3], f64) {
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    let shape = doc.body_shape(bodies[0]).unwrap();
    let bounds = shape.bounds.unwrap();
    let volume = doc.kernel().mass_properties(shape).unwrap().volume;
    (
        std::array::from_fn(|i| bounds.max[i] - bounds.min[i]),
        volume,
    )
}

/// Whether the component is the pin of the row `size`: its box and volume.
#[track_caller]
fn assert_body(doc: &Document<MockKernel>, component: ComponentUid, size: &str) {
    let (_, d, length, _) = ROWS.iter().find(|row| row.0 == size).unwrap();
    let (made, volume) = measured(doc, component);
    let wanted = [*d, *d, *length];
    assert!(
        (0..3).all(|i| (made[i] - wanted[i]).abs() < 1e-6),
        "{size}: {made:?}"
    );
    assert!((volume - d * d * length).abs() < 1e-6, "{size}: {volume}");
}

/// The designation of the row `size`, as the library's pattern makes it.
fn designation_of(size: &str) -> String {
    let (.., standard) = ROWS.iter().find(|row| row.0 == size).unwrap();
    format!("{standard} pin {size}")
}

/// The box, the volume and the designation of the row `size`.
#[track_caller]
fn assert_row(doc: &Document<MockKernel>, component: ComponentUid, size: &str) {
    assert_body(doc, component, size);
    assert_eq!(designation(doc, component), designation_of(size));
}

#[test]
fn an_option_in_parameters_inserts_the_same_as_the_rows_name() {
    for (size, ..) in ROWS {
        // By the row's name: as a copy (its own sketches and features) and
        // linked with its options.
        let mut doc = design();
        let copy = uid(&insert(&mut doc, Some(size), json!({"link": false})).unwrap());
        assert_row(&doc, copy, size);
        let mut doc = design();
        let named = uid(&insert(&mut doc, Some(size), json!({"parameters": {}})).unwrap());
        assert_row(&doc, named, size);
        // Linked without options; the mock keeps no size of such a body.
        let mut doc = design();
        let linked = uid(&insert(&mut doc, Some(size), json!({})).unwrap());
        assert_eq!(designation(&doc, linked), designation_of(size));

        // By its option.
        let mut doc = design();
        let answer = insert(
            &mut doc,
            None,
            json!({"parameters": {"Size": format!("'{size}'")}}),
        )
        .unwrap();
        assert_eq!(answer["moves"], json!([]), "{answer}");
        let given = uid(&answer);
        assert_row(&doc, given, size);
        assert_eq!(doc.assembly().name(given), designation_of(size));
        // And when the row named is another one, which it starts from.
        let mut doc = design();
        let answer = insert(
            &mut doc,
            Some("M10"),
            json!({"parameters": {"Size": format!("'{size}'")}}),
        );
        assert_row(&doc, uid(&answer.unwrap()), size);
    }
}

#[test]
fn a_placed_component_takes_the_values_of_the_row_it_is_changed_to() {
    // Inserted by the row's name (linked, with its options or without) and
    // by the option.
    let inserts = [
        (Some("M8"), json!({})),
        (Some("M8"), json!({"parameters": {}})),
        (None, json!({"parameters": {"Size": "'M8'"}})),
    ];
    for (config, fields) in inserts {
        let mut doc = design();
        let mut pin = uid(&insert(&mut doc, config, fields).unwrap());
        // To another row by the option, by its name, and by the option
        // again: nothing of the row before stays.
        for (size, by) in [
            ("M10", json!({"parameters": {"Size": "'M10'"}})),
            ("M6", json!({"config": "M6"})),
            ("M8", json!({"parameters": {"Size": "'M8'"}})),
            ("M10", json!({"config": "M10"})),
        ] {
            pin = change(&mut doc, pin, by).unwrap();
            assert_row(&doc, pin, size);
        }
        // Saved and opened again: no library needed, the row's standard
        // kept with its source.
        let mut reopened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
        reopened.kernel().measures.set(true);
        reopened.recompute();
        assert_row(&reopened, pin, "M10");
        let pin = change(&mut reopened, pin, json!({"parameters": {"Size": "'M8'"}})).unwrap();
        assert_row(&reopened, pin, "M8");
    }
}

#[test]
fn values_no_row_has_together_are_refused_with_the_options_name() {
    let mut doc = design();
    let before = doc.to_json();
    let refused = |answer: Result<Value, String>| answer.unwrap_err();
    // A Size that no row has.
    let why = refused(insert(
        &mut doc,
        None,
        json!({"parameters": {"Size": "'M9'"}}),
    ));
    assert!(
        why.contains("Pin: no row of its table has Size M9 (its rows have M6, M8, M10)"),
        "{why}"
    );
    // A combination that no row has: the row of this Size is 40 mm long.
    let why = refused(insert(
        &mut doc,
        None,
        json!({"parameters": {"Size": "'M8'", "Length": "60 mm"}}),
    ));
    assert!(
        why.contains("Length 60 mm does not go with Size M8: that row has Length 40 mm"),
        "{why}"
    );
    assert_eq!(doc.to_json(), before, "a refusal must leave the design");
    // With the row's own value the two agree.
    let fields = json!({"parameters": {"Size": "'M8'", "Length": "40 mm"}});
    let pin = uid(&insert(&mut doc, None, fields).unwrap());
    assert_row(&doc, pin, "M8");

    // The same for the placed component.
    let before = doc.to_json();
    let why = change(&mut doc, pin, json!({"parameters": {"Size": "'M9'"}})).unwrap_err();
    assert!(why.contains("no row of its table has Size M9"), "{why}");
    let wrong = json!({"parameters": {"Size": "'M10'", "D": "8 mm"}});
    let why = change(&mut doc, pin, wrong).unwrap_err();
    assert!(
        why.contains("D 8 mm does not go with Size M10: that row has D 10 mm"),
        "{why}"
    );
    assert_eq!(doc.to_json(), before, "a refusal must leave the design");
    // Its Length of the insert was the old row's.
    let pin = change(&mut doc, pin, json!({"parameters": {"Size": "'M10'"}})).unwrap();
    assert_row(&doc, pin, "M10");
}

#[test]
fn an_option_bound_to_the_design_brings_its_rows_values() {
    let mut doc = design();
    command(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Pins", "expression": "'M8'"}),
    )
    .unwrap();
    let answer = insert(&mut doc, None, json!({"parameters": {"Size": "Pins"}})).unwrap();
    let pin = uid(&answer);
    assert_row(&doc, pin, "M8");
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Pins", "expression": "'M10'"}),
    )
    .unwrap();
    assert_body(&doc, pin, "M10");
    // Another row by its name: the binding would hold it in this one.
    let why = change(&mut doc, pin, json!({"config": "M6"})).unwrap_err();
    assert!(
        why.contains("Size follows a parameter of this design"),
        "{why}"
    );
    assert_body(&doc, pin, "M10");
}
