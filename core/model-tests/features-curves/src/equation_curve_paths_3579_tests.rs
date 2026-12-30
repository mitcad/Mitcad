// SPDX-License-Identifier: MIT
//! A 3D Equation Curve as a Pipe's path through a Move's moved copy
//! (mitcad#3579), through the JSON api with the mock kernel. A self-crossing
//! curve is refused there as it is when the path names the curve itself
//! (mitcad#3513), the crossing as the place, before the geometry kernel is
//! asked, with no names, ids or coordinates in the text.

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

/// The figure-eight of mitcad#3513: it crosses itself at the origin (at
/// t = 0 and t = π), and ends where it starts.
fn figure_eight() -> Value {
    json!({"type": "equation_curve", "x": "10*sin(2*t)", "y": "10*sin(t)", "z": 0,
           "start": 0, "end": "2*PI"})
}

/// A Move's copy of `curve` 7 mm up.
fn moved_up(doc: &mut Document<MockKernel>, curve: &str) -> String {
    add(
        doc,
        json!({"type": "move", "bodies": [], "curves": [curve], "copy": true,
               "transform": {"type": "translate_xyz", "x": 0, "y": 0, "z": 7}}),
    )
}

fn pipe(doc: &mut Document<MockKernel>, path: Value, size: f64) -> String {
    add(
        doc,
        json!({"type": "pipe", "path": path, "size": size, "operation": "new_body"}),
    )
}

/// The places name one point, within 0.05 mm of `at`.
fn painted_at(places: &[NoticePlace], at: [f64; 3]) {
    match places {
        [NoticePlace::Point { at: p }] => assert!(
            (0..3).all(|k| (p[k] - at[k]).abs() <= 0.05),
            "painted at {p:?}, not {at:?}"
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

/// The text says what is wrong in words, without what a person does not
/// see.
fn in_words(error: &FeatureError) {
    assert!(
        user_text_leaks(&error.message).is_none(),
        "{:?} names what a person does not see",
        error.message
    );
    assert!(!error.message.contains("EquationCurve"), "{error:?}");
    assert!(!error.message.contains("Move"), "{error:?}");
    assert!(!error.message.contains('('), "{error:?}");
}

/// Refused as a self-crossing path, painted at `at`.
fn refused_as_crossing(error: &FeatureError, at: [f64; 3]) {
    assert!(
        error
            .message
            .contains("the path crosses or touches itself, so the pipe along it"),
        "{error:?}"
    );
    in_words(error);
    painted_at(&error.places, at);
}

#[test]
fn a_pipe_along_a_moved_copy_of_a_self_crossing_curve_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    let curve = add(&mut doc, figure_eight());
    let copy = moved_up(&mut doc, &curve);
    assert_eq!(status(&doc, &copy), FeatureStatus::Ok);
    let piped = pipe(&mut doc, json!({"feature": copy}), 2.0);
    // The copy's crossing, 7 mm above the curve's.
    refused_as_crossing(&failure(&doc, &piped), [0.0, 0.0, 7.0]);
    assert_eq!(asked(&doc, "pipe", &piped), 0, "the kernel was asked");
    // A curve that does not cross itself, moved, drives the Pipe: half a
    // circle rising 5 mm.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "equation_curve",
               "x": "10*cos(t)", "y": "10*sin(t)", "z": "5*t/PI", "start": 0, "end": "PI"}}),
    );
    assert_eq!(status(&doc, &piped), FeatureStatus::Ok);
    assert!(asked(&doc, "pipe", &piped) >= 1, "the kernel was not asked");
}
