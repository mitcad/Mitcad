// SPDX-License-Identifier: MIT
//! The empty component an import made for a referenced file it did not
//! find (mitcad#2658): marked with the file's saved path, listed by the
//! `components` query, kept by the design file and undo, filled later by
//! Locate Missing File (the `.iam` import's `locate_missing_file`, which
//! fills it as `fill_component_copy` does and clears the mark).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::ComponentUid;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

const SAVED: &str = r"C:\Elsewhere\Library\missing.ipt";

fn components(doc: &Document<MockKernel>) -> Value {
    serde_json::from_str(
        &doc.query(&json!({"query": "components"}).to_string())
            .unwrap(),
    )
    .unwrap()
}

/// The `components` query's entry of `uid`.
fn entry(doc: &Document<MockKernel>, uid: ComponentUid) -> Value {
    components(doc)["components"]
        .as_array()
        .unwrap()
        .iter()
        .find(|c| c["uid"] == json!(uid))
        .cloned()
        .unwrap()
}

/// A part document of one 10 x 10 x 5 block.
fn part() -> Document<MockKernel> {
    let mut part = Document::new(MockKernel::default());
    let sketch = part.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = part
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    part.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    part
}

#[test]
fn a_missing_files_component_is_marked_saved_and_undone() {
    let mut doc = Document::new(MockKernel::default());
    let (missing, _) = doc
        .add_component(Some("missing"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (other, _) = doc
        .add_component(Some("other"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let before = doc.undo_depth();
    doc.set_component_missing_file(missing, Some(SAVED))
        .unwrap();
    assert_eq!(doc.undo_depth(), before + 1);
    // The query names the file of the marked component only.
    assert_eq!(entry(&doc, missing)["missing_file"], json!(SAVED));
    assert!(entry(&doc, other).get("missing_file").is_none());
    // The same mark again changes nothing; the root is never one.
    doc.set_component_missing_file(missing, Some(SAVED))
        .unwrap();
    assert_eq!(doc.undo_depth(), before + 1);
    assert!(
        doc.set_component_missing_file(ComponentUid::ROOT, Some(SAVED))
            .is_err()
    );
    // The design file keeps it.
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert_eq!(entry(&opened, missing)["missing_file"], json!(SAVED));
    assert!(entry(&opened, other).get("missing_file").is_none());
    // Undo takes it back.
    doc.undo();
    assert!(entry(&doc, missing).get("missing_file").is_none());
}

#[test]
fn a_missing_files_component_is_filled_and_its_mark_cleared_in_one_step() {
    // What Locate Missing File does with a part's design: the component's
    // occurrences keep their placements and show the part's bodies.
    let mut doc = Document::new(MockKernel::default());
    let (missing, first) = doc
        .add_component(
            Some("missing"),
            ComponentUid::ROOT,
            Transform::translation([200.0, 0.0, 0.0]),
        )
        .unwrap();
    let second = doc
        .add_occurrence(
            missing,
            ComponentUid::ROOT,
            Transform::translation([0.0, 50.0, 0.0]),
        )
        .unwrap();
    doc.set_component_missing_file(missing, Some(SAVED))
        .unwrap();
    assert!(doc.component_bodies(missing).is_empty());
    let depth = doc.undo_depth();
    doc.fill_component_copy(&part(), missing, None).unwrap();
    doc.set_component_missing_file(missing, None).unwrap();
    doc.merge_undo(depth, "Locate Missing File missing");
    assert_eq!(doc.undo_depth(), depth + 1);
    assert_eq!(doc.component_bodies(missing).len(), 1);
    assert_eq!(doc.assembly().name(missing), "missing");
    assert!(entry(&doc, missing).get("missing_file").is_none());
    assert_eq!(
        doc.placement(first),
        Some(Transform::translation([200.0, 0.0, 0.0]))
    );
    assert_eq!(
        doc.placement(second),
        Some(Transform::translation([0.0, 50.0, 0.0]))
    );
    // One undo: empty and marked again.
    doc.undo();
    assert!(doc.component_bodies(missing).is_empty());
    assert_eq!(entry(&doc, missing)["missing_file"], json!(SAVED));
}
