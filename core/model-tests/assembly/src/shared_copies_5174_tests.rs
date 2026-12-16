// SPDX-License-Identifier: MIT
//! Copies that share a component whose occurrences a captured position
//! places (mitcad#5174). The `.f3d` import places the occurrences inside
//! the components of other documents with `capture_position` features in
//! their parents. Where every copy places them alike, the copies share the
//! parent: one component with one feature places them where each copy's
//! own would. Where the copies place them differently, the import names the
//! parent (`copy_also`) and each copy keeps its own, placed apart.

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

/// A sub-assembly placing a holder that places a pin (a block), the pin
/// put 3 mm along the holder by a captured position of the holder, the
/// sub-assembly placed twice in the root.
struct Placed {
    doc: Document<MockKernel>,
    sub: ComponentUid,
    holder: ComponentUid,
    first: OccurrenceUid,
    second: OccurrenceUid,
    holder_at: OccurrenceUid,
    pin_at: OccurrenceUid,
}

fn placed() -> Placed {
    let mut doc = Document::new(MockKernel::default());
    let (sub, first) = doc
        .add_component(Some("Sub"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let (holder, holder_at) = doc
        .add_component(Some("Holder"), sub, shift(0.0, 20.0, 0.0))
        .unwrap();
    let (pin, pin_at) = doc
        .add_component(Some("Pin"), holder, Transform::IDENTITY)
        .unwrap();
    doc.activate_component(pin).unwrap();
    small_block(&mut doc);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    doc.capture_positions(&[(pin_at, shift(3.0, 0.0, 0.0))])
        .unwrap();
    let second = doc
        .add_occurrence(sub, ComponentUid::ROOT, shift(100.0, 0.0, 0.0))
        .unwrap();
    Placed {
        doc,
        sub,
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
fn a_holder_whose_pin_every_copy_places_alike_is_shared() {
    let Placed {
        mut doc,
        sub,
        holder,
        first,
        second,
        holder_at,
        pin_at,
    } = placed();
    assert_eq!(captures_in(&doc, holder), 1);
    // A captured position reads nothing around the holder.
    assert_eq!(doc.sharing_blocker(holder, &BTreeSet::new()), None);
    let (copy, _) = doc.make_unique_sharing(second, &BTreeSet::new()).unwrap();
    assert_ne!(copy, sub);
    // The copy places the holder itself, with its one captured position.
    let placed: Vec<(OccurrenceUid, ComponentUid)> = doc
        .assembly()
        .children(copy)
        .map(|o| (o.uid, o.component))
        .collect();
    assert_eq!(placed.len(), 1);
    assert_eq!(placed[0].1, holder);
    assert_eq!(captures_in(&doc, holder), 1);
    assert_eq!(doc.placement(pin_at), Some(shift(3.0, 0.0, 0.0)));
    // The pin is 3 mm along the holder in both copies.
    let original = x_of(&doc, &[first, holder_at, pin_at]);
    let copied = x_of(&doc, &[second, placed[0].0, pin_at]);
    assert!((original - 3.0).abs() < 1e-9, "{original}");
    assert!((copied - 103.0).abs() < 1e-9, "{copied}");
}

#[test]
fn a_holder_whose_pin_the_copies_place_differently_is_kept_apart() {
    let Placed {
        mut doc,
        holder,
        first,
        second,
        holder_at,
        pin_at,
        ..
    } = placed();
    // The import names it: the paths through the copies place the pin
    // differently.
    let also = BTreeSet::from([holder]);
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
    // Its captured position is copied with it, naming the copy's pin.
    assert_eq!(captures_in(&doc, holder_copy), 1);
    let pin_copy = copied.occurrences[&pin_at];
    assert_ne!(pin_copy, pin_at);
    // The copy's pin goes 7 mm along its holder; the original's stays.
    doc.capture_positions(&[(pin_copy, shift(7.0, 0.0, 0.0))])
        .unwrap();
    let original = x_of(&doc, &[first, holder_at, pin_at]);
    let moved = x_of(&doc, &[second, holder_copy_at, pin_copy]);
    assert!((original - 3.0).abs() < 1e-9, "{original}");
    assert!((moved - 107.0).abs() < 1e-9, "{moved}");
}
