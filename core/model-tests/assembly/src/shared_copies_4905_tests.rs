// SPDX-License-Identifier: MIT
//! Copies of a component that keep sharing the components placed below it
//! (mitcad#4905): Make Unique and the fill of an empty component from
//! another of the design copy only the level that must differ; a component
//! placed below that nothing makes differ is placed by the copy itself, its
//! features evaluated once. A component the caller names, or one with a
//! feature after the timeline marker, is copied as before.

use std::collections::BTreeSet;

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

/// A 10 x 10 x 5 block (Sketch and Extrude) in the active component.
fn small_block(doc: &mut Document<MockKernel>) -> (FeatureUid, BodyUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (uid, BodyUid::new(uid, 0))
}

/// A sub-assembly with a block of its own that places a part (a block)
/// twice, placed twice in the root: the sub-assembly, the part and the
/// second occurrence of the sub-assembly.
fn assembly() -> (
    Document<MockKernel>,
    ComponentUid,
    ComponentUid,
    OccurrenceUid,
) {
    let mut doc = Document::new(MockKernel::default());
    let (sub, _) = doc
        .add_component(Some("Sub"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (part, _) = doc
        .add_component(Some("Part"), sub, Transform::IDENTITY)
        .unwrap();
    doc.add_occurrence(part, sub, shift(20.0, 0.0, 0.0))
        .unwrap();
    doc.activate_component(part).unwrap();
    small_block(&mut doc);
    doc.activate_component(sub).unwrap();
    small_block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(sub, ComponentUid::ROOT, shift(100.0, 0.0, 0.0))
        .unwrap();
    (doc, sub, part, second)
}

fn features_of(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    doc.features().filter(|f| f.component == component).count()
}

#[test]
fn make_unique_sharing_copies_the_level_and_keeps_the_part_placed_below_it() {
    let (mut doc, sub, part, second) = assembly();
    let (copy, copied) = doc.make_unique_sharing(second, &BTreeSet::new()).unwrap();
    assert_ne!(copy, sub);
    assert_eq!(doc.assembly().name(copy), "Sub (1)");
    assert_eq!(doc.assembly().occurrence(second).unwrap().component, copy);
    // The level's own block is copied, the part is not: the copy places
    // the part itself, which now has four occurrences, and its features
    // are not evaluated again.
    assert_eq!(copied.features.len(), 2);
    assert_eq!(features_of(&doc, copy), 2);
    assert_eq!(copied.occurrences.len(), 2);
    let placed: Vec<ComponentUid> = doc.assembly().children(copy).map(|o| o.component).collect();
    assert_eq!(placed, vec![part, part]);
    assert_eq!(doc.assembly().occurrences_of(part).count(), 4);
    assert_eq!(features_of(&doc, part), 2);
    assert!(
        doc.last_result()
            .evaluated
            .iter()
            .all(|uid| doc.feature(*uid).map(|f| f.component) != Some(part)),
        "the shared part's features were evaluated again"
    );
    // Every instance is there: the two levels' blocks and four parts.
    let bodies = doc.instances().into_iter().filter(|i| i.visible).count();
    assert_eq!(bodies, 6);
    // One undo step takes it back.
    doc.undo().unwrap();
    assert_eq!(doc.assembly().occurrence(second).unwrap().component, sub);
    assert_eq!(doc.assembly().occurrences_of(part).count(), 2);
}

#[test]
fn make_unique_sharing_copies_what_the_caller_names_as_make_unique_does() {
    let (mut doc, _, part, second) = assembly();
    let (copy, copied) = doc
        .make_unique_sharing(second, &BTreeSet::from([part]))
        .unwrap();
    // The part is copied with the level: its copy is what the copy places.
    assert_eq!(copied.features.len(), 4);
    let placed: Vec<ComponentUid> = doc.assembly().children(copy).map(|o| o.component).collect();
    assert_eq!(placed.len(), 2);
    assert_eq!(placed[0], placed[1]);
    assert_ne!(placed[0], part);
    assert_eq!(doc.assembly().name(placed[0]), "Part (1)");
    assert_eq!(features_of(&doc, placed[0]), 2);
    assert_eq!(doc.assembly().occurrences_of(part).count(), 2);
}

#[test]
fn a_part_with_a_feature_after_the_marker_is_copied() {
    let (mut doc, _, part, second) = assembly();
    // The part's block comes first in the timeline: the marker after its
    // sketch leaves its extrusion (and the level's block) rolled back.
    let sketch = doc
        .features()
        .position(|f| f.component == part)
        .expect("the part's sketch");
    doc.set_marker(sketch + 1).unwrap();
    let (copy, _) = doc.make_unique_sharing(second, &BTreeSet::new()).unwrap();
    let placed: Vec<ComponentUid> = doc.assembly().children(copy).map(|o| o.component).collect();
    assert_eq!(placed.len(), 2);
    assert_ne!(placed[0], part, "a part a copy would leave features out of");
}

#[test]
fn fill_component_sharing_fills_an_empty_component_from_another() {
    let (mut doc, sub, part, _) = assembly();
    let (empty, occurrence) = doc
        .add_component(Some("Empty"), ComponentUid::ROOT, shift(0.0, 50.0, 0.0))
        .unwrap();
    let copied = doc
        .fill_component_sharing(sub, empty, Some("Second"), &BTreeSet::new())
        .unwrap();
    assert_eq!(doc.assembly().name(empty), "Second");
    assert_eq!(
        doc.assembly().occurrence(occurrence).unwrap().component,
        empty
    );
    assert_eq!(copied.features.len(), 2);
    assert_eq!(features_of(&doc, empty), 2);
    let placed: Vec<ComponentUid> = doc
        .assembly()
        .children(empty)
        .map(|o| o.component)
        .collect();
    assert_eq!(placed, vec![part, part]);
    assert_eq!(doc.assembly().occurrences_of(part).count(), 4);
    // Neither a component that is not empty nor one placed in the source
    // is filled.
    assert!(
        doc.fill_component_sharing(sub, empty, None, &BTreeSet::new())
            .is_err()
    );
    let (inner, _) = doc
        .add_component(Some("Inner"), sub, Transform::IDENTITY)
        .unwrap();
    assert!(
        doc.fill_component_sharing(sub, inner, None, &BTreeSet::new())
            .is_err()
    );
}
