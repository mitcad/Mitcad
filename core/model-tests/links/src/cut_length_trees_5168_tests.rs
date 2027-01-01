// SPDX-License-Identifier: MIT
//! A library design with components cut to length (mitcad#5168): a piano
//! hinge whose two leaves turn on each other by a revolute joint, its
//! length `L`, linked with its components and options (mitcad#2948). Its
//! manifest cuts it to length (`build.length`); the design at the version
//! read has no length option, as a library version written before its parts
//! cut to length had one stores it. As a single part does since
//! mitcad#4462, it is read with the length an option all the same, within
//! the manifest's shortest and longest: inserted with `L` = 360 mm it is
//! named by the length, its options (the component's and the `configure`
//! query's) offer it, and an options change keeps it.

use std::collections::BTreeMap;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::ValueInput;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::properties::{PropertyOwner, PropertyValue};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, InsertOptions, LibraryPart};
use mitcad_model_api::DocumentApi;
use mitcad_model_tests_support::valves::own;

const V1: &str = "5168516851685168516851685168516851685168";

/// The region of the mock kernel's rectangle sketched at the origin.
const R: &str = "r{c1[c4,c2],c2[c1,c3],c3[c2,c4],c4[c3,c1]}";

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let answer = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A leaf of the hinge, a 10 × 10 × 5 block, by commands: its sketch is
/// `sketch`, its extrusion the next uid.
fn leaf_steps(name: &str, z: f64, sketch: &str) -> Vec<Value> {
    vec![
        json!({"cmd": "create_component", "name": name, "transform": {"translation": [0, 0, z]}}),
        json!({"cmd": "sketch.create"}),
        json!({"cmd": "sketch.add_rectangle", "sketch": sketch, "corner": [0, 0],
               "width": 10, "height": 10}),
        json!({"cmd": "add_feature", "def": {"type": "extrude",
               "profiles": [{"sketch": sketch, "region": R}],
               "extent": {"type": "distance", "distance": 5}, "operation": "new_body"}}),
        json!({"cmd": "activate_component", "component": "C0"}),
    ]
}

/// The library's piano hinge, made by one script of commands: its length
/// L (1000 mm) and how far it opens, Open; Fixed:1 at the origin,
/// grounded, and Flap:1 at (0, 0, 10), joined by the revolute joint Pin
/// from 0 to Open. With `option`, the length is an option of its own
/// table (the parts library from 2.12.0 on); without, the design has no
/// table (before it).
fn piano_hinge(option: bool) -> String {
    let mut doc = Document::new(MockKernel::default());
    let mut steps = vec![
        json!({"comment": "A piano hinge cut to length."}),
        json!({"cmd": "add_parameter", "name": "L", "expression": "1000 mm"}),
        json!({"cmd": "add_parameter", "name": "Open", "expression": "180 deg"}),
    ];
    steps.extend(leaf_steps("Fixed", 0.0, "F1"));
    steps.push(json!({"cmd": "ground_occurrence", "occurrence": "Fixed:1"}));
    steps.extend(leaf_steps("Flap", 10.0, "F3"));
    steps.push(
        json!({"cmd": "add_joint", "kind": "revolute", "name": "Pin",
           "a": {"occurrence": "Flap:1", "geometry": {"point": [0, 0, 0]}},
           "b": {"occurrence": "Fixed:1", "geometry": {"point": [0, 0, 10]}},
           "limits": {"rz": {"min": "0 deg", "max": "Open"}}}),
    );
    if option {
        steps.push(json!({"cmd": "set_configurations", "configurations": {
            "options": ["L"], "default": "1000 mm",
            "rows": [{"name": "1000 mm", "values": {"L": "1000 mm"}}]}}));
    }
    run(&mut doc, json!({"cmd": "run_script", "steps": steps}));
    for (name, uid) in [("Fixed", 2), ("Flap", 4)] {
        run(
            &mut doc,
            json!({"cmd": "rename_body", "uid": BodyUid::new(FeatureUid(uid), 0), "name": name}),
        );
    }
    doc.to_json()
}

/// The library in memory: `piano-hinge` without the length option,
/// `piano-hinge-option` with it, both cut to length by the manifest
/// (20 mm to 2000 mm).
struct Library {
    plain: String,
    option: String,
}

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let text = match request.component.as_str() {
            "piano-hinge" => self.plain.clone(),
            "piano-hinge-option" => self.option.clone(),
            other => return Err(format!("the library has no component {other}")),
        };
        Ok(LibrarySource {
            text,
            store: MemoryStore::new(),
            rev: V1.to_owned(),
            label: "v1.0.0".to_owned(),
            library: "test-hinges".to_owned(),
            url: "https://example.org/hinges.git".to_owned(),
            library_name: "Test hinges".to_owned(),
            component: request.component.clone(),
            authors: vec!["Hinge makers".to_owned()],
            path: format!("hinges/{}.mitcad", request.component),
            name: "Piano hinge".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Piano hinge L={L}".to_owned(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: Some(json!({"role": "connector",
                "length": {"parameter": "L", "min": "20 mm", "max": "2000 mm",
                           "stock": ["2000 mm"]}})),
            rows: BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn with_library() -> Document<MockKernel> {
    let library = Arc::new(Library {
        plain: piano_hinge(false),
        option: piano_hinge(true),
    });
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(library));
    doc
}

fn part(component: &str) -> LibraryPart {
    LibraryPart {
        library: "test-hinges".to_owned(),
        url: "https://example.org/hinges.git".to_owned(),
        rev: "v1.0.0".to_owned(),
        component: component.to_owned(),
        config: None,
        standard: String::new(),
        part: None,
    }
}

/// An insert with the length given.
fn at_length(length: &str) -> InsertOptions {
    InsertOptions {
        parameters: Some(BTreeMap::from([(
            "L".to_owned(),
            ValueInput::Name(length.to_owned()),
        )])),
        ..InsertOptions::default()
    }
}

/// The length the component's design is configured at, the options of its
/// configured table and the length's limits.
fn configured(
    doc: &Document<MockKernel>,
    component: ComponentUid,
) -> (f64, Vec<String>, Option<String>, Option<String>) {
    let shown = doc.component_options(component).expect("its options");
    assert!(shown.error.is_none(), "{:?}", shown.error);
    let state = shown.configured.expect("configured").state;
    let id = state.parameters.find("L").expect("its length");
    let limits = state.parameters.get(id).unwrap().limits();
    (
        state.parameters.value(id).unwrap(),
        state.configurations.options.clone(),
        limits.min.clone(),
        limits.max.clone(),
    )
}

/// The tree's options as written.
fn written(doc: &Document<MockKernel>, component: ComponentUid) -> BTreeMap<String, String> {
    let c = doc.assembly().component(component).unwrap();
    let tree = c
        .link
        .as_ref()
        .unwrap()
        .tree
        .as_ref()
        .expect("its components");
    let options = tree.options.as_ref().expect("its options");
    assert!(options.error.is_none(), "{options:?}");
    options.parameters.clone()
}

fn designation(doc: &Document<MockKernel>, component: ComponentUid) -> String {
    let c = doc.assembly().component(component).unwrap();
    c.library
        .as_ref()
        .expect("a library part")
        .designation
        .clone()
}

#[test]
fn a_hinge_cut_to_length_without_the_option_takes_its_length_and_keeps_it() {
    let mut doc = with_library();
    let (linked, _) = doc
        .insert_library_component(&part("piano-hinge"), &at_length("360 mm"))
        .unwrap();

    // Linked with its components and the pin, named by its length.
    let c = doc.assembly().component(linked).unwrap();
    assert!(c.link.as_ref().unwrap().tree.is_some());
    assert_eq!(doc.assembly().name(linked), "Piano hinge L=360");
    assert_eq!(designation(&doc, linked), "Piano hinge L=360");
    assert_eq!(written(&doc, linked)["L"], "360 mm");
    // Its options offer the length within the manifest's limits.
    let (length, options, min, max) = configured(&doc, linked);
    assert!((length - 360.0).abs() < 1e-9, "{length}");
    assert_eq!(options, ["L"]);
    assert_eq!(min.as_deref(), Some("20 mm"));
    assert_eq!(max.as_deref(), Some("2000 mm"));
    let answer = query(
        &doc,
        json!({"query": "configure", "component": linked.to_string()}),
    );
    assert_eq!(answer["options"][0]["name"], "L", "{answer}");
    assert_eq!(answer["options"][0]["value"], json!(360.0), "{answer}");
    assert_eq!(answer["options"][0]["domain"]["kind"], "range", "{answer}");
    assert_eq!(
        answer["options"][0]["domain"]["min"],
        json!(20.0),
        "{answer}"
    );
    assert_eq!(
        answer["options"][0]["domain"]["max"],
        json!(2000.0),
        "{answer}"
    );

    // Another option changed (Edit Options): the length kept.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "parameters": {"Open": "90 deg"}}),
    );
    assert_eq!(
        doc.undo_label(),
        Some("Change Options of Piano hinge L=360")
    );
    let texts = written(&doc, linked);
    assert_eq!(texts["L"], "360 mm");
    assert_eq!(texts["Open"], "90 deg");
    let (length, options, ..) = configured(&doc, linked);
    assert!((length - 360.0).abs() < 1e-9, "{length}");
    assert_eq!(options, ["L"]);
    assert_eq!(designation(&doc, linked), "Piano hinge L=360");

    // The length changed: the part is named by the new one.
    run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "parameters": {"L": "500 mm"}}),
    );
    assert_eq!(written(&doc, linked)["L"], "500 mm");
    let (length, ..) = configured(&doc, linked);
    assert!((length - 500.0).abs() < 1e-9, "{length}");
    assert_eq!(designation(&doc, linked), "Piano hinge L=500");
    let answer = query(
        &doc,
        json!({"query": "configure", "component": linked.to_string()}),
    );
    assert_eq!(answer["options"][0]["value"], json!(500.0), "{answer}");

    // Placed with no values of its own, the hinge is made anew by its first
    // change: a Part number typed on a leaf stays on that leaf (mitcad#8163).
    let mut doc = with_library();
    let (linked, _) = doc
        .insert_library_component(&part("piano-hinge-option"), &InsertOptions::default())
        .unwrap();
    let leaf = |doc: &Document<MockKernel>, hinge: ComponentUid, name: &str| {
        let a = doc.assembly();
        let mut inside = a.occurrences.iter().filter(|o| o.parent == hinge);
        let found = inside.find(|o| a.name(o.component).starts_with(name));
        found.expect("its leaf").component
    };
    let flap = leaf(&doc, linked, "Flap");
    own(&mut doc, flap, "Part number", "FLAP-1");
    let changed = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": linked.to_string(),
               "parameters": {"L": "500 mm"}}),
    );
    let hinge: ComponentUid = changed["component"].as_str().unwrap().parse().unwrap();
    assert_ne!(hinge, linked);
    let number = |name: &str| {
        let owner = PropertyOwner::Component(leaf(&doc, hinge, name));
        let number = doc.property_store().get(owner, "Identity", "Part number");
        number.map(|p| p.value.clone())
    };
    let typed = PropertyValue::Text("FLAP-1".to_owned());
    assert_eq!(number("Flap"), Some(typed));
    assert_eq!(number("Fixed"), None);
}
