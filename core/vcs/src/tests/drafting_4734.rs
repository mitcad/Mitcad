// SPDX-License-Identifier: MIT
//! A drawing's 2D drafting chunk files (`.mitcad/drafting/<aa>/<sha256>.json`,
//! mitcad#4734) under version control as the B-rep files are: a version
//! takes those its designs refer to and drops those none refers to, and an
//! older version opens with its drafting read from its own tree, and a
//! restored one brings it back into the project (mitcad#6461). Remove
//! Project keeps a design whose drafting is its only stored data
//! (mitcad#5929).

use serde_json::{Value, json};

use super::*;
use crate::projects::remove_project;

/// The model space's entities of the design's drawing D1.
fn model_space(doc: &Document<MockKernel>) -> Vec<Value> {
    let q = json!({"query": "drafting_query", "drawing": "D1",
                   "window": [[-1000, -1000], [1000, 1000]]});
    let answer: Value = serde_json::from_str(&doc.query(&q.to_string()).unwrap()).unwrap();
    answer["entities"].as_array().unwrap().clone()
}

fn drafting_files(repo: &ProjectRepo) -> Vec<String> {
    tree_files(repo)
        .into_iter()
        .filter(|f| f.starts_with(".mitcad/drafting/"))
        .collect()
}

#[test]
fn a_version_takes_the_drafting_chunk_files_its_designs_refer_to() {
    let scratch = Scratch::new("drafting");
    let (repo, mut doc, part) = project(&scratch);
    doc.command(r#"{"cmd": "add_drawing", "size": "A3"}"#)
        .unwrap();
    doc.command(
        &json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "CIRCLE", "center": [50, 20], "radius": 10}
        ]})
        .to_string(),
    )
    .unwrap();
    doc.save_file(&part, FileFormat::Auto).unwrap();
    let text = fs::read_to_string(&part).unwrap();
    let references = mitcad_model::file::drafting_references(&text).unwrap();
    assert!(!references.is_empty(), "{text}");
    let outcome = repo
        .commit(std::slice::from_ref(&part), "Drafting", &author())
        .unwrap();
    let files = drafting_files(&repo);
    let expected: Vec<String> = references
        .iter()
        .map(mitcad_model::file::chunk_path)
        .collect();
    assert_eq!(files.len(), expected.len(), "{files:?}");
    for path in &expected {
        assert!(files.contains(path), "{path}: {files:?}");
        assert!(outcome.written.contains(path), "{outcome:?}");
    }

    // Erased: the next version drops the chunk files; the older version
    // still opens with its entities, read from its own tree.
    let handles: Vec<Value> = model_space(&doc)
        .iter()
        .map(|e| e["handle"].clone())
        .collect();
    doc.command(&json!({"cmd": "drafting_erase", "drawing": "D1", "handles": handles}).to_string())
        .unwrap();
    doc.save_file(&part, FileFormat::Auto).unwrap();
    let outcome = repo
        .commit(std::slice::from_ref(&part), "Nothing drafted", &author())
        .unwrap();
    assert!(drafting_files(&repo).is_empty(), "{outcome:?}");
    for path in &expected {
        assert!(outcome.removed.contains(path), "{outcome:?}");
    }
    let first = repo.resolve("HEAD~1").unwrap();
    let old = repo
        .load_version(&first, &part, MockKernel::default())
        .unwrap();
    assert!(old.load_warnings().is_empty(), "{:?}", old.load_warnings());
    assert_eq!(model_space(&old).len(), 2);
}

/// Remove Project with a design whose drawings' 2D drafting is its only
/// data in the store (mitcad#5929): the design is written as a single file
/// with its entities inside before `.mitcad` goes, and opens with them
/// outside any project. One whose chunk file is missing refuses the
/// removal, nothing changed, and says that the drafting cannot be read.
#[test]
fn remove_project_keeps_a_design_whose_only_stored_data_is_drafting() {
    let scratch = Scratch::new("drafting-remove");
    let dir = scratch.join("Drafts");
    mitcad_model::Project::init(&dir).unwrap();
    let mut doc = Document::new(MockKernel::default());
    doc.command(r#"{"cmd": "add_drawing", "size": "A3"}"#)
        .unwrap();
    doc.command(
        &json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "CIRCLE", "center": [0, 0], "radius": 5}
        ]})
        .to_string(),
    )
    .unwrap();
    let part = dir.join("draft.mitcad");
    doc.save_file(&part, FileFormat::Auto).unwrap();
    let text = fs::read_to_string(&part).unwrap();
    let references = mitcad_model::file::drafting_references(&text).unwrap();
    assert!(!references.is_empty(), "{text}");
    assert!(
        mitcad_model::file::brep_references(&text)
            .unwrap()
            .is_empty()
    );
    assert!(mitcad_model::file::refers_to_store(&text).unwrap());

    // A chunk file missing: refused, the design and the store as they were.
    let chunk = dir.join(mitcad_model::file::chunk_path(
        references.iter().next().unwrap(),
    ));
    let aside = scratch.join("chunk-aside.json");
    fs::rename(&chunk, &aside).unwrap();
    for dry_run in [true, false] {
        let error = remove_project(&dir, dry_run, None).unwrap_err();
        assert!(error.to_string().contains("2D drafting"), "{error}");
        assert!(dir.join(PROJECT_MARKER).is_file());
        assert_eq!(fs::read_to_string(&part).unwrap(), text);
    }
    fs::rename(&aside, &chunk).unwrap();

    let plan = remove_project(&dir, true, None).unwrap();
    assert_eq!(plan.rewritten, ["draft.mitcad"], "{plan:?}");
    remove_project(&dir, false, None).unwrap();
    assert!(!dir.join(".mitcad").exists());
    let single = fs::read_to_string(&part).unwrap();
    assert!(
        mitcad_model::file::drafting_references(&single)
            .unwrap()
            .is_empty(),
        "{single}"
    );
    let opened = Document::load_design(&part, MockKernel::default()).unwrap();
    assert!(
        opened.load_warnings().is_empty(),
        "{:?}",
        opened.load_warnings()
    );
    assert_eq!(model_space(&opened).len(), 1);
}

/// Restoring a version whose 2D drafting a later version dropped
/// (mitcad#6461): its chunk files come back into the project's folder with
/// the design and are recorded with the restored version, and the design
/// opens with its entities.
#[test]
fn restoring_a_version_brings_its_drafting_back() {
    let scratch = Scratch::new("drafting-restore");
    let (repo, mut doc, part) = project(&scratch);
    doc.command(r#"{"cmd": "add_drawing", "size": "A3"}"#)
        .unwrap();
    doc.command(
        &json!({"cmd": "drafting_add", "drawing": "D1", "entities": [
            {"type": "LINE", "start": [0, 0], "end": [100, 0]},
            {"type": "CIRCLE", "center": [50, 20], "radius": 10}
        ]})
        .to_string(),
    )
    .unwrap();
    doc.save_file(&part, FileFormat::Auto).unwrap();
    let references =
        mitcad_model::file::drafting_references(&fs::read_to_string(&part).unwrap()).unwrap();
    let chunks: Vec<String> = references
        .iter()
        .map(mitcad_model::file::chunk_path)
        .collect();
    assert!(!chunks.is_empty());
    repo.commit(std::slice::from_ref(&part), "Drafting", &author())
        .unwrap();
    let drafted = repo.resolve("HEAD").unwrap();
    let handles: Vec<Value> = model_space(&doc)
        .iter()
        .map(|e| e["handle"].clone())
        .collect();
    doc.command(&json!({"cmd": "drafting_erase", "drawing": "D1", "handles": handles}).to_string())
        .unwrap();
    doc.save_file(&part, FileFormat::Auto).unwrap();
    repo.commit(std::slice::from_ref(&part), "Nothing drafted", &author())
        .unwrap();
    for path in &chunks {
        assert!(!repo.root().join(path).exists(), "{path} is still there");
    }

    let outcome = repo.restore(&part, &drafted, None, &author()).unwrap();
    assert!(outcome.warnings.is_empty(), "{outcome:?}");
    for path in &chunks {
        assert!(repo.root().join(path).is_file(), "{path} did not come back");
        assert!(outcome.written.contains(path), "{outcome:?}");
    }
    let opened = Document::load_design(&part, MockKernel::default()).unwrap();
    assert!(
        opened.load_warnings().is_empty(),
        "{:?}",
        opened.load_warnings()
    );
    assert_eq!(model_space(&opened).len(), 2);
}
