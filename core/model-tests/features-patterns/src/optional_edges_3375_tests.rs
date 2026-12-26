// SPDX-License-Identifier: MIT
//! A fillet set's edges rounded only where the body has them (mitcad#3375,
//! `optional_edges`), with the mock kernel: left out without a word on the
//! fillet's own body, rounded on a pattern's copies that have them, kept
//! through an edit that does not list them. And the edges single copies of
//! a circular pattern leave as they are (`unrounded_edges`).

use mitcad_model::ids::FeatureUid;
use mitcad_model::test_support::{block, def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::topo::{EdgeName, FaceName};
use mitcad_model::transform::Instance;
use mitcad_model::{Document, FeatureDef, FeatureStatus};
use serde_json::{Value, json};

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value), None).unwrap().uid
}

fn status(doc: &Document<MockKernel>, uid: FeatureUid) -> FeatureStatus {
    doc.status(uid).cloned().expect("recomputed")
}

fn faces(doc: &Document<MockKernel>) -> Vec<FaceName> {
    doc.body_shape("F2.b0".parse().unwrap())
        .expect("the block")
        .faces
        .clone()
}

/// The set of a fillet of 0.5: `edges`, and `optional` where given.
fn fillet(edges: &[&EdgeName], optional: Option<&[&EdgeName]>) -> Value {
    let mut set = json!({"edges": edges, "size": {"type": "constant", "radius": 0.5}});
    if let Some(optional) = optional {
        set["optional_edges"] = json!(optional);
    }
    json!({"type": "fillet", "body": "F2.b0", "sets": [set]})
}

struct Hole {
    doc: Document<MockKernel>,
    cut: FeatureUid,
    /// The hole's rim at the cut's end and the one at its start, which a
    /// chamfer has taken away.
    rim: EdgeName,
    gone: EdgeName,
}

/// The block with a hole cut through it (F4), whose rim at the cut's start
/// a chamfer (F5) has taken away: the hole has its other rim only, a copy
/// of the hole without the chamfer has both.
fn chamfered_hole() -> Hole {
    let mut b = block();
    let sketch = b
        .doc
        .add_sketch(mitcad_model::features::SketchPlane::Xy)
        .unwrap()
        .uid;
    let region = b
        .doc
        .add_circle(sketch, [10.0, 10.0], &num(5.0))
        .unwrap()
        .region;
    let cut = add(
        &mut b.doc,
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
               "extent": {"type": "through_all"}, "operation": "cut"}),
    );
    let side: FaceName = format!("{cut}:side(c1)").parse().unwrap();
    let rim = EdgeName::new(side.clone(), FaceName::end(cut, region.clone()));
    let gone = EdgeName::new(side, FaceName::start(cut, region));
    let chamfer = add(
        &mut b.doc,
        json!({"type": "chamfer", "body": "F2.b0", "edges": [gone],
               "size": {"type": "equal_distance", "distance": 1}}),
    );
    assert_eq!(status(&b.doc, chamfer), FeatureStatus::Ok);
    Hole {
        doc: b.doc,
        cut,
        rim,
        gone,
    }
}

/// The optional edges of a fillet's sets, as its definition holds them.
fn optional(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<Vec<EdgeName>> {
    match &doc.feature(uid).expect("the fillet").def {
        FeatureDef::Fillet(fillet) => fillet.sets.iter().map(|s| s.optional().to_vec()).collect(),
        other => panic!("not a fillet: {other:?}"),
    }
}

#[test]
fn an_optional_edge_is_rounded_on_the_copies_that_have_it() {
    let Hole {
        mut doc,
        cut,
        rim,
        gone,
    } = chamfered_hole();
    // On the fillet's own body the edge is gone: left out, no warning.
    let round = add(&mut doc, fillet(&[&rim], Some(&[&gone])));
    assert_eq!(status(&doc, round), FeatureStatus::Ok);
    assert!(doc.warnings(round).is_empty(), "{:?}", doc.warnings(round));
    let names = faces(&doc);
    assert!(names.contains(&FaceName::fillet(round, rim.clone())));
    assert!(!names.contains(&FaceName::fillet(round, gone.clone())));

    // The copies of the hole have both rims, and both are rounded.
    let pattern = add(
        &mut doc,
        json!({"type": "rectangular_pattern",
               "objects": {"type": "features", "features": [cut, round]},
               "direction1": {"axis": "x", "quantity": 3, "distance": 15},
               "distance_type": "spacing"}),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    let names = faces(&doc);
    for k in 1..=2 {
        for edge in [&rim, &gone] {
            let [a, b] = edge
                .faces()
                .each_ref()
                .map(|f| Instance::new(pattern, k).face(f.clone()));
            let face = FaceName::fillet(pattern, EdgeName::new(a, b));
            assert!(names.contains(&face), "{face}: {names:?}");
        }
    }
}

#[test]
fn an_edge_the_fillet_names_and_the_body_lacks_still_fails() {
    // The same edge among the set's own edges is an error, as before.
    let Hole {
        mut doc, rim, gone, ..
    } = chamfered_hole();
    let round = add(&mut doc, fillet(&[&rim, &gone], None));
    assert!(
        matches!(status(&doc, round), FeatureStatus::Failed(_)),
        "{:?}",
        status(&doc, round)
    );
}

#[test]
fn optional_edges_stay_through_an_edit_that_does_not_list_them() {
    let Hole {
        mut doc, rim, gone, ..
    } = chamfered_hole();
    let round = add(&mut doc, fillet(&[&rim], Some(&[&gone])));
    assert_eq!(optional(&doc, round), [vec![gone.clone()]]);
    // Left out (as the panel does, which does not show them): kept.
    doc.edit_feature(round, &def(fillet(&[&rim], None)))
        .unwrap();
    assert_eq!(optional(&doc, round), [vec![gone.clone()]]);
    // Saved and read again.
    let text = doc.to_json();
    assert!(text.contains("optional_edges"), "{text}");
    // An empty list takes them away, and the fillet is written plainly.
    doc.edit_feature(round, &def(fillet(&[&rim], Some(&[]))))
        .unwrap();
    assert_eq!(optional(&doc, round), [Vec::<EdgeName>::new()]);
    assert!(!doc.to_json().contains("optional_edges"));
}

#[test]
fn an_edge_is_listed_once_as_optional_or_not() {
    let Hole { mut doc, rim, .. } = chamfered_hole();
    let error = doc
        .add_feature(&def(fillet(&[&rim], Some(&[&rim]))), None)
        .map(|_| ())
        .unwrap_err();
    assert!(
        error.to_string().contains("listed more than once"),
        "{error}"
    );
}

/// A circular pattern of `features` about Z, two copies 0.2 rad apart,
/// with `unrounded` where given.
fn turned(features: &[FeatureUid], unrounded: Option<Value>) -> Value {
    let mut value = json!({
        "type": "circular_pattern",
        "objects": {"type": "features", "features": features},
        "axis": {"type": "origin", "axis": "z"}, "quantity": 3, "angle": 0.4});
    if let Some(unrounded) = unrounded {
        value["unrounded_edges"] = unrounded;
    }
    value
}

/// Whether the copy `k` of `edge` by `pattern` is rounded in `names`.
fn copy_rounded(names: &[FaceName], pattern: FeatureUid, k: u32, edge: &EdgeName) -> bool {
    let [a, b] = edge
        .faces()
        .each_ref()
        .map(|f| Instance::new(pattern, k).face(f.clone()));
    names.contains(&FaceName::fillet(pattern, EdgeName::new(a, b)))
}

/// The elements whose edges a pattern leaves, as its definition holds them.
fn unrounded(doc: &Document<MockKernel>, uid: FeatureUid) -> Vec<(u32, Vec<EdgeName>)> {
    match &doc.feature(uid).expect("the pattern").def {
        FeatureDef::CircularPattern(pattern) => pattern
            .unrounded()
            .iter()
            .map(|c| (c.element, c.edges.clone()))
            .collect(),
        other => panic!("not a circular pattern: {other:?}"),
    }
}

#[test]
fn a_circular_patterns_copy_leaves_the_edges_it_lists() {
    let Hole {
        mut doc,
        cut,
        rim,
        gone,
    } = chamfered_hole();
    let round = add(&mut doc, fillet(&[&rim], Some(&[&gone])));
    let pattern = add(
        &mut doc,
        turned(
            &[cut, round],
            Some(json!([{"element": 1, "edges": [gone]}])),
        ),
    );
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    // The first copy keeps the edge and rounds its other one, the second
    // rounds both.
    let names = faces(&doc);
    assert!(copy_rounded(&names, pattern, 1, &rim), "{names:?}");
    assert!(!copy_rounded(&names, pattern, 1, &gone), "{names:?}");
    assert!(copy_rounded(&names, pattern, 2, &rim), "{names:?}");
    assert!(copy_rounded(&names, pattern, 2, &gone), "{names:?}");

    // Every edge of the first copy left: nothing rounded there, and no
    // warning, as asked.
    doc.edit_feature(
        pattern,
        &def(turned(
            &[cut, round],
            Some(json!([{"element": 1, "edges": [gone, rim]}])),
        )),
    )
    .unwrap();
    assert_eq!(status(&doc, pattern), FeatureStatus::Ok);
    assert!(
        doc.warnings(pattern).is_empty(),
        "{:?}",
        doc.warnings(pattern)
    );
    let names = faces(&doc);
    assert!(!copy_rounded(&names, pattern, 1, &rim), "{names:?}");
    assert!(copy_rounded(&names, pattern, 2, &rim), "{names:?}");
}

#[test]
fn the_edges_a_copy_leaves_stay_through_an_edit_that_does_not_list_them() {
    let Hole {
        mut doc, cut, rim, ..
    } = chamfered_hole();
    let round = add(&mut doc, fillet(&[&rim], None));
    let list = json!([{"element": 2, "edges": [rim]}]);
    let pattern = add(&mut doc, turned(&[cut, round], Some(list)));
    let kept = vec![(2, vec![rim.clone()])];
    assert_eq!(unrounded(&doc, pattern), kept);
    // Left out (as the panel does, which does not show them): kept.
    doc.edit_feature(pattern, &def(turned(&[cut, round], None)))
        .unwrap();
    assert_eq!(unrounded(&doc, pattern), kept);
    assert!(doc.to_json().contains("unrounded_edges"));
    // An empty list takes them away, and the pattern is written plainly.
    doc.edit_feature(pattern, &def(turned(&[cut, round], Some(json!([])))))
        .unwrap();
    assert!(unrounded(&doc, pattern).is_empty());
    assert!(!doc.to_json().contains("unrounded_edges"));
}

#[test]
fn edges_a_copy_cannot_leave_are_refused() {
    let Hole {
        mut doc, cut, rim, ..
    } = chamfered_hole();
    let round = add(&mut doc, fillet(&[&rim], None));
    let at = |element: u32| json!({"element": element, "edges": [rim]});
    let mut optimized = turned(&[cut, round], Some(json!([at(1)])));
    optimized["compute"] = json!("optimized");
    let mut body = turned(&[], Some(json!([at(1)])));
    body["objects"] = json!({"type": "bodies", "bodies": ["F2.b0"]});
    for (value, expected) in [
        (
            turned(&[cut, round], Some(json!([at(0)]))),
            "element 0 is the original",
        ),
        (
            turned(&[cut, round], Some(json!([at(1), at(1)]))),
            "element 1 is listed more than once",
        ),
        (optimized, "need the Adjust or Identical compute option"),
        (body, "apply to a pattern of features only"),
    ] {
        let error = doc
            .add_feature(&def(value), None)
            .map(|_| ())
            .unwrap_err()
            .to_string();
        assert!(error.contains(expected), "{error}");
    }
}
