// SPDX-License-Identifier: MIT
//! The other evaluators of a saved explicit cut scope read only what it
//! names, as an Extrude or Revolve cut does (mitcad#4766, a follow-up of
//! mitcad#4588): a Combine cut across the components of an assembly
//! (`scoped_cut`), a Pocket Insert, and a Mirror or a pattern that repeats
//! an owner-only cut. Each keeps its result when an occurrence it does not
//! name moves, and is evaluated again when a body it cuts or its tool
//! changes; the Combine also when an included part moves against the cut.

use serde_json::{Value, json};

use mitcad_model::features::{FeatureDef, SketchPlane, ValueInput};
use mitcad_model::ids::{BodyUid, ComponentUid, FeatureUid, OccurrenceUid};
use mitcad_model::test_support::{def, num};
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus, Transform};

use crate::pocket_insert_3672_tests::{block_def, sample};

/// Places `occurrence` at `at` in its parent, as a drag leaves it, and
/// whether each of `features` was evaluated again for it.
fn moved(
    doc: &mut Document<MockKernel>,
    occurrence: OccurrenceUid,
    at: [f64; 3],
    features: &[FeatureUid],
) -> Vec<bool> {
    doc.set_occurrence_transform(occurrence, Transform::translation(at), false)
        .unwrap();
    let evaluated = doc.stats().evaluated;
    features.iter().map(|f| evaluated.contains(f)).collect()
}

fn evaluated(doc: &Document<MockKernel>, feature: FeatureUid) -> bool {
    doc.stats().evaluated.contains(&feature)
}

fn history(doc: &Document<MockKernel>, body: BodyUid) -> String {
    doc.body_shape(body).unwrap().history.clone()
}

fn add(doc: &mut Document<MockKernel>, value: &FeatureDef<ValueInput>) -> FeatureUid {
    doc.add_feature(value, None).unwrap().uid
}

// Combine (`scoped_cut`).

/// A box of `length` × 10 × `height` at x = `x` in the active component.
fn box_def(x: f64, length: f64, height: f64) -> FeatureDef<ValueInput> {
    def(
        json!({"type": "box", "plane": "xy", "corner": [x, 0], "length": length,
               "width": 10, "height": height, "operation": "new_body"}),
    )
}

/// The root's tool: a box over x and y in [3, 3 + `size`], 10 high.
fn tool_def(size: f64) -> FeatureDef<ValueInput> {
    def(
        json!({"type": "box", "plane": "xy", "corner": [3, 3], "length": size,
               "width": size, "height": 10, "operation": "new_body"}),
    )
}

#[test]
fn an_explicit_combine_cut_is_reused_when_a_part_it_does_not_name_moves() {
    let kernel = MockKernel::default();
    kernel.cuts_by_bounds.set(true);
    let mut doc = Document::new(kernel);
    // A bracket the scope includes, at x = 12: the tool reaches it.
    let (bracket, bracket_at) = doc
        .create_component(
            Some("Bracket"),
            Transform::translation([12.0, 0.0, 0.0]),
            true,
        )
        .unwrap();
    let bracket_box = add(&mut doc, &box_def(0.0, 10.0, 5.0));
    let bracket_body = BodyUid::new(bracket_box, 0);
    // A spare part the scope leaves out, which the tool reaches too.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, spare_at) = doc
        .create_component(
            Some("Spare"),
            Transform::translation([0.0, 12.0, 0.0]),
            true,
        )
        .unwrap();
    let spare_body = BodyUid::new(add(&mut doc, &box_def(0.0, 10.0, 5.0)), 0);
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let tool = add(&mut doc, &tool_def(14.0));
    let uid = add(
        &mut doc,
        &def(
            json!({"type": "combine", "tools": [BodyUid::new(tool, 0)], "operation": "cut",
            "cut_scope": {"context": {"component": "C0", "occurrence": ""},
                "targets": {"type": "explicit", "included": [
                    {"component": bracket, "occurrence": bracket_at.to_string()}]}}}),
        ),
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(history(&doc, bracket_body).starts_with("cut("));
    let spare = history(&doc, spare_body);
    assert!(!spare.starts_with("cut("));
    doc.recompute();
    let cut = history(&doc, bracket_body);

    // The spare part moves, through the tool and away: the cut is reused.
    assert_eq!(moved(&mut doc, spare_at, [5.0, 5.0, 0.0], &[uid]), [false]);
    assert_eq!(
        moved(&mut doc, spare_at, [200.0, 0.0, 0.0], &[uid]),
        [false]
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(history(&doc, bracket_body), cut);
    assert_eq!(history(&doc, spare_body), spare);

    // The bracket moves against the root, whose tool cuts it: made again.
    assert_eq!(
        moved(&mut doc, bracket_at, [13.0, 0.0, 0.0], &[uid]),
        [true]
    );
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // The bracket's body changes: made again.
    doc.edit_feature(bracket_box, &box_def(0.0, 10.0, 6.0))
        .unwrap();
    assert!(evaluated(&doc, uid), "the included body changed");
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // The tool changes: made again.
    doc.edit_feature(tool, &tool_def(15.0)).unwrap();
    assert!(evaluated(&doc, uid), "the tool changed");
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(history(&doc, bracket_body).starts_with("cut("));
    assert_eq!(history(&doc, spare_body), spare);
}

// Pocket Insert (its scope names the target's occurrence and body).

#[test]
fn a_pocket_insert_is_reused_when_a_part_it_does_not_name_moves() {
    let (mut doc, input, target, part, part_at) = sample();
    // Another part of the assembly, before the insertion.
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let (_, other_at) = doc
        .create_component(
            Some("Other"),
            Transform::translation([0.0, 60.0, 0.0]),
            true,
        )
        .unwrap();
    add(&mut doc, &block_def([0.0, 0.0], 6.0, 3.0));
    doc.activate_component(ComponentUid::ROOT).unwrap();
    let uid = add(&mut doc, &def(input));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    doc.recompute();
    let pocket = history(&doc, target);
    let seated = doc.placement(part_at);

    // The other part moves, onto the target and away: reused.
    assert_eq!(moved(&mut doc, other_at, [40.0, 0.0, 0.0], &[uid]), [false]);
    assert_eq!(moved(&mut doc, other_at, [0.0, 90.0, 0.0], &[uid]), [false]);
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert_eq!(history(&doc, target), pocket);
    assert_eq!(doc.placement(part_at), seated);

    // The target's body changes (wider about the same axis): made again.
    doc.edit_feature(target.feature, &block_def([5.0, 5.0], 12.0, 5.0))
        .unwrap();
    assert!(evaluated(&doc, uid), "the target body changed");
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    // The part, the pocket's tool, changes: made again.
    doc.edit_feature(part.feature, &block_def([0.0, 0.0], 5.0, 2.0))
        .unwrap();
    assert!(evaluated(&doc, uid), "the part changed");
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!(history(&doc, target).contains("insertion_prism("));
}

// Mirror and patterns of an owner-only cut (`local_replay_bodies`,
// `copy_reach`).

/// An owner-only cut of Part (C1 at O1): a circle of 10 at (15, 25) on XY,
/// `depth` into Part's box.
fn owner_only_cut(sketch: FeatureUid, region: &Value, depth: f64) -> FeatureDef<ValueInput> {
    def(
        json!({"type": "extrude", "profiles": [{"sketch": sketch, "region": region}],
        "extent": {"type": "distance", "distance": depth}, "operation": "cut",
        "cut_scope": {"context": {"component": "C1", "occurrence": "O1"},
            "targets": {"type": "explicit",
                "included": [{"component": "C1", "occurrence": "O1"}]}}}),
    )
}

/// Part's box: 50 × 50 × `height` at its origin.
fn part_box(height: f64) -> FeatureDef<ValueInput> {
    def(
        json!({"type": "box", "plane": "xy", "length": 50, "width": 50, "height": height,
               "operation": "new_body"}),
    )
}

#[test]
fn a_mirror_or_pattern_of_an_owner_only_cut_is_reused_when_another_part_moves() {
    for repeat in ["adjust", "identical", "pattern"] {
        let mut doc = Document::new(MockKernel::default());
        let (part, part_at) = doc
            .create_component(
                Some("Part"),
                Transform::translation([100.0, 0.0, 0.0]),
                true,
            )
            .unwrap();
        assert_eq!((part, part_at), (ComponentUid(1), OccurrenceUid(1)));
        let part_feature = add(&mut doc, &part_box(20.0));
        let body = BodyUid::new(part_feature, 0);
        // Another part, placed beside Part before its cut.
        doc.activate_component(ComponentUid::ROOT).unwrap();
        let (_, other_at) = doc
            .create_component(
                Some("Other"),
                Transform::translation([300.0, 0.0, 0.0]),
                true,
            )
            .unwrap();
        let other = BodyUid::new(add(&mut doc, &part_box(20.0)), 0);
        doc.activate_component(part).unwrap();
        let sketch = doc.add_sketch(SketchPlane::Xy).unwrap().uid;
        let region = doc
            .add_circle(sketch, [15.0, 25.0], &num(10.0))
            .unwrap()
            .region;
        let region = serde_json::to_value(region).unwrap();
        let cut = add(&mut doc, &owner_only_cut(sketch, &region, 6.0));
        let definition = match repeat {
            "pattern" => json!({"type": "rectangular_pattern",
                "objects": {"type": "features", "features": [cut]},
                "direction1": {"axis": {"type": "origin", "axis": "x"}, "quantity": 2,
                               "distance": 20},
                "distance_type": "spacing"}),
            compute => json!({"type": "mirror",
                "objects": {"type": "features", "features": [cut]},
                "plane": {"type": "fixed", "origin": [25, 0, 0], "normal": [1, 0, 0]},
                "compute": compute}),
        };
        let repeated = add(&mut doc, &def(definition));
        assert_eq!(doc.status(cut), Some(&FeatureStatus::Ok), "{repeat}");
        assert_eq!(doc.status(repeated), Some(&FeatureStatus::Ok), "{repeat}");
        assert!(history(&doc, body).starts_with("cut(cut("), "{repeat}");
        let untouched = history(&doc, other);
        doc.recompute();
        let repeated_cut = history(&doc, body);

        // The other part moves, onto Part and away: both are reused.
        for at in [[100.0, 0.0, 0.0], [300.0, 80.0, 0.0]] {
            assert_eq!(
                moved(&mut doc, other_at, at, &[cut, repeated]),
                [false, false],
                "{repeat}: Other moved to {at:?}"
            );
        }
        // Part moves with its bodies: the same cut, the same copies.
        assert_eq!(
            moved(&mut doc, part_at, [0.0, 100.0, 0.0], &[cut, repeated]),
            [false, false],
            "{repeat}: Part moved"
        );
        assert_eq!(doc.status(repeated), Some(&FeatureStatus::Ok), "{repeat}");
        assert_eq!(history(&doc, body), repeated_cut, "{repeat}");
        assert_eq!(history(&doc, other), untouched, "{repeat}");

        // Part's body changes: the cut and its copies are made again.
        doc.edit_feature(part_feature, &part_box(22.0)).unwrap();
        assert!(evaluated(&doc, cut), "{repeat}: the body changed");
        assert!(evaluated(&doc, repeated), "{repeat}: the body changed");
        assert_eq!(doc.status(repeated), Some(&FeatureStatus::Ok), "{repeat}");
        // The cut's tool changes: its copies are made again.
        doc.edit_feature(cut, &owner_only_cut(sketch, &region, 8.0))
            .unwrap();
        assert!(evaluated(&doc, repeated), "{repeat}: the tool changed");
        assert_eq!(doc.status(repeated), Some(&FeatureStatus::Ok), "{repeat}");
        assert!(history(&doc, body).starts_with("cut(cut("), "{repeat}");
        assert_eq!(history(&doc, other), untouched, "{repeat}");
    }
}
