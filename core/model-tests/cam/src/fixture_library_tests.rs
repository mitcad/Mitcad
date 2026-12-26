// SPDX-License-Identifier: MIT
//! The user's fixture library (FX2): bodies saved as a design file of
//! their own, listed, and put into a job at a setup's stock.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::cam::library::set_user_cam_library;
use mitcad_model::test_support::{fails_and_leaves_redo, undo_a_step};
use mitcad_model::testing::{MockKernel, unique_temp_dir};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let result = doc
        .command(&command.to_string())
        .unwrap_or_else(|e| panic!("{command}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, command: Value) -> String {
    match doc.command(&command.to_string()) {
        Ok(result) => panic!("{command} was taken: {result}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    let answer = doc
        .query(&query.to_string())
        .unwrap_or_else(|e| panic!("{query}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A 40 x 30 x 10 part (F1.b0), two jaws beside it (F2.b0, F3.b0) and a
/// setup on the part.
fn job() -> Document<MockKernel> {
    let kernel = MockKernel::default();
    kernel.box_faces.set(true);
    let mut doc = Document::new(kernel);
    command(
        &mut doc,
        json!([
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 0],
             "length": 40, "width": 30, "height": 10, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, 30],
             "length": 40, "width": 20, "height": 6, "operation": "new_body"}},
            {"cmd": "add_feature", "def": {"type": "box", "plane": "xy", "corner": [0, -20],
             "length": 40, "width": 20, "height": 6, "operation": "new_body"}},
            {"cmd": "cam_setup_add", "setup": {"bodies": ["F1.b0"]}},
        ]),
    );
    doc
}

#[test]
fn bodies_save_as_a_fixture_and_go_into_a_setup() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let user = unique_temp_dir("cam-fixture-library");
    set_user_cam_library(Some(user.clone()));
    let mut doc = job();
    let list = |doc: &Document<MockKernel>| -> Vec<String> {
        query(doc, json!({"query": "cam_fixture_library"}))["fixtures"]
            .as_array()
            .unwrap()
            .iter()
            .map(|f| f["name"].as_str().unwrap().to_owned())
            .collect()
    };
    assert!(list(&doc).is_empty());

    // Names that cannot be a file's, no bodies, a body that is not there.
    for name in [
        "", "  ", "../vise", "a/b", "a\\b", ".vise", "vise.", "NUL", "com1",
    ] {
        let why = refused(
            &mut doc,
            json!({"cmd": "cam_fixture_save", "bodies": ["F2.b0"], "name": name}),
        );
        assert!(
            why.contains("name") || why.contains("Name"),
            "{name}: {why}"
        );
    }
    let why = refused(&mut doc, json!({"cmd": "cam_fixture_save", "name": "Vise"}));
    assert!(why.contains("no solid body"), "{why}");
    refused(
        &mut doc,
        json!({"cmd": "cam_fixture_save", "bodies": ["F9.b0"], "name": "Vise"}),
    );
    assert!(!user.join("cam/fixtures").exists());

    command(
        &mut doc,
        json!({"cmd": "rename_body", "uid": "F3.b0", "name": "Moving jaw"}),
    );
    // Saved: the design stays as it was.
    let (before, depth) = (doc.to_json(), doc.undo_depth());
    let saved = command(
        &mut doc,
        json!({"cmd": "cam_fixture_save", "bodies": ["F2.b0", "F3.b0"], "name": " Soft  jaws "}),
    );
    assert_eq!(saved["name"], json!("Soft jaws"), "{saved}");
    assert_eq!(saved["bodies"], json!(2));
    assert_eq!(saved["replaced"], json!(false));
    assert!(user.join("cam/fixtures/Soft jaws.mitcad").is_file());
    assert_eq!((doc.to_json(), doc.undo_depth()), (before, depth));
    assert_eq!(list(&doc), ["Soft jaws"]);

    // The name again: only with replace, into the same file.
    let again = |replace: bool| {
        json!({"cmd": "cam_fixture_save", "bodies": ["F2.b0"], "name": "soft JAWS",
               "replace": replace})
    };
    assert!(refused(&mut doc, again(false)).contains("replace it"));
    assert_eq!(command(&mut doc, again(true))["replaced"], json!(true));
    assert_eq!(list(&doc), ["Soft jaws"]);
    command(
        &mut doc,
        json!({"cmd": "cam_fixture_save", "bodies": ["F2.b0", "F3.b0"], "name": "Soft jaws",
               "replace": true}),
    );
    let shown = query(
        &doc,
        json!({"query": "cam_fixture_library", "name": "SOFT jaws"}),
    );
    assert_eq!(shown["fixture"]["name"], json!("Soft jaws"));
    assert_eq!(shown["fixture"]["bodies"].as_array().unwrap().len(), 2);

    // Into the next job: a component of its own, in the setup's fixtures,
    // one undo step.
    let mut next = job();
    let (before, depth) = (next.to_json(), next.undo_depth());
    assert!(
        refused(
            &mut next,
            json!({"cmd": "cam_fixture_insert", "name": "Vise", "setup": 1})
        )
        .contains("no fixture named Vise")
    );
    let inserted = command(
        &mut next,
        json!({"cmd": "cam_fixture_insert", "name": "soft jaws", "setup": 1}),
    );
    assert_eq!(inserted["component_name"], json!("Soft jaws"), "{inserted}");
    assert_eq!(inserted["bodies"].as_array().unwrap().len(), 2);
    assert_eq!(inserted["machined_by"], json!([]));
    // The crash messages name its bodies as they were named.
    let held = query(&next, json!({"query": "cam_fixtures", "setup": 1}));
    let names: Vec<&str> = held["fixtures"]
        .as_array()
        .unwrap()
        .iter()
        .map(|f| f["name"].as_str().unwrap())
        .collect();
    assert_eq!(names, ["Soft jaws:1 Body2", "Soft jaws:1 Moving jaw"]);
    let setup = query(&next, json!({"query": "cam_setups"}))["setups"][0].clone();
    assert_eq!(setup["fixtures"], inserted["bodies"], "{setup}");
    assert_eq!(setup["bodies"], json!(["F1.b0"]));
    assert_eq!(next.undo_depth(), depth + 1);
    assert_eq!(next.undo_label(), Some("Insert Fixture Soft jaws"));
    next.undo();
    assert_eq!(next.to_json(), before);

    // Without a setup: only the component. A setup that names no bodies
    // machines it too, and that is told.
    command(&mut next, json!({"cmd": "cam_setup_add", "setup": {}}));
    let alone = command(
        &mut next,
        json!({"cmd": "cam_fixture_insert", "name": "Soft jaws"}),
    );
    assert_eq!(alone["setup"], Value::Null);
    assert_eq!(alone["machined_by"].as_array().unwrap().len(), 1, "{alone}");
    set_user_cam_library(None);
}

#[test]
fn a_damaged_fixture_is_told_and_leaves_the_design_as_it_was() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let user = unique_temp_dir("cam-fixture-damaged");
    set_user_cam_library(Some(user.clone()));
    let folder = user.join("cam/fixtures");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("Broken.mitcad"), "{ not a design").unwrap();
    std::fs::write(folder.join("notes.txt"), "no fixture").unwrap();
    // A design without a body.
    std::fs::write(
        folder.join("Empty.mitcad"),
        Document::new(MockKernel::default()).to_json(),
    )
    .unwrap();
    let mut doc = job();
    let (before, depth) = (doc.to_json(), doc.undo_depth());
    let all = query(&doc, json!({"query": "cam_fixture_library"}));
    assert_eq!(all["fixtures"].as_array().unwrap().len(), 2, "{all}");
    for name in ["Broken", "Empty"] {
        assert!(
            doc.query(&json!({"query": "cam_fixture_library", "name": name}).to_string())
                .is_err()
        );
        refused(
            &mut doc,
            json!({"cmd": "cam_fixture_insert", "name": name, "setup": 1}),
        );
        assert_eq!((doc.to_json(), doc.undo_depth()), (before.clone(), depth));
        assert_eq!(doc.redo_label(), None);
    }
    set_user_cam_library(None);
}

/// A fixture that shows no body is found when its copy is in: the copy
/// goes, and Redo, which was emptied then, offers the user's step
/// (mitcad#6778).
#[test]
fn a_fixture_that_cannot_be_inserted_leaves_redo() {
    let _library = crate::USER_LIBRARY
        .lock()
        .unwrap_or_else(|e| e.into_inner());
    let user = unique_temp_dir("cam-fixture-redo");
    set_user_cam_library(Some(user.clone()));
    let folder = user.join("cam/fixtures");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(
        folder.join("Empty.mitcad"),
        Document::new(MockKernel::default()).to_json(),
    )
    .unwrap();
    let mut doc = job();
    undo_a_step(&mut doc);
    let error = fails_and_leaves_redo(&mut doc, |doc| {
        doc.command(&json!({"cmd": "cam_fixture_insert", "name": "Empty", "setup": 1}).to_string())
    });
    set_user_cam_library(None);
    assert!(error.contains("shows no solid body"), "{error}");
}
