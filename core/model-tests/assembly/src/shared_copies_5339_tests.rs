// SPDX-License-Identifier: MIT
//! A copy made for a reference's context that shares a component placed
//! alike (mitcad#5339). The `.f3d` import makes an occurrence of a
//! component of another document unique when two references of one item
//! are in different occurrences of it. That copy is made once the
//! occurrences inside have their last placements and before the captured
//! positions place them at their points of the timeline
//! (`capture_position` features in their parents). Where every copy places
//! the occurrences in a component below it alike, the copy shares that
//! component: the features the replay adds to it later place them on the
//! copy's path too. Where the copies place them differently, the import
//! names the component (`copy_also`) and the copy keeps its own, which
//! stays where it was when the copy was made.

use std::collections::BTreeSet;

use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{ComponentUid, OccurrenceUid};
use mitcad_model::test_support::{extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model::{Document, SharingBlocker};

fn shift(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation([x, y, z])
}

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

/// A profile (the component the references are in) placing a holder that
/// places a pin (a block), the profile placed twice in the root. The pin
/// has its last placement, 3 mm along the holder, as the positions plan
/// leaves it before the contexts are found.
struct Placed {
    doc: Document<MockKernel>,
    profile: ComponentUid,
    holder: ComponentUid,
    first: OccurrenceUid,
    second: OccurrenceUid,
    holder_at: OccurrenceUid,
    pin_at: OccurrenceUid,
}

fn placed() -> Placed {
    let mut doc = Document::new(MockKernel::default());
    let (profile, first) = doc
        .add_component(Some("Profile"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    doc.activate_component(profile).unwrap();
    small_block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (holder, holder_at) = doc
        .add_component(Some("Holder"), profile, shift(0.0, 20.0, 0.0))
        .unwrap();
    let (pin, pin_at) = doc
        .add_component(Some("Pin"), holder, Transform::IDENTITY)
        .unwrap();
    doc.activate_component(pin).unwrap();
    small_block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let second = doc
        .add_occurrence(profile, ComponentUid::ROOT, shift(100.0, 0.0, 0.0))
        .unwrap();
    let refused = doc.set_occurrence_transforms(&[(pin_at, shift(3.0, 0.0, 0.0))]);
    assert!(refused.is_empty());
    Placed {
        doc,
        profile,
        holder,
        first,
        second,
        holder_at,
        pin_at,
    }
}

fn captures_in(doc: &Document<MockKernel>, component: ComponentUid) -> usize {
    doc.features()
        .filter(|f| f.component == component && f.def.type_name() == "capture_position")
        .count()
}

fn x_of(doc: &Document<MockKernel>, path: &[OccurrenceUid]) -> f64 {
    doc.path_transform(path).translation[0]
}

#[test]
fn a_holder_placed_alike_is_shared_by_a_copy_for_a_context() {
    let Placed {
        mut doc,
        profile,
        holder,
        first,
        second,
        holder_at,
        pin_at,
    } = placed();
    // The reference's profile is copied; nothing names the holder.
    let also = BTreeSet::from([profile]);
    assert_eq!(doc.sharing_blocker(holder, &BTreeSet::new()), None);
    let (copy, copied) = doc.make_unique_sharing(second, &also).unwrap();
    assert_ne!(copy, profile);
    let placed: Vec<(OccurrenceUid, ComponentUid)> = doc
        .assembly()
        .children(copy)
        .map(|o| (o.uid, o.component))
        .collect();
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].1, holder);
    // The pin is not copied: the copy places the holder's own.
    assert_eq!(
        copied.occurrences.get(&pin_at).copied().unwrap_or(pin_at),
        pin_at
    );
    // The replay's captured position at its point, in the one holder:
    // both paths have the pin 5 mm along it from there on.
    doc.capture_positions(&[(pin_at, shift(5.0, 0.0, 0.0))])
        .unwrap();
    assert_eq!(captures_in(&doc, holder), 1);
    let original = x_of(&doc, &[first, holder_at, pin_at]);
    let shared = x_of(&doc, &[second, placed[0].0, pin_at]);
    assert!((original - 5.0).abs() < 1e-9, "{original}");
    assert!((shared - 105.0).abs() < 1e-9, "{shared}");
}

#[test]
fn a_holder_placed_differently_is_kept_apart_by_a_copy_for_a_context() {
    let Placed {
        mut doc,
        profile,
        holder,
        first,
        second,
        holder_at,
        pin_at,
    } = placed();
    // The import names the holder: the paths place the pin differently.
    let also = BTreeSet::from([profile, holder]);
    assert_eq!(
        doc.sharing_blocker(holder, &also),
        Some(SharingBlocker::Named(holder))
    );
    let (copy, copied) = doc.make_unique_sharing(second, &also).unwrap();
    let (holder_copy_at, holder_copy) = doc
        .assembly()
        .children(copy)
        .map(|o| (o.uid, o.component))
        .next()
        .unwrap();
    assert_ne!(holder_copy, holder);
    let pin_copy = copied.occurrences[&pin_at];
    assert_ne!(pin_copy, pin_at);
    // The copy's pin starts at the last placement it had when the copy
    // was made; the original's moves with its captured position, the
    // copy's with its own.
    let kept = x_of(&doc, &[second, holder_copy_at, pin_copy]);
    assert!((kept - 103.0).abs() < 1e-9, "{kept}");
    doc.capture_positions(&[(pin_at, shift(5.0, 0.0, 0.0))])
        .unwrap();
    doc.capture_positions(&[(pin_copy, shift(7.0, 0.0, 0.0))])
        .unwrap();
    assert_eq!(captures_in(&doc, holder), 1);
    assert_eq!(captures_in(&doc, holder_copy), 1);
    let original = x_of(&doc, &[first, holder_at, pin_at]);
    let moved = x_of(&doc, &[second, holder_copy_at, pin_copy]);
    assert!((original - 5.0).abs() < 1e-9, "{original}");
    assert!((moved - 107.0).abs() < 1e-9, "{moved}");
}
