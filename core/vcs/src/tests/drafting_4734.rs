// SPDX-License-Identifier: MIT
//! A drawing's 2D drafting chunk files (`.mitcad/drafting/<aa>/<sha256>.json`,
//! mitcad#4734) under version control as the B-rep files are: a version
//! takes those its designs refer to and drops those none refers to, and an
//! older version opens with its drafting read from its own tree.

use serde_json::{Value, json};

use super::*;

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
