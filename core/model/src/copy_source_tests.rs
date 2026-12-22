// SPDX-License-Identifier: MIT
//! A design kept only for its copies (mitcad#5976,
//! `Document::keep_for_copies`), with the mock kernel: the `.f3d` import of
//! an assembly keeps each document it refers to until the design's copies
//! of it are made, and those copies evaluate every feature again, so the
//! document's own evaluated geometry is dropped, while what the copies and
//! the import read of it stays and a copy made from it is the same.

use crate::Document;
use crate::ids::ComponentUid;
use crate::test_support::block;
use crate::testing::MockKernel;
use crate::transform::Transform;

/// The bodies of a design as their names with their shapes' histories.
fn bodies(doc: &Document<MockKernel>) -> Vec<(String, String)> {
    let mut list: Vec<(String, String)> = doc
        .bodies()
        .iter()
        .map(|b| (b.name.clone(), b.shape.history.clone()))
        .collect();
    list.sort();
    list
}

/// A copy of `source` filled into an empty component of a new design.
fn copied(source: &Document<MockKernel>) -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    let (into, _) = doc
        .add_component(Some("Holder"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    doc.fill_component_copy(source, into, Some("Block"))
        .unwrap();
    doc
}

#[test]
fn a_design_kept_for_its_copies_drops_its_geometry_and_copies_the_same() {
    let mut b = block();
    b.join_boss();
    let placed = Transform::translation([5.0, 0.0, 0.0]);
    let (_, inner) = b
        .doc
        .add_component(Some("Inner"), ComponentUid::ROOT, placed)
        .unwrap();
    let shown = b.doc.feature_shown(b.sketch);
    assert!(b.doc.memory_cache_bytes() > 0);
    assert_eq!(bodies(&b.doc).len(), 1);
    let before = copied(&b.doc);
    assert_eq!(bodies(&before).len(), 1);

    let (results, bytes) = b.doc.keep_for_copies();
    // Its features' results and the cached ones are gone.
    assert!(results >= 2, "{results} results dropped");
    assert!(bytes > 0);
    assert_eq!(b.doc.memory_cache_bytes(), 0);
    assert!(bodies(&b.doc).is_empty());
    // What the copies and the import read of it stays.
    assert_eq!(b.doc.placement(inner), Some(placed));
    assert_eq!(b.doc.feature_shown(b.sketch), shown);
    assert!(
        b.doc
            .assembly()
            .children(ComponentUid::ROOT)
            .any(|o| o.uid == inner)
    );

    // A copy made from it now is the copy made before.
    let after = copied(&b.doc);
    assert_eq!(bodies(&after), bodies(&before));
    assert_eq!(
        after.assembly().occurrences.len(),
        before.assembly().occurrences.len()
    );
}
