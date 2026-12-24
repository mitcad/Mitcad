// SPDX-License-Identifier: MIT
//! The names of the bodies of a component linked with options or in a row
//! of its design's table (mitcad#6286), with the mock kernel. The source
//! is a pipe flange with the bodies Flange, Gasket and Bolt, the options
//! Size and Seal and the rows DN50, DN80 and Bare (without the Gasket).
//!
//! - Linked without options, with `parameters` and in a row, the bodies
//!   have the same names, and keep them when the row or a value changes;
//!   with the bodies in the root and in a component of the design.
//! - A row or a value of this design without the Gasket: each body has the
//!   name it has in the design then, a name given here stays, and undo
//!   brings the names back.
//! - Update Link brings a renamed body's name; a design saved before takes
//!   the names with its next edit.
//! - A library part does the same, with options and without; one of a
//!   single body is named by its designation.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{BodyUid, ComponentUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, ValueInput};
use mitcad_model_api::DocumentApi;

const FILE: &str = "flange.mitcad";
const V1: &str = "1111111111111111111111111111111111111111";
const ALL: [&str; 3] = ["Bolt", "Flange", "Gasket"];

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    let reply = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&reply).unwrap()
}

/// The flange (see the module docs), its bodies in a component when
/// `made`; only the first `bodies` of Flange, Gasket and Bolt.
fn flange(made: bool, bodies: usize) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("Size", "100 mm"), ("Seal", "'Yes'")] {
        run(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    if made {
        doc.create_component(Some("Pipe flange"), Transform::IDENTITY, true)
            .unwrap();
    }
    for (i, name) in ["Flange", "Gasket", "Bolt"]
        .into_iter()
        .take(bodies)
        .enumerate()
    {
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(
                sketch,
                [0.0, 50.0 * i as f64],
                &ValueInput::Name("Size".into()),
                &num(20.0),
            )
            .unwrap()
            .region;
        let uid = doc
            .add_feature(&extrude(sketch, &[&region], 10.0, "new_body", &[]), None)
            .unwrap()
            .uid;
        doc.rename_body(BodyUid::new(uid, 0), name).unwrap();
        if name == "Gasket" {
            run(
                &mut doc,
                json!({"cmd": "suppress_feature", "uid": uid, "expression": "Seal == 'No'"}),
            );
        }
    }
    if made {
        doc.activate_component(ComponentUid::ROOT).unwrap();
    }
    run(
        &mut doc,
        json!({"cmd": "set_configurations", "configurations": {
            "options": ["Size", "Seal"], "closed": false, "default": "DN50",
            "rows": [
                {"name": "DN50", "values": {"Size": "100 mm", "Seal": "'Yes'"}},
                {"name": "DN80", "values": {"Size": "140 mm", "Seal": "'Yes'"}},
                {"name": "Bare", "values": {"Size": "100 mm", "Seal": "'No'"}}]}}),
    );
    doc
}

fn folder(name: &str, source: &Document<MockKernel>) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    write(&dir, source);
    dir
}

fn write(dir: &Path, source: &Document<MockKernel>) {
    std::fs::write(dir.join(FILE), source.to_json()).unwrap();
}

/// The flange inserted linked with the fields of `with`: its component.
fn insert(doc: &mut Document<MockKernel>, dir: &Path, with: &Value) -> ComponentUid {
    let mut cmd = json!({"cmd": "insert_component", "path": FILE, "link": true,
                         "base": dir.to_string_lossy()});
    for (field, value) in with.as_object().unwrap() {
        cmd[field] = value.clone();
    }
    component(&run(doc, cmd))
}

fn component(reply: &Value) -> ComponentUid {
    reply["component"].as_str().unwrap().parse().unwrap()
}

/// The names of the bodies of every component, sorted: those of the one
/// flange inserted, also of the components linked with it.
fn names(doc: &Document<MockKernel>) -> Vec<String> {
    let mut names: Vec<String> = doc
        .assembly()
        .components
        .iter()
        .flat_map(|c| doc.component_bodies(c.uid))
        .map(|body| doc.body_name(body))
        .collect();
    names.sort();
    names
}

fn body_named(doc: &Document<MockKernel>, component: ComponentUid, name: &str) -> BodyUid {
    doc.component_bodies(component)
        .into_iter()
        .find(|body| doc.body_name(*body) == name)
        .unwrap_or_else(|| panic!("no body {name} in {:?}", names(doc)))
}

/// Edit Options: the component in the row `config`.
fn change_row(doc: &mut Document<MockKernel>, component: ComponentUid, config: &str) {
    run(
        doc,
        json!({"cmd": "set_component_parameters", "component": component.to_string(),
               "config": config}),
    );
}

#[test]
fn the_bodies_have_the_same_names_without_options_with_parameters_and_in_a_row() {
    for made in [false, true] {
        let dir = folder("6286-forms", &flange(made, 3));
        for with in [
            json!({}),
            json!({"parameters": {"Size": "120 mm"}}),
            json!({"config": "DN80"}),
            json!({"config": "DN80", "parameters": {"Size": "120 mm"}}),
        ] {
            let mut doc = Document::new(MockKernel::default());
            let linked = insert(&mut doc, &dir, &with);
            assert_eq!(names(&doc), ALL, "made {made}: {with}");
            if with == json!({}) {
                continue;
            }
            // Another row and another value: the same bodies.
            for row in ["DN50", "DN80"] {
                change_row(&mut doc, linked, row);
                assert_eq!(names(&doc), ALL, "made {made}: {with}, then {row}");
            }
            run(
                &mut doc,
                json!({"cmd": "set_component_parameters", "component": linked.to_string(),
                       "parameters": {"Size": "130 mm"}}),
            );
            assert_eq!(names(&doc), ALL, "made {made}: {with}, then Size");
            // The row without the Gasket, and back.
            change_row(&mut doc, linked, "Bare");
            assert_eq!(names(&doc), ["Bolt", "Flange"], "made {made}: {with}");
            change_row(&mut doc, linked, "DN50");
            assert_eq!(names(&doc), ALL, "made {made}: {with}, back");
        }
    }
}

#[test]
fn the_names_follow_a_parameter_of_this_design_and_a_name_given_here_stays() {
    let dir = folder("6286-bound", &flange(false, 3));
    let mut doc = Document::new(MockKernel::default());
    run(
        &mut doc,
        json!({"cmd": "add_parameter", "name": "Sealed", "expression": "'Yes'"}),
    );
    let linked = insert(&mut doc, &dir, &json!({"parameters": {"Seal": "Sealed"}}));
    assert_eq!(names(&doc), ALL);
    let front = body_named(&doc, linked, "Flange");
    doc.rename_body(front, "Front").unwrap();

    // The Gasket goes: the body after it takes its number and its own name.
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Sealed", "expression": "'No'"}),
    );
    assert_eq!(names(&doc), ["Bolt", "Front"]);
    assert_eq!(doc.body_name(front), "Front");
    // The names are of the edit's own undo step.
    doc.undo().unwrap();
    assert_eq!(names(&doc), ["Bolt", "Front", "Gasket"]);
    doc.redo().unwrap();
    assert_eq!(names(&doc), ["Bolt", "Front"]);
    run(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "Sealed", "expression": "'Yes'"}),
    );
    assert_eq!(names(&doc), ["Bolt", "Front", "Gasket"]);
}

#[test]
fn update_link_brings_new_names_and_a_design_saved_before_takes_them() {
    let mut source = flange(false, 3);
    let dir = folder("6286-update", &source);
    let mut doc = Document::new(MockKernel::default());
    let linked = insert(&mut doc, &dir, &json!({"config": "DN80"}));
    let gasket = source
        .component_bodies(ComponentUid::ROOT)
        .into_iter()
        .find(|body| source.body_name(*body) == "Gasket")
        .unwrap();
    source.rename_body(gasket, "Sealing ring").unwrap();
    write(&dir, &source);
    run(
        &mut doc,
        json!({"cmd": "update_link", "component": linked.to_string(),
               "base": dir.to_string_lossy()}),
    );
    let wanted = ["Bolt", "Flange", "Sealing ring"];
    assert_eq!(names(&doc), wanted);

    // Saved and opened again: the names, and the record of them that lets
    // them follow the next row.
    let mut again = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    again.recompute();
    assert_eq!(names(&again), wanted);
    change_row(&mut again, linked, "Bare");
    assert_eq!(names(&again), ["Bolt", "Flange"]);

    // As a design saved before its bodies took the names.
    let mut state = doc.state().clone();
    for c in &mut state.assembly.components {
        if let Some(link) = c.link.as_mut() {
            link.given.clear();
        }
    }
    for (i, name) in state.body_names.values_mut().enumerate() {
        *name = format!("Body{}", 41 + i);
    }
    let mut old = Document::from_state(MockKernel::default(), state);
    old.recompute();
    assert_eq!(names(&old), ["Body41", "Body42", "Body43"]);
    change_row(&mut old, linked, "DN50");
    assert_eq!(names(&old), wanted);
}

/// A library in memory with the flange at one version.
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
            library: "test-flanges".to_owned(),
            url: "https://example.org/flanges.git".to_owned(),
            library_name: "Test flanges".to_owned(),
            component: request.component.clone(),
            authors: vec!["Flange makers".to_owned()],
            path: "flanges/flange.mitcad".to_owned(),
            name: "Pipe flange".to_owned(),
            standard: String::new(),
            license: "CC0-1.0".to_owned(),
            designation: "Flange {config}".to_owned(),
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

#[test]
fn a_library_part_has_the_same_names_with_options_and_without() {
    // (bodies, the names in the row DN50, those in DN80)
    let cases: [(usize, &[&str], &[&str]); 2] =
        [(3, &ALL, &ALL), (1, &["Flange DN50"], &["Flange DN80"])];
    for (bodies, first, second) in cases {
        for parameters in [None, Some(json!({}))] {
            let mut doc = Document::new(MockKernel::default());
            doc.set_link_resolver(Some(Arc::new(Library {
                text: flange(false, bodies).to_json(),
            })));
            let mut cmd = json!({"cmd": "insert_component", "library": {
                "id": "test-flanges", "url": "https://example.org/flanges.git", "rev": V1,
                "component": "flange", "config": "DN50"}});
            if let Some(parameters) = &parameters {
                cmd["parameters"] = parameters.clone();
            }
            let linked = component(&run(&mut doc, cmd));
            assert_eq!(names(&doc), first, "{bodies} bodies, {parameters:?}");
            run(
                &mut doc,
                json!({"cmd": "update_library_parts", "changes": [
                    {"component": linked.to_string(), "config": "DN80"}]}),
            );
            assert_eq!(names(&doc), second, "{bodies} bodies, {parameters:?}");
        }
    }
}
