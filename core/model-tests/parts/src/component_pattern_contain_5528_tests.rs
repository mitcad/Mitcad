// SPDX-License-Identifier: MIT
//! Mirror and patterns of components that pick the active component, or a
//! component that contains it (mitcad#5528): the copies go into the active
//! component, so they cannot copy it. The refusal says the cause and the
//! way out (Activate Component on the parent, or the root), in the preview
//! the panel shows (OK off) and when the feature is added; with the parent
//! or the root active, the same pick mirrors or patterns the component.

use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;
use serde_json::{Value, json};

/// The words of the refusal that say the cause and the way out.
const CAUSE: &str = "the picked component is the active component or contains it";
const WAY_OUT: &str = "Activate Component on its parent component (or the root)";

fn box_def() -> Value {
    json!({"type":"box", "plane":"xy", "corner":[0,0], "length":10,
        "width":10, "height":10, "operation":"new_body"})
}

/// A component with a 10 mm box, placed at `at` in the active component
/// and left active.
fn make_part(
    doc: &mut Document<MockKernel>,
    name: &str,
    at: [f64; 3],
) -> (ComponentUid, OccurrenceUid) {
    let (component, occurrence) = doc
        .create_component(Some(name), Transform::translation(at), true)
        .unwrap();
    doc.add_feature(&def(box_def()), None).unwrap();
    (component, occurrence)
}

fn components(occurrence: OccurrenceUid) -> Value {
    json!({"type":"components", "occurrences":[occurrence.to_string()]})
}

fn mirror(occurrence: OccurrenceUid) -> Value {
    json!({"type":"mirror", "objects":components(occurrence), "plane":"yz"})
}

fn rectangular(occurrence: OccurrenceUid) -> Value {
    json!({"type":"rectangular_pattern", "objects":components(occurrence),
        "direction1":{"axis":"x","quantity":3,"distance":40},
        "distance_type":"extent"})
}

fn point_pattern(occurrence: OccurrenceUid) -> Value {
    json!({"type":"pattern_at_points", "objects":components(occurrence),
        "targets":[{"point":{"point":[80.0, 60.0, 0.0]}}]})
}

/// The refusal the panel shows: the preview's error (OK stays off while a
/// preview fails), whether the api answers with an error report or an
/// error.
fn preview_refusal(doc: &mut Document<MockKernel>, definition: &Value) -> String {
    let request = json!({"cmd":"add_feature", "def":definition}).to_string();
    match doc.preview(&request) {
        Ok(answer) => {
            let report: Value = serde_json::from_str(&answer).unwrap();
            assert_eq!(report["status"], "error", "{report}");
            report["error"].as_str().unwrap_or_default().to_owned()
        }
        Err(error) => error.to_string(),
    }
}

/// Adding `definition` is refused, in the preview and on OK, with the
/// message that says the cause and the way out; nothing is added.
fn assert_refused(doc: &mut Document<MockKernel>, definition: &Value) {
    let features = doc.features().count();
    let instances = doc.instances().len();
    let shown = preview_refusal(doc, definition);
    assert!(
        shown.contains(CAUSE) && shown.contains(WAY_OUT),
        "{definition}: {shown}"
    );
    assert!(!shown.contains("would contain itself"), "{shown}");
    let error = doc
        .add_feature(&def(definition.clone()), None)
        .unwrap_err()
        .to_string();
    assert!(
        error.contains(CAUSE) && error.contains(WAY_OUT),
        "{definition}: {error}"
    );
    assert_eq!(doc.features().count(), features, "nothing added");
    assert_eq!(doc.instances().len(), instances, "no copy placed");
}

/// With `active` active, `definition` adds a feature that places one more
/// instance of the component or more.
fn assert_copies(
    doc: &mut Document<MockKernel>,
    active: ComponentUid,
    component: ComponentUid,
    definition: &Value,
) {
    doc.activate_component(active).unwrap();
    let before = count(doc, component);
    let uid = doc
        .add_feature(&def(definition.clone()), None)
        .unwrap_or_else(|e| panic!("{definition}: {e}"))
        .uid;
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok), "{definition}");
    assert!(count(doc, component) > before, "{definition}: no copy");
}

fn count(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    doc.instances()
        .into_iter()
        .filter(|i| i.component == component)
        .count()
}

#[test]
fn mirror_and_patterns_of_the_active_component_say_to_activate_its_parent() {
    let mut doc = Document::new(MockKernel::default());
    let (part, source) = make_part(&mut doc, "Part", [20.0, 0.0, 0.0]);
    // The reported case: the component is active and its occurrence is
    // picked for a Mirror of Components.
    for definition in [mirror(source), rectangular(source), point_pattern(source)] {
        doc.activate_component(part).unwrap();
        assert_refused(&mut doc, &definition);
    }
    // With the root (its parent) active, the same picks copy it.
    assert_copies(&mut doc, ComponentUid::ROOT, part, &mirror(source));
    assert_copies(&mut doc, ComponentUid::ROOT, part, &rectangular(source));
    assert_copies(&mut doc, ComponentUid::ROOT, part, &point_pattern(source));
}

#[test]
fn mirror_and_patterns_of_a_component_that_contains_the_active_one_are_refused_alike() {
    let mut doc = Document::new(MockKernel::default());
    // Outer in the root, Inner in Outer; Inner active.
    let (outer, outer_occurrence) = make_part(&mut doc, "Outer", [20.0, 0.0, 0.0]);
    let (inner, _) = make_part(&mut doc, "Inner", [0.0, 20.0, 0.0]);
    for definition in [
        mirror(outer_occurrence),
        rectangular(outer_occurrence),
        point_pattern(outer_occurrence),
    ] {
        doc.activate_component(inner).unwrap();
        assert_refused(&mut doc, &definition);
        // Outer itself active: the same refusal.
        doc.activate_component(outer).unwrap();
        assert_refused(&mut doc, &definition);
    }
    // With the root active, Outer (and Inner in it) is mirrored.
    assert_copies(
        &mut doc,
        ComponentUid::ROOT,
        outer,
        &mirror(outer_occurrence),
    );
    assert!(
        count(&doc, inner) >= 2,
        "Inner comes with the copy of Outer"
    );
}
