// SPDX-License-Identifier: MIT
//! Why a copy that shares the components below it copies one of them
//! (mitcad#4979, `Document::sharing_blocker`): the `.f3d` import's trace
//! names the rule that makes a document's features evaluated again, with
//! the component and the feature.

use std::collections::BTreeSet;

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::sketch::Ref;
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, SharingBlocker};

/// A 10 x 10 x 5 block (Sketch and Extrude) in the active component.
fn small_block(doc: &mut Document<MockKernel>) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    doc.add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap();
}

/// A sub-assembly with a block of its own that places a part (a block),
/// placed twice in the root: the sub-assembly, the part and the second
/// occurrence of the sub-assembly.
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
    doc.activate_component(part).unwrap();
    small_block(&mut doc);
    doc.activate_component(sub).unwrap();
    small_block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(
            sub,
            ComponentUid::ROOT,
            Transform::translation([100.0, 0.0, 0.0]),
        )
        .unwrap();
    (doc, sub, part, second)
}

#[test]
fn a_part_that_reads_nothing_outside_it_has_nothing_keeping_it_copied() {
    let (doc, _, part, _) = assembly();
    assert_eq!(doc.sharing_blocker(part, &BTreeSet::new()), None);
}

#[test]
fn a_part_the_caller_names_is_copied_because_it_names_it() {
    let (doc, sub, part, _) = assembly();
    let also = BTreeSet::from([part]);
    assert_eq!(
        doc.sharing_blocker(part, &also),
        Some(SharingBlocker::Named(part))
    );
    // The level that places it is kept copied by it too.
    assert_eq!(
        doc.sharing_blocker(sub, &also),
        Some(SharingBlocker::Named(part))
    );
}

#[test]
fn a_part_with_a_feature_after_the_marker_names_the_feature() {
    let (mut doc, _, part, second) = assembly();
    let sketch = doc
        .features()
        .position(|f| f.component == part)
        .expect("the part's sketch");
    doc.set_marker(sketch + 1).unwrap();
    let extrusion = doc
        .features()
        .filter(|f| f.component == part)
        .nth(1)
        .expect("the part's extrusion")
        .uid;
    assert_eq!(
        doc.sharing_blocker(part, &BTreeSet::new()),
        Some(SharingBlocker::ReadsAround(part, extrusion))
    );
    // The answer agrees with what the copy does: the part is copied.
    let (copy, _) = doc.make_unique_sharing(second, &BTreeSet::new()).unwrap();
    let placed: Vec<ComponentUid> = doc.assembly().children(copy).map(|o| o.component).collect();
    assert_eq!(placed.len(), 1);
    assert_ne!(placed[0], part);
}

/// A frame placing a sub-assembly of two parts, the second with a sketch
/// that projects a line of the first's, picked through the paths from the
/// root (mitcad#5053). The placements of the frame's and the
/// sub-assembly's occurrences cancel out of the projection's link, so the
/// sub-assembly reads nothing around it and a copy of the frame places it
/// as it is; the second part alone reads where its sibling is.
#[test]
fn a_sketch_projecting_a_siblings_line_reads_nothing_above_their_parent() {
    let mut doc = Document::new(MockKernel::default());
    let (frame, frame_at) = doc
        .add_component(
            Some("Frame"),
            ComponentUid::ROOT,
            Transform::translation([50.0, 0.0, 0.0]),
        )
        .unwrap();
    let (sub, sub_at) = doc
        .add_component(Some("Sub"), frame, Transform::translation([0.0, 30.0, 0.0]))
        .unwrap();
    let (first, first_at) = doc
        .add_component(Some("First"), sub, Transform::IDENTITY)
        .unwrap();
    let (second, second_at) = doc
        .add_component(
            Some("Second"),
            sub,
            Transform::translation([20.0, 0.0, 0.0]),
        )
        .unwrap();
    doc.activate_component(first).unwrap();
    let source = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let line = doc
        .add_rectangle(source, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .curves[0];
    doc.activate_component(second).unwrap();
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    doc.project_sketch_geometry(
        sketch,
        source,
        Some(&[Ref::Curve(line)]),
        true,
        Some(&[frame_at, sub_at, first_at]),
        Some(&[frame_at, sub_at, second_at]),
        false,
        false,
    )
    .unwrap();
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let none = BTreeSet::new();
    let blocker = doc.sharing_blocker(second, &none);
    assert!(
        matches!(blocker, Some(SharingBlocker::Reads(c, f, _)) if c == second && f == sketch),
        "{blocker:?}"
    );
    assert_eq!(doc.sharing_blocker(sub, &none), None);
    assert_eq!(doc.sharing_blocker(frame, &none), None);
    // A copy of the frame places the sub-assembly itself.
    let again = doc
        .add_occurrence(
            frame,
            ComponentUid::ROOT,
            Transform::translation([200.0, 0.0, 0.0]),
        )
        .unwrap();
    let (copy, _) = doc.make_unique_sharing(again, &none).unwrap();
    let placed: Vec<ComponentUid> = doc.assembly().children(copy).map(|o| o.component).collect();
    assert_eq!(placed, vec![sub]);
}
