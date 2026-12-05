// SPDX-License-Identifier: MIT
//! 3D Equation Curve (mitcad#3222) through the JSON api with the mock
//! kernel: a helical spring with flat ends written as one curve of the
//! parameters `r`, `p` and `n` lies on its cylinder from (10, 0, 0) up to
//! (10, 0, p (n - 1)), drives a Pipe, and follows a changed pitch with the
//! Pipe after it; it keeps its formulas through save and reopen; it is
//! placed in a Coordinate System's frame; a renamed parameter is renamed in
//! its formulas and one they name is not deleted; its refusals say what is
//! wrong. The solid is checked with OCCT by
//! `tools/cli/tests/equation_curve.json` (`cli.equation_curve`).

use serde_json::{Value, json};

use mitcad_model::Document;
use mitcad_model::FeatureStatus;
use mitcad_model::features::intersection_curve::curve_polyline;
use mitcad_model::ids::FeatureUid;
use mitcad_model::kernel::Curve3;
use mitcad_model::testing::MockKernel;
use mitcad_model_api::DocumentApi;

fn command(doc: &mut Document<MockKernel>, value: Value) -> Value {
    let result = doc
        .command(&value.to_string())
        .unwrap_or_else(|e| panic!("{value}: {e}"));
    serde_json::from_str(&result).unwrap()
}

fn refused(doc: &mut Document<MockKernel>, value: Value) -> String {
    match doc.command(&value.to_string()) {
        Ok(answer) => panic!("{value} was not refused: {answer}"),
        Err(e) => e.to_string(),
    }
}

fn query(doc: &Document<MockKernel>, value: Value) -> Value {
    serde_json::from_str(&doc.query(&value.to_string()).unwrap()).unwrap()
}

fn uid(name: &str) -> FeatureUid {
    name.parse().unwrap()
}

fn status(doc: &Document<MockKernel>, feature: &str) -> FeatureStatus {
    doc.status(uid(feature)).cloned().expect("recomputed")
}

fn error(doc: &Document<MockKernel>, feature: &str) -> String {
    match status(doc, feature) {
        FeatureStatus::Failed(message) => message.agent_text().to_owned(),
        other => panic!("expected a failure, got {other:?}"),
    }
}

fn add(doc: &mut Document<MockKernel>, def: Value) -> String {
    command(doc, json!({"cmd": "add_feature", "def": def}))["uid"]
        .as_str()
        .expect("a uid")
        .to_owned()
}

fn near(a: [f64; 3], b: [f64; 3], tolerance: f64) -> bool {
    (0..3).all(|k| (a[k] - b[k]).abs() <= tolerance)
}

/// The curve's points as it is drawn (on the spline).
fn drawn(doc: &Document<MockKernel>, feature: &str) -> Vec<[f64; 3]> {
    let curve = doc.feature_curve(uid(feature)).expect("a curve");
    assert_eq!(curve.len(), 1, "one piece");
    assert_eq!(curve[0].name, format!("{feature}:curve1"));
    assert!(
        matches!(curve[0].curve, Curve3::BSpline { .. }),
        "{:?}",
        curve[0].curve
    );
    curve_polyline(&curve)
}

/// `t` in turns: one flat turn at each end, its pitch rising from 0 to
/// `p` over it and falling back to 0 over the last (z'' = 0 where they
/// meet the middle turns, so the curve is smooth there), `n` turns in all
/// of radius `r`, `p (n - 1)` high.
fn spring() -> Value {
    json!({"type": "equation_curve",
           "x": "r*cos(2*PI*t)", "y": "r*sin(2*PI*t)",
           "z": "p*if(t < 1, t/2 - sin(PI*t)/(2*PI), \
                 if(t > n - 1, n - 1 - ((n - t)/2 - sin(PI*(n - t))/(2*PI)), t - 1/2))",
           "start": 0, "end": "n"})
}

/// The design's parameters `r` = 10 mm, `p` = 5 mm and `n` = 6.
fn design() -> Document<MockKernel> {
    let mut doc = Document::new(MockKernel::default());
    for (name, expression) in [("r", "10 mm"), ("p", "5 mm"), ("n", "6")] {
        command(
            &mut doc,
            json!({"cmd": "add_parameter", "name": name, "expression": expression}),
        );
    }
    doc
}

/// The spring lies on its cylinder between its ends, its ends turns flat.
fn assert_spring(doc: &Document<MockKernel>, feature: &str, height: f64) {
    let points = drawn(doc, feature);
    let (first, last) = (points[0], points[points.len() - 1]);
    assert!(near(first, [10.0, 0.0, 0.0], 1e-9), "{first:?}");
    assert!(near(last, [10.0, 0.0, height], 1e-9), "{last:?}");
    for p in &points {
        assert!(
            (p[0].hypot(p[1]) - 10.0).abs() <= 0.01,
            "{p:?} is off the cylinder"
        );
        assert!(
            p[2] >= -0.01 && p[2] <= height + 0.01,
            "{p:?} is beyond the ends"
        );
    }
}

#[test]
fn a_spring_with_flat_ends_drives_a_pipe_and_follows_its_pitch() {
    let mut doc = design();
    let curve = add(&mut doc, spring());
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_spring(&doc, &curve, 25.0);
    // Construction geometry, listed by the feature_curves query.
    let curves = query(&doc, json!({"query": "feature_curves"}));
    assert_eq!(curves[0]["name"], "EquationCurve1", "{curves}");
    // A 2 mm Pipe along it (a circle swept along the curve).
    let pipe = add(
        &mut doc,
        json!({"type": "pipe", "path": {"feature": curve}, "size": 2, "operation": "new_body"}),
    );
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    let piped = |doc: &Document<MockKernel>| -> Vec<String> {
        doc.kernel()
            .specs
            .borrow()
            .iter()
            .filter(|s| s.starts_with(&format!("pipe {pipe} ")))
            .cloned()
            .collect()
    };
    let before = piped(&doc);
    assert!(
        before
            .last()
            .is_some_and(|s| s.contains(&format!("path {curve}:curve1 "))),
        "{before:?}"
    );
    // The pitch changes: the curve is made again, 20 high, and so is the
    // Pipe along it.
    command(
        &mut doc,
        json!({"cmd": "set_parameter", "name": "p", "expression": "4 mm"}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_spring(&doc, &curve, 20.0);
    assert_eq!(status(&doc, &pipe), FeatureStatus::Ok);
    assert!(
        piped(&doc).len() > before.len(),
        "the pipe was not made again"
    );
}

#[test]
fn it_keeps_its_formulas_through_save_and_reopen() {
    let mut doc = design();
    let curve = add(&mut doc, spring());
    let saved = doc.to_json();
    let mut loaded = Document::from_json(&saved, MockKernel::default()).unwrap();
    assert_eq!(loaded.to_json(), saved);
    loaded.recompute();
    assert_eq!(status(&loaded, &curve), FeatureStatus::Ok);
    assert_spring(&loaded, &curve, 25.0);
    let feature = query(&loaded, json!({"query": "feature", "uid": curve}));
    let def = &feature["def"];
    assert_eq!(def["type"], "equation_curve", "{feature}");
    assert_eq!(def["x"], "r*cos(2*PI*t)");
    assert_eq!(def["start"], "0");
    assert_eq!(def["end"], "n");
    // The default tolerance and a plain t are left out.
    assert!(def.get("tolerance").is_none(), "{def}");
    assert!(def.get("variable_unit").is_none(), "{def}");
}

#[test]
fn it_is_placed_in_a_coordinate_system() {
    let mut doc = design();
    // Origin at (100, 0, 50), X turned 90 degrees about Z: along +Y, its Y
    // along -X.
    let frame = add(
        &mut doc,
        json!({"type": "coordinate_system", "origin": {"point": [100, 0, 50]},
               "angle": "90 deg"}),
    );
    assert_eq!(status(&doc, &frame), FeatureStatus::Ok);
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "t", "y": "t^2/10", "z": "2*t",
               "start": 0, "end": 10, "frame": frame}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let points = drawn(&doc, &curve);
    // (0, 0, 0) of the frame is its origin; (10, 10, 20) of it is
    // 10 along +Y, 10 along -X and 20 up from there.
    assert!(near(points[0], [100.0, 0.0, 50.0], 1e-9), "{:?}", points[0]);
    let last = points[points.len() - 1];
    assert!(near(last, [90.0, 10.0, 70.0], 1e-9), "{last:?}");
    // An angle in degrees with t an angle: a quarter circle of radius 10
    // on the frame's XY plane.
    command(
        &mut doc,
        json!({"cmd": "edit_feature", "uid": curve, "def": {"type": "equation_curve",
               "x": "10*cos(t)", "y": "10*sin(t)", "z": 0, "start": 0, "end": 90,
               "variable_unit": "angle", "frame": frame}}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let points = drawn(&doc, &curve);
    let last = points[points.len() - 1];
    assert!(near(last, [90.0, 0.0, 50.0], 1e-9), "{last:?}");
}

#[test]
fn a_renamed_parameter_follows_and_a_used_one_stays() {
    let mut doc = design();
    let curve = add(&mut doc, spring());
    command(
        &mut doc,
        json!({"cmd": "rename_parameter", "name": "p", "new_name": "pitch"}),
    );
    let feature = query(&doc, json!({"query": "feature", "uid": curve}));
    let z = feature["def"]["z"].as_str().unwrap();
    assert!(z.starts_with("pitch*if("), "{z}");
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    assert_spring(&doc, &curve, 25.0);
    let message = refused(
        &mut doc,
        json!({"cmd": "delete_parameter", "name": "pitch"}),
    );
    assert!(message.contains("EquationCurve1"), "{message}");
}

#[test]
fn refusals_say_what_is_wrong() {
    let mut doc = design();
    // A reversed range.
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "t", "y": 0, "z": 0, "start": 5, "end": 1}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("empty or reversed"), "{message}");
    // A formula that gives an angle, not a length.
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "t", "y": 0, "z": "t * 1 deg",
               "start": 0, "end": 1}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("formula z gives no length"), "{message}");
    // A name that is no parameter.
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "t", "y": "q*t", "z": 0, "start": 0, "end": 1}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("formula y"), "{message}");
    // A curve that stands still.
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "r", "y": 0, "z": 0, "start": 0, "end": 1}),
    );
    let message = error(&doc, &curve);
    assert!(message.contains("the same point"), "{message}");
    // A formula that does not read, or none, is refused at once.
    let message = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "equation_curve", "x": "t", "y": "(",
               "z": 0, "start": 0, "end": 1}}),
    );
    assert!(message.contains("formula y does not read"), "{message}");
    let message = refused(
        &mut doc,
        json!({"cmd": "add_feature", "def": {"type": "equation_curve", "x": "t", "y": " ",
               "z": 0, "start": 0, "end": 1}}),
    );
    assert!(message.contains("needs the formula y"), "{message}");
    // A curve that crosses itself is made, with a warning.
    let curve = add(
        &mut doc,
        json!({"type": "equation_curve", "x": "10*sin(t)", "y": "10*sin(t)*cos(t)", "z": 0,
               "start": 0, "end": "2*PI"}),
    );
    assert_eq!(status(&doc, &curve), FeatureStatus::Ok);
    let warnings = doc.warnings(uid(&curve));
    assert!(
        warnings
            .iter()
            .any(|w| w.contains("crosses or touches itself")),
        "{warnings:?}"
    );
}
