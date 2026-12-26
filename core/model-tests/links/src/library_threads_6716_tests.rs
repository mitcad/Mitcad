// SPDX-License-Identifier: MIT
//! Modeled Threads of a library component (mitcad#6716) with the mock kernel
//! and a library in memory: the choice stored with the component, changed,
//! undone and saved, kept over another size and a library update; a copy's
//! own threads; a thread that cannot be modeled told in words; one line in
//! the parts list for both ways; and a component without threads, which
//! offers none. What the kernel makes of them is
//! `cli.library_modeled_threads`.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::FeatureDef;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::ComponentUid;
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

const V1: &str = "1111111111111111111111111111111111111111";
const V2: &str = "2222222222222222222222222222222222222222";

fn command(doc: &mut Document<MockKernel>, command: &Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, step: Value) -> Value {
    command(doc, &step).unwrap_or_else(|e| panic!("{step}: {e}"))
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

/// A round pin of the sizes M4 and M6, `threaded` with a cosmetic thread
/// that follows the size, `length` mm long.
fn pin(threaded: bool, length: &str) -> String {
    let mut doc = Document::new(MockKernel::default());
    for (name, value) in [("d", "4 mm"), ("P", "0.7 mm"), ("L", length)] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": value}),
        );
    }
    run(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "cylinder", "plane": "xy", "center": [0, 0],
               "diameter": "d", "height": "L", "operation": "new_body"}}),
    );
    if threaded {
        run(
            &mut doc,
            json!({"cmd": "add_feature", "def": {"type": "thread",
                   "faces": [{"body": "F1.b0", "face": "F1:side0"}],
                   "thread": {"standard": "custom"}, "custom": {"major": "d", "pitch": "P"},
                   "modeled": false}}),
        );
    }
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "selectors": ["Size"], "parameters": ["d", "P"], "default": "M4", "rows": [
                {"name": "M4", "select": {"Size": "M4"}, "values": {"d": "4 mm", "P": "0.7 mm"}},
                {"name": "M6", "select": {"Size": "M6"}, "values": {"d": "6 mm", "P": "1 mm"}}]}}),
    );
    doc.to_json()
}

/// A library of a threaded and a plain pin, longer in its second version.
struct Library;

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        let newer = request.rev == V2;
        Ok(LibrarySource {
            text: pin(
                request.component == "stud",
                if newer { "12 mm" } else { "10 mm" },
            ),
            store: MemoryStore::new(),
            rev: request.rev.clone(),
            label: if newer { "v1.1.0" } else { "v1.0.0" }.to_owned(),
            library: "test-pins".to_owned(),
            url: "https://example.org/pins.git".to_owned(),
            library_name: "Test pins".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: format!("pins/{}.mitcad", request.component),
            name: "Round pin".to_owned(),
            standard: "TP 2".to_owned(),
            license: "CC0-1.0".to_owned(),
            designation: String::new(),
            supplier: None,
            part_number: None,
            supplier_url: None,
            build: None,
            rows: std::collections::BTreeMap::new(),
            non_printable: false,
            not_sectioned: false,
            parts: Vec::new(),
        })
    }
}

fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    doc.set_link_resolver(Some(Arc::new(Library)));
    doc
}

/// `insert_component` of the pin `component` in M4.
fn insert(component: &str, extra: Value) -> Value {
    let mut step = json!({"cmd": "insert_component", "library": {"id": "test-pins",
        "url": "https://example.org/pins.git", "rev": V1, "component": component, "config": "M4"}});
    for (key, value) in extra.as_object().unwrap() {
        step[key] = value.clone();
    }
    step
}

fn uid(answer: &Value) -> ComponentUid {
    answer["component"].as_str().unwrap().parse().unwrap()
}

/// The component's choice as the choosers read it: null where there is
/// nothing to choose.
fn choice(doc: &Document<MockKernel>, component: ComponentUid) -> Value {
    query(doc, json!({"query": "configure", "component": component}))["modeled_threads"].clone()
}

/// Whether the component's body was made with a modeled thread.
fn is_modeled(doc: &mut Document<MockKernel>, component: ComponentUid) -> bool {
    doc.recompute();
    let bodies = doc.component_bodies(component);
    assert_eq!(bodies.len(), 1, "{bodies:?}");
    doc.body_shape(bodies[0])
        .unwrap()
        .history
        .contains("thread(")
}

#[test]
fn the_choice_is_off_until_it_is_made_and_undone_in_one_step() {
    let mut doc = design();
    let stud = uid(&run(&mut doc, insert("stud", json!({}))));
    assert_eq!(choice(&doc, stud), json!(false));
    assert!(!is_modeled(&mut doc, stud));

    let on = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": stud, "modeled_threads": true}),
    );
    let modeled = uid(&on);
    assert_eq!(on["modeled_threads"], json!(true), "{on}");
    assert_eq!(on["threads"], json!(true), "{on}");
    assert_eq!(choice(&doc, modeled), json!(true));
    assert!(is_modeled(&mut doc, modeled));

    doc.undo().unwrap();
    assert_eq!(choice(&doc, stud), json!(false));
    assert!(!is_modeled(&mut doc, stud));
    doc.redo().unwrap();
    assert!(is_modeled(&mut doc, modeled));

    let off = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": modeled, "modeled_threads": false}),
    );
    assert_eq!(off["modeled_threads"], json!(false), "{off}");
    assert!(!is_modeled(&mut doc, uid(&off)));
}

#[test]
fn the_choice_is_kept_over_a_size_a_library_update_and_a_saved_file() {
    let mut doc = design();
    let stud = uid(&run(
        &mut doc,
        insert("stud", json!({"modeled_threads": true})),
    ));
    assert_eq!(choice(&doc, stud), json!(true));
    assert!(is_modeled(&mut doc, stud));

    let larger = run(
        &mut doc,
        json!({"cmd": "set_component_parameters", "component": stud, "config": "M6"}),
    );
    let stud = uid(&larger);
    assert_eq!(larger["modeled_threads"], json!(true), "{larger}");
    assert!(is_modeled(&mut doc, stud));

    run(
        &mut doc,
        json!({"cmd": "update_library_parts", "changes": [{"component": stud, "rev": V2}]}),
    );
    assert_eq!(choice(&doc, stud), json!(true));
    assert!(is_modeled(&mut doc, stud));

    // The file has the choice beside the features, so that a MitCad without
    // it opens the design with the threads cosmetic.
    let saved = doc.to_json();
    let file: Value = serde_json::from_str(&saved).unwrap();
    assert_eq!(
        file["modeled_threads"].as_array().map(Vec::len),
        Some(1),
        "{}",
        file["modeled_threads"]
    );
    assert!(!file["features"].to_string().contains("modeled_threads"));
    let mut reopened = Document::from_json(&saved, MockKernel::default()).unwrap();
    reopened.set_link_resolver(Some(Arc::new(Library)));
    assert_eq!(choice(&reopened, stud), json!(true));
    assert!(is_modeled(&mut reopened, stud));
}

#[test]
fn both_ways_of_a_size_are_in_one_design_and_one_line_of_the_parts_list() {
    let mut doc = design();
    let plain = uid(&run(&mut doc, insert("stud", json!({}))));
    let modeled = uid(&run(
        &mut doc,
        insert("stud", json!({"modeled_threads": true})),
    ));
    assert_ne!(plain, modeled);
    assert!(!is_modeled(&mut doc, plain));
    assert!(is_modeled(&mut doc, modeled));
    let rows = doc.bom_rows(false);
    let counted: Vec<usize> = rows
        .iter()
        .map(|row| row.needs.iter().map(|need| need.quantity).sum())
        .collect();
    assert_eq!(counted, [2], "{rows:?}");
}

#[test]
fn a_copy_has_its_own_threads_modeled() {
    for on in [false, true] {
        let mut doc = design();
        let copy = uid(&run(
            &mut doc,
            insert("stud", json!({"link": false, "modeled_threads": on})),
        ));
        let threads: Vec<bool> = doc
            .features()
            .filter(|f| f.component == copy)
            .filter_map(|f| match &f.def {
                FeatureDef::Thread(def) => Some(def.modeled),
                _ => None,
            })
            .collect();
        assert_eq!(threads, [on]);
    }
}

#[test]
fn a_thread_that_cannot_be_modeled_stays_cosmetic_and_is_told() {
    let mut doc = design();
    doc.kernel().fail.borrow_mut().insert("thread");
    let stud = uid(&run(
        &mut doc,
        insert("stud", json!({"modeled_threads": true})),
    ));
    assert!(!is_modeled(&mut doc, stud));
    // The choice stays: another size may be modeled.
    assert_eq!(choice(&doc, stud), json!(true));
    let told: Vec<String> = doc
        .features()
        .filter(|f| f.component == stud)
        .flat_map(|f| doc.warnings(f.uid).to_vec())
        .collect();
    assert_eq!(
        told,
        ["A thread of this component cannot be modeled in this size, so it stays cosmetic"]
    );
}

#[test]
fn a_component_without_threads_offers_no_choice() {
    let mut doc = design();
    let plain = uid(&run(&mut doc, insert("dowel", json!({}))));
    assert_eq!(choice(&doc, plain), Value::Null);
    for step in [
        insert("dowel", json!({"modeled_threads": true})),
        insert("dowel", json!({"modeled_threads": true, "link": false})),
        json!({"cmd": "set_component_parameters", "component": plain, "modeled_threads": true}),
    ] {
        let error = command(&mut doc, &step).unwrap_err();
        assert!(error.contains("no cosmetic thread to model"), "{error}");
    }
    // Nor does a component of the design's own.
    let own = run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Bracket"}),
    );
    let error = command(
        &mut doc,
        &json!({"cmd": "set_component_parameters", "component": own["component"],
                "modeled_threads": true}),
    )
    .unwrap_err();
    assert!(error.contains("is not a library component"), "{error}");
}
