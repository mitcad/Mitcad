// SPDX-License-Identifier: MIT
//! Ground first component (mitcad#6033, Preferences › Design): a new
//! design made with the flag starts with its Component1:1 grounded as its
//! initial state (no undo step, not modified, a move of it refused, an
//! import into it still as into an empty design); with the document's flag
//! on, the first component New Component or Insert Component places in an
//! empty root is grounded in that command's undo step, and the second one
//! is not; with the flag off (the default) nothing is grounded by itself.

use serde_json::{Value, json};

use mitcad_model::expr::LengthUnit;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::DesignPreset;
use mitcad_model::project_policy::StartPreset;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FileFormat, InsertOptions, SketchDisplay};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    serde_json::from_str(&doc.command(&command.to_string()).unwrap()).unwrap()
}

fn new_design(preset: DesignPreset, ground_first: bool) -> Document<MockKernel> {
    Document::new_design_start(
        MockKernel::default(),
        LengthUnit::Millimetre,
        StartPreset::BuiltIn(preset),
        &SketchDisplay::default(),
        ground_first,
    )
}

/// The occurrences placed in the root, in order, with whether each is
/// grounded.
fn in_root(doc: &Document<MockKernel>) -> Vec<(OccurrenceUid, bool)> {
    doc.assembly()
        .occurrences
        .iter()
        .filter(|o| o.parent == ComponentUid::ROOT)
        .map(|o| (o.uid, o.grounded))
        .collect()
}

fn grounded(doc: &Document<MockKernel>, uid: OccurrenceUid) -> bool {
    doc.assembly().occurrence(uid).unwrap().grounded
}

#[test]
fn a_new_design_with_the_flag_starts_with_component1_grounded() {
    let mut doc = new_design(DesignPreset::Hybrid, true);
    let placed = in_root(&doc);
    assert_eq!(placed.len(), 1);
    let (first, is_grounded) = placed[0];
    assert!(is_grounded);
    assert_eq!(doc.assembly().occurrence_name(first), "Component1:1");
    // Its initial state: no undo step, not modified.
    assert_eq!(doc.undo_depth(), 0);
    assert!(!doc.is_modified());
    // Still as empty as a new design: an import into it asks nothing
    // (mitcad#1629).
    assert!(!doc.has_content());
    // A move of it is refused in words.
    let refusal = doc
        .set_occurrence_transform(first, Transform::translation([10.0, 0.0, 0.0]), false)
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("Component1:1 is grounded"), "{refusal}");
    // Ground and Unground stay: it can be freed at any time.
    command(
        &mut doc,
        json!({"cmd": "ground_occurrence", "occurrence": first.to_string(), "grounded": false}),
    );
    assert!(!grounded(&doc, first));
    doc.set_occurrence_transform(first, Transform::translation([10.0, 0.0, 0.0]), false)
        .unwrap();
}

#[test]
fn without_the_flag_a_new_design_starts_as_before() {
    let doc = new_design(DesignPreset::Hybrid, false);
    assert_eq!(in_root(&doc).len(), 1);
    assert!(in_root(&doc).iter().all(|(_, g)| !g));
    assert_eq!(doc.undo_depth(), 0);
    assert!(!doc.is_modified());
    // The presets that start with the root alone have nothing to ground.
    for preset in [
        DesignPreset::Assembly,
        DesignPreset::Component,
        DesignPreset::DrawingOnly,
    ] {
        let doc = new_design(preset, true);
        assert!(doc.assembly().occurrences.is_empty(), "{preset:?}");
        assert!(!doc.is_modified(), "{preset:?}");
    }
    // The file of such a new design (the projects' new_design) keeps it.
    let text = mitcad_model::file::empty_design_start(
        LengthUnit::Millimetre,
        StartPreset::BuiltIn(DesignPreset::Hybrid),
        None,
        true,
    );
    let opened = Document::from_json(&text, MockKernel::default()).unwrap();
    assert!(in_root(&opened).iter().all(|(_, g)| *g));
    assert_eq!(in_root(&opened).len(), 1);
}

#[test]
fn new_component_in_an_empty_root_is_grounded_in_its_own_undo_step() {
    let mut doc = new_design(DesignPreset::Assembly, false);
    doc.set_ground_first_component(true);
    assert!(doc.ground_first_component());
    let reply = command(&mut doc, json!({"cmd": "create_component", "name": "Base"}));
    let first: OccurrenceUid = reply["occurrence"]
        .as_str()
        .unwrap_or_else(|| panic!("{reply}"))
        .parse()
        .unwrap();
    assert!(grounded(&doc, first));
    // One undo step that undoes both.
    assert_eq!(doc.undo_depth(), 1);
    // The second and later components are not grounded. (Activating the
    // root is an undo step of its own, so the undos below go by depth.)
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let before_second = doc.undo_depth();
    let (_, second) = doc
        .create_component(Some("Arm"), Transform::IDENTITY, false)
        .unwrap();
    assert!(!grounded(&doc, second));
    assert!(grounded(&doc, first));
    while doc.undo_depth() > before_second && doc.undo().is_some() {}
    assert!(doc.assembly().occurrence(second).is_none());
    assert!(grounded(&doc, first));
    // Undoing the first command takes back the component and its grounding
    // together; redoing it brings both back.
    while doc.undo_depth() > 0 && doc.undo().is_some() {}
    assert!(doc.assembly().occurrences.is_empty());
    doc.redo();
    assert!(grounded(&doc, first));
}

#[test]
fn after_every_component_is_deleted_the_next_one_is_grounded() {
    let mut doc = new_design(DesignPreset::Hybrid, false);
    doc.set_ground_first_component(true);
    let (component1, was_grounded) = in_root(&doc)[0];
    assert!(!was_grounded, "the flag does not change an existing design");
    doc.delete_occurrence(component1).unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    assert!(in_root(&doc).is_empty());
    let depth = doc.undo_depth();
    let (_, made) = doc
        .create_component(None, Transform::IDENTITY, true)
        .unwrap();
    assert!(grounded(&doc, made));
    assert_eq!(doc.undo_depth(), depth + 1);
    let refusal = doc
        .set_occurrence_transform(made, Transform::translation([0.0, 5.0, 0.0]), false)
        .unwrap_err()
        .to_string();
    assert!(refusal.contains("is grounded"), "{refusal}");
    doc.undo();
    assert!(in_root(&doc).is_empty());
}

#[test]
fn a_component_placed_inside_another_or_beside_one_is_not_grounded() {
    let mut doc = new_design(DesignPreset::Hybrid, false);
    doc.set_ground_first_component(true);
    // The root holds Component1:1: a new component beside it stays free,
    // and so does one placed inside Component1 (active).
    let (_, inside) = doc
        .create_component(Some("Inner"), Transform::IDENTITY, false)
        .unwrap();
    assert!(!grounded(&doc, inside));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, beside) = doc
        .create_component(Some("Beside"), Transform::IDENTITY, false)
        .unwrap();
    assert!(!grounded(&doc, beside));
}

#[test]
fn without_the_flag_nothing_is_grounded_by_itself() {
    let mut doc = new_design(DesignPreset::Assembly, false);
    assert!(!doc.ground_first_component());
    let (_, made) = doc
        .create_component(None, Transform::IDENTITY, false)
        .unwrap();
    assert!(!grounded(&doc, made));
}

#[test]
fn insert_component_into_an_empty_root_is_grounded_in_the_insert_step() {
    let dir = mitcad_model::testing::unique_temp_dir("ground-first-6033");
    let part = dir.join("part.mitcad");
    let mut source = Document::new(MockKernel::default());
    let sketch = source.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = source
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    source
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
    source.save_file(&part, FileFormat::Single).unwrap();

    let mut doc = new_design(DesignPreset::Assembly, false);
    doc.set_ground_first_component(true);
    let options = InsertOptions {
        base: Some(dir.clone()),
        ..InsertOptions::default()
    };
    let (_, first) = doc
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    assert!(grounded(&doc, first));
    assert_eq!(doc.undo_depth(), 1);
    // The second insert is not grounded.
    let (_, second) = doc
        .insert_component(part.to_str().unwrap(), &options)
        .unwrap();
    assert!(!grounded(&doc, second));
    let _ = std::fs::remove_dir_all(&dir);
}
