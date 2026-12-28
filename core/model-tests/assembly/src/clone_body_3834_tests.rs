// SPDX-License-Identifier: MIT
//! Clone Body (mitcad#3834, GitHub mitcad/Mitcad#1330) on the mock kernel:
//! a body's copy at the timeline marker becomes a component of its own
//! inside the body's component, in one undo step; the steps before the
//! copy change both bodies, a later step on either changes that one only;
//! the design file keeps it; and each body's own timeline (the
//! `body_timeline` query, Show in Timeline Only on a body) lists the
//! shared steps through the copy and the steps of its own branch.

use mitcad_model_commands::prelude::*;
use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::features::SketchPlane;
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{block, def, extrude, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::transform::Transform;
use mitcad_model_api::DocumentApi;

fn query(doc: &Document<MockKernel>, query: Value) -> Value {
    serde_json::from_str(&doc.query(&query.to_string()).unwrap()).unwrap()
}

fn command(doc: &mut Document<MockKernel>, command: Value) -> Value {
    let text = command.to_string();
    match doc.command(&text) {
        Ok(answer) => serde_json::from_str(&answer).unwrap(),
        Err(e) => panic!("{text}: {e}"),
    }
}

fn text(value: &Value) -> String {
    value.as_str().unwrap_or_default().to_owned()
}

fn bounds(doc: &Document<MockKernel>, body: BodyUid) -> ([f64; 3], [f64; 3]) {
    let b = doc.body_shape(body).unwrap().bounds.unwrap();
    (b.min, b.max)
}

fn assert_bounds(doc: &Document<MockKernel>, body: BodyUid, min: [f64; 3], max: [f64; 3]) {
    let (lo, hi) = bounds(doc, body);
    let near = |a: [f64; 3], e: [f64; 3]| (0..3).all(|i| (a[i] - e[i]).abs() < 1e-9);
    assert!(
        near(lo, min) && near(hi, max),
        "{body}: {lo:?} .. {hi:?}, expected {min:?} .. {max:?}"
    );
}

/// A move of `body` along the model axes, in `component`.
fn shift(
    doc: &mut Document<MockKernel>,
    body: BodyUid,
    [x, y, z]: [f64; 3],
    component: ComponentUid,
) -> FeatureUid {
    let uid = doc
        .add_feature_to(
            &def(json!({"type": "move", "bodies": [body],
                        "transform": {"type": "translate_xyz", "x": x, "y": y, "z": z}})),
            None,
            Some(component),
        )
        .unwrap()
        .uid;
    assert!(
        doc.status(uid).is_some_and(|s| s.is_ok()),
        "{:?}",
        doc.status(uid)
    );
    uid
}

/// Edits a move made by [`shift`].
fn reshift(doc: &mut Document<MockKernel>, uid: FeatureUid, body: BodyUid, [x, y, z]: [f64; 3]) {
    doc.edit_feature(
        uid,
        &def(json!({"type": "move", "bodies": [body],
                    "transform": {"type": "translate_xyz", "x": x, "y": y, "z": z}})),
    )
    .unwrap();
}

/// The steps of a body's own timeline, by feature uid.
fn steps(doc: &Document<MockKernel>, body: BodyUid) -> (Vec<String>, String) {
    let answer = query(doc, json!({"query": "body_timeline", "body": body}));
    let features = answer["features"]
        .as_array()
        .unwrap()
        .iter()
        .map(text)
        .collect();
    (features, text(&answer["component"]))
}

fn uids(list: &[FeatureUid]) -> Vec<String> {
    list.iter().map(ToString::to_string).collect()
}

#[test]
fn a_clone_at_the_end_follows_the_steps_before_it_and_branches_apart() {
    let mut b = block();
    let a = b.body;
    // A step on Body A before the clone.
    let first = shift(&mut b.doc, a, [10.0, 0.0, 0.0], ComponentUid::ROOT);
    assert_bounds(&b.doc, a, [10.0, 0.0, 0.0], [70.0, 40.0, 20.0]);
    let depth = b.doc.undo_depth();

    let made = command(&mut b.doc, json!({"cmd": "clone_body", "body": a}));
    // One undo step for the copy and its component.
    assert_eq!(b.doc.undo_depth(), depth + 1);
    assert_eq!(b.doc.undo_label(), Some("Clone Body1"));
    let copy: FeatureUid = text(&made["feature"]).parse().unwrap();
    let clone: BodyUid = text(&made["body"]).parse().unwrap();
    let from: FeatureUid = text(&made["component_feature"]).parse().unwrap();
    let component: ComponentUid = text(&made["component"]).parse().unwrap();
    let occurrence: OccurrenceUid = text(&made["occurrence"]).parse().unwrap();
    assert_eq!(clone, BodyUid::new(copy, 0));
    assert_eq!(b.doc.feature(copy).unwrap().def.type_name(), "move");
    assert_eq!(
        b.doc.feature(from).unwrap().def.type_name(),
        "component_from_bodies"
    );
    // Both steps in the source's component, the clone in a new component
    // inside it, placed where the source is, named after the new body.
    assert_eq!(b.doc.feature(copy).unwrap().component, ComponentUid::ROOT);
    assert_eq!(b.doc.feature(from).unwrap().component, ComponentUid::ROOT);
    assert_eq!(b.doc.body_component(clone), Some(component));
    assert_eq!(b.doc.body_component(a), Some(ComponentUid::ROOT));
    let placed = b.doc.assembly().occurrence(occurrence).unwrap();
    assert_eq!(placed.parent, ComponentUid::ROOT);
    assert_eq!(placed.component, component);
    assert!(!placed.grounded);
    assert_eq!(text(&made["name"]), b.doc.body_name(clone));
    assert_eq!(b.doc.assembly().name(component), b.doc.body_name(clone));
    assert_bounds(&b.doc, clone, [10.0, 0.0, 0.0], [70.0, 40.0, 20.0]);

    // A later step on either body changes that one only.
    let on_a = shift(&mut b.doc, a, [0.0, 0.0, 50.0], ComponentUid::ROOT);
    let on_b = shift(&mut b.doc, clone, [0.0, 100.0, 0.0], component);
    assert_bounds(&b.doc, a, [10.0, 0.0, 50.0], [70.0, 40.0, 70.0]);
    assert_bounds(&b.doc, clone, [10.0, 100.0, 0.0], [70.0, 140.0, 20.0]);

    // Edits of the steps before the copy change both.
    b.doc
        .edit_feature(
            b.extrude,
            &extrude(b.sketch, &[&b.region], 30.0, "new_body", &[]),
        )
        .unwrap();
    reshift(&mut b.doc, first, a, [20.0, 0.0, 0.0]);
    assert_bounds(&b.doc, a, [20.0, 0.0, 50.0], [80.0, 40.0, 80.0]);
    assert_bounds(&b.doc, clone, [20.0, 100.0, 0.0], [80.0, 140.0, 30.0]);
    // And a later step's edit still only its own body.
    reshift(&mut b.doc, on_b, clone, [0.0, 200.0, 0.0]);
    assert_bounds(&b.doc, a, [20.0, 0.0, 50.0], [80.0, 40.0, 80.0]);
    assert_bounds(&b.doc, clone, [20.0, 200.0, 0.0], [80.0, 240.0, 30.0]);

    // Each body's own timeline: the shared steps through the copy, then
    // its own branch; Body B's with the step that made its component.
    let (of_a, a_component) = steps(&b.doc, a);
    assert_eq!(of_a, uids(&[b.sketch, b.extrude, first, copy, on_a]));
    assert_eq!(a_component, ComponentUid::ROOT.to_string());
    let (of_b, b_component) = steps(&b.doc, clone);
    assert_eq!(of_b, uids(&[b.sketch, b.extrude, first, copy, from, on_b]));
    assert_eq!(b_component, component.to_string());

    // The design file keeps the copy, its component and its occurrence.
    let saved = b.doc.to_json();
    // (Loading evaluates nothing; the recompute builds the bodies.)
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    loaded.recompute();
    assert_eq!(loaded.body_component(clone), Some(component));
    assert_eq!(
        loaded
            .assembly()
            .occurrence(occurrence)
            .map(|o| o.component),
        Some(component)
    );
    assert_eq!(loaded.feature(copy).unwrap().def.type_name(), "move");
    assert_eq!(bounds(&loaded, a), bounds(&b.doc, a));
    assert_eq!(bounds(&loaded, clone), bounds(&b.doc, clone));
    assert_eq!(steps(&loaded, clone).0, of_b);
}

/// A 10 x 10 x 5 block in the active component.
fn small_block(doc: &mut Document<MockKernel>) -> (FeatureUid, FeatureUid, BodyUid) {
    let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
    let region = doc
        .add_rectangle(sketch, [0.0, 0.0], &num(10.0), &num(10.0))
        .unwrap()
        .region;
    let uid = doc
        .add_feature(&extrude(sketch, &[&region], 5.0, "new_body", &[]), None)
        .unwrap()
        .uid;
    (sketch, uid, BodyUid::new(uid, 0))
}

#[test]
fn a_clone_inside_the_timeline_of_a_nested_component_undoes_at_once() {
    let mut doc = Document::new(MockKernel::default());
    let (part, _) = doc
        .create_component(Some("Part"), Transform::IDENTITY, true)
        .unwrap();
    let (sketch, made, a) = small_block(&mut doc);
    let first = shift(&mut doc, a, [10.0, 0.0, 0.0], part);
    let second = shift(&mut doc, a, [0.0, 10.0, 0.0], part);
    let count = doc.features().count();
    // The split after the first move: the marker rolled back before the
    // second.
    let split = doc.features().position(|f| f.uid == second).unwrap();
    doc.set_marker(split).unwrap();
    let depth = doc.undo_depth();
    let cloned = doc.clone_body(a).unwrap();
    assert_eq!(doc.undo_depth(), depth + 1);
    let clone = cloned.body;
    // The copy and its component step at the marker, before the second
    // move; the new component inside the active one.
    let order: Vec<FeatureUid> = doc.features().map(|f| f.uid).collect();
    assert_eq!(order[split], cloned.copy.uid);
    assert_eq!(order[split + 1], cloned.component_feature.uid);
    assert_eq!(order[split + 2], second);
    assert_eq!(doc.feature(cloned.copy.uid).unwrap().component, part);
    let occurrence = cloned.occurrence.unwrap();
    assert_eq!(doc.assembly().occurrence(occurrence).unwrap().parent, part);
    doc.set_marker(doc.features().count()).unwrap();
    assert_bounds(&doc, a, [10.0, 10.0, 0.0], [20.0, 20.0, 5.0]);
    assert_bounds(&doc, clone, [10.0, 0.0, 0.0], [20.0, 10.0, 5.0]);

    // An edit before the split changes both; the second move stays Body
    // A's.
    reshift(&mut doc, first, a, [30.0, 0.0, 0.0]);
    assert_bounds(&doc, a, [30.0, 10.0, 0.0], [40.0, 20.0, 5.0]);
    assert_bounds(&doc, clone, [30.0, 0.0, 0.0], [40.0, 10.0, 5.0]);

    let (of_a, _) = steps(&doc, a);
    assert_eq!(of_a, uids(&[sketch, made, first, cloned.copy.uid, second]));
    let (of_b, in_component) = steps(&doc, clone);
    assert_eq!(
        of_b,
        uids(&[
            sketch,
            made,
            first,
            cloned.copy.uid,
            cloned.component_feature.uid
        ])
    );
    assert_eq!(in_component, cloned.component.to_string());

    // Undo takes the clone back at once (the edit and the marker's move
    // first), redo brings it.
    doc.undo();
    doc.undo();
    assert_eq!(doc.features().count(), count + 2);
    assert_eq!(doc.undo_label(), Some("Clone Body1"));
    doc.undo();
    assert_eq!(doc.features().count(), count);
    assert!(doc.assembly().component(cloned.component).is_none());
    doc.redo();
    assert_eq!(doc.features().count(), count + 2);
    assert_eq!(doc.body_component(clone), Some(cloned.component));
}

#[test]
fn a_body_that_is_not_there_is_refused_in_words() {
    let mut b = block();
    let depth = b.doc.undo_depth();
    let missing = BodyUid::new(b.extrude, 7);
    let error = b.doc.clone_body(missing).unwrap_err().to_string();
    assert!(error.contains("does not exist"), "{error}");
    assert_eq!(b.doc.undo_depth(), depth);
    let error = b
        .doc
        .query(&json!({"query": "body_timeline", "body": "F99.b0"}).to_string())
        .unwrap_err()
        .to_string();
    assert!(error.contains("body F99.b0 does not exist"), "{error}");
}
