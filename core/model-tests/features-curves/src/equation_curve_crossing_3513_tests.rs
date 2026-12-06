// SPDX-License-Identifier: MIT
//! A 3D Equation Curve that crosses itself (mitcad#3513) through the JSON
//! api with the mock kernel: a figure-eight, x = 10 sin(2t), y = 10 sin(t),
//! z = 0 over a whole turn, crosses itself at the origin. Alone it is made
//! with a warning painted there; a Pipe or a Sweep along it and a Loft
//! through it as a rail refuse it in words, with the place painted on
//! hover and no names, ids or coordinates in the text, before the
//! geometry kernel is asked; the curve keeps only its warning.

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::ids::FeatureUid;
use mitcad_model::notice::{FeatureError, NoticePlace, user_text_leaks};
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn failure(doc: &Document<MockKernel>, feature: &str) -> FeatureError {
    match status(doc, feature) {
        FeatureStatus::Failed(error) => error,
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

/// The figure-eight: it crosses itself at the origin (at t = 0 and
/// t = π), and ends where it starts.
fn figure_eight() -> Value {
    json!({"type": "equation_curve", "x": "10*sin(2*t)", "y": "10*sin(t)", "z": 0,
           "start": 0, "end": "2*PI"})
}

/// The places name one point, near the origin.
fn at_the_crossing(places: &[NoticePlace]) {
    match places {
        [NoticePlace::Point { at }] => assert!(
            at.iter().all(|c| c.abs() <= 0.05),
            "the crossing is painted at {at:?}"
        ),
        other => panic!("one point expected: {other:?}"),
    }
}

/// The kernel specs of a feature: none when it was refused before the
/// kernel was asked.
fn asked(doc: &Document<MockKernel>, kind: &str, feature: &str) -> usize {
    let lead = format!("{kind} {feature} ");
    doc.kernel()
        .specs
        .borrow()
        .iter()
        .filter(|s| s.starts_with(&lead))
        .count()
}

/// The refusal says in words that `what` crosses itself; the place is the
/// failure's, not the text's.
fn refused_in_words(error: &FeatureError, what: &str) {
    assert!(
        error
            .message
            .contains(&format!("{what} crosses or touches itself")),
        "{error:?}"
    );
    assert!(
        user_text_leaks(&error.message).is_none(),
        "{:?} names what a person does not see",
        error.message
    );
    assert!(!error.message.contains("EquationCurve"), "{error:?}");
    assert!(!error.message.contains('('), "{error:?}");
    at_the_crossing(&error.places);
}

/// The curve itself is made, with the warning only, painted at its
/// crossing.
fn only_warned(doc: &Document<MockKernel>, curve: &str) {
    assert_eq!(status(doc, curve), FeatureStatus::Ok);
    let warnings = doc.warnings(uid(curve));
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("crosses or touches itself")),
        "{warnings:?}"
    );
    let places = doc.warning_places(uid(curve));
    let (_, places) = places
        .iter()
        .find(|(m, _)| m.contains("crosses or touches itself"))
        .expect("the warning has its place");
    at_the_crossing(places);
}

#[test]
fn alone_the_curve_only_warns() {
    let mut doc = Document::new(MockKernel::default());
    let curve = add(&mut doc, figure_eight());
    only_warned(&doc, &curve);
}

#[test]
fn a_pipe_along_it_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    let curve = add(&mut doc, figure_eight());
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    refused_in_words(&failure(&doc, &pipe), "the path");
    assert_eq!(asked(&doc, "pipe", &pipe), 0, "the kernel was asked");
    only_warned(&doc, &curve);
    // A curve that does not cross itself drives the Pipe: half a circle
    // rising 5 mm.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "equation_curve",
               "x": "10*cos(t)", "y": "10*sin(t)", "z": "5*t/PI", "start": 0, "end": "PI"}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert!(
        doc.warnings(uid(&curve)).is_empty(),
        "{:?}",
        doc.warnings(uid(&curve))
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    assert!(asked(&doc, "pipe", &pipe) >= 1, "the kernel was not asked");
}

#[test]
fn a_sweep_along_it_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    // A 2 mm circle on the YZ plane, at the curve's start.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    let circle = command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 2}),
    );
    let region = circle["region"].as_str().expect("a region").to_owned();
    let curve = add(&mut doc, figure_eight());
    let sweep = add(
        &mut doc,
        json!({"type": "sweep", "profiles": [{"sketch": "F1", "region": region}],
               "path": {"feature": curve}, "operation": "new_body"}),
    );
    refused_in_words(&failure(&doc, &sweep), "the path");
    assert_eq!(asked(&doc, "sweep", &sweep), 0, "the kernel was asked");
    only_warned(&doc, &curve);
}

#[test]
fn a_loft_through_it_as_a_rail_is_refused_in_words() {
    let mut doc = Document::new(MockKernel::default());
    // Two 10 mm circles, on the XY and the YZ plane.
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F1", "center": [0, 0], "diameter": 10}),
    );
    command(&mut doc, json!({"cmd": "sketch.create", "plane": "yz"}));
    command(
        &mut doc,
        json!({"cmd": "sketch.add_circle", "sketch": "F2", "center": [0, 5], "diameter": 10}),
    );
    let curve = add(&mut doc, figure_eight());
    let loft = add(
        &mut doc,
        json!({"type": "loft", "sections": [
                {"type": "profile", "sketch": "F1", "region": "r{c1}"},
                {"type": "profile", "sketch": "F2", "region": "r{c1}"}],
               "rails": [{"feature": curve}], "operation": "new_body"}),
    );
    refused_in_words(&failure(&doc, &loft), "a rail");
    assert_eq!(asked(&doc, "loft", &loft), 0, "the kernel was asked");
    only_warned(&doc, &curve);
}
