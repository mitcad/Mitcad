// SPDX-License-Identifier: MIT
//! An `import_file` that fails after its first step is taken back as a whole
//! (mitcad#6775), with the mock kernel: the design and Undo are as before it,
//! and Redo offers the step the user had undone, not the import that failed.
//! Here Move to origin and a STEP assembly; a glTF file is in `files-formats`.

use std::sync::Arc;

use serde_json::{Value, json};

use mitcad_model::exchange::{ImportAssembly, ImportBody, ImportInstance, ImportPart};
use mitcad_model::testing::{MockKernel, MockShape};
use mitcad_model::{ComponentUid, Document, RecomputeMonitor, Transform};
use mitcad_model_api::DocumentApi;

fn add(doc: &mut Document<MockKernel>, name: &str) {
    doc.add_component(Some(name), ComponentUid::ROOT, Transform::IDENTITY)
        .expect("the component is added");
}

/// A design with a component of the user's, and a second one undone: the
/// step Redo offers.
fn undone() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    add(&mut doc, "Mine");
    add(&mut doc, "Undone");
    doc.undo().expect("a step to undo");
    doc
}

/// What a failed import must leave as it was.
#[derive(Debug, PartialEq)]
struct State {
    json: String,
    revision: u64,
    undo_depth: usize,
    undo: Option<String>,
    redo: Option<String>,
    redo_revision: Option<u64>,
    bodies: usize,
}

fn state(doc: &Document<MockKernel>) -> State {
    State {
        json: doc.to_json(),
        revision: doc.revision(),
        undo_depth: doc.undo_depth(),
        undo: doc.undo_label().map(str::to_owned),
        redo: doc.redo_label().map(str::to_owned),
        redo_revision: doc.redo_revision(),
        bodies: doc.bodies().len(),
    }
}

/// Runs the import, which must fail, and expects the design, Undo and Redo
/// as before it; Redo then brings the user's component back and has nothing
/// more to offer. Gives the import's error.
fn fails_and_leaves_redo(doc: &mut Document<MockKernel>, import: Value) -> String {
    let before = state(doc);
    assert!(before.redo.is_some());
    let error = doc
        .command(&import.to_string())
        .expect_err("the import fails")
        .to_string();
    assert_eq!(state(doc), before, "after: {error}");
    doc.set_monitor(None);
    assert_eq!(doc.redo(), before.redo);
    let names: Vec<&str> = doc
        .assembly()
        .components
        .iter()
        .map(|c| c.name.as_str())
        .collect();
    assert_eq!(names, ["Mine", "Undone"]);
    assert_eq!(doc.redo_label(), None);
    error
}

/// Cancels the document's work when the kernel is asked for `operation`,
/// as the user's cancel or the memory guard does during the import.
fn cancel_on(doc: &mut Document<MockKernel>, operation: &'static str) {
    let monitor = Arc::new(RecomputeMonitor::new());
    *doc.kernel().cancel_on.borrow_mut() = Some((operation, Arc::clone(&monitor)));
    doc.set_monitor(Some(monitor));
}

fn body(name: &str, history: &str) -> ImportBody<MockShape> {
    ImportBody {
        name: Some(name.to_owned()),
        color: None,
        shape: MockShape::imported(history, 6),
        face_colors: Vec::new(),
    }
}

fn file(doc: &Document<MockKernel>, path: &str, bodies: Vec<ImportBody<MockShape>>) {
    doc.kernel()
        .files
        .borrow_mut()
        .insert(path.to_owned(), bodies);
}

/// The import and the Move are made when the Move turns out to fail.
#[test]
fn a_move_to_origin_that_fails_leaves_redo() {
    let mut doc = undone();
    file(&doc, "scan.stl", vec![body("scan", "mesh")]);
    doc.kernel().fail.borrow_mut().insert("transform");
    let error = fails_and_leaves_redo(
        &mut doc,
        json!({"cmd": "import_file", "path": "scan.stl", "to_origin": true}),
    );
    assert!(
        error.contains("the imported file could not be moved to the origin"),
        "{error}"
    );
}

/// The assembly's component is made and placed when its bodies fail, with
/// and without a component around it all.
#[test]
fn an_assembly_that_fails_half_way_leaves_redo() {
    for wrap in [false, true] {
        let mut doc = undone();
        let assembly = ImportAssembly {
            parts: vec![ImportPart {
                name: Some("Rail".to_owned()),
                bodies: vec![body("Rail", "rail")],
                instances: Vec::new(),
            }],
            roots: vec![ImportInstance {
                part: 0,
                name: None,
                transform: Transform::IDENTITY,
            }],
        };
        doc.kernel()
            .assemblies
            .borrow_mut()
            .insert("rails.step".to_owned(), assembly);
        cancel_on(&mut doc, "adopt");
        let error = fails_and_leaves_redo(
            &mut doc,
            json!({"cmd": "import_file", "path": "rails.step", "wrap": wrap}),
        );
        assert_eq!(error, "the computation was canceled", "wrap {wrap}");
    }
}
