// SPDX-License-Identifier: MIT
//! The join tolerance of a copied design (mitcad#7119), with the mock
//! kernel: what a design with one (an import's) is made with goes on in the
//! component that a copy of it makes, and in each one inside it, while the
//! design's own features stay exact, and the other way round. Inserted from
//! a file, chosen parts of it and a library's component; pasted new, made
//! unique, moved into a new component, saved as a design; saved and opened
//! again. What the kernel makes of it is `cli.copy_join_tolerance`.

use std::collections::BTreeSet;
use std::path::Path;
use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::file::MemoryStore;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::library::{LibraryRequest, LibrarySource, LinkResolver};
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::{MockKernel, WorkerLog, unique_temp_dir};
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

type Doc = Document<MockKernel>;

const FILE: &str = "import.mitcad";

/// A kernel whose log has the calls of its forks too: a recompute with
/// workers (`core.model.assembly.workers`) joins the bodies of a copy's
/// components on those, and each fork counts its own calls only.
fn kernel() -> MockKernel {
    let kernel = MockKernel::default();
    *kernel.workers.borrow_mut() = Some(Arc::new(WorkerLog::default()));
    kernel
}

/// How many calls of `op` the document's kernel and its forks had.
fn calls(doc: &Doc, op: &str) -> usize {
    let log = doc.kernel().workers.borrow().clone();
    let log = log.expect("the kernel is one of `kernel`");
    log.events().iter().filter(|e| e.op == op).count()
}

fn run(doc: &mut Doc, command: Value) -> Value {
    let answer = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A block and another joined to it, in the active component.
fn joined_blocks(doc: &mut Doc) {
    for operation in ["new_body", "join"] {
        let block = json!({"type": "box", "plane": "xy", "corner": [0, 0], "length": 40,
                           "width": 40, "height": 10, "operation": operation});
        doc.add_feature(&def(block), None).unwrap();
    }
}

/// A design with a join in its root and one in its component Lid, whose
/// join tolerance is `tolerance`; the Lid's occurrence.
fn design(tolerance: Option<f64>) -> (Doc, OccurrenceUid) {
    let mut doc = Document::new(kernel());
    doc.set_join_tolerance(tolerance).unwrap();
    joined_blocks(&mut doc);
    let (_, lid) = doc
        .create_component(Some("Lid"), Transform::IDENTITY, true)
        .unwrap();
    joined_blocks(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    (doc, lid)
}

/// The file of `folder` inserted as a copy, `parts` of it unless null.
fn insert(doc: &mut Doc, folder: &Path, parts: Value) -> (ComponentUid, OccurrenceUid) {
    let mut command = json!({"cmd": "insert_component", "path": FILE, "link": false,
                             "base": folder.to_string_lossy()});
    if !parts.is_null() {
        command["parts"] = parts;
    }
    let answer = run(doc, command);
    let uid = |field: &str| answer[field].as_str().unwrap().to_owned();
    (
        uid("component").parse().unwrap(),
        uid("occurrence").parse().unwrap(),
    )
}

/// How many joins were made within a tolerance.
fn within(doc: &Doc) -> usize {
    calls(doc, "join_within")
}

fn components(doc: &Doc) -> BTreeSet<ComponentUid> {
    doc.assembly().components.iter().map(|c| c.uid).collect()
}

/// The join tolerance of each component that is not one of `own`.
fn copied(doc: &Doc, own: &BTreeSet<ComponentUid>) -> Vec<Option<f64>> {
    components(doc)
        .difference(own)
        .map(|c| doc.component_join_tolerance(*c))
        .collect()
}

/// The `join_tolerance` of the components in the design file, those that
/// have one.
fn saved(doc: &Doc) -> Vec<Value> {
    let file: Value = serde_json::from_str(&doc.to_json()).unwrap();
    file["components"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(|c| c.get("join_tolerance").cloned())
        .collect()
}

fn reopened(doc: &Doc) -> Doc {
    let json = doc.to_json();
    let mut opened = Document::from_json(&json, kernel()).unwrap();
    opened.recompute();
    assert_eq!(opened.to_json(), json);
    opened
}

#[test]
fn a_copy_keeps_the_join_tolerance_of_its_design() {
    let folder = unique_temp_dir("7119-copy");
    let (source, lid) = design(Some(0.01));
    std::fs::write(folder.join(FILE), source.to_json()).unwrap();

    // The design's own joins are exact.
    let (mut doc, _) = design(None);
    assert_eq!(within(&doc), 0);
    assert!(calls(&doc, "join") > 0);
    let own = components(&doc);
    let before = doc.to_json();

    // The copy's are made within the tolerance, in both its components.
    insert(&mut doc, &folder, Value::Null);
    assert_eq!(copied(&doc, &own), [Some(0.01); 2]);
    assert_eq!(doc.join_tolerance(), None);
    for c in &own {
        assert_eq!(doc.component_join_tolerance(*c), None);
    }
    let made = within(&doc);
    assert!(made >= 2, "{made}");

    // Within that tolerance: what one kernel is asked for, without workers.
    let (mut single, _) = design(None);
    single.set_recompute_workers(1);
    insert(&mut single, &folder, Value::Null);
    let specs = single.kernel().specs.borrow().clone();
    let mut joins = specs.iter().filter(|s| s.starts_with("join within "));
    assert!(joins.clone().count() >= 2, "{specs:?}");
    assert!(joins.all(|s| s == "join within 0.01"), "{specs:?}");

    // A join added to the design is exact still.
    joined_blocks(&mut doc);
    assert_eq!(within(&doc), made);
    for f in doc.features() {
        let status = doc.status(f.uid);
        assert!(status.is_some_and(|s| s.is_ok()), "{}: {status:?}", f.name);
    }
    assert_eq!(saved(&doc), [json!(0.01), json!(0.01)]);

    // Saved and opened again it is the same.
    let opened = reopened(&doc);
    assert_eq!(copied(&opened, &own), [Some(0.01); 2]);
    assert_eq!(opened.join_tolerance(), None);
    assert!(within(&opened) >= 2);
    let mut bad: Value = serde_json::from_str(&doc.to_json()).unwrap();
    for c in bad["components"].as_array_mut().unwrap() {
        c["join_tolerance"] = json!(-0.01);
    }
    assert!(Document::from_json(&bad.to_string(), MockKernel::default()).is_err());

    // One Undo takes the copy back with it (after the two blocks').
    for _ in 0..3 {
        doc.undo().unwrap();
    }
    assert_eq!(doc.to_json(), before);

    // Chosen parts of the design: the Lid alone, in the component of the
    // design.
    let parts = json!({"occurrences": [lid]});
    let (part, _) = insert(&mut doc, &folder, parts);
    assert_eq!(copied(&doc, &own), [Some(0.01); 2]);
    assert!(
        doc.features()
            .any(|f| f.component != part && !own.contains(&f.component) && !f.component.is_root())
    );
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn an_exact_design_stays_exact_in_a_design_with_a_join_tolerance() {
    let folder = unique_temp_dir("7119-exact");
    let (source, _) = design(None);
    std::fs::write(folder.join(FILE), source.to_json()).unwrap();
    let (mut doc, _) = design(Some(0.02));
    let own = components(&doc);
    let made = within(&doc);
    assert!(made >= 2, "{made}");

    insert(&mut doc, &folder, Value::Null);
    assert_eq!(copied(&doc, &own), [None::<f64>; 2]);
    assert_eq!(within(&doc), made, "no join of the copy is widened");
    assert_eq!(doc.join_tolerance(), Some(0.02));
    assert_eq!(saved(&doc), [json!(0.0), json!(0.0)]);
    let opened = reopened(&doc);
    assert_eq!(copied(&opened, &own), [None::<f64>; 2]);
    for c in &own {
        assert_eq!(opened.component_join_tolerance(*c), Some(0.02));
    }
    doc.undo().unwrap();

    // A design with the same tolerance: the copy follows the design's, and
    // nothing of it is in the file.
    let (source, _) = design(Some(0.02));
    std::fs::write(folder.join(FILE), source.to_json()).unwrap();
    insert(&mut doc, &folder, Value::Null);
    assert_eq!(copied(&doc, &own), [Some(0.02); 2]);
    assert!(saved(&doc).is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

#[test]
fn what_is_made_of_a_copy_keeps_its_join_tolerance() {
    let folder = unique_temp_dir("7119-within");
    let (source, _) = design(Some(0.01));
    std::fs::write(folder.join(FILE), source.to_json()).unwrap();
    let (mut doc, _) = design(None);
    let own = components(&doc);
    let (copy, copy_at) = insert(&mut doc, &folder, Value::Null);

    // Pasted new, and one of two placements made unique.
    doc.paste_new(copy_at, Some(Transform::IDENTITY)).unwrap();
    assert_eq!(copied(&doc, &own), [Some(0.01); 4]);
    doc.undo().unwrap();
    doc.copy_occurrence(copy_at, Some(Transform::IDENTITY))
        .unwrap();
    doc.make_unique(copy_at).unwrap();
    assert_eq!(copied(&doc, &own), [Some(0.01); 4]);
    doc.undo().unwrap();
    doc.undo().unwrap();
    assert_eq!(copied(&doc, &own), [Some(0.01); 2]);

    // Its features moved into a component of their own.
    run(
        &mut doc,
        json!({"cmd": "move_to_component", "component": copy}),
    );
    assert_eq!(copied(&doc, &own), [Some(0.01); 3]);
    doc.undo().unwrap();

    // A component that a feature of the copy makes; one that a feature of
    // the design makes is exact.
    for (component, tolerance) in [(copy, Some(0.01)), (ComponentUid::ROOT, None)] {
        doc.activate_component(component).unwrap();
        let known = components(&doc);
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
            .unwrap()
            .region;
        let made = extrude(sketch, &[&region], 5.0, "new_component", &[]);
        doc.add_feature(&made, None).unwrap();
        assert_eq!(copied(&doc, &known), [tolerance]);
    }

    // Saved as a design of its own, it is that design's tolerance.
    let path = folder.join("saved.mitcad");
    run(
        &mut doc,
        json!({"cmd": "save_component_as_design", "component": copy, "path": path,
               "base": folder}),
    );
    let text = std::fs::read_to_string(&path).unwrap();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert_eq!(opened.join_tolerance(), Some(0.01));
    assert!(saved(&opened).is_empty());
    let _ = std::fs::remove_dir_all(&folder);
}

/// A library whose one component is a design with a join tolerance.
struct Library;

impl LinkResolver for Library {
    fn library_source(&self, request: &LibraryRequest) -> Result<LibrarySource, String> {
        Ok(LibrarySource {
            text: design(Some(0.01)).0.to_json(),
            store: MemoryStore::new(),
            rev: request.rev.clone(),
            label: "v1.0.0".to_owned(),
            library: "test-imports".to_owned(),
            url: "https://example.org/imports.git".to_owned(),
            library_name: "Test imports".to_owned(),
            component: request.component.clone(),
            authors: Vec::new(),
            path: format!("parts/{}.mitcad", request.component),
            name: "Bracket".to_owned(),
            standard: String::new(),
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

#[test]
fn a_library_component_inserted_as_a_copy_keeps_its_join_tolerance() {
    let (mut doc, _) = design(None);
    doc.set_link_resolver(Some(Arc::new(Library)));
    let own = components(&doc);
    run(
        &mut doc,
        json!({"cmd": "insert_component", "link": false, "library": {
            "id": "test-imports", "url": "https://example.org/imports.git",
            "rev": "1111111111111111111111111111111111111111", "component": "bracket"}}),
    );
    assert_eq!(copied(&doc, &own), [Some(0.01); 2]);
    assert_eq!(doc.join_tolerance(), None);
    assert!(within(&doc) >= 2);
}
