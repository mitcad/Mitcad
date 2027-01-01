// SPDX-License-Identifier: MIT
//! A Sweep along connected curves of several sources picked directly, and a
//! Coil's setbacks (mitcad#8169), with the mock kernel.
//!
//! A path of a leg's sketch, a helix and another leg's sketch is the path a
//! Composite Curve of the same picks makes: the same curves in the same order
//! and direction, whichever pick comes between; it follows its sources. Picks
//! that branch or leave a gap are refused in the Composite Curve's words, and
//! where only Chain Selection makes them branch, the words say to turn it off.
//! No other path takes several sources.

use serde_json::{Value, json};

use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::test_support::def;
use mitcad_model::testing::MockKernel;
use mitcad_model::{Document, FeatureStatus};
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn add(doc: &mut Document<MockKernel>, value: Value) -> FeatureUid {
    doc.add_feature(&def(value.clone()), None)
        .unwrap_or_else(|e| panic!("{value}: {e}"))
        .uid
}

/// A 3D sketch on XY of the line c3 from `a` to `b`.
fn line(a: [f64; 3], b: [f64; 3]) -> Value {
    json!({"type": "spatial_sketch", "support": "xy",
           "points": [{"id": "p1", "at": a}, {"id": "p2", "at": b}],
           "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"}]})
}

fn pick(sketch: FeatureUid) -> Value {
    json!({"sketch": sketch, "curve": "c3"})
}

/// The curves the kernel swept along last.
fn swept(doc: &Document<MockKernel>) -> Vec<Curve3> {
    let paths = doc.kernel().swept_paths.borrow();
    let (_, path) = paths.last().expect("a sweep");
    path.iter().map(|piece| piece.curve.clone()).collect()
}

fn failure(doc: &Document<MockKernel>, uid: FeatureUid) -> String {
    match doc.status(uid) {
        Some(FeatureStatus::Failed(error)) => error.message.clone(),
        other => panic!("not refused: {other:?}"),
    }
}

/// A 1 mm circle about the origin on YZ, as a sweep's profiles.
fn profiles(doc: &mut Document<MockKernel>) -> Value {
    let made = command(doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    let sketch = made["uid"].clone();
    let made = command(
        doc,
        json!({"cmd": "sketch.add_circle", "sketch": sketch, "center": [0, 0], "diameter": 1}),
    );
    json!([{"sketch": sketch, "region": made["region"]}])
}

#[test]
fn a_sweep_joins_curves_of_several_sources_as_a_composite_curve_does() {
    let mut doc = Document::new(MockKernel::default());
    let profiles = profiles(&mut doc);
    let sweep = |path: Value| json!({"type": "sweep", "profiles": profiles, "path": path, "operation": "new_body"});
    // A leg along X to where a helix about Z starts, the helix of one turn,
    // and a leg on from its end.
    let first = add(&mut doc, line([0.0, 0.0, 0.0], [20.0, 0.0, 0.0]));
    let helix = add(
        &mut doc,
        json!({"type": "helix_curve", "axis": "z", "radius": 20, "pitch": 15, "revolutions": 1}),
    );
    let last = add(&mut doc, line([20.0, 0.0, 15.0], [60.0, 0.0, 15.0]));
    let coil = json!({"feature": helix});

    // Out of order: the first pick starts it.
    let picks = json!([pick(first), pick(last), coil]);
    let composite = add(
        &mut doc,
        json!({"type": "composite_curve", "curves": picks}),
    );
    let by_composite = add(&mut doc, sweep(json!({"feature": composite})));
    assert_eq!(doc.status(by_composite), Some(&FeatureStatus::Ok));
    let expected = swept(&doc);
    assert_eq!(expected.len(), 3);
    let direct = add(&mut doc, sweep(json!({"joined": picks})));
    assert_eq!(doc.status(direct), Some(&FeatureStatus::Ok));
    assert_eq!(swept(&doc), expected);

    // It follows its sources.
    doc.edit_feature(first, &def(line([5.0, 0.0, 0.0], [20.0, 0.0, 0.0])))
        .unwrap();
    assert_eq!(doc.status(direct), Some(&FeatureStatus::Ok));
    match &swept(&doc)[0] {
        Curve3::Line { start, .. } => assert_eq!(*start, [5.0, 0.0, 0.0]),
        other => panic!("not the leg: {other:?}"),
    }

    // Without the helix the legs do not meet; a third curve at a joint branches.
    let apart = add(
        &mut doc,
        sweep(json!({"joined": [pick(first), pick(last)]})),
    );
    assert!(
        failure(&doc, apart).contains("gap between them"),
        "{}",
        failure(&doc, apart)
    );
    let side = add(&mut doc, line([20.0, 0.0, 0.0], [20.0, 0.0, -9.0]));
    let branched = add(
        &mut doc,
        sweep(json!({"joined": [pick(first), coil, pick(side)]})),
    );
    assert!(
        failure(&doc, branched).contains("three or more of them meet"),
        "{}",
        failure(&doc, branched)
    );
    // A branch that only Chain Selection takes in.
    let forked = json!({"type": "spatial_sketch", "support": "xy",
        "points": [{"id": "p1", "at": [0, 0, 0]}, {"id": "p2", "at": [20, 0, 0]},
                   {"id": "p4", "at": [20, 0, -9]}],
        "curves": [{"id": "c3", "type": "line", "start": "p1", "end": "p2"},
                   {"id": "c5", "type": "line", "start": "p2", "end": "p4"}]});
    let forked = add(&mut doc, forked);
    let picked = json!([pick(forked), coil]);
    let alone = add(&mut doc, sweep(json!({"joined": picked})));
    assert_eq!(doc.status(alone), Some(&FeatureStatus::Ok));
    let chained = add(&mut doc, sweep(json!({"joined": picked, "chain": true})));
    assert!(
        failure(&doc, chained).contains("turn it off"),
        "{}",
        failure(&doc, chained)
    );

    // Only a Sweep's own path takes them.
    let pipe = json!({"type": "pipe", "path": {"joined": picks}, "section": "circular",
                      "size": 1, "operation": "new_body"});
    let refused = doc.add_feature(&def(pipe), None).map(|added| added.uid);
    let refused = refused.expect_err("a pipe takes one source").to_string();
    assert!(refused.contains("Composite Curve"), "{refused}");
}

/// The value after `word` in the kernel's last coil.
fn number_after(doc: &Document<MockKernel>, word: &str) -> f64 {
    let specs = doc.kernel().specs.borrow();
    let spec = specs.iter().rev().find(|s| s.starts_with("coil "));
    let spec = spec.expect("a coil");
    let (_, rest) = spec
        .split_once(&format!(" {word} "))
        .unwrap_or_else(|| panic!("no {word} in {spec}"));
    rest.split_whitespace().next().unwrap().parse().unwrap()
}

#[test]
fn a_coils_setbacks_reach_the_kernel_with_and_without_flat_ends() {
    let mut doc = Document::new(MockKernel::default());
    let coil = |extra: Value| {
        let mut value = json!({"type": "coil", "plane": "xy", "center": [0, 0], "diameter": 40,
            "helix": {"type": "revolutions_and_pitch", "revolutions": 3, "pitch": 10},
            "section_size": 4, "operation": "new_body"});
        for (key, item) in extra.as_object().unwrap() {
            value[key] = item.clone();
        }
        value
    };
    // A quarter turn off the start and a turn's rise off the end: the coil of
    // the turns between, of the same pitch and diameter.
    let cut = json!({"start_setback": {"angle": "90 deg"},
                     "end_setback": {"axial_distance": "10 mm"}});
    let uid = add(&mut doc, coil(cut.clone()));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!((number_after(&doc, "revolutions") - 1.75).abs() < 1e-9);
    assert!((number_after(&doc, "pitch") - 10.0).abs() < 1e-9);
    assert!((number_after(&doc, "diameter") - 40.0).abs() < 1e-9);
    // With a flat start the whole coil and what is cut off it.
    let mut flat = cut;
    flat["start"] = json!({"flat_angle": "180 deg", "transition_angle": "0 deg"});
    let uid = add(&mut doc, coil(flat));
    assert_eq!(doc.status(uid), Some(&FeatureStatus::Ok));
    assert!((number_after(&doc, "revolutions") - 3.0).abs() < 1e-9);
    assert!((number_after(&doc, "setbacks") - std::f64::consts::FRAC_PI_2).abs() < 1e-9);
}
