// SPDX-License-Identifier: MIT
//! The first component inserted into an empty assembly, grounded as the
//! base (mitcad#5831, GitHub mitcad/Mitcad#1831) with the mock kernel:
//! `insert_component`'s `ground_first`, which the application's inserts
//! send. Linked and copied inserts under the Assembly preset (the Root
//! active) and the Hybrid one (Component1 active), a nested parent, a
//! refused first insert, the parent's own occurrences counted (hidden ones,
//! an ungrounded one, the last one deleted), the source's own occurrences
//! and grounding kept, one undo step, save and reopen, a scripted insert
//! and New Component placing as before, and Move, Unground and a placement
//! afterwards.

use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::expr::LengthUnit;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::DesignPreset;
use mitcad_model::test_support::{def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Result<Value, String> {
    doc.command(&command.to_string())
        .map(|text| serde_json::from_str(&text).unwrap())
        .map_err(|e| e.to_string())
}

fn run(doc: &mut Document<MockKernel>, cmd: Value) -> Value {
    let text = cmd.to_string();
    command(doc, cmd).unwrap_or_else(|e| panic!("{text}: {e}"))
}

/// A 10 x 10 x 5 block in the active component.
fn block_in(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A design file of one block, `block.mitcad` in a folder of the test's
/// own.
fn block_file(name: &str) -> PathBuf {
    let dir = mitcad_model::testing::unique_temp_dir(name);
    let path = dir.join("block.mitcad");
    let mut source = Document::new(MockKernel::default());
    block_in(&mut source);
    std::fs::write(&path, source.to_json()).unwrap();
    path
}

fn new_design(preset: DesignPreset) -> Document<MockKernel> {
    Document::new_design_from_preset(MockKernel::default(), LengthUnit::Millimetre, preset)
}

/// The application's insert of `path` (`ground_first`) from its folder,
/// named `name`, linked or a copy, with `extra` fields.
fn insert(
    doc: &mut Document<MockKernel>,
    path: &Path,
    name: &str,
    link: bool,
    extra: Value,
) -> Value {
    let base = path.parent().unwrap().to_string_lossy().into_owned();
    let mut cmd = json!({"cmd": "insert_component", "path": path.to_string_lossy(),
                         "base": base, "name": name, "link": link, "ground_first": true});
    for (key, value) in extra.as_object().unwrap() {
        cmd[key] = value.clone();
    }
    run(doc, cmd)
}

fn occurrence(answer: &Value) -> OccurrenceUid {
    answer["occurrence"].as_str().unwrap().parse().unwrap()
}

fn grounded(doc: &Document<MockKernel>, o: OccurrenceUid) -> bool {
    doc.assembly().occurrence(o).unwrap().grounded
}

fn assert_at(doc: &Document<MockKernel>, o: OccurrenceUid, at: [f64; 3]) {
    let found = doc.placement(o).unwrap().translation;
    assert!(
        (0..3).all(|i| (found[i] - at[i]).abs() < 1e-9),
        "{found:?} != {at:?}"
    );
}

#[test]
fn the_first_insert_into_an_empty_assembly_is_grounded_as_the_base() {
    let path = block_file("5831-assembly");
    let mut doc = new_design(DesignPreset::Assembly);
    assert_eq!(doc.active_component(), ComponentUid::ROOT);
    let depth = doc.undo_depth();
    // Linked, dropped at (10, 0, 0): grounded there, in the insert's one
    // step under the insert's label.
    let base = insert(
        &mut doc,
        &path,
        "Base",
        true,
        json!({"transform": {"translation": [10, 0, 0]}}),
    );
    let o1 = occurrence(&base);
    assert_eq!(base["first"], true, "{base}");
    assert_eq!(base["grounded"]["occurrence"], json!(o1), "{base}");
    assert_eq!(base["grounded"]["name"], "Base:1", "{base}");
    assert!(grounded(&doc, o1));
    assert_at(&doc, o1, [10.0, 0.0, 0.0]);
    assert_eq!(doc.undo_depth(), depth + 1);
    let label = doc.undo_label().unwrap().to_owned();
    assert!(!label.starts_with("Ground"), "{label}");

    // The next insert, a copy, is free: no `first`, no `grounded`.
    let second = insert(&mut doc, &path, "Second", false, json!({}));
    let o2 = occurrence(&second);
    assert!(second.get("first").is_none(), "{second}");
    assert!(second.get("grounded").is_none(), "{second}");
    assert!(!grounded(&doc, o2));
    assert!(grounded(&doc, o1));

    // Undo takes the second back, then the base with its grounding; redo
    // brings both back in one step.
    assert!(doc.undo().is_some());
    assert_eq!(doc.undo(), Some(label.clone()));
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.assembly().occurrence(o1).is_none());
    assert_eq!(doc.redo(), Some(label));
    assert!(grounded(&doc, o1));
    assert_at(&doc, o1, [10.0, 0.0, 0.0]);
}

#[test]
fn a_copied_insert_into_a_hybrid_designs_component1_is_grounded_there() {
    let path = block_file("5831-hybrid");
    let mut doc = new_design(DesignPreset::Hybrid);
    let component1 = doc.active_component();
    assert_eq!(component1, ComponentUid(1));
    let root_children: Vec<OccurrenceUid> = doc
        .assembly()
        .children(ComponentUid::ROOT)
        .map(|o| o.uid)
        .collect();
    let base = insert(&mut doc, &path, "Base", false, json!({}));
    let o = occurrence(&base);
    assert_eq!(doc.assembly().occurrence(o).unwrap().parent, component1);
    assert_eq!(base["grounded"]["name"], "Base:1", "{base}");
    assert!(grounded(&doc, o));
    // Component1's own occurrence in the root stays as it was.
    for other in root_children {
        assert!(!grounded(&doc, other));
    }
    // A linked one after it is free.
    let next = insert(&mut doc, &path, "Next", true, json!({}));
    assert!(next.get("grounded").is_none(), "{next}");
    assert!(!grounded(&doc, occurrence(&next)));
}

#[test]
fn a_nested_parent_counts_only_its_own_occurrences() {
    let path = block_file("5831-nested");
    let mut doc = new_design(DesignPreset::Assembly);
    // New Component grounds nothing; its answer says it is the root's
    // first.
    let frame = run(
        &mut doc,
        json!({"cmd": "create_component", "name": "Frame"}),
    );
    assert_eq!(frame["first"], true, "{frame}");
    let frame_o = occurrence(&frame);
    let frame_c: ComponentUid = frame["component"].as_str().unwrap().parse().unwrap();
    assert_eq!(doc.active_component(), frame_c);
    assert!(!grounded(&doc, frame_o));
    // Frame is active and empty: the insert into it is its base, although
    // the root has an occurrence.
    let base = insert(&mut doc, &path, "Base", false, json!({}));
    let o = occurrence(&base);
    assert_eq!(doc.assembly().occurrence(o).unwrap().parent, frame_c);
    assert!(grounded(&doc, o), "{base}");
    // A second one in Frame is free.
    let second = insert(&mut doc, &path, "Second", false, json!({}));
    assert!(!grounded(&doc, occurrence(&second)));
    // Back in the root, which has Frame:1: free too, and Frame:1 stays
    // free.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let in_root = insert(&mut doc, &path, "Loose", false, json!({}));
    assert!(in_root.get("grounded").is_none(), "{in_root}");
    assert!(!grounded(&doc, occurrence(&in_root)));
    assert!(!grounded(&doc, frame_o));
}

#[test]
fn a_refused_insert_consumes_no_first_placement() {
    let path = block_file("5831-refused");
    let missing = path.with_file_name("missing.mitcad");
    let mut doc = new_design(DesignPreset::Assembly);
    let depth = doc.undo_depth();
    // The first of a batch refused: nothing changed, nothing grounded.
    let refused = command(
        &mut doc,
        json!({"cmd": "insert_component", "path": missing.to_string_lossy(),
               "ground_first": true}),
    );
    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(doc.undo_depth(), depth);
    assert!(doc.assembly().is_empty());
    // The next one is the first.
    let base = insert(&mut doc, &path, "Base", true, json!({}));
    assert!(grounded(&doc, occurrence(&base)), "{base}");
    assert_eq!(doc.undo_depth(), depth + 1);
}

#[test]
fn the_parents_own_occurrences_decide_hidden_ungrounded_and_deleted_ones() {
    let path = block_file("5831-children");
    let mut doc = new_design(DesignPreset::Assembly);
    let base = insert(&mut doc, &path, "Base", false, json!({}));
    let o1 = occurrence(&base);
    // Ungrounded by hand: the next insert does not ground anything again.
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": o1, "grounded": false}),
    );
    let second = insert(&mut doc, &path, "Second", false, json!({}));
    let o2 = occurrence(&second);
    assert!(!grounded(&doc, o1));
    assert!(!grounded(&doc, o2));
    // Both deleted: the next insert is the first again.
    run(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": o1}),
    );
    run(
        &mut doc,
        json!({"cmd": "delete_occurrence", "occurrence": o2}),
    );
    assert_eq!(doc.assembly().children(ComponentUid::ROOT).count(), 0);
    let again = insert(&mut doc, &path, "Again", false, json!({}));
    let o3 = occurrence(&again);
    assert!(grounded(&doc, o3), "{again}");
    // Hidden, it still counts: the next insert is free.
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_visible", "occurrence": o3, "visible": false}),
    );
    let after_hidden = insert(&mut doc, &path, "Visible", false, json!({}));
    assert!(after_hidden.get("grounded").is_none(), "{after_hidden}");
    assert!(!grounded(&doc, occurrence(&after_hidden)));
}

#[test]
fn a_scripted_insert_places_as_before() {
    let path = block_file("5831-scripted");
    let mut doc = new_design(DesignPreset::Assembly);
    let depth = doc.undo_depth();
    // Without `ground_first`: told it is the first, not grounded.
    let answer = run(
        &mut doc,
        json!({"cmd": "insert_component", "path": path.to_string_lossy()}),
    );
    assert_eq!(answer["first"], true, "{answer}");
    assert!(answer.get("grounded").is_none(), "{answer}");
    assert!(!grounded(&doc, occurrence(&answer)));
    assert_eq!(doc.undo_depth(), depth + 1);
}

#[test]
fn the_sources_own_occurrences_and_grounding_stay_as_they_came() {
    // A source with Inner (grounded) and Outer (free) in its root.
    let dir = mitcad_model::testing::unique_temp_dir("5831-source");
    let path = dir.join("pair.mitcad");
    let mut source = Document::new(MockKernel::default());
    let (_, inner) = source
        .create_component(Some("Inner"), Transform::IDENTITY, true)
        .unwrap();
    block_in(&mut source);
    source.activate_component(ComponentUid::ROOT).unwrap();
    source
        .create_component(
            Some("Outer"),
            Transform::translation([30.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    block_in(&mut source);
    source.activate_component(ComponentUid::ROOT).unwrap();
    source.set_occurrence_grounded(inner, true).unwrap();
    std::fs::write(&path, source.to_json()).unwrap();

    let mut doc = new_design(DesignPreset::Assembly);
    let pair = insert(&mut doc, &path, "Pair", false, json!({}));
    let o = occurrence(&pair);
    assert!(grounded(&doc, o), "{pair}");
    let component: ComponentUid = pair["component"].as_str().unwrap().parse().unwrap();
    let a = doc.assembly();
    let inside: Vec<(String, bool)> = a
        .children(component)
        .map(|c| (a.name(c.component), c.grounded))
        .collect();
    assert_eq!(inside.len(), 2, "{inside:?}");
    for (name, grounded) in &inside {
        assert_eq!(*grounded, name.starts_with("Inner"), "{inside:?}");
    }
}

#[test]
fn saved_and_opened_the_base_keeps_its_place_and_a_manual_unground_stays() {
    let path = block_file("5831-saved");
    let mut doc = new_design(DesignPreset::Assembly);
    let base = insert(
        &mut doc,
        &path,
        "Base",
        false,
        json!({"transform": {"translation": [0, 20, 0]}}),
    );
    let o = occurrence(&base);
    let opened = Document::from_json(&doc.to_json(), MockKernel::default()).unwrap();
    assert!(opened.assembly().occurrence(o).unwrap().grounded);
    assert_at(&opened, o, [0.0, 20.0, 0.0]);
    // Ungrounded and saved: opening grounds nothing.
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": o, "grounded": false}),
    );
    let text = doc.to_json();
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert!(!opened.assembly().occurrence(o).unwrap().grounded);
    assert_at(&opened, o, [0.0, 20.0, 0.0]);
    assert_eq!(opened.to_json(), text);
}

#[test]
fn a_move_keeps_the_base_grounded_and_unground_frees_its_placement() {
    let path = block_file("5831-move");
    let mut doc = new_design(DesignPreset::Assembly);
    let base = insert(&mut doc, &path, "Base", false, json!({}));
    let o = occurrence(&base);
    // Its own placement is not set while it is grounded.
    let refused = command(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": o,
               "transform": {"translation": [5, 0, 0]}}),
    )
    .unwrap_err();
    assert!(refused.contains("grounded"), "{refused}");
    assert_at(&doc, o, [0.0, 0.0, 0.0]);
    // Unground: its placement is set as any other's.
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": o, "grounded": false}),
    );
    assert!(!grounded(&doc, o));
    run(
        &mut doc,
        json!({"cmd": "set_occurrence_transform", "occurrence": o,
               "transform": {"translation": [5, 0, 0]}}),
    );
    assert_at(&doc, o, [5.0, 0.0, 0.0]);
    // Grounded again, Move/Copy's feature of the base alone moves it and
    // keeps it grounded.
    run(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": o}),
    );
    doc.add_feature(
        &def(json!({"type": "move_occurrence", "occurrences": [o],
                    "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 7}})),
        None,
    )
    .unwrap();
    assert!(grounded(&doc, o));
    assert_at(&doc, o, [5.0, 0.0, 7.0]);
}
