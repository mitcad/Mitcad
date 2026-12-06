// SPDX-License-Identifier: MIT
//! A 3D Equation Curve as a Pipe's path through a Move's moved copy or a
//! sketch curve projected from it (mitcad#3579), through the JSON api with
//! the mock kernel. A self-crossing curve is refused there as it is when
//! the path names the curve itself (mitcad#3513), the crossing as the
//! place; a curve that comes closer to itself than the Pipe's section is
//! wide, without crossing, is refused with its own words, the two nearest
//! points as the places. Both before the geometry kernel is asked, with
//! no names, ids or coordinates in the text.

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

/// The figure-eight lifted where it starts and lowered half a turn on:
/// its two passes over the origin lie 1 mm apart (z = 0.5 and z = -0.5),
/// so it does not cross itself; seen along Z it does, at the origin.
fn near_eight() -> Value {
    json!({"type": "equation_curve", "x": "10*sin(2*t)", "y": "10*sin(t)",
           "z": "0.5*cos(t)", "start": 0, "end": "2*PI"})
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

/// Refused as a path that comes about 1 mm close to itself under a
/// section of `size`, painted at the two passes at `z` and `z - 1`.
fn refused_as_near(error: &FeatureError, size: &str, z: f64) {
    assert!(
        error.message.contains("the path comes within")
            && error.message.contains(&format!(
                "mm of itself, closer than the pipe's section of {size} mm is wide"
            )),
        "{error:?}"
    );
    in_words(error);
    let mut zs: Vec<f64> = error
        .places
        .iter()
        .map(|place| match place {
            NoticePlace::Point { at } => {
                assert!(at[0].abs() <= 0.05 && at[1].abs() <= 0.05, "{at:?}");
                at[2]
            }
            other => panic!("points expected: {other:?}"),
        })
        .collect();
    zs.sort_by(f64::total_cmp);
    assert_eq!(zs.len(), 2, "{error:?}");
    assert!((zs[0] - (z - 1.0)).abs() <= 0.05, "{zs:?}");
    assert!((zs[1] - z).abs() <= 0.05, "{zs:?}");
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

#[test]
fn a_pipe_along_a_projected_curve_that_crosses_itself_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    // In space the curve passes over the origin twice, 1 mm apart.
    let curve = add(&mut doc, near_eight());
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert!(
        doc.warnings(uid(&curve)).is_empty(),
        "{:?}",
        doc.warnings(uid(&curve))
    );
    // Projected onto XY, linked, it crosses itself at the origin.
    let sketch = command(&mut doc, json!({"cmd": "sketch.create", "plane": "xy"}))["uid"]
        .as_str()
        .expect("a sketch")
        .to_owned();
    let projected = command(
        &mut doc,
        json!({"cmd": "sketch.project", "sketch": sketch, "source": {"feature": curve},
               "linked": true}),
    );
    let projected_curve = projected["entities"]
        .as_array()
        .expect("entities")
        .iter()
        .filter_map(Value::as_str)
        .find(|e| e.starts_with('c'))
        .unwrap_or_else(|| panic!("a projected curve: {projected}"))
        .to_owned();
    let piped = pipe(
        &mut doc,
        json!({"sketch": sketch, "curves": [projected_curve]}),
        0.5,
    );
    refused_as_crossing(&failure(&doc, &piped), [0.0, 0.0, 0.0]);
    assert_eq!(asked(&doc, "pipe", &piped), 0, "the kernel was asked");
}

#[test]
fn a_pipe_wider_than_the_curve_comes_to_itself_is_refused() {
    let mut doc = Document::new(MockKernel::default());
    let curve = add(&mut doc, near_eight());
    // A 2 mm section: the passes 1 mm apart would overlap.
    let wide = pipe(&mut doc, json!({"feature": curve}), 2.0);
    refused_as_near(&failure(&doc, &wide), "2", 0.5);
    assert_eq!(asked(&doc, "pipe", &wide), 0, "the kernel was asked");
    // The curve itself is made without a warning: it does not cross
    // itself.
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert!(
        doc.warnings(uid(&curve)).is_empty(),
        "{:?}",
        doc.warnings(uid(&curve))
    );
    // A 0.5 mm section fits between the passes.
    let thin = pipe(&mut doc, json!({"feature": curve}), 0.5);
    assert_eq!(status(&doc, &thin), FeatureStatus::Ok);
    assert!(asked(&doc, "pipe", &thin) >= 1, "the kernel was not asked");
    // Through a Move's copy 7 mm up, the same.
    let copy = moved_up(&mut doc, &curve);
    let wide_copy = pipe(&mut doc, json!({"feature": copy}), 2.0);
    refused_as_near(&failure(&doc, &wide_copy), "2", 7.5);
    assert_eq!(asked(&doc, "pipe", &wide_copy), 0, "the kernel was asked");
    // Along part of the path only, the place may lie beyond it: the
    // kernel is asked.
    let part = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2,
               "extent": {"type": "partial", "fraction": 0.25}, "operation": "new_body"}),
    );
    assert!(
        !matches!(status(&doc, &part), FeatureStatus::Failed(ref e) if e.message.contains("comes within")),
        "{:?}",
        status(&doc, &part)
    );
}
