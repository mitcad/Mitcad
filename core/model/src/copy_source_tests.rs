// SPDX-License-Identifier: MIT
//! A design kept only for its copies (mitcad#5976,
//! `Document::keep_for_copies`), with the mock kernel: the `.f3d` import of
//! an assembly keeps each document it refers to until the design's copies
//! of it are made. What the copies and the import read of it stays and a
//! copy made from it is the same, whether it takes the document's results
//! (mitcad#6081) or, once those are dropped too, evaluates every feature
//! again: the same features, names, bodies and versions.

use serde_json::json;

use crate::features::SketchPlane;
use crate::ids::{BodyUid, ComponentUid, FeatureUid};
use crate::properties::{PropertyOwner, Source};
use crate::test_support::{block, def, extrude, num, top_edge};
use crate::testing::MockKernel;
use crate::transform::Transform;
use crate::{ComponentCopy, Document};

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

    let (results, bytes) = b.doc.keep_for_copies(false);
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

/// [`copied`] with what was copied, into a design with eight sketches of its
/// own, whose join tolerance is `tolerance`: the copy's features begin at F9,
/// so that none has its source's id and their ids sort otherwise as texts.
fn copied_with(
    source: &Document<MockKernel>,
    tolerance: Option<f64>,
) -> (Document<MockKernel>, ComponentCopy) {
    let mut doc = Document::new(MockKernel::default());
    doc.set_join_tolerance(tolerance).unwrap();
    copied_into(source, doc)
}

/// [`copied_with`], into `doc`.
fn copied_into(
    source: &Document<MockKernel>,
    mut doc: Document<MockKernel>,
) -> (Document<MockKernel>, ComponentCopy) {
    for _ in 0..8 {
        doc.add_sketch(SketchPlane::Xy).unwrap();
    }
    let (into, _) = doc
        .add_component(Some("Holder"), ComponentUid::ROOT, Transform::IDENTITY)
        .unwrap();
    let copy = doc
        .fill_component_copy(source, into, Some("Block"))
        .unwrap();
    (doc, copy)
}

/// The types of the features the last recompute evaluated.
fn evaluated(doc: &Document<MockKernel>) -> Vec<&'static str> {
    doc.stats()
        .evaluated
        .iter()
        .map(|uid| doc.feature(*uid).unwrap().def.type_name())
        .collect()
}

/// Everything a design's bodies are: ids, versions and shapes.
fn versions(doc: &Document<MockKernel>) -> Vec<(BodyUid, u128, crate::testing::MockShape)> {
    doc.last_result()
        .bodies
        .iter()
        .map(|(uid, body)| (*uid, body.version, body.value.clone()))
        .collect()
}

#[test]
fn a_copy_takes_the_results_of_the_design_it_copies() {
    // A block, a boss joined to it and a rounded edge (F1 to F5).
    let mut b = block();
    b.join_boss();
    let edge = top_edge(b.extrude, 1, &b.region, 0);
    let fillet = b.fillet(&[&edge], 2.0);
    assert!(b.status(fillet).is_ok(), "{:?}", b.status(fillet));
    for kept in [false, true] {
        if kept {
            // The results stay for the copies, the rest goes.
            b.doc.keep_for_copies(true);
            assert!(bodies(&b.doc).is_empty());
            assert_eq!(b.doc.kept_for_copies(), 5);
            assert_eq!(b.doc.memory_cache_bytes(), 0);
        }
        let (taking, copy) = copied_with(&b.doc, None);
        assert_eq!(copy.results.taken, 3, "{:?}", copy.results);
        assert!(copy.results.apart.is_empty(), "{:?}", copy.results);
        assert_eq!(evaluated(&taking), ["sketch", "sketch"]);
        let copied_fillet: FeatureUid = copy.features[&fillet];
        assert_ne!(copied_fillet, fillet);
        assert!(taking.status(copied_fillet).unwrap().is_ok());

        // The same design as one that evaluates every feature: a copy of
        // the design without its results.
        let mut without = block();
        without.join_boss();
        without.fillet(&[&edge], 2.0);
        without.doc.keep_for_copies(false);
        let (evaluating, copy) = copied_with(&without.doc, None);
        assert_eq!(copy.results.taken, 0);
        assert_eq!(evaluated(&evaluating).len(), 5);
        assert_eq!(versions(&taking).len(), 1);
        assert_eq!(versions(&taking), versions(&evaluating));
    }
    // Dropped for want of memory: evaluated again.
    b.doc.release_results_for_copies();
    let (doc, copy) = copied_with(&b.doc, None);
    assert_eq!(copy.results.taken, 0);
    assert_eq!(evaluated(&doc).len(), 5);
}

#[test]
fn a_feature_whose_inputs_differ_is_evaluated_and_those_after_it_too() {
    // The print-bridged hole reads the design's layer height, which the
    // design it is copied into has at another value: the block and the boss
    // are taken, the hole and the cut after it are evaluated, and what
    // differs is said.
    let mut b = block();
    let (_, _, join) = b.join_boss();
    let hole = def(json!({"type": "hole",
        "placement": {"type": "plane", "plane": {"origin": [0, 0, 0], "normal": [0, 0, -1]},
                      "points": [[30, 20, 0]]},
        "diameter": 3.4, "kind": {"type": "counterbore", "diameter": 6.5, "depth": 3.4},
        "extent": {"type": "through_all"}, "print_bridging": "sacrificial"}));
    let hole = b.doc.add_feature(&hole, None).unwrap().uid;
    assert!(b.status(hole).is_ok(), "{:?}", b.status(hole));
    let cut = b.circle_extrude("cut", &[b.body]);
    let mut other = Document::new(MockKernel::default());
    other
        .set_property(
            PropertyOwner::Component(ComponentUid::ROOT),
            "Print Process",
            "layer_height",
            None,
            Some(&json!(0.12)),
            None,
            Source::User,
            None,
        )
        .unwrap();
    let (doc, copy) = copied_into(&b.doc, other);
    assert_eq!(copy.results.taken, 2, "{:?}", copy.results);
    assert_eq!(
        copy.results.apart,
        [(
            copy.features[&hole],
            "a setting of the design differs".to_owned()
        )]
    );
    let evaluated = doc.stats().evaluated;
    for uid in [hole, cut] {
        assert!(evaluated.contains(&copy.features[&uid]), "{evaluated:?}");
    }
    for uid in [b.extrude, join] {
        assert!(!evaluated.contains(&copy.features[&uid]), "{evaluated:?}");
    }
    assert!(doc.stats().error.is_none(), "{:?}", doc.stats().error);
}

#[test]
fn a_copy_takes_the_results_made_with_another_join_tolerance() {
    // The copy keeps the join tolerance of its source (mitcad#7119), here
    // none, where the design it is copied into has one, and the other way
    // round: no input differs, and nothing is joined again.
    for (from, to) in [(None, Some(0.05)), (Some(0.01), None)] {
        let mut b = block();
        b.doc.set_join_tolerance(from).unwrap();
        b.join_boss();
        b.circle_extrude("cut", &[b.body]);
        let (doc, copy) = copied_with(&b.doc, to);
        assert_eq!(copy.results.taken, 3, "{:?}", copy.results);
        assert!(copy.results.apart.is_empty(), "{:?}", copy.results);
        let holder = doc.feature(copy.features[&b.extrude]).unwrap().component;
        assert_eq!(doc.component_join_tolerance(holder), from);
        assert_eq!(doc.join_tolerance(), to);
        assert_eq!(doc.kernel().count("join_within"), 0);

        // The same as an evaluation of the copy gives.
        b.doc.keep_for_copies(false);
        let (evaluating, again) = copied_with(&b.doc, to);
        assert_eq!(again.results.taken, 0);
        assert_eq!(versions(&doc), versions(&evaluating));
    }
}

#[test]
fn a_copy_edited_later_evaluates_what_the_edit_changes() {
    // The results taken are the copy's own: an extrusion added to the copy
    // goes on from them, and nothing before it is evaluated.
    let mut b = block();
    b.join_boss();
    let (mut doc, copy) = copied_with(&b.doc, None);
    let holder = doc.feature(copy.features[&b.extrude]).unwrap().component;
    doc.activate_component(holder).unwrap();
    let body = BodyUid::new(copy.features[&b.extrude], 0);
    let cut = extrude(copy.features[&b.sketch], &[&b.region], 5.0, "cut", &[body]);
    let added = doc.add_feature(&cut, None).unwrap().uid;
    assert_eq!(doc.stats().evaluated, [added]);
    assert!(doc.status(added).unwrap().is_ok());
}

#[test]
fn a_copy_takes_an_extrusion_whose_sketch_changed_elsewhere() {
    // An extrusion reads the regions it takes of its sketch (mitcad#6080): a
    // rectangle drawn apart from them leaves it with the result it has, made
    // of an earlier version of the sketch, and the copy takes that one.
    let changed = || {
        let mut b = block();
        b.doc
            .add_rectangle(b.sketch, [500.0, 500.0], &num(5.0), &num(5.0))
            .unwrap();
        assert_eq!(b.evaluated(), [b.sketch]);
        b
    };
    let b = changed();
    let (mut taking, copy) = copied_with(&b.doc, None);
    assert_eq!(copy.results.taken, 1, "{:?}", copy.results);
    assert!(copy.results.apart.is_empty(), "{:?}", copy.results);
    assert_eq!(evaluated(&taking), ["sketch"]);

    // The same as an evaluation of the copy gives.
    let mut without = changed();
    without.doc.keep_for_copies(false);
    let (evaluating, again) = copied_with(&without.doc, None);
    assert_eq!(again.results.taken, 0);
    assert_eq!(versions(&taking).len(), 1);
    assert_eq!(versions(&taking), versions(&evaluating));

    // A change of the region itself evaluates the copy's extrusion.
    let width = b.doc.parameters().find("d1").unwrap();
    let width = taking.parameters().name(copy.parameters[&width]);
    taking.set_parameter(&width, 80.0).unwrap();
    assert_eq!(evaluated(&taking), ["sketch", "extrude"]);
}
