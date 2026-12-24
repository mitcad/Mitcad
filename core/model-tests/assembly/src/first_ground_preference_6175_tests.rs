// SPDX-License-Identifier: MIT
//! The first component inserted into an empty assembly with the preference
//! Ground first component on and off (mitcad#6175) with the mock kernel:
//! `insert_component` with `ground_first` answers `grounded` in both cases,
//! in one undo step; the second insert, one without `ground_first` and one
//! whose source grounds its own component do not; and the steps Component
//! from Web runs on a download the preference grounded (freed, placed and
//! grounded again) stay one undo step.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::DesignPreset;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn run(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    let answer = doc.command(&text).unwrap_or_else(|e| panic!("{text}: {e}"));
    serde_json::from_str(&answer).unwrap()
}

/// A design file of one block in its only component, which is grounded in
/// its root when `grounded`; in a folder of the test's own.
fn block_file(name: &str, grounded: bool) -> PathBuf {
    let path = mitcad_model::testing::unique_temp_dir(name).join("block.mitcad");
    let mut source = Document::new(MockKernel::default());
    let (_, top) = source
        .create_component(Some("Block"), Transform::IDENTITY, true)
        .unwrap();
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    source
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    source.activate_component(ComponentUid::ROOT).unwrap();
    if grounded {
        source.set_occurrence_grounded(top, true).unwrap();
    }
    std::fs::write(&path, source.to_json()).unwrap();
    path
}

/// A new design of `preset`, the preference `on` or off.
fn new_design(preset: DesignPreset, on: bool) -> Document<MockKernel> {
    let mut doc =
        Document::new_design_from_preset(MockKernel::default(), LengthUnit::Millimetre, preset);
    doc.set_ground_first_component(on);
    doc
}

/// Inserts a copy of `path` named `name`, as the application does when
/// `ground_first`, else as a script does.
fn insert(doc: &mut Document<MockKernel>, path: &Path, name: &str, ground_first: bool) -> Value {
    let mut command = json!({"cmd": "insert_component", "path": path.to_string_lossy(),
                             "link": false, "name": name});
    if ground_first {
        command["ground_first"] = json!(true);
    }
    run(doc, command)
}

fn occurrence(answer: &Value) -> OccurrenceUid {
    answer["occurrence"].as_str().unwrap().parse().unwrap()
}

fn grounded(doc: &Document<MockKernel>, uid: OccurrenceUid) -> bool {
    doc.assembly().occurrence(uid).unwrap().grounded
}

#[test]
fn the_first_insert_answers_grounded_with_the_preference_on_and_off() {
    let path = block_file("6175-first", false);
    for on in [false, true] {
        let mut doc = new_design(DesignPreset::Assembly, on);
        let depth = doc.undo_depth();
        let base = insert(&mut doc, &path, "Base", true);
        let first = occurrence(&base);
        assert_eq!(base["first"], true, "{on}: {base}");
        assert_eq!(base["grounded"]["occurrence"], json!(first), "{on}: {base}");
        assert_eq!(base["grounded"]["name"], "Base:1", "{on}: {base}");
        assert!(grounded(&doc, first), "{on}");
        // One undo step under the insert's label.
        assert_eq!(doc.undo_depth(), depth + 1, "{on}");
        let label = doc.undo_label().unwrap().to_owned();
        assert!(label.starts_with("Insert "), "{on}: {label}");
        // The second insert says nothing and is free.
        let second = insert(&mut doc, &path, "Second", true);
        assert!(second.get("grounded").is_none(), "{on}: {second}");
        assert!(!grounded(&doc, occurrence(&second)), "{on}");
        // Undo takes the base and its grounding back together, redo brings
        // both.
        doc.undo();
        doc.undo();
        assert_eq!(doc.undo_depth(), depth, "{on}");
        assert!(doc.assembly().occurrence(first).is_none(), "{on}");
        doc.redo();
        assert!(grounded(&doc, first), "{on}");
    }
}

#[test]
fn the_first_insert_into_component1_answers_grounded_with_the_preference_on() {
    // Component1 is active and empty: the preference's rule is the root's
    // only, the insert's own grounds it there.
    let path = block_file("6175-hybrid", false);
    let mut doc = new_design(DesignPreset::Hybrid, true);
    let depth = doc.undo_depth();
    let base = insert(&mut doc, &path, "Base", true);
    let first = occurrence(&base);
    assert_ne!(
        doc.assembly().occurrence(first).unwrap().parent,
        ComponentUid::ROOT
    );
    assert_eq!(base["grounded"]["name"], "Base:1", "{base}");
    assert!(grounded(&doc, first));
    assert_eq!(doc.undo_depth(), depth + 1);
}

#[test]
fn an_insert_without_ground_first_answers_no_grounded() {
    // The source's own component is grounded in its file: its occurrence
    // here is a new one, which that does not ground.
    let path = block_file("6175-scripted", true);
    for on in [false, true] {
        let mut doc = new_design(DesignPreset::Assembly, on);
        let answer = insert(&mut doc, &path, "Base", false);
        assert_eq!(answer["first"], true, "{on}: {answer}");
        assert!(answer.get("grounded").is_none(), "{on}: {answer}");
        // Grounded by the preference alone, as before.
        assert_eq!(grounded(&doc, occurrence(&answer)), on);
    }
}

#[test]
fn a_download_the_preference_grounded_is_placed_in_the_inserts_step() {
    // Component from Web's commands: the insert, the base freed for Move,
    // its placement and the grounding, each merged into the insert's step.
    let mut doc = new_design(DesignPreset::Assembly, true);
    let depth = doc.undo_depth();
    let made = run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Mount"}),
    );
    let o = occurrence(&made);
    assert_eq!(made["first"], true, "{made}");
    assert!(grounded(&doc, o));
    run(
        &mut doc,
        json!({"cmd": "activate_component", "component": "C0"}),
    );
    let merge = json!({"cmd": "merge_undo", "depth": depth, "label": "Insert mount.step"});
    run(&mut doc, merge.clone());
    for step in [
        json!({"cmd": "ground_occurrence", "occurrence": o, "grounded": false}),
        json!({"cmd": "set_occurrence_transform", "occurrence": o,
               "transform": {"translation": [40, 0, 0]}}),
        json!({"cmd": "ground_occurrence", "occurrence": o, "grounded": true}),
    ] {
        run(&mut doc, step);
        run(&mut doc, merge.clone());
        assert_eq!(doc.undo_depth(), depth + 1);
    }
    assert!(grounded(&doc, o));
    assert_eq!(doc.placement(o).unwrap().translation, [40.0, 0.0, 0.0]);
    assert_eq!(doc.undo(), Some("Insert mount.step".to_owned()));
    assert!(doc.assembly().occurrences.is_empty());
    doc.redo();
    assert!(grounded(&doc, o));
    assert_eq!(doc.placement(o).unwrap().translation, [40.0, 0.0, 0.0]);
}
