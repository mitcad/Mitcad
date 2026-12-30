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
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::policy::DesignPreset;
use mitcad_model::project_policy::StartPreset;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, SketchDisplay};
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
